//! Isolated original offline custody candidate. No authentication or service call.
#[cfg(feature = "native")]
use crate::ffi;
use std::rc::Rc;
#[cfg(feature = "native")]
use std::{fmt, marker::PhantomData};

const BUFFER: usize = 4096;
const MAXIMUM_UPDATES: u8 = 64;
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
            incoming: Direction::new(prepared.incoming),
            outgoing: Direction::new(prepared.outgoing),
            proof: prepared.proof,
        })
    }
}
struct Direction<C: Cipher> {
    cipher: Option<C>,
    bytes: [u8; BUFFER],
    length: usize,
    written: usize,
    updates: u8,
}
impl<C: Cipher> Direction<C> {
    fn new(cipher: C) -> Self {
        Self {
            cipher: Some(cipher),
            bytes: [0; BUFFER],
            length: 0,
            written: 0,
            updates: 0,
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
        if self.updates == MAXIMUM_UPDATES {
            return Err(self.refuse(Error::Capacity));
        }
        self.updates += 1;
        let Some(cipher) = self.cipher.as_mut() else {
            return Err(Error::Refused);
        };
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
        let (backend, token) = ffi::Native::new(mode)?;
        Ok(Self {
            inner: Login {
                backend,
                mode,
                token,
                used: false,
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
    };
    matches!(login.respond(first, second), Err(Error::Rejected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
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
        let last = pair.outgoing.pending().to_vec();
        pair.outgoing.consume(0)?;
        assert_eq!(pair.outgoing.stage(&[8]), Err(Error::Capacity));
        assert_eq!(pair.outgoing.pending(), last);
        assert_eq!(
            owner.backend.cipher_calls.get(),
            usize::from(MAXIMUM_UPDATES)
        );
        pair.outgoing.consume(BUFFER)?;
        pair.outgoing.stage(&[])?;
        assert_eq!(pair.outgoing.stage(&[8]), Err(Error::Capacity));
        assert!(pair.outgoing.pending().is_empty());
        assert_eq!(pair.outgoing.stage(&[]), Err(Error::Refused));
        assert_eq!(
            owner.backend.cipher_calls.get(),
            usize::from(MAXIMUM_UPDATES)
        );
        pair.incoming.stage(&[9])?;
        assert_eq!(
            owner.backend.cipher_calls.get(),
            usize::from(MAXIMUM_UPDATES) + 1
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
