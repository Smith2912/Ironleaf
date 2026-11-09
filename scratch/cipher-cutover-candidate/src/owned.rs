//! Raw coalesced tail custody and bounded diagnostic ciphertext staging.
use crate::policy::{Ledger, SessionPlan, Usage};
use ironleaf_java::login::{self, ClientboundLogin, LoginLimits, ServerboundLogin};
use ironleaf_wire::frame::{self, FrameLimits};
use std::time::{Duration, Instant};
const MAXIMUM_LIFETIME: Duration = Duration::from_secs(10);
const INPUT: usize = 8192;
const REQUEST: usize = 512;
const SEGMENT: usize = 4096;

/// Pre-authentication storage only. It contains no key, peer claim, or grant.
/// Both capacities are charged before either buffer can be used by a cutover.
pub struct CipherBufferReservation {
    input: Vec<u8>,
    plain: Vec<u8>,
}
impl CipherBufferReservation {
    pub fn try_reserve(maximum_bytes: usize) -> Result<Self, CutoverError> {
        let mut input = Vec::new();
        input
            .try_reserve_exact(INPUT)
            .map_err(|_| CutoverError::InputCapacity)?;
        let remaining = maximum_bytes
            .checked_sub(input.capacity())
            .ok_or(CutoverError::InputCapacity)?;
        let mut plain = Vec::new();
        plain
            .try_reserve_exact(INPUT)
            .map_err(|_| CutoverError::InputCapacity)?;
        if plain.capacity() > remaining {
            return Err(CutoverError::InputCapacity);
        }
        input.resize(INPUT, 0);
        plain.resize(INPUT, 0);
        Ok(Self { input, plain })
    }
    pub fn reserved_bytes(&self) -> Option<usize> {
        self.input.capacity().checked_add(self.plain.capacity())
    }
}
impl Drop for CipherBufferReservation {
    fn drop(&mut self) {
        self.input.fill(0);
        self.plain.fill(0);
    }
}
#[cfg(feature = "bounded-session")]
fn service_error(error: ironleaf_session_service_candidate::ServiceError) -> CutoverError {
    match error {
        ironleaf_session_service_candidate::ServiceError::Expired => CutoverError::Expired,
        _ => CutoverError::Policy,
    }
}
const REFUSAL: &str = r#"{"text":"Authentication unavailable"}"#;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutoverError {
    Closed,
    InvalidDeadline,
    Expired,
    OutputPending,
    InputCapacity,
    PlaintextPending,
    Malformed,
    Crypto,
    Policy,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutoverStep {
    NeedInput,
    CipherReadyAdmissionBlocked,
}
trait Duplex {
    fn usage(&self) -> [Usage; 2];
    fn decrypt(&mut self, input: &[u8]) -> Result<(), CutoverError>;
    fn incoming(&self) -> &[u8];
    fn consume_incoming(&mut self, n: usize) -> Result<(), CutoverError>;
    fn encrypt(&mut self, input: &[u8]) -> Result<(), CutoverError>;
    fn outgoing(&self) -> &[u8];
    fn consume_outgoing(&mut self, n: usize) -> Result<(), CutoverError>;
}
trait Backend {
    type Pair: Duplex;
    fn key(&self) -> &[u8];
    fn token(&self) -> [u8; 4];
    fn respond(&mut self, secret: &[u8], token: &[u8]) -> Result<Self::Pair, CutoverError>;
}
struct Owner<B: Backend> {
    deadline: Instant,
    policy: Option<Ledger>,
    backend: Option<B>,
    pair: Option<B::Pair>,
    buffers: CipherBufferReservation,
    input_len: usize,
    plain_len: usize,
    request: [u8; REQUEST],
    request_len: usize,
    request_written: usize,
    closed: bool,
    disconnect: bool,
}
fn login_limits() -> LoginLimits {
    LoginLimits {
        maximum_payload_bytes: 517,
        maximum_array_bytes: 256,
        maximum_rest_bytes: 0,
    }
}
fn hello_limits() -> LoginLimits {
    LoginLimits {
        maximum_payload_bytes: 509,
        maximum_array_bytes: 294,
        maximum_rest_bytes: 0,
    }
}
fn framing(maximum_body_bytes: usize) -> FrameLimits {
    FrameLimits {
        maximum_body_bytes,
        maximum_length_prefix_bytes: 3,
    }
}
impl<B: Backend> Owner<B> {
    fn new(backend: B, deadline: Instant) -> Result<Self, CutoverError> {
        let buffers = CipherBufferReservation::try_reserve(2 * INPUT)?;
        let now = Instant::now();
        if deadline <= now || deadline.duration_since(now) > MAXIMUM_LIFETIME {
            return Err(CutoverError::InvalidDeadline);
        }
        if ![162, 294].contains(&backend.key().len()) {
            return Err(CutoverError::Malformed);
        }
        let token = backend.token();
        // Parent-relayed contained26.3 facts confirm empty server ID and true
        // authentication. Source framing alone establishes no client acceptance.
        let payload = login::encode_clientbound(
            &ClientboundLogin::Hello {
                server_id: "",
                public_key: backend.key(),
                challenge: &token,
                should_authenticate: true,
            },
            hello_limits(),
        )
        .map_err(|_| CutoverError::Malformed)?;
        let bytes = frame::encode_uncompressed(1, &payload, framing(REQUEST - 3))
            .map_err(|_| CutoverError::Malformed)?;
        if bytes.len() > REQUEST {
            return Err(CutoverError::Malformed);
        }
        let mut request = [0; REQUEST];
        request[..bytes.len()].copy_from_slice(&bytes);
        if Instant::now() >= deadline {
            return Err(CutoverError::Expired);
        }
        Ok(Self {
            deadline,
            policy: None,
            backend: Some(backend),
            pair: None,
            buffers,
            input_len: 0,
            plain_len: 0,
            request,
            request_len: bytes.len(),
            request_written: 0,
            closed: false,
            disconnect: false,
        })
    }
    // Build the same fixed request while the caller retains the backend on
    // every ordinary failure. No alternate key, token or policy is accepted.
    #[cfg(any(test, feature = "native"))]
    fn new_retaining(backend: B, deadline: Instant) -> Result<Self, (CutoverError, B)> {
        let buffers = match CipherBufferReservation::try_reserve(2 * INPUT) {
            Ok(value) => value,
            Err(error) => return Err((error, backend)),
        };
        Self::new_retaining_reserved(backend, deadline, buffers)
    }
    fn new_retaining_reserved(
        backend: B,
        deadline: Instant,
        buffers: CipherBufferReservation,
    ) -> Result<Self, (CutoverError, B)> {
        let request_result = (|| -> Result<_, CutoverError> {
            let now = Instant::now();
            if deadline <= now || deadline.duration_since(now) > MAXIMUM_LIFETIME {
                return Err(CutoverError::InvalidDeadline);
            }
            if ![162, 294].contains(&backend.key().len()) {
                return Err(CutoverError::Malformed);
            }
            let token = backend.token();
            let payload = login::encode_clientbound(
                &ClientboundLogin::Hello {
                    server_id: "",
                    public_key: backend.key(),
                    challenge: &token,
                    should_authenticate: true,
                },
                hello_limits(),
            )
            .map_err(|_| CutoverError::Malformed)?;
            let bytes = frame::encode_uncompressed(1, &payload, framing(REQUEST - 3))
                .map_err(|_| CutoverError::Malformed)?;
            if bytes.len() > REQUEST {
                return Err(CutoverError::Malformed);
            }
            let mut request = [0; REQUEST];
            request[..bytes.len()].copy_from_slice(&bytes);
            if Instant::now() >= deadline {
                return Err(CutoverError::Expired);
            }
            Ok((request, bytes.len()))
        })();
        let (request, request_len) = match request_result {
            Ok(value) => value,
            Err(error) => return Err((error, backend)),
        };
        Ok(Self {
            deadline,
            policy: None,
            backend: Some(backend),
            pair: None,
            buffers,
            input_len: 0,
            plain_len: 0,
            request,
            request_len,
            request_written: 0,
            closed: false,
            disconnect: false,
        })
    }
    fn new_with_plan(backend: B, plan: SessionPlan) -> Result<Self, CutoverError> {
        let mut owner = Self::new(backend, plan.auth_deadline())?;
        owner.policy = Some(Ledger::new(plan));
        Ok(owner)
    }
    fn close(&mut self) {
        self.closed = true;
        self.buffers.input.fill(0);
        self.buffers.plain.fill(0);
        self.request.fill(0);
        self.input_len = 0;
        self.plain_len = 0;
        self.request_len = 0;
        self.request_written = 0;
        self.pair = None;
        self.backend = None;
    }
    fn fail<T>(&mut self, error: CutoverError) -> Result<T, CutoverError> {
        self.close();
        Err(error)
    }
    fn check(&self) -> Result<(), CutoverError> {
        if self.closed {
            Err(CutoverError::Closed)
        } else if Instant::now() >= self.deadline {
            Err(CutoverError::Expired)
        } else {
            Ok(())
        }
    }
    fn poll_deadline(&mut self) -> Result<(), CutoverError> {
        match self.check() {
            Err(CutoverError::Expired) => self.fail(CutoverError::Expired),
            result => result,
        }
    }
    fn receive(&mut self, bytes: &[u8]) -> Result<(), CutoverError> {
        self.poll_deadline()?;
        if self.closed || self.disconnect {
            return Err(CutoverError::Closed);
        }
        if self.pair.is_some() {
            if self.plain_len != 0 {
                return Err(CutoverError::PlaintextPending);
            }
            if bytes.len() > INPUT {
                return self.fail(CutoverError::InputCapacity);
            }
            let result = match self.pair.as_mut() {
                Some(pair) => decrypt_into(
                    pair,
                    bytes,
                    &mut self.buffers.plain,
                    self.deadline,
                    &mut self.policy,
                ),
                None => Err(CutoverError::Closed),
            };
            match result {
                Ok(n) => {
                    self.poll_deadline()?;
                    self.plain_len = n;
                    Ok(())
                }
                Err(error) => self.fail(error),
            }
        } else {
            if bytes.len() > INPUT - self.input_len {
                return self.fail(CutoverError::InputCapacity);
            }
            self.buffers.input[self.input_len..self.input_len + bytes.len()].copy_from_slice(bytes);
            self.input_len += bytes.len();
            Ok(())
        }
    }
    fn process_key(&mut self) -> Result<CutoverStep, CutoverError> {
        self.poll_deadline()?;
        if self.closed {
            return Err(CutoverError::Closed);
        }
        if self.pair.is_some() {
            return Err(CutoverError::Malformed);
        }
        if self.request_written != self.request_len {
            return Err(CutoverError::OutputPending);
        }
        let packet =
            match frame::decode_uncompressed(&self.buffers.input[..self.input_len], framing(517)) {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(CutoverStep::NeedInput),
                Err(_) => return self.fail(CutoverError::Malformed),
            };
        let key = match login::decode_serverbound(packet.id, packet.payload, login_limits()) {
            Ok(ServerboundLogin::Key {
                key_bytes,
                encrypted_challenge,
            }) => (key_bytes, encrypted_challenge),
            _ => return self.fail(CutoverError::Malformed),
        };
        // Canonical entire plaintext KEY frame is an original strict policy.
        // Reencode/preallocate BEFORE irreversible crypto; remaining raw bytes
        // are not interpreted as plaintext frames, including their outer prefix.
        let payload = login::encode_serverbound(
            &ServerboundLogin::Key {
                key_bytes: key.0,
                encrypted_challenge: key.1,
            },
            login_limits(),
        )
        .map_err(|_| CutoverError::Malformed);
        let canonical = match payload.and_then(|p| {
            frame::encode_uncompressed(1, &p, framing(517)).map_err(|_| CutoverError::Malformed)
        }) {
            Ok(bytes) => bytes,
            Err(error) => return self.fail(error),
        };
        if canonical != self.buffers.input[..packet.consumed] {
            return self.fail(CutoverError::Malformed);
        }
        let consumed = packet.consumed;
        if let Err(error) = self.check() {
            return self.fail(error);
        }
        let mut pair = match self.backend.as_mut() {
            Some(backend) => match backend.respond(key.0, key.1) {
                Ok(pair) => pair,
                Err(error) => return self.fail(error),
            },
            None => return self.fail(CutoverError::Closed),
        };
        // All tail decryption/copies complete in private staging before the
        // cutover becomes visible. Any partial failure closes and clears both
        // directions; no caller can retry transformation or observe partial tail.
        let length = match decrypt_into(
            &mut pair,
            &self.buffers.input[consumed..self.input_len],
            &mut self.buffers.plain,
            self.deadline,
            &mut self.policy,
        ) {
            Ok(length) => length,
            Err(error) => return self.fail(error),
        };
        self.poll_deadline()?;
        self.buffers.input.fill(0);
        self.input_len = 0;
        self.plain_len = length;
        self.request.fill(0);
        self.request_len = 0;
        self.request_written = 0;
        self.backend = None;
        self.pair = Some(pair);
        Ok(CutoverStep::CipherReadyAdmissionBlocked)
    }
    fn output(&self) -> Result<&[u8], CutoverError> {
        self.check()?;
        Ok(if let Some(pair) = &self.pair {
            pair.outgoing()
        } else {
            &self.request[self.request_written..self.request_len]
        })
    }
    fn consume_output(&mut self, n: usize) -> Result<(), CutoverError> {
        self.poll_deadline()?;
        if self.closed {
            return Err(CutoverError::Closed);
        }
        if let Some(pair) = self.pair.as_mut() {
            if pair.consume_outgoing(n).is_err() {
                return self.fail(CutoverError::Crypto);
            }
            if self.disconnect && pair.outgoing().is_empty() {
                self.close();
            }
        } else {
            if n > self.request_len - self.request_written {
                return self.fail(CutoverError::Malformed);
            }
            self.request_written += n;
        }
        Ok(())
    }
    fn plaintext(&self) -> Result<&[u8], CutoverError> {
        self.check()?;
        Ok(&self.buffers.plain[..self.plain_len])
    }
    fn consume_plaintext(&mut self, n: usize) -> Result<(), CutoverError> {
        self.poll_deadline()?;
        if self.closed {
            return Err(CutoverError::Closed);
        }
        if n > self.plain_len {
            return self.fail(CutoverError::Malformed);
        }
        self.buffers.plain.copy_within(n..self.plain_len, 0);
        self.buffers.plain[self.plain_len - n..self.plain_len].fill(0);
        self.plain_len -= n;
        Ok(())
    }
    fn stage_diagnostic_output(&mut self, plaintext: &[u8]) -> Result<(), CutoverError> {
        self.stage_output(plaintext, false)
    }
    fn stage_output(&mut self, plaintext: &[u8], shutdown: bool) -> Result<(), CutoverError> {
        self.poll_deadline()?;
        if self.disconnect {
            return Err(CutoverError::Closed);
        }
        if self.plain_len != 0 {
            return Err(CutoverError::PlaintextPending);
        }
        let Some(pair) = self.pair.as_mut() else {
            return Err(CutoverError::Malformed);
        };
        if !pair.outgoing().is_empty() {
            return Err(CutoverError::OutputPending);
        }
        if plaintext.is_empty() {
            return Err(CutoverError::Malformed);
        }
        if plaintext.len() > SEGMENT {
            return self.fail(CutoverError::InputCapacity);
        }
        if Instant::now() >= self.deadline {
            return self.fail(CutoverError::Expired);
        }
        // NativeDuplex owns the shared outbound lifetime quota, including prior
        // diagnostic/refusal updates. Never replace its pair or reset counters.
        if let Some(policy) = self.policy.as_mut() {
            if let Err(error) = policy.charge(1, plaintext.len(), shutdown, pair.usage()) {
                return self.fail(error);
            }
        }
        let result = pair.encrypt(plaintext);
        if let Some(policy) = self.policy.as_ref() {
            if let Err(error) = policy.verify(Duplex::usage(pair)) {
                return self.fail(error);
            }
        }
        if result.is_err() || pair.outgoing().len() != plaintext.len() {
            return self.fail(CutoverError::Crypto);
        }
        self.poll_deadline()?;
        self.disconnect |= shutdown;
        Ok(())
    }
    fn stage_refusal(&mut self) -> Result<(), CutoverError> {
        self.poll_deadline()?;
        if self.closed || self.disconnect {
            return Err(CutoverError::Closed);
        }
        let Some(pair) = self.pair.as_mut() else {
            return Err(CutoverError::Malformed);
        };
        if !pair.outgoing().is_empty() {
            return Err(CutoverError::OutputPending);
        }
        // This refusal path frames only a fixed Disconnect. The diagnostic
        // staging seam carries bytes without interpreting or granting admission.
        let payload = login::encode_clientbound(
            &ClientboundLogin::Disconnect { reason: REFUSAL },
            login_limits(),
        )
        .map_err(|_| CutoverError::Malformed)?;
        let bytes = frame::encode_uncompressed(0, &payload, framing(SEGMENT - 3))
            .map_err(|_| CutoverError::Malformed)?;
        if Instant::now() >= self.deadline {
            return self.fail(CutoverError::Expired);
        }
        if let Some(policy) = self.policy.as_mut() {
            if let Err(error) = policy.charge(1, bytes.len(), true, pair.usage()) {
                return self.fail(error);
            }
        }
        let result = pair.encrypt(&bytes);
        if let Some(policy) = self.policy.as_ref() {
            if let Err(error) = policy.verify(Duplex::usage(pair)) {
                return self.fail(error);
            }
        }
        if result.is_err() {
            return self.fail(CutoverError::Crypto);
        }
        self.poll_deadline()?;
        self.disconnect = true;
        self.buffers.plain.fill(0);
        self.plain_len = 0;
        Ok(())
    }
}
fn decrypt_into<D: Duplex>(
    pair: &mut D,
    input: &[u8],
    output: &mut [u8],
    deadline: Instant,
    policy: &mut Option<Ledger>,
) -> Result<usize, CutoverError> {
    if let Some(policy) = policy.as_ref() {
        policy.verify(Duplex::usage(pair))?;
    }
    let mut offset = 0;
    for chunk in input.chunks(SEGMENT) {
        if Instant::now() >= deadline {
            return Err(CutoverError::Expired);
        }
        if let Some(policy) = policy.as_mut() {
            policy.charge(0, chunk.len(), false, pair.usage())?;
        }
        let result = pair.decrypt(chunk);
        if let Some(policy) = policy.as_ref() {
            policy.verify(Duplex::usage(pair))?;
        }
        result?;
        if Instant::now() >= deadline {
            return Err(CutoverError::Expired);
        }
        let bytes = pair.incoming();
        if bytes.len() != chunk.len() {
            return Err(CutoverError::Crypto);
        }
        output[offset..offset + bytes.len()].copy_from_slice(bytes);
        let n = bytes.len();
        pair.consume_incoming(n)?;
        offset += n;
    }
    Ok(offset)
}
#[cfg(feature = "native")]
impl Duplex for ironleaf_native_offline_candidate::NativeDuplex {
    fn usage(&self) -> [Usage; 2] {
        let actual = self.usage();
        [actual.incoming(), actual.outgoing()].map(|direction| Usage {
            updates: direction.updates() as usize,
            bytes: direction.bytes() as usize,
        })
    }
    fn decrypt(&mut self, input: &[u8]) -> Result<(), CutoverError> {
        self.stage_incoming(input).map_err(|_| CutoverError::Crypto)
    }
    fn incoming(&self) -> &[u8] {
        self.incoming()
    }
    fn consume_incoming(&mut self, n: usize) -> Result<(), CutoverError> {
        self.consume_incoming(n).map_err(|_| CutoverError::Crypto)
    }
    fn encrypt(&mut self, input: &[u8]) -> Result<(), CutoverError> {
        self.stage_outgoing(input).map_err(|_| CutoverError::Crypto)
    }
    fn outgoing(&self) -> &[u8] {
        self.outgoing()
    }
    fn consume_outgoing(&mut self, n: usize) -> Result<(), CutoverError> {
        self.consume_outgoing(n).map_err(|_| CutoverError::Crypto)
    }
}
#[cfg(feature = "native")]
impl Backend for ironleaf_native_offline_candidate::NativeLogin {
    type Pair = ironleaf_native_offline_candidate::NativeDuplex;
    fn key(&self) -> &[u8] {
        self.public_request_key()
    }
    fn token(&self) -> [u8; 4] {
        self.challenge()
    }
    fn respond(&mut self, secret: &[u8], token: &[u8]) -> Result<Self::Pair, CutoverError> {
        self.respond(secret, token)
            .map_err(|_| CutoverError::Crypto)
    }
}
/// Socket-free native consumer, usable only in a qualified receiver. No Login
/// Success encoder or admission API. Diagnostic bytes carry no identity authority;
/// logical consume counts remain host assertions.
#[cfg(feature = "native")]
pub struct NativeCutover {
    inner: Owner<ironleaf_native_offline_candidate::NativeLogin>,
}
#[cfg(feature = "native")]
impl core::fmt::Debug for NativeCutover {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("NativeCutover { content: [redacted] }")
    }
}
#[cfg(feature = "native")]
impl NativeCutover {
    pub fn new_with_plan_retaining_reserved(
        login: ironleaf_native_offline_candidate::NativeLogin,
        plan: SessionPlan,
        buffers: CipherBufferReservation,
    ) -> Result<
        Self,
        (
            CutoverError,
            ironleaf_native_offline_candidate::NativeLogin,
            SessionPlan,
        ),
    > {
        if login.policy() != plan.profile() {
            return Err((CutoverError::Policy, login, plan));
        }
        let mut owner = match Owner::new_retaining_reserved(login, plan.auth_deadline(), buffers) {
            Ok(owner) => owner,
            Err((error, login)) => return Err((error, login, plan)),
        };
        owner.policy = Some(Ledger::new(plan));
        Ok(Self { inner: owner })
    }
    pub fn new_retaining_reserved(
        login: ironleaf_native_offline_candidate::NativeLogin,
        deadline: Instant,
        buffers: CipherBufferReservation,
    ) -> Result<Self, (CutoverError, ironleaf_native_offline_candidate::NativeLogin)> {
        Owner::new_retaining_reserved(login, deadline, buffers).map(|inner| Self { inner })
    }
    pub fn new_with_plan(
        login: ironleaf_native_offline_candidate::NativeLogin,
        plan: SessionPlan,
    ) -> Result<Self, CutoverError> {
        if login.policy() != plan.profile() {
            return Err(CutoverError::Policy);
        }
        Ok(Self {
            inner: Owner::new_with_plan(login, plan)?,
        })
    }
    /// Preserve the exact login and plan on ordinary construction refusal.
    pub fn new_with_plan_retaining(
        login: ironleaf_native_offline_candidate::NativeLogin,
        plan: SessionPlan,
    ) -> Result<
        Self,
        (
            CutoverError,
            ironleaf_native_offline_candidate::NativeLogin,
            SessionPlan,
        ),
    > {
        if login.policy() != plan.profile() {
            return Err((CutoverError::Policy, login, plan));
        }
        let mut owner = match Owner::new_retaining(login, plan.auth_deadline()) {
            Ok(owner) => owner,
            Err((error, login)) => return Err((error, login, plan)),
        };
        owner.policy = Some(Ledger::new(plan));
        Ok(Self { inner: owner })
    }
    /// Preserve the exact native login on ordinary construction refusal.
    pub fn new_retaining(
        login: ironleaf_native_offline_candidate::NativeLogin,
        deadline: Instant,
    ) -> Result<Self, (CutoverError, ironleaf_native_offline_candidate::NativeLogin)> {
        Owner::new_retaining(login, deadline).map(|inner| Self { inner })
    }
    pub fn new(
        login: ironleaf_native_offline_candidate::NativeLogin,
        deadline: Instant,
    ) -> Result<Self, CutoverError> {
        Ok(Self {
            inner: Owner::new(login, deadline)?,
        })
    }
    /// Consume actual completed HTTP auth work and its sealed profile. The
    /// SAME owner/pair survives; the original attached plan supplies deadlines.
    /// No copied identity, host assertion or new cipher grants continuation.
    #[cfg(feature = "bounded-session")]
    pub fn into_bounded_session<'a>(
        mut self,
        completion: ironleaf_session_service_candidate::AuthWorkComplete<'a>,
    ) -> Result<
        (
            NativeSessionCutover,
            ironleaf_session_service_candidate::SessionProfile<'a>,
        ),
        CutoverError,
    > {
        self.inner.poll_deadline()?;
        let Some(policy) = self.inner.policy.as_ref() else {
            return self.inner.fail(CutoverError::Policy);
        };
        let whole_deadline = policy.whole_deadline();
        if self.inner.plain_len != 0 {
            return self.inner.fail(CutoverError::PlaintextPending);
        }
        let Some(pair) = self.inner.pair.as_ref() else {
            return self.inner.fail(CutoverError::Malformed);
        };
        if !pair.outgoing().is_empty() {
            return self.inner.fail(CutoverError::OutputPending);
        }
        if let Err(error) = policy.verify(Duplex::usage(pair)) {
            return self.inner.fail(error);
        }
        let auth_deadline = match completion.auth_deadline() {
            Ok(deadline) => deadline,
            Err(error) => return self.inner.fail(service_error(error)),
        };
        if auth_deadline != self.inner.deadline {
            return self.inner.fail(CutoverError::Policy);
        }
        let hash = match pair.server_hash().as_str() {
            Ok(hash) => hash,
            Err(_) => return self.inner.fail(CutoverError::Crypto),
        };
        if !matches!(completion.signed_hash(), Ok(bound) if bound == hash) {
            return self.inner.fail(CutoverError::Policy);
        }
        let profile = match completion.into_session_with_policy(whole_deadline, policy.profile()) {
            Ok(profile) => profile,
            Err(error) => return self.inner.fail(service_error(error)),
        };
        // Crossing auth expiry during consuming release cannot extend freshness.
        self.inner.poll_deadline()?;
        let Some(pair) = self.inner.pair.as_ref() else {
            return self.inner.fail(CutoverError::Closed);
        };
        let actual = Duplex::usage(pair);
        let Some(policy) = self.inner.policy.as_mut() else {
            return self.inner.fail(CutoverError::Policy);
        };
        if let Err(error) = policy.enter_completed_bootstrap(actual) {
            return self.inner.fail(error);
        }
        self.inner.deadline = whole_deadline;
        self.inner.poll_deadline()?;
        Ok((NativeSessionCutover { inner: self.inner }, profile))
    }
    pub fn receive(&mut self, bytes: &[u8]) -> Result<(), CutoverError> {
        self.inner.receive(bytes)
    }
    pub fn process_key(&mut self) -> Result<CutoverStep, CutoverError> {
        self.inner.process_key()
    }
    /// Generates session metadata using ONLY this cutover's existing login RNG.
    /// The host must lazily cache it before successful KEY processing drops the
    /// login backend. After KEY this method refuses without replacing the pair,
    /// regenerating a key/context, or changing cipher counters. Listener reuse
    /// while active and reset when empty belong to the host, not this primitive.
    pub fn generate_session_nonce(
        &mut self,
    ) -> Result<ironleaf_native_offline_candidate::NativeSessionNonce, CutoverError> {
        self.inner.poll_deadline()?;
        if self.inner.disconnect {
            return Err(CutoverError::Closed);
        }
        let nonce = match self.inner.backend.as_ref() {
            Some(backend) => match backend.generate_session_nonce() {
                Ok(nonce) => nonce,
                Err(_) => return self.inner.fail(CutoverError::Crypto),
            },
            None => return Err(CutoverError::Malformed),
        };
        self.inner.poll_deadline()?;
        Ok(nonce)
    }
    pub fn output(&self) -> Result<&[u8], CutoverError> {
        self.inner.output()
    }
    pub fn consume_output(&mut self, n: usize) -> Result<(), CutoverError> {
        self.inner.consume_output(n)
    }
    pub fn plaintext(&self) -> Result<&[u8], CutoverError> {
        self.inner.plaintext()
    }
    pub fn consume_plaintext(&mut self, n: usize) -> Result<(), CutoverError> {
        self.inner.consume_plaintext(n)
    }
    pub fn stage_refusal(&mut self) -> Result<(), CutoverError> {
        self.inner.stage_refusal()
    }
    /// Stages one nonempty already-framed diagnostic segment, at most4096 bytes,
    /// on the SAME live pair. Pending plaintext/output or refusal prevents it.
    /// Native outbound64-update/256KiB lifetime limits include all prior output;
    /// crypto/quota failure closes both directions. This performs no packet
    /// encoding, socket write, Login Success, identity validation or admission.
    pub fn stage_diagnostic_output(&mut self, plaintext: &[u8]) -> Result<(), CutoverError> {
        self.inner.stage_diagnostic_output(plaintext)
    }
    pub fn transport_fault(&mut self) {
        self.inner.close();
    }
    pub fn poll_deadline(&mut self) -> Result<(), CutoverError> {
        self.inner.poll_deadline()
    }
    pub fn server_hash(
        &self,
    ) -> Result<Option<&ironleaf_native_offline_candidate::ServerHash>, CutoverError> {
        self.inner.check()?;
        Ok(self.inner.pair.as_ref().map(|pair| pair.server_hash()))
    }
    /// Same-pair cumulative attempted cipher work only. Metadata is not native
    /// qualification, socket delivery or an admission capability; no reset.
    pub fn cipher_usage(
        &self,
    ) -> Result<Option<ironleaf_native_offline_candidate::NativeDuplexUsage>, CutoverError> {
        self.inner.check()?;
        Ok(self.inner.pair.as_ref().map(|pair| pair.usage()))
    }
}

/// Private bounded continuation transport; carries no public admission grant.
/// Auth entry consumes real opaque service completion. Logical phase progression
/// still requires the actual host's protocol ACK/loading checks.
#[cfg(feature = "bounded-session")]
pub struct NativeSessionCutover {
    inner: Owner<ironleaf_native_offline_candidate::NativeLogin>,
}
#[cfg(feature = "bounded-session")]
impl core::fmt::Debug for NativeSessionCutover {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("NativeSessionCutover { content: [redacted] }")
    }
}
#[cfg(feature = "bounded-session")]
impl Drop for NativeSessionCutover {
    fn drop(&mut self) {
        self.inner.close();
    }
}
#[cfg(feature = "bounded-session")]
impl NativeSessionCutover {
    pub fn profile(&self) -> ironleaf_session_policy::SessionPolicy {
        self.inner.policy.as_ref().map_or(
            ironleaf_session_policy::SessionPolicy::Diagnostic,
            Ledger::profile,
        )
    }
    pub fn whole_deadline(&self) -> Instant {
        self.inner.deadline
    }
    pub fn receive(&mut self, bytes: &[u8]) -> Result<(), CutoverError> {
        self.inner.receive(bytes)
    }
    pub fn output(&self) -> Result<&[u8], CutoverError> {
        self.inner.output()
    }
    /// True only after a successful final shutdown drain closes this owner.
    /// Invalid counts, expiry and previously closed state remain errors.
    pub fn consume_output(&mut self, n: usize) -> Result<bool, CutoverError> {
        self.inner.consume_output(n)?;
        Ok(self.inner.closed)
    }
    pub fn plaintext(&self) -> Result<&[u8], CutoverError> {
        self.inner.plaintext()
    }
    pub fn consume_plaintext(&mut self, n: usize) -> Result<(), CutoverError> {
        self.inner.consume_plaintext(n)
    }
    pub fn stage_session_output(&mut self, plaintext: &[u8]) -> Result<(), CutoverError> {
        self.inner.stage_output(plaintext, false)
    }
    pub fn stage_shutdown_output(&mut self, plaintext: &[u8]) -> Result<(), CutoverError> {
        self.inner.stage_output(plaintext, true)
    }
    /// Phase accounting only: the host must own actual bootstrap ACK/loading
    /// state. Empty pending buffers cannot establish identity or admission.
    pub fn enter_play(&mut self) -> Result<(), CutoverError> {
        self.inner.poll_deadline()?;
        if self.inner.plain_len != 0 {
            return Err(CutoverError::PlaintextPending);
        }
        let Some(pair) = self.inner.pair.as_ref() else {
            return self.inner.fail(CutoverError::Closed);
        };
        if !pair.outgoing().is_empty() {
            return Err(CutoverError::OutputPending);
        }
        let actual = Duplex::usage(pair);
        let Some(policy) = self.inner.policy.as_mut() else {
            return self.inner.fail(CutoverError::Policy);
        };
        if let Err(error) = policy.enter_play(actual) {
            return self.inner.fail(error);
        }
        self.inner.poll_deadline()
    }
    /// Charge one bounded action before the actual gameplay state mutation.
    pub fn action(&mut self) -> Result<(), CutoverError> {
        self.inner.poll_deadline()?;
        let Some(pair) = self.inner.pair.as_ref() else {
            return self.inner.fail(CutoverError::Closed);
        };
        let actual = Duplex::usage(pair);
        let Some(policy) = self.inner.policy.as_mut() else {
            return self.inner.fail(CutoverError::Policy);
        };
        if let Err(error) = policy.verify(actual).and_then(|()| policy.action()) {
            return self.inner.fail(error);
        }
        self.inner.poll_deadline()
    }
    pub fn poll_deadline(&mut self) -> Result<(), CutoverError> {
        self.inner.poll_deadline()
    }
    pub fn transport_fault(&mut self) {
        self.inner.close();
    }
    pub fn cipher_usage(
        &self,
    ) -> Result<Option<ironleaf_native_offline_candidate::NativeDuplexUsage>, CutoverError> {
        self.inner.check()?;
        Ok(self.inner.pair.as_ref().map(|pair| pair.usage()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cipher_buffer_reservation_is_bounded_and_initialized() -> Result<(), CutoverError> {
        assert!(CipherBufferReservation::try_reserve(2 * INPUT - 1).is_err());
        let storage = CipherBufferReservation::try_reserve(4 * INPUT)?;
        assert_eq!(storage.input.len(), INPUT);
        assert_eq!(storage.plain.len(), INPUT);
        assert!(storage.input.iter().all(|byte| *byte == 0));
        assert!(storage.plain.iter().all(|byte| *byte == 0));
        assert!(
            storage
                .reserved_bytes()
                .is_some_and(|n| (2 * INPUT..=4 * INPUT).contains(&n))
        );
        Ok(())
    }
    use std::{cell::Cell, rc::Rc};
    struct Pair {
        incoming: Vec<u8>,
        outgoing: Vec<u8>,
        written: usize,
        read_offset: u8,
        write_offset: u8,
        calls: Rc<Cell<usize>>,
        fail_at: Option<usize>,
        encrypt_calls: Rc<Cell<usize>>,
        fail_encrypt: bool,
        usage: [Usage; 2],
    }
    impl Duplex for Pair {
        fn usage(&self) -> [Usage; 2] {
            self.usage
        }
        fn decrypt(&mut self, input: &[u8]) -> Result<(), CutoverError> {
            self.usage[0].updates += 1;
            self.usage[0].bytes += input.len();
            let n = self.calls.get() + 1;
            self.calls.set(n);
            if self.fail_at == Some(n) {
                return Err(CutoverError::Crypto);
            }
            self.incoming = input
                .iter()
                .map(|b| {
                    let out = *b ^ self.read_offset;
                    self.read_offset = self.read_offset.wrapping_add(1);
                    out
                })
                .collect();
            Ok(())
        }
        fn incoming(&self) -> &[u8] {
            &self.incoming
        }
        fn consume_incoming(&mut self, n: usize) -> Result<(), CutoverError> {
            if n != self.incoming.len() {
                return Err(CutoverError::Crypto);
            }
            self.incoming.clear();
            Ok(())
        }
        fn encrypt(&mut self, input: &[u8]) -> Result<(), CutoverError> {
            self.usage[1].updates += 1;
            self.usage[1].bytes += input.len();
            self.encrypt_calls.set(self.encrypt_calls.get() + 1);
            if self.fail_encrypt {
                return Err(CutoverError::Crypto);
            }
            self.outgoing = input
                .iter()
                .map(|b| {
                    let out = *b ^ self.write_offset;
                    self.write_offset = self.write_offset.wrapping_add(1);
                    out
                })
                .collect();
            self.written = 0;
            Ok(())
        }
        fn outgoing(&self) -> &[u8] {
            &self.outgoing[self.written..]
        }
        fn consume_outgoing(&mut self, n: usize) -> Result<(), CutoverError> {
            if n > self.outgoing.len() - self.written {
                return Err(CutoverError::Crypto);
            }
            self.written += n;
            Ok(())
        }
    }
    struct Mock {
        offline: bool,
        responses: Rc<Cell<usize>>,
        transforms: Rc<Cell<usize>>,
        reject: bool,
        fail_at: Option<usize>,
    }
    impl Backend for Mock {
        type Pair = Pair;
        fn key(&self) -> &[u8] {
            if self.offline { &[7; 294] } else { &[7; 162] }
        }
        fn token(&self) -> [u8; 4] {
            [1, 2, 3, 4]
        }
        fn respond(&mut self, secret: &[u8], token: &[u8]) -> Result<Pair, CutoverError> {
            self.responses.set(self.responses.get() + 1);
            if self.reject
                || secret.len() != if self.offline { 256 } else { 128 }
                || token.len() != if self.offline { 256 } else { 128 }
            {
                return Err(CutoverError::Crypto);
            }
            Ok(Pair {
                incoming: Vec::new(),
                outgoing: Vec::new(),
                written: 0,
                read_offset: 0,
                write_offset: 0,
                calls: self.transforms.clone(),
                fail_at: self.fail_at,
                encrypt_calls: Rc::new(Cell::new(0)),
                fail_encrypt: false,
                usage: [Usage::default(); 2],
            })
        }
    }
    #[test]
    fn reserved_cipher_buffers_keep_identity_and_wipe_on_close() -> Result<(), &'static str> {
        let buffers = CipherBufferReservation::try_reserve(4 * INPUT).map_err(|_| "reserve")?;
        let input = buffers.input.as_ptr();
        let plain = buffers.plain.as_ptr();
        let backend = Mock {
            offline: false,
            responses: Rc::new(Cell::new(0)),
            transforms: Rc::new(Cell::new(0)),
            reject: false,
            fail_at: None,
        };
        let mut owner = Owner::new_retaining_reserved(
            backend,
            Instant::now() + Duration::from_secs(2),
            buffers,
        )
        .map_err(|_| "construct")?;
        assert_eq!(owner.buffers.input.as_ptr(), input);
        assert_eq!(owner.buffers.plain.as_ptr(), plain);
        owner.buffers.input[0] = 7;
        owner.buffers.plain[0] = 9;
        owner.close();
        assert!(owner.buffers.input.iter().all(|value| *value == 0));
        assert!(owner.buffers.plain.iter().all(|value| *value == 0));
        Ok(())
    }
    #[test]
    fn retaining_constructor_returns_the_same_backend_on_deadline_refusal()
    -> Result<(), &'static str> {
        let calls = Rc::new(Cell::new(0));
        let backend = Mock {
            offline: false,
            responses: calls.clone(),
            transforms: Rc::new(Cell::new(0)),
            reject: false,
            fail_at: None,
        };
        match Owner::new_retaining(backend, Instant::now()) {
            Err((CutoverError::InvalidDeadline, retained)) => {
                assert!(Rc::ptr_eq(&calls, &retained.responses));
                assert_eq!(calls.get(), 0);
            }
            _ => return Err("expired deadline did not return the original backend"),
        }
        Ok(())
    }
    fn owner(reject: bool, fail_at: Option<usize>) -> Result<Owner<Mock>, CutoverError> {
        Owner::new(
            Mock {
                offline: false,
                responses: Rc::new(Cell::new(0)),
                transforms: Rc::new(Cell::new(0)),
                reject,
                fail_at,
            },
            Instant::now() + Duration::from_secs(5),
        )
    }
    fn key() -> Result<Vec<u8>, CutoverError> {
        let p = login::encode_serverbound(
            &ServerboundLogin::Key {
                key_bytes: &[1; 128],
                encrypted_challenge: &[2; 128],
            },
            login_limits(),
        )
        .map_err(|_| CutoverError::Malformed)?;
        frame::encode_uncompressed(1, &p, framing(517)).map_err(|_| CutoverError::Malformed)
    }
    fn coded(input: &[u8], start: u8) -> Vec<u8> {
        input
            .iter()
            .enumerate()
            .map(|(i, b)| *b ^ start.wrapping_add(i as u8))
            .collect()
    }
    fn drain(owner: &mut Owner<Mock>) -> Result<(), CutoverError> {
        let n = owner.output()?.len();
        owner.consume_output(n)
    }
    #[test]
    fn invalid_deadlines_refuse_before_backend_work() -> Result<(), CutoverError> {
        for deadline in [Instant::now(), Instant::now() + Duration::from_secs(11)] {
            let responses = Rc::new(Cell::new(0));
            let transforms = Rc::new(Cell::new(0));
            let result = Owner::new(
                Mock {
                    offline: false,
                    responses: responses.clone(),
                    transforms: transforms.clone(),
                    reject: false,
                    fail_at: None,
                },
                deadline,
            );
            assert!(matches!(result, Err(CutoverError::InvalidDeadline)));
            assert_eq!(responses.get(), 0);
            assert_eq!(transforms.get(), 0);
        }
        Ok(())
    }
    #[test]
    fn expiry_refuses_views_and_closes_each_mutable_boundary_without_crypto()
    -> Result<(), CutoverError> {
        // Deterministic private expiry injection; no sleeping or alternate
        // public clock/deadline-reset API. Cover all logical transport phases.
        for phase in 0..4 {
            for operation in 0..7 {
                let mut owner = owner(false, None)?;
                let backend = owner.backend.as_ref().ok_or(CutoverError::Closed)?;
                let responses = backend.responses.clone();
                let transforms = backend.transforms.clone();
                if phase >= 1 {
                    drain(&mut owner)?;
                    let mut input = key()?;
                    if phase >= 2 {
                        input.extend(coded(&[1, 2, 3], 0));
                    }
                    owner.receive(&input)?;
                }
                if phase >= 2 {
                    owner.process_key()?;
                }
                if phase == 3 {
                    owner.stage_refusal()?;
                    owner.consume_output(1)?;
                }
                let prior = (responses.get(), transforms.get());
                owner.deadline = Instant::now();
                assert_eq!(owner.output(), Err(CutoverError::Expired));
                assert_eq!(owner.plaintext(), Err(CutoverError::Expired));
                // Immutable access refuses without claiming immediate cleanup.
                assert!(!owner.closed);
                let result = match operation {
                    0 => owner.receive(&[9]),
                    1 => owner.process_key().map(|_| ()),
                    2 => owner.consume_output(0),
                    3 => owner.consume_plaintext(0),
                    4 => owner.stage_refusal(),
                    5 => owner.stage_diagnostic_output(&[9]),
                    _ => owner.poll_deadline(),
                };
                assert_eq!(result, Err(CutoverError::Expired));
                assert!(owner.closed);
                assert!(owner.backend.is_none() && owner.pair.is_none());
                assert!(
                    owner
                        .buffers
                        .input
                        .iter()
                        .chain(&owner.buffers.plain)
                        .chain(&owner.request)
                        .all(|b| *b == 0)
                );
                assert_eq!(
                    (owner.input_len, owner.plain_len, owner.request_len),
                    (0, 0, 0)
                );
                assert_eq!((responses.get(), transforms.get()), prior);
                assert_eq!(owner.output(), Err(CutoverError::Closed));
                assert_eq!(owner.plaintext(), Err(CutoverError::Closed));
                assert_eq!(owner.receive(&[]), Err(CutoverError::Closed));
                assert_eq!(owner.process_key(), Err(CutoverError::Closed));
                assert_eq!(owner.poll_deadline(), Err(CutoverError::Closed));
                assert_eq!((responses.get(), transforms.get()), prior);
            }
        }
        Ok(())
    }
    #[test]
    fn plaintext_request_drains_before_one_key_and_raw_tail_migrates_once()
    -> Result<(), CutoverError> {
        let mut owner = owner(false, None)?;
        let responses = owner
            .backend
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .responses
            .clone();
        let transforms = owner
            .backend
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .transforms
            .clone();
        let request = frame::decode_uncompressed(owner.output()?, framing(REQUEST))
            .map_err(|_| CutoverError::Malformed)?
            .ok_or(CutoverError::Malformed)?;
        assert_eq!(request.id, 1);
        assert!(
            matches!(login::decode_clientbound(1,request.payload,login_limits()),Ok(ClientboundLogin::Hello{server_id:"",public_key,challenge:[1,2,3,4],should_authenticate:true}) if public_key.len()==162)
        );
        let mut input = key()?;
        input.extend(coded(&[1, 3], 0));
        owner.receive(&input)?;
        owner.consume_output(0)?;
        assert_eq!(owner.process_key(), Err(CutoverError::OutputPending));
        assert_eq!(responses.get(), 0);
        owner.consume_output(1)?;
        assert_eq!(owner.process_key(), Err(CutoverError::OutputPending));
        drain(&mut owner)?;
        assert_eq!(
            owner.process_key()?,
            CutoverStep::CipherReadyAdmissionBlocked
        );
        assert_eq!(responses.get(), 1);
        assert_eq!(transforms.get(), 1);
        assert_eq!(owner.plaintext()?, [1, 3]);
        assert_eq!(owner.receive(&[0]), Err(CutoverError::PlaintextPending));
        assert_eq!(transforms.get(), 1);
        owner.consume_plaintext(1)?;
        assert_eq!(owner.plaintext()?, [3]);
        owner.consume_plaintext(1)?;
        owner.receive(&coded(&[2, 4, 9], 2))?;
        assert_eq!(owner.plaintext()?, [2, 4, 9]);
        assert_eq!(transforms.get(), 2);
        Ok(())
    }
    #[test]
    fn every_key_split_and_fragmented_encrypted_tail_preserve_stream_offset()
    -> Result<(), CutoverError> {
        let key = key()?;
        for split in 0..key.len() {
            let mut owner = owner(false, None)?;
            drain(&mut owner)?;
            owner.receive(&key[..split])?;
            assert_eq!(owner.process_key()?, CutoverStep::NeedInput);
            let mut rest = key[split..].to_vec();
            rest.push(coded(&[1], 0)[0]);
            owner.receive(&rest)?;
            assert_eq!(
                owner.process_key()?,
                CutoverStep::CipherReadyAdmissionBlocked
            );
            assert_eq!(owner.plaintext()?, [1]);
            owner.consume_plaintext(1)?;
            owner.receive(&coded(&[3], 1))?;
            assert_eq!(owner.plaintext()?, [3]);
        }
        Ok(())
    }
    #[test]
    fn partial_tail_crypto_failure_and_malformed_plaintext_never_publish()
    -> Result<(), CutoverError> {
        for reject in [false, true] {
            let mut owner = owner(reject, Some(2))?;
            let responses = owner
                .backend
                .as_ref()
                .ok_or(CutoverError::Closed)?
                .responses
                .clone();
            let transforms = owner
                .backend
                .as_ref()
                .ok_or(CutoverError::Closed)?
                .transforms
                .clone();
            drain(&mut owner)?;
            let mut input = key()?;
            input.extend(coded(&vec![8; SEGMENT + 1], 0));
            owner.receive(&input)?;
            assert_eq!(owner.process_key(), Err(CutoverError::Crypto));
            assert!(owner.closed);
            assert_eq!(owner.output(), Err(CutoverError::Closed));
            assert_eq!(owner.plaintext(), Err(CutoverError::Closed));
            assert_eq!(responses.get(), 1);
            assert_eq!(transforms.get(), if reject { 0 } else { 2 });
            assert_eq!(owner.receive(&[]), Err(CutoverError::Closed));
        }
        let mut nonminimal_outer = key()?;
        assert_ne!(nonminimal_outer[0] & 0x80, 0);
        assert_eq!(nonminimal_outer[1] & 0x80, 0);
        nonminimal_outer[1] |= 0x80;
        nonminimal_outer.insert(2, 0);
        let mut nonminimal_array = login::encode_serverbound(
            &ServerboundLogin::Key {
                key_bytes: &[1; 128],
                encrypted_challenge: &[2; 128],
            },
            login_limits(),
        )
        .map_err(|_| CutoverError::Malformed)?;
        nonminimal_array[1] |= 0x80;
        nonminimal_array.insert(2, 0);
        let nonminimal_array = frame::encode_uncompressed(1, &nonminimal_array, framing(517))
            .map_err(|_| CutoverError::Malformed)?;
        for bytes in [
            vec![0],
            vec![1, 3],
            vec![0x81, 0, 1],
            nonminimal_outer,
            nonminimal_array,
        ] {
            let mut owner = owner(false, None)?;
            let responses = owner
                .backend
                .as_ref()
                .ok_or(CutoverError::Closed)?
                .responses
                .clone();
            drain(&mut owner)?;
            owner.receive(&bytes)?;
            assert_eq!(owner.process_key(), Err(CutoverError::Malformed));
            assert!(owner.closed);
            assert_eq!(responses.get(), 0);
        }
        Ok(())
    }
    #[test]
    fn encrypted_disconnect_includes_outer_prefix_and_zero_partial_writes_retain_bytes()
    -> Result<(), CutoverError> {
        let mut owner = owner(false, None)?;
        drain(&mut owner)?;
        owner.receive(&key()?)?;
        owner.process_key()?;
        owner.stage_refusal()?;
        let encrypted = owner.output()?.to_vec();
        let decoded = coded(&encrypted, 0);
        let packet = frame::decode_uncompressed(&decoded, framing(SEGMENT))
            .map_err(|_| CutoverError::Malformed)?
            .ok_or(CutoverError::Malformed)?;
        assert_eq!(packet.id, 0);
        assert!(matches!(
            login::decode_clientbound(0, packet.payload, login_limits()),
            Ok(ClientboundLogin::Disconnect { reason: REFUSAL })
        ));
        owner.consume_output(0)?;
        assert_eq!(owner.output()?, encrypted);
        owner.consume_output(1)?;
        assert_eq!(owner.output()?, &encrypted[1..]);
        assert_eq!(owner.receive(&[1]), Err(CutoverError::Closed));
        owner.consume_output(encrypted.len() - 1)?;
        assert!(owner.closed);
        assert_eq!(owner.output(), Err(CutoverError::Closed));
        Ok(())
    }
    #[test]
    fn capacity_and_transport_write_faults_are_terminal() -> Result<(), CutoverError> {
        let mut a = owner(false, None)?;
        assert_eq!(a.receive(&[0; INPUT + 1]), Err(CutoverError::InputCapacity));
        assert!(a.closed);
        let mut b = owner(false, None)?;
        let n = b.output()?.len();
        assert_eq!(b.consume_output(n + 1), Err(CutoverError::Malformed));
        assert!(b.closed);
        let mut c = owner(false, None)?;
        c.close();
        assert_eq!(c.process_key(), Err(CutoverError::Closed));
        assert_eq!(c.output(), Err(CutoverError::Closed));
        let mut d = owner(false, None)?;
        drain(&mut d)?;
        d.receive(&key()?)?;
        d.process_key()?;
        d.stage_refusal()?;
        let n = d.output()?.len();
        assert_eq!(d.consume_output(n + 1), Err(CutoverError::Crypto));
        assert!(d.closed);
        Ok(())
    }
    #[test]
    fn offline_2048_request_der_and_ciphertext_bounds_are_separate() -> Result<(), CutoverError> {
        let mut owner = Owner::new(
            Mock {
                offline: true,
                responses: Rc::new(Cell::new(0)),
                transforms: Rc::new(Cell::new(0)),
                reject: false,
                fail_at: None,
            },
            Instant::now() + Duration::from_secs(5),
        )?;
        let packet = frame::decode_uncompressed(owner.output()?, framing(REQUEST))
            .map_err(|_| CutoverError::Malformed)?
            .ok_or(CutoverError::Malformed)?;
        assert!(
            matches!(login::decode_clientbound(packet.id, packet.payload, hello_limits()),
            Ok(ClientboundLogin::Hello { public_key, .. }) if public_key.len() == 294)
        );
        drain(&mut owner)?;
        let payload = login::encode_serverbound(
            &ServerboundLogin::Key {
                key_bytes: &[1; 256],
                encrypted_challenge: &[2; 256],
            },
            login_limits(),
        )
        .map_err(|_| CutoverError::Malformed)?;
        let bytes = frame::encode_uncompressed(1, &payload, framing(517))
            .map_err(|_| CutoverError::Malformed)?;
        owner.receive(&bytes)?;
        assert_eq!(
            owner.process_key()?,
            CutoverStep::CipherReadyAdmissionBlocked
        );
        Ok(())
    }
    #[test]
    fn equal_request_bytes_do_not_share_drain_key_or_close_custody() -> Result<(), CutoverError> {
        // Original independent private mocks, not sockets or native crypto.
        let mut first = owner(false, None)?;
        let mut second = owner(false, None)?;
        let first_responses = first
            .backend
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .responses
            .clone();
        let second_responses = second
            .backend
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .responses
            .clone();
        let retained = second.output()?.to_vec();
        assert_eq!(first.output()?, retained);
        drain(&mut first)?;
        first.receive(&key()?)?;
        second.receive(&key()?)?;
        assert_eq!(second.process_key(), Err(CutoverError::OutputPending));
        assert_eq!(second_responses.get(), 0);
        assert_eq!(second.output()?, retained);
        assert_eq!(
            first.process_key()?,
            CutoverStep::CipherReadyAdmissionBlocked
        );
        assert_eq!(first_responses.get(), 1);
        first.close();
        assert!(first.closed && first.backend.is_none() && first.pair.is_none());
        assert!(!second.closed);
        assert_eq!(second.output()?, retained);
        assert_eq!(second.process_key(), Err(CutoverError::OutputPending));
        assert_eq!(second_responses.get(), 0);
        drain(&mut second)?;
        assert_eq!(
            second.process_key()?,
            CutoverStep::CipherReadyAdmissionBlocked
        );
        assert_eq!(second_responses.get(), 1);
        assert_eq!(first.receive(&coded(&[3], 0)), Err(CutoverError::Closed));
        assert_eq!(first.process_key(), Err(CutoverError::Closed));
        assert_eq!(first.output(), Err(CutoverError::Closed));
        second.receive(&coded(&[3], 0))?;
        assert_eq!(second.plaintext()?, [3]);
        second.consume_plaintext(1)?;
        second.receive(&coded(&[5], 1))?;
        assert_eq!(second.plaintext()?, [5]);
        assert_eq!((first_responses.get(), second_responses.get()), (1, 1));
        Ok(())
    }
    #[test]
    fn expired_old_owner_cannot_advance_another_owners_retained_pair() -> Result<(), CutoverError> {
        let mut first = owner(false, None)?;
        let mut second = owner(false, None)?;
        let first_transforms = first
            .backend
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .transforms
            .clone();
        let second_transforms = second
            .backend
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .transforms
            .clone();
        for (owner, tail) in [(&mut first, &[9][..]), (&mut second, &[4, 5][..])] {
            drain(owner)?;
            let mut input = key()?;
            input.extend(coded(tail, 0));
            owner.receive(&input)?;
            assert_eq!(
                owner.process_key()?,
                CutoverStep::CipherReadyAdmissionBlocked
            );
        }
        first.deadline = Instant::now();
        assert_eq!(first.plaintext(), Err(CutoverError::Expired));
        assert_eq!(first.poll_deadline(), Err(CutoverError::Expired));
        assert!(first.closed && first.pair.is_none());
        assert_eq!(first.receive(&coded(&[7, 8], 2)), Err(CutoverError::Closed));
        assert_eq!(first.stage_refusal(), Err(CutoverError::Closed));
        assert_eq!(first.consume_plaintext(0), Err(CutoverError::Closed));
        second.poll_deadline()?;
        assert_eq!(second.plaintext()?, [4, 5]);
        second.consume_plaintext(1)?;
        assert_eq!(second.plaintext()?, [5]);
        second.consume_plaintext(1)?;
        second.receive(&coded(&[7, 8], 2))?;
        assert_eq!(second.plaintext()?, [7, 8]);
        assert_eq!((first_transforms.get(), second_transforms.get()), (1, 2));
        Ok(())
    }
    #[test]
    fn diagnostic_segments_retain_partial_ciphertext_and_outbound_offset()
    -> Result<(), CutoverError> {
        let mut owner = owner(false, None)?;
        drain(&mut owner)?;
        let mut input = key()?;
        input.extend(coded(&[8, 9], 0));
        owner.receive(&input)?;
        owner.process_key()?;
        let calls = owner
            .pair
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .encrypt_calls
            .clone();
        assert_eq!(
            owner.stage_diagnostic_output(&[1, 2, 3]),
            Err(CutoverError::PlaintextPending)
        );
        assert_eq!(calls.get(), 0);
        assert_eq!(owner.plaintext()?, [8, 9]);
        owner.consume_plaintext(2)?;
        owner.stage_diagnostic_output(&[1, 2, 3])?;
        assert_eq!(owner.output()?, [1, 3, 1]);
        assert_eq!(calls.get(), 1);
        owner.consume_output(0)?;
        owner.consume_output(1)?;
        assert_eq!(owner.output()?, [3, 1]);
        assert_eq!(
            owner.stage_diagnostic_output(&[4]),
            Err(CutoverError::OutputPending)
        );
        assert_eq!(calls.get(), 1);
        assert_eq!(owner.output()?, [3, 1]);
        owner.consume_output(2)?;
        let next = [5_u8; SEGMENT];
        owner.stage_diagnostic_output(&next)?;
        assert_eq!(owner.output()?, coded(&next, 3));
        assert_eq!(calls.get(), 2);
        owner.consume_output(SEGMENT)?;
        assert!(!owner.closed && owner.pair.is_some());
        // Outbound transforms cannot consume inbound stream progress.
        owner.receive(&coded(&[6], 2))?;
        assert_eq!(owner.plaintext()?, [6]);
        Ok(())
    }
    #[test]
    fn diagnostic_bounds_and_refusal_mixing_preserve_or_close_exact_custody()
    -> Result<(), CutoverError> {
        let mut before_key = owner(false, None)?;
        let request = before_key.output()?.to_vec();
        assert_eq!(
            before_key.stage_diagnostic_output(&[1]),
            Err(CutoverError::Malformed)
        );
        assert_eq!(before_key.output()?, request);
        assert!(!before_key.closed);
        let mut live = owner(false, None)?;
        drain(&mut live)?;
        live.receive(&key()?)?;
        live.process_key()?;
        let calls = live
            .pair
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .encrypt_calls
            .clone();
        assert_eq!(
            live.stage_diagnostic_output(&[]),
            Err(CutoverError::Malformed)
        );
        assert_eq!(calls.get(), 0);
        live.stage_diagnostic_output(&[7])?;
        assert_eq!(live.stage_refusal(), Err(CutoverError::OutputPending));
        assert_eq!(live.output()?, [7]);
        assert_eq!(calls.get(), 1);
        live.consume_output(1)?;
        live.stage_refusal()?;
        let refusal = live.output()?.to_vec();
        assert_eq!(
            live.stage_diagnostic_output(&[2]),
            Err(CutoverError::Closed)
        );
        assert_eq!(live.output()?, refusal);
        assert_eq!(calls.get(), 2);
        live.consume_output(refusal.len())?;
        assert!(live.closed);
        let mut oversized = owner(false, None)?;
        drain(&mut oversized)?;
        oversized.receive(&key()?)?;
        oversized.process_key()?;
        let calls = oversized
            .pair
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .encrypt_calls
            .clone();
        assert_eq!(
            oversized.stage_diagnostic_output(&[0; SEGMENT + 1]),
            Err(CutoverError::InputCapacity)
        );
        assert!(oversized.closed && oversized.pair.is_none());
        assert_eq!(calls.get(), 0);
        Ok(())
    }
    #[test]
    fn diagnostic_crypto_failure_and_expiry_close_without_reusing_pair() -> Result<(), CutoverError>
    {
        for expired in [false, true] {
            let mut owner = owner(false, None)?;
            drain(&mut owner)?;
            owner.receive(&key()?)?;
            owner.process_key()?;
            let pair = owner.pair.as_mut().ok_or(CutoverError::Closed)?;
            let calls = pair.encrypt_calls.clone();
            pair.fail_encrypt = true;
            if expired {
                owner.deadline = Instant::now();
            }
            assert_eq!(
                owner.stage_diagnostic_output(&[1]),
                Err(if expired {
                    CutoverError::Expired
                } else {
                    CutoverError::Crypto
                })
            );
            assert_eq!(calls.get(), usize::from(!expired));
            assert!(owner.closed && owner.pair.is_none() && owner.backend.is_none());
            assert_eq!(
                owner.stage_diagnostic_output(&[2]),
                Err(CutoverError::Closed)
            );
            assert_eq!(owner.output(), Err(CutoverError::Closed));
            assert_eq!(owner.plaintext(), Err(CutoverError::Closed));
            assert_eq!(calls.get(), usize::from(!expired));
        }
        Ok(())
    }
    fn planned(
        incoming: &[usize],
        outgoing: &[usize],
        shutdown: &[usize],
    ) -> Result<SessionPlan, CutoverError> {
        let now = Instant::now();
        SessionPlan::new(
            now + Duration::from_secs(5),
            now + Duration::from_secs(20),
            [
                crate::policy::StageSegments { incoming, outgoing },
                crate::policy::StageSegments {
                    incoming: &[4096],
                    outgoing: &[4096],
                },
                crate::policy::StageSegments {
                    incoming: &[4096],
                    outgoing: &[4096],
                },
                crate::policy::StageSegments {
                    incoming: &[],
                    outgoing: shutdown,
                },
            ],
            crate::policy::CompressionPolicy::NoCompression,
        )
    }
    fn planned_owner(
        incoming: &[usize],
        outgoing: &[usize],
        shutdown: &[usize],
    ) -> Result<Owner<Mock>, CutoverError> {
        Owner::new_with_plan(
            Mock {
                offline: false,
                responses: Rc::new(Cell::new(0)),
                transforms: Rc::new(Cell::new(0)),
                reject: false,
                fail_at: None,
            },
            planned(incoming, outgoing, shutdown)?,
        )
    }
    #[test]
    fn planned_auth_quota_precedes_actual_call_and_shutdown_credit_is_separate()
    -> Result<(), CutoverError> {
        // Pure original mock checks custody/accounting; no native authority.
        let mut owner = planned_owner(&[2], &[1], &[512])?;
        drain(&mut owner)?;
        let mut bytes = key()?;
        bytes.extend(coded(&[2, 3], 0));
        owner.receive(&bytes)?;
        owner.process_key()?;
        owner.consume_plaintext(2)?;
        owner.stage_diagnostic_output(&[5])?;
        owner.consume_output(1)?;
        let calls = owner
            .pair
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .encrypt_calls
            .clone();
        owner.stage_refusal()?;
        assert_eq!(calls.get(), 2);
        let actual = owner.pair.as_ref().ok_or(CutoverError::Closed)?.usage();
        owner
            .policy
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .verify(actual)?;
        assert_eq!(
            actual[0],
            Usage {
                updates: 1,
                bytes: 2
            }
        );
        assert_eq!(actual[1].updates, 2);
        let mut owner = planned_owner(&[], &[1], &[512])?;
        drain(&mut owner)?;
        owner.receive(&key()?)?;
        owner.process_key()?;
        owner.stage_diagnostic_output(&[1])?;
        owner.consume_output(1)?;
        let calls = owner
            .pair
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .encrypt_calls
            .clone();
        assert_eq!(
            owner.stage_diagnostic_output(&[2]),
            Err(CutoverError::Policy)
        );
        assert_eq!(calls.get(), 1);
        assert!(owner.closed);
        Ok(())
    }
    #[test]
    fn planned_failed_update_never_refunds_and_counter_mismatch_closes() -> Result<(), CutoverError>
    {
        for mismatch in [false, true] {
            let mut owner = planned_owner(&[], &[3], &[])?;
            drain(&mut owner)?;
            owner.receive(&key()?)?;
            owner.process_key()?;
            let pair = owner.pair.as_mut().ok_or(CutoverError::Closed)?;
            let calls = pair.encrypt_calls.clone();
            pair.fail_encrypt = true;
            if mismatch {
                pair.usage[1].updates = 1;
            }
            assert_eq!(
                owner.stage_diagnostic_output(&[1, 2, 3]),
                Err(if mismatch {
                    CutoverError::Policy
                } else {
                    CutoverError::Crypto
                })
            );
            assert_eq!(calls.get(), usize::from(!mismatch));
            let ledger = owner.policy.as_ref().ok_or(CutoverError::Closed)?;
            ledger.verify(if mismatch {
                [Usage::default(); 2]
            } else {
                [
                    Usage::default(),
                    Usage {
                        updates: 1,
                        bytes: 3,
                    },
                ]
            })?;
            assert!(owner.closed);
        }
        Ok(())
    }
    #[test]
    fn planned_coalesced_tail_and_fragment_counts_spend_auth_before_native()
    -> Result<(), CutoverError> {
        let mut owner = planned_owner(&[2], &[], &[])?;
        drain(&mut owner)?;
        owner.receive(&key()?)?;
        owner.process_key()?;
        owner.receive(&coded(&[1], 0))?;
        owner.consume_plaintext(1)?;
        let calls = owner
            .pair
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .calls
            .clone();
        assert_eq!(owner.receive(&coded(&[2], 1)), Err(CutoverError::Policy));
        assert_eq!(calls.get(), 1);
        assert!(owner.closed);
        let mut owner = planned_owner(&[], &[], &[])?;
        drain(&mut owner)?;
        let mut bytes = key()?;
        bytes.push(7);
        owner.receive(&bytes)?;
        let calls = owner
            .backend
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .transforms
            .clone();
        assert_eq!(owner.process_key(), Err(CutoverError::Policy));
        assert_eq!(calls.get(), 0);
        assert!(owner.closed);
        Ok(())
    }
    #[test]
    fn plan_deadlines_and_total_reservations_are_immutable_and_bounded() -> Result<(), CutoverError>
    {
        let plan = planned(&[], &[], &[])?;
        assert!(plan.whole_deadline() > plan.auth_deadline());
        for length in [0, 4097, usize::MAX] {
            assert!(matches!(
                planned(&[length], &[], &[]),
                Err(CutoverError::Policy)
            ));
        }
        assert!(matches!(
            planned(&[1; 63], &[], &[]),
            Err(CutoverError::Policy)
        ));
        let now = Instant::now();
        assert!(matches!(
            SessionPlan::new(
                now + Duration::from_secs(11),
                now + Duration::from_secs(20),
                std::array::from_fn(|_| crate::policy::StageSegments {
                    incoming: &[],
                    outgoing: &[]
                }),
                crate::policy::CompressionPolicy::NoCompression
            ),
            Err(CutoverError::InvalidDeadline)
        ));
        Ok(())
    }
    #[test]
    fn planned_shutdown_final_drain_preserves_charges_and_never_reencrypts()
    -> Result<(), CutoverError> {
        // Source-only mock transform; no cleanup or native authority.
        let mut owner = planned_owner(&[], &[], &[3])?;
        drain(&mut owner)?;
        owner.receive(&key()?)?;
        owner.process_key()?;
        owner.stage_output(&[1, 2, 3], true)?;
        let pair = owner.pair.as_ref().ok_or(CutoverError::Closed)?;
        let calls = pair.encrypt_calls.clone();
        let usage = Duplex::usage(pair);
        owner
            .policy
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .verify(usage)?;
        owner.consume_output(0)?;
        owner.consume_output(1)?;
        assert!(!owner.closed);
        assert_eq!(owner.output()?.len(), 2);
        assert_eq!(calls.get(), 1);
        owner.consume_output(2)?;
        assert!(owner.closed);
        assert!(owner.pair.is_none());
        assert_eq!(calls.get(), 1);
        owner
            .policy
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .verify(usage)?;
        assert_eq!(owner.consume_output(0), Err(CutoverError::Closed));
        assert_eq!(owner.stage_output(&[4], true), Err(CutoverError::Closed));
        assert_eq!(calls.get(), 1);
        let mut owner = planned_owner(&[], &[], &[1])?;
        drain(&mut owner)?;
        owner.receive(&key()?)?;
        owner.process_key()?;
        let calls = owner
            .pair
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .encrypt_calls
            .clone();
        assert_eq!(owner.stage_output(&[1, 2], true), Err(CutoverError::Policy));
        assert_eq!(calls.get(), 0);
        assert!(owner.closed);
        owner
            .policy
            .as_ref()
            .ok_or(CutoverError::Closed)?
            .verify([Usage::default(); 2])?;
        Ok(())
    }
}
