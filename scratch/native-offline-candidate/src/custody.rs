//! Isolated original offline custody candidate. No authentication or service call.
#[cfg(feature = "native")]
use crate::ffi;
use ironleaf_session_policy::SessionPolicy;
#[cfg(feature = "native")]
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

const BUFFER: usize = 4096;
#[cfg(test)]
const MAXIMUM_UPDATES: u32 = 64;
/// Cumulative attempted work on one cipher direction, not execution/provider,
/// socket delivery, authenticated identity or permission evidence. No reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeDirectionUsage {
    updates: u32,
    bytes: u32,
}
impl NativeDirectionUsage {
    pub fn updates(self) -> u32 {
        self.updates
    }
    pub fn bytes(self) -> u32 {
        self.bytes
    }
}
/// Read-only metadata for the two independently retained cipher directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeDuplexUsage {
    incoming: NativeDirectionUsage,
    outgoing: NativeDirectionUsage,
}
impl NativeDuplexUsage {
    pub fn incoming(self) -> NativeDirectionUsage {
        self.incoming
    }
    pub fn outgoing(self) -> NativeDirectionUsage {
        self.outgoing
    }
}
/// Public session metadata, not a profile UUID, authenticated identity or grant.
/// No public constructor, cloning or randomness source injection exists. The
/// bytes may be copied as metadata; thread confinement carries no freshness.
pub struct NativeSessionNonce {
    bytes: [u8; 16],
    _thread: PhantomData<Rc<()>>,
}
impl NativeSessionNonce {
    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.bytes
    }
}
impl core::fmt::Debug for NativeSessionNonce {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("NativeSessionNonce { content: [redacted] }")
    }
}
fn session_nonce_from_random(
    generate: impl FnOnce(&mut [u8; 16]) -> Result<(), Error>,
) -> Result<NativeSessionNonce, Error> {
    let mut bytes = [0; 16];
    if let Err(error) = generate(&mut bytes) {
        bytes.fill(0);
        return Err(error);
    }
    // UUID randomUUID version 4 and RFC variant, preserving the other 122 bits.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(NativeSessionNonce {
        bytes,
        _thread: PhantomData,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    Rejected,
    Capacity,
    Refused,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyMode {
    LegacyLogin1024,
    OfflineFixture2048,
}
impl KeyMode {
    fn bytes(self) -> usize {
        match self {
            Self::LegacyLogin1024 => 128,
            Self::OfflineFixture2048 => 256,
        }
    }
}

// Private backend permits only the paired protocol operation, never a public
// arbitrary decrypt. The mock exists only under cfg(test), not as qualification.
pub(crate) trait Backend {
    type Cipher: Cipher;
    type Proof;
    type CallFrame;
    fn call_frame(&self) -> Self::CallFrame;
    fn prepare_pair(&mut self) -> Result<(), Error>;
    fn decrypt(&mut self, input: &[u8], output: &mut [u8; 256]) -> (bool, usize);
    fn token_equal(&self, a: &[u8; 4], b: &[u8; 4]) -> bool;
    fn ciphers(
        &mut self,
        secret: &[u8; 16],
    ) -> Result<PreparedCiphers<Self::Cipher, Self::Proof>, Error>;
}
pub(crate) struct PreparedCiphers<C: Cipher, P> {
    pub(crate) incoming: C,
    pub(crate) outgoing: C,
    pub(crate) proof: P,
}
pub(crate) trait Cipher {
    fn update(&mut self, input: &[u8], output: &mut [u8]) -> Result<(), Error>;
}
struct Login<B: Backend> {
    backend: B,
    mode: KeyMode,
    token: [u8; 4],
    used: bool,
    policy: SessionPolicy,
}
impl<B: Backend> Login<B> {
    fn respond(
        &mut self,
        encrypted_secret: &[u8],
        encrypted_token: &[u8],
    ) -> Result<Duplex<B::Cipher, B::Proof>, Error> {
        if self.used {
            return Err(Error::Refused);
        }
        self.used = true;
        let _frame = self.backend.call_frame();
        if encrypted_secret.len() != self.mode.bytes() || encrypted_token.len() != self.mode.bytes()
        {
            return Err(Error::Rejected);
        }
        self.backend.prepare_pair().map_err(|_| Error::Rejected)?;
        let mut first = [0_u8; 256];
        let mut second = [0_u8; 256];
        // Both complete structural inputs receive an operation, without branching
        // on the first result. Native status/length remain private.
        let (first_ok, first_len) = self.backend.decrypt(encrypted_secret, &mut first);
        let (second_ok, second_len) = self.backend.decrypt(encrypted_token, &mut second);
        let mut token = [0_u8; 4];
        token.copy_from_slice(&second[..4]);
        let token_ok = self.backend.token_equal(&token, &self.token);
        let accepted = first_ok & second_ok & (first_len == 16) & (second_len == 4) & token_ok;
        if !accepted {
            return Err(Error::Rejected);
        }
        let mut secret = [0_u8; 16];
        secret.copy_from_slice(&first[..16]);
        let prepared = self.backend.ciphers(&secret).map_err(|_| Error::Rejected)?;
        Ok(Duplex {
            incoming: Direction::with_policy(prepared.incoming, self.policy),
            outgoing: Direction::with_policy(prepared.outgoing, self.policy),
            proof: prepared.proof,
        })
    }
}
struct Direction<C: Cipher> {
    cipher: Option<C>,
    bytes: [u8; BUFFER],
    length: usize,
    written: usize,
    updates: u32,
    attempted_bytes: u32,
    policy: SessionPolicy,
}
impl<C: Cipher> Direction<C> {
    fn with_policy(cipher: C, policy: SessionPolicy) -> Self {
        Self {
            cipher: Some(cipher),
            bytes: [0; BUFFER],
            length: 0,
            written: 0,
            updates: 0,
            attempted_bytes: 0,
            policy,
        }
    }
    fn refuse(&mut self, error: Error) -> Error {
        self.bytes.fill(0);
        self.cipher = None;
        self.length = 0;
        self.written = 0;
        error
    }
    fn stage(&mut self, input: &[u8]) -> Result<(), Error> {
        if self.cipher.is_none() {
            return Err(Error::Refused);
        }
        if self.length != 0 {
            return Err(Error::Capacity);
        }
        if input.len() > BUFFER {
            return Err(self.refuse(Error::Capacity));
        }
        if input.is_empty() {
            return Ok(());
        }
        if self.updates >= self.policy.cipher_updates()
            || input.len() > (self.policy.cipher_bytes() - self.attempted_bytes) as usize
        {
            return Err(self.refuse(Error::Capacity));
        }
        let Some(cipher) = self.cipher.as_mut() else {
            return Err(Error::Refused);
        };
        // Enforce the selected fixed profile's independent update and byte caps.
        // Count a failed admitted call too;
        // retaining/draining output never refunds work or resets either count.
        self.updates += 1;
        self.attempted_bytes += input.len() as u32;
        if cipher
            .update(input, &mut self.bytes[..input.len()])
            .is_err()
        {
            return Err(self.refuse(Error::Rejected));
        }
        self.length = input.len();
        self.written = 0;
        Ok(())
    }
    fn pending(&self) -> &[u8] {
        &self.bytes[self.written..self.length]
    }
    fn usage(&self) -> NativeDirectionUsage {
        NativeDirectionUsage {
            updates: self.updates,
            bytes: self.attempted_bytes,
        }
    }
    fn consume(&mut self, count: usize) -> Result<(), Error> {
        if self.cipher.is_none() {
            return Err(Error::Refused);
        }
        if count > self.length - self.written {
            return Err(self.refuse(Error::Rejected));
        }
        self.written += count;
        if self.written == self.length {
            self.bytes[..self.length].fill(0);
            self.length = 0;
            self.written = 0;
        }
        Ok(())
    }
}
struct Duplex<C: Cipher, P> {
    incoming: Direction<C>,
    outgoing: Direction<C>,
    proof: P,
}
impl<C: Cipher, P> Duplex<C, P> {
    fn usage(&self) -> NativeDuplexUsage {
        NativeDuplexUsage {
            incoming: self.incoming.usage(),
            outgoing: self.outgoing.usage(),
        }
    }
}

pub(crate) fn implicit_valid(
    status: i32,
    kind: u32,
    returned: usize,
    value: u32,
    key_unchanged: bool,
) -> bool {
    status == 1
        && kind == 2
        && returned == std::mem::size_of::<u32>()
        && value == 1
        && key_unchanged
}

/// Thread-confined RSA key factory minting per-connection `NativeLogin` owners
/// sharing one generated RSA keypair on the same worker thread.
#[cfg(feature = "native")]
pub struct NativeLoginFactory {
    backend: ffi::NativeFactory,
    mode: KeyMode,
    _thread: PhantomData<Rc<()>>,
}
#[cfg(feature = "native")]
impl NativeLoginFactory {
    pub fn new(mode: KeyMode) -> Result<Self, Error> {
        Ok(Self {
            backend: ffi::NativeFactory::new(mode)?,
            mode,
            _thread: PhantomData,
        })
    }
    pub fn mode(&self) -> KeyMode {
        self.mode
    }
    pub fn public_request_key(&self) -> &[u8] {
        self.backend.public_request_key()
    }
    pub fn mint_login(&self, policy: SessionPolicy) -> Result<NativeLogin, Error> {
        let (backend, token) = self.backend.mint()?;
        Ok(NativeLogin {
            inner: Login {
                backend,
                mode: self.mode,
                token,
                used: false,
                policy,
            },
            _thread: PhantomData,
        })
    }
}
#[cfg(feature = "native")]
impl fmt::Debug for NativeLoginFactory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NativeLoginFactory { content: [redacted] }")
    }
}

/// Thread-confined paired-login owner. Construction invokes native operations
/// only under the explicit feature and qualified controlled-worker handoff.
#[cfg(feature = "native")]
pub struct NativeLogin {
    inner: Login<ffi::Native>,
    _thread: PhantomData<Rc<()>>,
}
#[cfg(feature = "native")]
impl NativeLogin {
    pub fn new(mode: KeyMode) -> Result<Self, Error> {
        Self::new_with_policy(mode, SessionPolicy::Diagnostic)
    }
    pub fn policy(&self) -> SessionPolicy {
        self.inner.policy
    }
    pub fn new_with_policy(mode: KeyMode, policy: SessionPolicy) -> Result<Self, Error> {
        let (backend, token) = ffi::Native::new(mode)?;
        Ok(Self {
            inner: Login {
                backend,
                mode,
                token,
                used: false,
                policy,
            },
            _thread: PhantomData,
        })
    }
    pub fn challenge(&self) -> [u8; 4] {
        self.inner.token
    }
    pub fn public_request_key(&self) -> &[u8] {
        self.inner.backend.public_request_key()
    }
    /// Generates one session nonce through THIS login owner's retained, checked
    /// provider RNG chain. Listener lazy caching/reuse/reset belongs to its host;
    /// this method supplies no admission and constructs no context/key/cipher.
    pub fn generate_session_nonce(&self) -> Result<NativeSessionNonce, Error> {
        session_nonce_from_random(|output| self.inner.backend.generate_session_nonce(output))
    }
    pub fn respond(&mut self, secret: &[u8], token: &[u8]) -> Result<NativeDuplex, Error> {
        self.inner.respond(secret, token).map(|inner| NativeDuplex {
            inner,
            _thread: PhantomData,
        })
    }
}
/// Two independent retained AES/CFB8 contexts, secret key=IV. No cloning/reset,
/// secret accessor or socket delivery proof. consume_* is a trusted local count.
#[cfg(feature = "native")]
pub struct NativeDuplex {
    inner: Duplex<ffi::NativeCipher, crate::server_hash::ServerHash>,
    _thread: PhantomData<Rc<()>>,
}
#[cfg(feature = "native")]
impl NativeDuplex {
    pub fn usage(&self) -> NativeDuplexUsage {
        self.inner.usage()
    }
    pub fn server_hash(&self) -> &crate::server_hash::ServerHash {
        &self.inner.proof
    }
    pub fn stage_outgoing(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.inner.outgoing.stage(bytes)
    }
    pub fn outgoing(&self) -> &[u8] {
        self.inner.outgoing.pending()
    }
    pub fn consume_outgoing(&mut self, n: usize) -> Result<(), Error> {
        self.inner.outgoing.consume(n)
    }
    pub fn stage_incoming(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.inner.incoming.stage(bytes)
    }
    pub fn incoming(&self) -> &[u8] {
        self.inner.incoming.pending()
    }
    pub fn consume_incoming(&mut self, n: usize) -> Result<(), Error> {
        self.inner.incoming.consume(n)
    }
}
// Uniform content-redacted formatting; no native error stack/provider padding
// status/plaintext length becomes a public error or Debug field.
#[cfg(feature = "native")]
impl fmt::Debug for NativeLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NativeLogin { content: [redacted] }")
    }
}
#[cfg(feature = "native")]
impl fmt::Debug for NativeDuplex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NativeDuplex { content: [redacted] }")
    }
}

#[cfg(all(test, feature = "native"))]
pub(crate) fn native_roundtrip_fixture(
    backend: ffi::Native,
    mode: KeyMode,
    token: [u8; 4],
    first: &[u8],
    second: &[u8],
) -> Result<(), Error> {
    let mut login = Login {
        backend,
        mode,
        token,
        used: false,
        policy: SessionPolicy::Diagnostic,
    };
    let mut pair = login.respond(first, second)?;
    let rendered = pair.proof.as_str().map_err(|_| Error::Rejected)?;
    assert!((1..=41).contains(&rendered.len()));
    pair.outgoing.stage(&[1, 2, 3, 4])?;
    let encrypted = pair.outgoing.pending().to_vec();
    pair.outgoing.consume(0)?;
    assert_eq!(pair.outgoing.pending(), encrypted);
    pair.outgoing.consume(1)?;
    assert_eq!(pair.outgoing.pending(), &encrypted[1..]);
    pair.incoming.stage(&encrypted)?;
    assert_eq!(pair.incoming.pending(), [1, 2, 3, 4]);
    pair.incoming.consume(4)?;
    pair.outgoing.consume(3)?;
    pair.outgoing.stage(&[5, 6])?;
    let encrypted = pair.outgoing.pending().to_vec();
    pair.incoming.stage(&encrypted)?;
    assert_eq!(pair.incoming.pending(), [5, 6]);
    Ok(())
}
#[cfg(all(test, feature = "native"))]
pub(crate) fn native_rejection_fixture(
    backend: ffi::Native,
    mode: KeyMode,
    token: [u8; 4],
    first: &[u8],
    second: &[u8],
) -> bool {
    let mut login = Login {
        backend,
        mode,
        token,
        used: false,
        policy: SessionPolicy::Diagnostic,
    };
    matches!(login.respond(first, second), Err(Error::Rejected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn session_nonce_preserves_random_bits_except_uuid_version_and_variant() -> Result<(), Error> {
        for fill in 0..=u8::MAX {
            let calls = Cell::new(0);
            let nonce = session_nonce_from_random(|bytes| {
                calls.set(calls.get() + 1);
                assert_eq!(*bytes, [0; 16]);
                bytes.fill(fill);
                Ok(())
            })?;
            let mut expected = [fill; 16];
            expected[6] = (fill & 15) | 64;
            expected[8] = (fill & 63) | 128;
            assert_eq!(nonce.as_bytes(), &expected);
            assert_eq!(calls.get(), 1);
            assert_eq!(
                format!("{nonce:?}"),
                "NativeSessionNonce { content: [redacted] }"
            );
        }
        Ok(())
    }
    #[test]
    fn session_nonce_random_failure_never_publishes_partial_metadata() {
        for error in [
            Error::Unavailable,
            Error::Rejected,
            Error::Capacity,
            Error::Refused,
        ] {
            let calls = Cell::new(0);
            let result = session_nonce_from_random(|bytes| {
                calls.set(calls.get() + 1);
                bytes[..7].fill(0xa5);
                Err(error)
            });
            assert!(matches!(result, Err(actual) if actual == error));
            assert_eq!(calls.get(), 1);
        }
    }
    #[test]
    fn cumulative_usage_counts_attempts_not_partial_receipts_or_refused_work() -> Result<(), Error>
    {
        let mut owner = login((true, 16), (true, 4), [1, 2, 3, 4]);
        let mut pair = owner.respond(&[0; 128], &[0; 128])?;
        assert_eq!(pair.usage().incoming().updates(), 0);
        assert_eq!(pair.usage().outgoing().bytes(), 0);
        pair.outgoing.stage(&[])?;
        assert_eq!(pair.usage().outgoing().updates(), 0);
        pair.outgoing.stage(&[1, 2, 3])?;
        let first = pair.usage();
        assert_eq!(
            (first.outgoing().updates(), first.outgoing().bytes()),
            (1, 3)
        );
        assert_eq!(
            (first.incoming().updates(), first.incoming().bytes()),
            (0, 0)
        );
        pair.outgoing.consume(0)?;
        pair.outgoing.consume(1)?;
        assert_eq!(pair.usage(), first);
        assert_eq!(pair.outgoing.stage(&[9]), Err(Error::Capacity));
        assert_eq!(pair.usage(), first);
        pair.outgoing.consume(2)?;
        pair.outgoing.stage(&[4, 5])?;
        assert_eq!(
            (
                pair.usage().outgoing().updates(),
                pair.usage().outgoing().bytes()
            ),
            (2, 5)
        );
        if let Some(cipher) = pair.incoming.cipher.as_mut() {
            cipher.fail = true;
        }
        assert_eq!(pair.incoming.stage(&[9; 7]), Err(Error::Rejected));
        let failed = pair.usage();
        assert_eq!(
            (failed.incoming().updates(), failed.incoming().bytes()),
            (1, 7)
        );
        assert_eq!(pair.incoming.stage(&[0]), Err(Error::Refused));
        assert_eq!(pair.usage(), failed);
        Ok(())
    }
    struct MockCipher {
        calls: Rc<Cell<usize>>,
        offset: u8,
        fail: bool,
    }
    impl Cipher for MockCipher {
        fn update(&mut self, input: &[u8], output: &mut [u8]) -> Result<(), Error> {
            self.calls.set(self.calls.get() + 1);
            if self.fail {
                return Err(Error::Rejected);
            }
            for (i, o) in input.iter().zip(output) {
                *o = *i ^ self.offset;
                self.offset = self.offset.wrapping_add(1);
            }
            Ok(())
        }
    }
    struct Mock {
        calls: usize,
        first: (bool, usize),
        second: (bool, usize),
        token: [u8; 4],
        cipher_calls: Rc<Cell<usize>>,
        qualification: (i32, u32, usize, u32, bool),
        errors: Rc<Cell<usize>>,
        cipher_failure: bool,
    }
    struct MockFrame(Rc<Cell<usize>>);
    impl MockFrame {
        fn new(errors: Rc<Cell<usize>>) -> Self {
            errors.set(0);
            Self(errors)
        }
    }
    impl Drop for MockFrame {
        fn drop(&mut self) {
            self.0.set(0);
        }
    }
    impl Backend for Mock {
        type Cipher = MockCipher;
        type Proof = ();
        type CallFrame = MockFrame;
        fn call_frame(&self) -> MockFrame {
            MockFrame::new(self.errors.clone())
        }
        fn prepare_pair(&mut self) -> Result<(), Error> {
            self.errors.set(1);
            let (s, k, n, v, key) = self.qualification;
            if implicit_valid(s, k, n, v, key) {
                Ok(())
            } else {
                Err(Error::Unavailable)
            }
        }
        fn decrypt(&mut self, _: &[u8], out: &mut [u8; 256]) -> (bool, usize) {
            let _frame = self.call_frame();
            self.calls += 1;
            self.errors.set(self.calls + 1);
            if self.calls == 1 {
                out[..16].fill(23);
                self.first
            } else {
                out[..4].copy_from_slice(&self.token);
                self.second
            }
        }
        fn token_equal(&self, a: &[u8; 4], b: &[u8; 4]) -> bool {
            a == b
        }
        fn ciphers(&mut self, _: &[u8; 16]) -> Result<PreparedCiphers<MockCipher, ()>, Error> {
            self.errors.set(4);
            if self.cipher_failure {
                return Err(Error::Unavailable);
            }
            Ok(PreparedCiphers {
                incoming: MockCipher {
                    calls: self.cipher_calls.clone(),
                    offset: 0,
                    fail: false,
                },
                outgoing: MockCipher {
                    calls: self.cipher_calls.clone(),
                    offset: 0,
                    fail: false,
                },
                proof: (),
            })
        }
    }
    fn login(first: (bool, usize), second: (bool, usize), token: [u8; 4]) -> Login<Mock> {
        Login {
            backend: Mock {
                calls: 0,
                first,
                second,
                token,
                cipher_calls: Rc::new(Cell::new(0)),
                qualification: (1, 2, 4, 1, true),
                errors: Rc::new(Cell::new(0)),
                cipher_failure: false,
            },
            mode: KeyMode::LegacyLogin1024,
            token: [1, 2, 3, 4],
            used: false,
            policy: SessionPolicy::Diagnostic,
        }
    }
    #[test]
    fn paired_failure_never_skips_second_and_exposes_only_generic_refusal() {
        for (first, second, token) in [
            ((false, 0), (true, 4), [1, 2, 3, 4]),
            ((true, 86), (true, 4), [1, 2, 3, 4]),
            ((true, 16), (true, 0), [1, 2, 3, 4]),
            ((true, 16), (true, 4), [1, 2, 3, 5]),
        ] {
            let mut owner = login(first, second, token);
            assert!(matches!(
                owner.respond(&[0; 128], &[0; 128]),
                Err(Error::Rejected)
            ));
            assert_eq!(owner.backend.calls, 2);
            assert!(matches!(
                owner.respond(&[0; 128], &[0; 128]),
                Err(Error::Refused)
            ));
            assert_eq!(owner.backend.calls, 2);
        }
    }
    #[test]
    fn incomplete_structure_does_not_decrypt_and_modes_are_explicit() {
        for (first, second) in [(127, 128), (128, 127), (129, 128), (128, 129)] {
            let mut owner = login((true, 16), (true, 4), [1, 2, 3, 4]);
            assert!(matches!(
                owner.respond(&[0; 129][..first], &[0; 129][..second]),
                Err(Error::Rejected)
            ));
            assert_eq!(owner.backend.calls, 0);
        }
        let mut fixture = login((true, 16), (true, 4), [1, 2, 3, 4]);
        fixture.mode = KeyMode::OfflineFixture2048;
        assert!(fixture.respond(&[0; 256], &[0; 256]).is_ok());
        assert_eq!(fixture.backend.calls, 2);
    }
    #[test]
    fn paired_ciphers_retain_partial_zero_writes_and_independent_directions() -> Result<(), Error> {
        let mut owner = login((true, 16), (true, 4), [1, 2, 3, 4]);
        let mut pair = owner.respond(&[0; 128], &[0; 128])?;
        assert_eq!(pair.proof, ());
        pair.outgoing.stage(&[10, 20, 30])?;
        let before = pair.outgoing.pending().to_vec();
        pair.outgoing.consume(0)?;
        assert_eq!(pair.outgoing.pending(), before);
        pair.outgoing.consume(1)?;
        assert_eq!(pair.outgoing.pending(), &before[1..]);
        assert_eq!(pair.outgoing.stage(&[9]), Err(Error::Capacity));
        pair.incoming.stage(&[10, 20, 30])?;
        assert_eq!(pair.incoming.pending(), before);
        pair.incoming.consume(3)?;
        pair.outgoing.consume(2)?;
        pair.outgoing.stage(&[10])?;
        assert_eq!(pair.outgoing.pending(), [10 ^ 3]);
        assert_eq!(owner.backend.cipher_calls.get(), 3);
        Ok(())
    }
    #[test]
    fn cipher_fault_or_invalid_written_count_is_terminal() -> Result<(), Error> {
        let mut owner = login((true, 16), (true, 4), [1, 2, 3, 4]);
        let mut pair = owner.respond(&[0; 128], &[0; 128])?;
        pair.outgoing.stage(&[4])?;
        assert_eq!(pair.outgoing.consume(2), Err(Error::Rejected));
        assert!(pair.outgoing.pending().is_empty());
        assert_eq!(pair.outgoing.stage(&[4]), Err(Error::Refused));
        if let Some(c) = pair.incoming.cipher.as_mut() {
            c.fail = true;
        }
        assert_eq!(pair.incoming.stage(&[4]), Err(Error::Rejected));
        assert_eq!(pair.incoming.consume(0), Err(Error::Refused));
        let mut owner = login((true, 16), (true, 4), [1, 2, 3, 4]);
        let mut pair = owner.respond(&[0; 128], &[0; 128])?;
        pair.incoming.stage(&[0; BUFFER])?;
        assert_eq!(pair.incoming.pending().len(), BUFFER);
        pair.incoming.consume(BUFFER)?;
        assert_eq!(pair.incoming.stage(&[0; BUFFER + 1]), Err(Error::Capacity));
        assert!(pair.incoming.pending().is_empty());
        assert_eq!(pair.incoming.stage(&[]), Err(Error::Refused));
        Ok(())
    }
    #[cfg(feature = "native")]
    #[test]
    #[ignore = "run explicitly in a fresh process: the native owner allows one initialization"]
    fn railway_retained_native_cipher_original_workload() -> Result<(), Error> {
        // Offline original fixed-secret fixture. No client, account or admission.
        let (mut backend, _) = crate::ffi::Native::new(KeyMode::LegacyLogin1024)?;
        let prepared = backend.ciphers(&[0x4d; 16])?;
        let mut incoming = Direction::with_policy(prepared.incoming, SessionPolicy::Railway60);
        let mut outgoing = Direction::with_policy(prepared.outgoing, SessionPolicy::Railway60);
        for _ in 0..18 {
            outgoing.stage(&[0x2a; 4096])?;
            outgoing.consume(4096)?;
        }
        for tick in 0..1200 {
            incoming.stage(&[0x3a; 27])?;
            incoming.consume(27)?;
            incoming.stage(&[0x3a; 2])?;
            incoming.consume(2)?;
            if tick % 200 == 0 {
                incoming.stage(&[0x5a; 10])?;
                incoming.consume(10)?;
                outgoing.stage(&[0x7a; 10])?;
                outgoing.consume(10)?;
            }
            if [200, 400, 401].contains(&tick) {
                for _ in 0..4 {
                    outgoing.stage(&[0x6a; 512])?;
                    outgoing.consume(512)?;
                }
            }
        }
        assert_eq!(incoming.usage().updates(), 2406);
        assert_eq!(outgoing.usage().updates(), 36);
        assert!(incoming.pending().is_empty() && outgoing.pending().is_empty());
        Ok(())
    }
    #[test]
    fn railway_native_update_and_byte_caps_are_independent_and_terminal() -> Result<(), Error> {
        for (length, calls) in [(1, 8192), (4096, 2048)] {
            let counter = Rc::new(Cell::new(0));
            let mut direction = Direction::with_policy(
                MockCipher {
                    calls: counter.clone(),
                    offset: 0,
                    fail: false,
                },
                SessionPolicy::Railway60,
            );
            for _ in 0..calls {
                direction.stage(&vec![7; length])?;
                direction.consume(length)?;
            }
            let before = direction.usage();
            assert_eq!(direction.stage(&[1]), Err(Error::Capacity));
            assert_eq!(counter.get(), calls);
            assert_eq!(direction.usage(), before);
            assert_eq!(direction.stage(&[1]), Err(Error::Refused));
        }
        Ok(())
    }
    #[test]
    fn lifetime_update_limit_preserves_last_pending_bytes_then_refuses_without_call()
    -> Result<(), Error> {
        let mut owner = login((true, 16), (true, 4), [1, 2, 3, 4]);
        let mut pair = owner.respond(&[0; 128], &[0; 128])?;
        for _ in 0..MAXIMUM_UPDATES - 1 {
            pair.outgoing.stage(&[7; BUFFER])?;
            pair.outgoing.consume(BUFFER)?;
        }
        pair.outgoing.stage(&[7; BUFFER])?;
        assert_eq!(pair.usage().outgoing().updates(), MAXIMUM_UPDATES);
        assert_eq!(pair.usage().outgoing().bytes(), 262144);
        let last = pair.outgoing.pending().to_vec();
        let usage = pair.usage();
        pair.outgoing.consume(0)?;
        assert_eq!(pair.outgoing.stage(&[8]), Err(Error::Capacity));
        assert_eq!(pair.outgoing.pending(), last);
        assert_eq!(owner.backend.cipher_calls.get(), MAXIMUM_UPDATES as usize);
        pair.outgoing.consume(BUFFER)?;
        pair.outgoing.stage(&[])?;
        assert_eq!(pair.outgoing.stage(&[8]), Err(Error::Capacity));
        assert!(pair.outgoing.pending().is_empty());
        assert_eq!(pair.outgoing.stage(&[]), Err(Error::Refused));
        assert_eq!(pair.usage(), usage);
        assert_eq!(owner.backend.cipher_calls.get(), MAXIMUM_UPDATES as usize);
        pair.incoming.stage(&[9])?;
        assert_eq!(
            owner.backend.cipher_calls.get(),
            MAXIMUM_UPDATES as usize + 1
        );
        Ok(())
    }
    #[test]
    fn private_call_frames_clear_injected_errors_without_skipping_either_decrypt() {
        for (first, second, preparation_failure, cipher_failure, expected_calls) in [
            ((false, 0), (true, 4), false, false, 2),
            ((true, 16), (false, 0), false, false, 2),
            ((true, 16), (true, 4), true, false, 0),
            ((true, 16), (true, 4), false, true, 2),
        ] {
            let mut owner = login(first, second, [1, 2, 3, 4]);
            owner.backend.errors.set(99);
            owner.backend.cipher_failure = cipher_failure;
            if preparation_failure {
                owner.backend.qualification.0 = 0;
            }
            assert!(matches!(
                owner.respond(&[0; 128], &[0; 128]),
                Err(Error::Rejected)
            ));
            assert_eq!(owner.backend.calls, expected_calls);
            assert_eq!(owner.backend.errors.get(), 0);
            owner.backend.errors.set(98);
            assert!(matches!(
                owner.respond(&[0; 128], &[0; 128]),
                Err(Error::Refused)
            ));
            assert_eq!(owner.backend.errors.get(), 98);
        }
    }
    #[test]
    fn unchanged_success_or_wrong_type_width_value_never_attests_implicit_rejection() {
        assert!(implicit_valid(1, 2, 4, 1, true));
        for answer in [
            (1, 2, usize::MAX, 0, true),
            (1, 2, usize::MAX, 1, true),
            (0, 2, 4, 1, true),
            (1, 1, 4, 1, true),
            (1, 2, 8, 1, true),
            (1, 2, 4, 0, true),
            (1, 2, 4, 2, true),
            (1, 2, 4, 1, false),
        ] {
            let (status, kind, size, value, key) = answer;
            assert!(!implicit_valid(status, kind, size, value, key));
            let mut owner = login((true, 16), (true, 4), [1, 2, 3, 4]);
            owner.backend.qualification = answer;
            assert!(matches!(
                owner.respond(&[0; 128], &[0; 128]),
                Err(Error::Rejected)
            ));
            assert_eq!(owner.backend.calls, 0);
            assert_eq!(owner.backend.cipher_calls.get(), 0);
        }
    }
}
