//! Private process-local native output ownership. This is not delivery evidence.
use ironleaf_auth_admission_candidate::AdmissionError;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const SEGMENT: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttemptResult {
    None,
    StageUnknown,
    Offered {
        offset: usize,
        length: usize,
    },
    Pending {
        offset: usize,
        length: usize,
    },
    Bytes {
        offset: usize,
        length: usize,
        actual: usize,
    },
    UnknownAfterWrite {
        offset: usize,
        length: usize,
    },
}

pub(crate) struct NativeOutputState {
    bytes: [u8; SEGMENT],
    length: usize,
    offset: usize,
    generation: Option<u64>,
    attempt_id: u64,
    attempt: AttemptResult,
    loss: bool,
}

struct NativeOutputInner {
    state: RefCell<NativeOutputState>,
    loss: Cell<bool>,
    fault: Cell<bool>,
    terminal: Cell<bool>,
}

// Neither handle is Clone. The writer is the only mutation capability. Rc is
// deliberately local-thread only; taking the receiver never grants writing.
pub(super) struct NativeOutputWriter(Rc<NativeOutputInner>);
pub(crate) struct NativeOutputReceiver(Rc<NativeOutputInner>);

pub(super) fn pair() -> (NativeOutputWriter, NativeOutputReceiver) {
    let state = Rc::new(NativeOutputInner {
        state: RefCell::new(NativeOutputState {
            bytes: [0; SEGMENT],
            length: 0,
            offset: 0,
            generation: None,
            attempt_id: 0,
            attempt: AttemptResult::None,
            loss: false,
        }),
        loss: Cell::new(false),
        fault: Cell::new(false),
        terminal: Cell::new(false),
    });
    (
        NativeOutputWriter(Rc::clone(&state)),
        NativeOutputReceiver(state),
    )
}

impl NativeOutputWriter {
    pub(super) fn bind(&mut self, generation: u64) -> Result<(), AdmissionError> {
        if self.0.loss.get() || self.0.fault.get() {
            return Err(AdmissionError::Refused);
        }
        let mut s = self.0.state.try_borrow_mut().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        if generation == 0 || s.generation.is_some() || s.offset != s.length {
            return Err(AdmissionError::Mismatch);
        }
        s.generation = Some(generation);
        Ok(())
    }
    pub(super) fn remaining(&self) -> Result<usize, AdmissionError> {
        if self.0.loss.get() || self.0.fault.get() {
            return Err(AdmissionError::Refused);
        }
        let s = self.0.state.try_borrow().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        Ok(s.length - s.offset)
    }
    pub(super) fn stage(&mut self, source: &[u8]) -> Result<(), AdmissionError> {
        if self.0.loss.get() || self.0.fault.get() {
            return Err(AdmissionError::Refused);
        }
        let mut s = self.0.state.try_borrow_mut().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        if s.offset != s.length || source.is_empty() || source.len() > SEGMENT {
            return Err(AdmissionError::Input);
        }
        s.bytes.fill(0);
        s.bytes[..source.len()].copy_from_slice(source);
        s.length = source.len();
        s.offset = 0;
        // Until staging returns, a failure may have altered cipher state.
        s.attempt = AttemptResult::StageUnknown;
        Ok(())
    }
    pub(super) fn staged(&mut self) -> Result<(), AdmissionError> {
        if self.0.loss.get() || self.0.fault.get() {
            return Err(AdmissionError::Refused);
        }
        let mut s = self.0.state.try_borrow_mut().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        if s.attempt != AttemptResult::StageUnknown {
            return Err(AdmissionError::Mismatch);
        }
        s.attempt = AttemptResult::None;
        Ok(())
    }
    pub(super) fn stage_unknown(&mut self) -> Result<(), AdmissionError> {
        self.0.fault.set(true);
        if self.0.loss.get() {
            return Err(AdmissionError::Refused);
        }
        let mut s = self.0.state.try_borrow_mut().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        s.attempt = AttemptResult::StageUnknown;
        Ok(())
    }
    pub(super) fn offer(&mut self, source: &[u8]) -> Result<usize, AdmissionError> {
        if self.0.loss.get() || self.0.fault.get() {
            return Err(AdmissionError::Refused);
        }
        let mut s = self.0.state.try_borrow_mut().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        if matches!(
            s.attempt,
            AttemptResult::StageUnknown
                | AttemptResult::Offered { .. }
                | AttemptResult::UnknownAfterWrite { .. }
        ) {
            return Err(AdmissionError::Refused);
        }
        let n = source.len().min(s.length - s.offset);
        if n == 0 || s.bytes[s.offset..s.offset + n] != source[..n] {
            return Err(AdmissionError::Mismatch);
        }
        s.attempt_id = s
            .attempt_id
            .checked_add(1)
            .ok_or(AdmissionError::Exhausted)?;
        s.attempt = AttemptResult::Offered {
            offset: s.offset,
            length: n,
        };
        Ok(n)
    }
    pub(super) fn pending(&mut self, offered: usize) -> Result<(), AdmissionError> {
        if self.0.loss.get() || self.0.fault.get() {
            return Err(AdmissionError::Refused);
        }
        let mut s = self.0.state.try_borrow_mut().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        if s.attempt
            != (AttemptResult::Offered {
                offset: s.offset,
                length: offered,
            })
        {
            return Err(AdmissionError::Mismatch);
        }
        s.attempt = AttemptResult::Pending {
            offset: s.offset,
            length: offered,
        };
        Ok(())
    }
    pub(super) fn unknown(&mut self, offered: usize) -> Result<(), AdmissionError> {
        self.0.fault.set(true);
        if self.0.loss.get() {
            return Err(AdmissionError::Refused);
        }
        let mut s = self.0.state.try_borrow_mut().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        if s.attempt
            != (AttemptResult::Offered {
                offset: s.offset,
                length: offered,
            })
        {
            return Err(AdmissionError::Mismatch);
        }
        s.attempt = AttemptResult::UnknownAfterWrite {
            offset: s.offset,
            length: offered,
        };
        Ok(())
    }
    pub(super) fn advance(&mut self, actual: usize, offered: usize) -> Result<(), AdmissionError> {
        if self.0.loss.get() || self.0.fault.get() {
            return Err(AdmissionError::Refused);
        }
        let mut s = self.0.state.try_borrow_mut().map_err(|_| {
            self.0.loss.set(true);
            AdmissionError::Refused
        })?;
        if s.attempt
            != (AttemptResult::Offered {
                offset: s.offset,
                length: offered,
            })
            || actual == 0
            || actual > offered
            || actual > s.length - s.offset
        {
            self.0.fault.set(true);
            return Err(AdmissionError::Socket);
        }
        s.attempt = AttemptResult::Bytes {
            offset: s.offset,
            length: offered,
            actual,
        };
        s.offset += actual;
        // Retain the full segment until the next legitimate stage. The native
        // owner can still fail after the count but before the host sees it.
        Ok(())
    }
}

impl NativeOutputReceiver {
    // Succeeds only after the writer is dropped and only for the exact sealed
    // generation. Failure returns the same receiver and retains the bytes.
    pub(crate) fn take(self, generation: u64) -> Result<NativeOutputState, Self> {
        if !self.0.terminal.get() {
            return Err(self);
        }
        let mismatched = self.0.state.try_borrow().map_or_else(
            |_| {
                self.0.loss.set(true);
                true
            },
            |s| s.generation != Some(generation),
        );
        if mismatched {
            return Err(self);
        }
        match Rc::try_unwrap(self.0) {
            Ok(inner) => {
                let mut state = inner.state.into_inner();
                state.loss = inner.loss.get() || inner.fault.get();
                Ok(state)
            }
            Err(state) => Err(Self(state)),
        }
    }
}

impl Drop for NativeOutputWriter {
    fn drop(&mut self) {
        // The transport declares its real session before this writer, so its
        // session is dropped first. This flag does not prove peer delivery.
        self.0.terminal.set(true);
    }
}

impl NativeOutputState {
    // Diagnostics remain deliberately finite: owned bytes never become a
    // writer or a public packet API. No settlement or zeroization is claimed.
    pub(crate) fn retained_segment(&self) -> (usize, usize) {
        (self.length, self.offset)
    }
    pub(crate) fn has_unknown_outcome(&self) -> bool {
        self.loss
            || matches!(
                self.attempt,
                AttemptResult::StageUnknown
                    | AttemptResult::Offered { .. }
                    | AttemptResult::UnknownAfterWrite { .. }
            )
    }
    pub(crate) fn identity_and_attempt(&self) -> (Option<u64>, u64, AttemptResult) {
        (self.generation, self.attempt_id, self.attempt)
    }
    /// Compare only against the already-owned host offer; this does not write,
    /// expose plaintext, or establish that a peer received any bytes.
    #[cfg(test)]
    pub(crate) fn matches_retained_segment(&self, expected: &[u8]) -> bool {
        expected.len() == self.length && self.bytes[..self.length] == *expected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_take_retains_unknown_and_checks_exact_generation() -> Result<(), AdmissionError> {
        let (mut writer, receiver) = pair();
        writer.bind(7)?;
        writer.stage(b"abcd")?;
        writer.staged()?;
        assert_eq!(writer.offer(b"abcd")?, 4);
        writer.advance(2, 4)?;
        assert_eq!(writer.offer(b"cd")?, 2);
        writer.unknown(2)?;
        let receiver = match receiver.take(7) {
            Err(receiver) => receiver,
            Ok(_) => return Err(AdmissionError::Mismatch),
        };
        drop(writer);
        let receiver = match receiver.take(8) {
            Err(receiver) => receiver,
            Ok(_) => return Err(AdmissionError::Mismatch),
        };
        let state = match receiver.take(7) {
            Ok(state) => state,
            Err(_) => return Err(AdmissionError::Mismatch),
        };
        assert_eq!(&state.bytes[..state.length], b"abcd");
        assert!(state.matches_retained_segment(b"abcd"));
        assert!(!state.matches_retained_segment(b"abce"));
        assert_eq!(state.identity_and_attempt().0, Some(7));
        assert_eq!(state.identity_and_attempt().1, 2);
        assert_eq!(state.offset, 2);
        assert_eq!(
            state.attempt,
            AttemptResult::UnknownAfterWrite {
                offset: 2,
                length: 2
            }
        );
        Ok(())
    }

    #[test]
    fn pending_and_mismatched_offer_do_not_advance() -> Result<(), AdmissionError> {
        let (mut writer, receiver) = pair();
        writer.bind(9)?;
        writer.stage(b"xy")?;
        writer.staged()?;
        assert!(writer.offer(b"zz").is_err());
        assert_eq!(writer.offer(b"xy")?, 2);
        writer.pending(2)?;
        assert_eq!(writer.remaining()?, 2);
        drop(writer);
        let state = match receiver.take(9) {
            Ok(state) => state,
            Err(_) => return Err(AdmissionError::Mismatch),
        };
        assert_eq!(state.offset, 0);
        assert_eq!(
            state.attempt,
            AttemptResult::Pending {
                offset: 0,
                length: 2
            }
        );
        Ok(())
    }

    #[test]
    fn borrow_conflict_is_sticky_and_preserves_terminal_unknown() -> Result<(), AdmissionError> {
        let (mut writer, receiver) = pair();
        writer.bind(11)?;
        writer.stage(b"x")?;
        writer.staged()?;
        writer.offer(b"x")?;
        let held = Rc::clone(&writer.0);
        let borrowed = held.state.borrow();
        assert!(writer.advance(1, 1).is_err());
        drop(borrowed);
        drop(held);
        assert!(writer.offer(b"x").is_err());
        drop(writer);
        let state = match receiver.take(11) {
            Ok(state) => state,
            Err(_) => return Err(AdmissionError::Mismatch),
        };
        assert!(state.has_unknown_outcome());
        assert_eq!(state.retained_segment(), (1, 0));
        Ok(())
    }

    #[test]
    fn ambiguous_outcomes_cannot_be_replayed_or_restaged() -> Result<(), AdmissionError> {
        for staging_fault in [false, true] {
            let (mut writer, receiver) = pair();
            writer.bind(13)?;
            writer.stage(b"abc")?;
            if staging_fault {
                writer.stage_unknown()?;
                assert!(writer.staged().is_err());
            } else {
                writer.staged()?;
                writer.offer(b"abc")?;
                writer.unknown(3)?;
            }
            assert!(writer.offer(b"abc").is_err());
            assert!(writer.stage(b"abc").is_err());
            drop(writer);
            let state = match receiver.take(13) {
                Ok(state) => state,
                Err(_) => return Err(AdmissionError::Mismatch),
            };
            assert!(state.has_unknown_outcome());
            assert!(state.matches_retained_segment(b"abc"));
            assert_eq!(state.retained_segment(), (3, 0));
        }
        Ok(())
    }
}
