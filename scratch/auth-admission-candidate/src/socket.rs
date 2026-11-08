//! Private syscall-custody core; mocks can never manufacture admission evidence.
#[cfg(test)]
use ironleaf_attempt_budget_candidate::AttemptBudget;
use ironleaf_attempt_budget_candidate::BudgetClock;
use std::io;

const SEGMENT: usize = 4096;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocketStep {
    pub written: usize,
    pub read: usize,
    pub cipher_ready: bool,
    pub closed: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SocketError {
    Closed,
    Transport,
    Cutover,
    Budget,
    Count,
    Eof,
}
trait Transport {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize>;
    fn write(&mut self, input: &[u8]) -> io::Result<usize>;
    fn close(&mut self);
}
trait CutoverIo {
    fn poll_deadline(&mut self) -> Result<(), SocketError>;
    fn output(&self) -> Result<&[u8], SocketError>;
    fn consume_output(&mut self, count: usize) -> Result<(), SocketError>;
    fn receive(&mut self, input: &[u8]) -> Result<(), SocketError>;
    fn process_key(&mut self) -> Result<bool, SocketError>;
    fn plaintext(&self) -> Result<&[u8], SocketError>;
    fn transport_fault(&mut self);
}
struct Association<T: Transport> {
    io: Option<T>,
    scratch: [u8; SEGMENT],
    cipher_ready: bool,
    retain_cipher_terminal: bool,
}
fn pending(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}
impl<T: Transport> Association<T> {
    fn new(io: T) -> Self {
        Self {
            io: Some(io),
            scratch: [0; SEGMENT],
            cipher_ready: false,
            retain_cipher_terminal: false,
        }
    }
    fn is_open(&self) -> bool {
        self.io.is_some()
    }
    fn close(&mut self) {
        self.scratch.fill(0);
        if let Some(mut io) = self.io.take() {
            io.close();
        }
    }
    fn read_prelude(
        &mut self,
        prelude: &mut crate::intro::Prelude,
        budget: &impl BudgetClock,
    ) -> Result<crate::intro::HelloStep, SocketError> {
        let result = (|| {
            budget.check().map_err(|_| SocketError::Budget)?;
            if !self.is_open() || self.cipher_ready {
                return Err(SocketError::Closed);
            }
            if prelude.ready() {
                return Ok(crate::intro::HelloStep::Parsed);
            }
            let room = prelude.room().min(SEGMENT);
            if room == 0 {
                return Err(SocketError::Count);
            }
            let count = match self
                .io
                .as_mut()
                .ok_or(SocketError::Closed)?
                .read(&mut self.scratch[..room])
            {
                Ok(0) => return Err(SocketError::Transport),
                Ok(n) if n <= room => n,
                Ok(_) => return Err(SocketError::Count),
                Err(error) if pending(&error) => 0,
                Err(_) => return Err(SocketError::Transport),
            };
            budget.check().map_err(|_| SocketError::Budget)?;
            if count == 0 {
                return Ok(crate::intro::HelloStep::Pending);
            }
            prelude
                .receive(&self.scratch[..count])
                .map_err(|_| SocketError::Cutover)
        })();
        self.scratch.fill(0);
        if result.is_err() {
            self.close();
        }
        result
    }
    fn write_cipher(
        &mut self,
        bytes: &[u8],
        budget: &impl BudgetClock,
    ) -> Result<Option<usize>, SocketError> {
        let result = (|| {
            budget.check().map_err(|_| SocketError::Budget)?;
            if bytes.is_empty() || bytes.len() > SEGMENT {
                return Err(SocketError::Count);
            }
            let result = self.io.as_mut().ok_or(SocketError::Closed)?.write(bytes);
            budget.check().map_err(|_| SocketError::Budget)?;
            match result {
                Ok(n) if n != 0 && n <= bytes.len() => Ok(Some(n)),
                Ok(_) => Err(SocketError::Count),
                Err(error) if pending(&error) => Ok(None),
                Err(_) => Err(SocketError::Transport),
            }
        })();
        if result.is_err() && !self.retain_cipher_terminal {
            self.close();
        }
        result
    }
    fn read_cipher(
        &mut self,
        bytes: &mut [u8],
        budget: &impl BudgetClock,
    ) -> Result<Option<usize>, SocketError> {
        let result = (|| {
            budget.check().map_err(|_| SocketError::Budget)?;
            if bytes.is_empty() || bytes.len() > SEGMENT {
                return Err(SocketError::Count);
            }
            let result = self.io.as_mut().ok_or(SocketError::Closed)?.read(bytes);
            budget.check().map_err(|_| SocketError::Budget)?;
            match result {
                Ok(n) if n != 0 && n <= bytes.len() => Ok(Some(n)),
                Ok(0) => Err(SocketError::Eof),
                Ok(_) => Err(SocketError::Count),
                Err(error) if pending(&error) => Ok(None),
                Err(_) => Err(SocketError::Transport),
            }
        })();
        if result.is_err() {
            if !self.retain_cipher_terminal {
                self.close();
            }
            bytes.fill(0);
        }
        result
    }
    fn poll(
        &mut self,
        control: &mut impl CutoverIo,
        budget: &impl BudgetClock,
        refusal: bool,
    ) -> Result<SocketStep, SocketError> {
        let result = self.pump(control, budget, refusal);
        self.scratch.fill(0);
        if result.is_err() {
            self.close();
            control.transport_fault();
        }
        result
    }
    fn pump(
        &mut self,
        control: &mut impl CutoverIo,
        budget: &impl BudgetClock,
        refusal: bool,
    ) -> Result<SocketStep, SocketError> {
        budget.check().map_err(|_| SocketError::Budget)?;
        if !self.is_open() {
            return Err(SocketError::Closed);
        }
        control.poll_deadline()?;
        let mut step = SocketStep {
            written: 0,
            read: 0,
            cipher_ready: self.cipher_ready,
            closed: false,
        };
        let output = control.output()?;
        if !output.is_empty() {
            let bytes = &output[..output.len().min(SEGMENT)];
            match self.io.as_mut().ok_or(SocketError::Closed)?.write(bytes) {
                Ok(0) => return Err(SocketError::Transport),
                Ok(count) if count <= bytes.len() => {
                    budget.check().map_err(|_| SocketError::Budget)?;
                    control.consume_output(count)?;
                    step.written = count;
                }
                Ok(_) => return Err(SocketError::Count),
                Err(error) if pending(&error) => {}
                Err(_) => return Err(SocketError::Transport),
            }
        }
        budget.check().map_err(|_| SocketError::Budget)?;
        if refusal {
            match control.output() {
                Err(SocketError::Closed) => {
                    self.close();
                    step.closed = true;
                }
                Ok(_) => control.poll_deadline()?,
                Err(error) => return Err(error),
            }
            return Ok(step);
        }
        control.poll_deadline()?;
        // A retained plaintext view blocks the next read BEFORE its syscall.
        if control.plaintext()?.is_empty() {
            budget.check().map_err(|_| SocketError::Budget)?;
            match self
                .io
                .as_mut()
                .ok_or(SocketError::Closed)?
                .read(&mut self.scratch)
            {
                Ok(0) => return Err(SocketError::Transport),
                Ok(count) if count <= SEGMENT => {
                    budget.check().map_err(|_| SocketError::Budget)?;
                    control.receive(&self.scratch[..count])?;
                    step.read = count;
                }
                Ok(_) => return Err(SocketError::Count),
                Err(error) if pending(&error) => {}
                Err(_) => return Err(SocketError::Transport),
            }
        }
        budget.check().map_err(|_| SocketError::Budget)?;
        control.poll_deadline()?;
        if !self.cipher_ready && control.output()?.is_empty() {
            self.cipher_ready = control.process_key()?;
        }
        budget.check().map_err(|_| SocketError::Budget)?;
        control.poll_deadline()?;
        step.cipher_ready = self.cipher_ready;
        Ok(step)
    }
}
impl<T: Transport> Drop for Association<T> {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(feature = "native-http")]
mod native {
    use super::*;
    use ironleaf_cipher_cutover_candidate::{CutoverError, CutoverStep, NativeCutover};
    use std::{
        io::{Read, Write},
        net::{Shutdown, TcpStream},
    };
    fn map(error: CutoverError) -> SocketError {
        if matches!(error, CutoverError::Closed) {
            SocketError::Closed
        } else {
            SocketError::Cutover
        }
    }
    impl CutoverIo for NativeCutover {
        fn poll_deadline(&mut self) -> Result<(), SocketError> {
            NativeCutover::poll_deadline(self).map_err(map)
        }
        fn output(&self) -> Result<&[u8], SocketError> {
            NativeCutover::output(self).map_err(map)
        }
        fn consume_output(&mut self, n: usize) -> Result<(), SocketError> {
            NativeCutover::consume_output(self, n).map_err(map)
        }
        fn receive(&mut self, b: &[u8]) -> Result<(), SocketError> {
            NativeCutover::receive(self, b).map_err(map)
        }
        fn process_key(&mut self) -> Result<bool, SocketError> {
            NativeCutover::process_key(self)
                .map(|step| matches!(step, CutoverStep::CipherReadyAdmissionBlocked))
                .map_err(map)
        }
        fn plaintext(&self) -> Result<&[u8], SocketError> {
            NativeCutover::plaintext(self).map_err(map)
        }
        fn transport_fault(&mut self) {
            NativeCutover::transport_fault(self);
        }
    }
    struct TcpIo {
        stream: TcpStream,
        shutdown_attempted: bool,
    }
    impl Transport for TcpIo {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.stream.read(b)
        }
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.stream.write(b)
        }
        fn close(&mut self) {
            if !self.shutdown_attempted {
                self.shutdown_attempted = true;
                let _ = self.stream.shutdown(Shutdown::Both);
            }
        }
    }
    pub(crate) struct SocketCustody {
        inner: Association<TcpIo>,
        close_failure: Option<crate::actual::NativeCloseError>,
    }
    /// Constructed only by the actual TcpStream syscall below. The generic
    /// Transport::close path and mocked transports cannot mint this witness.
    pub(crate) struct SocketShutdown {
        _private: (),
    }
    impl SocketCustody {
        pub(crate) fn enable_checked_terminal_policy(&mut self) {
            self.inner.retain_cipher_terminal = true;
        }
        pub(crate) fn new(stream: TcpStream) -> Result<Self, SocketError> {
            stream
                .set_nonblocking(true)
                .map_err(|_| SocketError::Transport)?;
            Ok(Self {
                inner: Association::new(TcpIo {
                    stream,
                    shutdown_attempted: false,
                }),
                close_failure: None,
            })
        }
        /// A separate transition for caller-owned handoff: an ordinary
        /// nonblocking setup failure returns the same stream to its owner.
        pub(crate) fn new_retaining(stream: TcpStream) -> Result<Self, (SocketError, TcpStream)> {
            if stream.set_nonblocking(true).is_err() {
                return Err((SocketError::Transport, stream));
            }
            Ok(Self {
                inner: Association::new(TcpIo {
                    stream,
                    shutdown_attempted: false,
                }),
                close_failure: None,
            })
        }
        pub(crate) fn retain_close_failure(&mut self, error: crate::actual::NativeCloseError) {
            if self.close_failure.is_none() {
                self.close_failure = Some(error);
            }
        }
        pub(crate) fn close_failure(&self) -> Option<&crate::actual::NativeCloseError> {
            self.close_failure.as_ref()
        }
        pub(crate) fn shutdown_checked(&mut self) -> io::Result<SocketShutdown> {
            if self.close_failure.is_some() {
                return Err(io::Error::other("terminal socket closure failure retained"));
            }
            let io = self
                .inner
                .io
                .as_mut()
                .ok_or_else(|| io::Error::other("socket custody already released"))?;
            if io.shutdown_attempted {
                return Err(io::Error::other("socket shutdown already attempted"));
            }
            // Latch before the real syscall; an unknown result cannot be retried
            // into a later successful closure witness. Retain the actual stream.
            io.shutdown_attempted = true;
            io.stream.shutdown(Shutdown::Both)?;
            self.inner.scratch.fill(0);
            Ok(SocketShutdown { _private: () })
        }
        pub(crate) fn close(&mut self) {
            if self.close_failure.is_some() {
                return;
            }
            self.inner.close();
        }
        pub(crate) fn is_open(&self) -> bool {
            self.close_failure.is_none()
                && self
                    .inner
                    .io
                    .as_ref()
                    .is_some_and(|io| !io.shutdown_attempted)
        }
        pub(crate) fn read_prelude(
            &mut self,
            prelude: &mut crate::intro::Prelude,
            budget: &impl BudgetClock,
        ) -> Result<crate::intro::HelloStep, SocketError> {
            self.inner.read_prelude(prelude, budget)
        }
        pub(crate) fn write_cipher(
            &mut self,
            bytes: &[u8],
            budget: &impl BudgetClock,
        ) -> Result<Option<usize>, SocketError> {
            self.inner.write_cipher(bytes, budget)
        }
        pub(crate) fn read_cipher(
            &mut self,
            bytes: &mut [u8],
            budget: &impl BudgetClock,
        ) -> Result<Option<usize>, SocketError> {
            self.inner.read_cipher(bytes, budget)
        }
        pub(crate) fn is_loopback(&self) -> bool {
            self.inner.io.as_ref().is_some_and(|io| {
                io.stream
                    .peer_addr()
                    .is_ok_and(|addr| addr.ip().is_loopback())
                    && io
                        .stream
                        .local_addr()
                        .is_ok_and(|addr| addr.ip().is_loopback())
            })
        }
        pub(crate) fn poll(
            &mut self,
            cutover: &mut NativeCutover,
            budget: &impl BudgetClock,
            refusal: bool,
        ) -> Result<SocketStep, SocketError> {
            self.inner.poll(cutover, budget, refusal)
        }
    }
}
#[cfg(feature = "native-http")]
pub(crate) use native::{SocketCustody, SocketShutdown};
#[cfg(test)]
mod checked_terminal_tests {
    use super::*;
    use ironleaf_attempt_budget_candidate::Cancellation;
    use std::{
        cell::Cell,
        rc::Rc,
        time::{Duration, Instant},
    };

    // This tests resource retention only. A generic/mock transport cannot
    // construct SocketShutdown, NativeCloseReceipt or authentication evidence.
    struct CounterIo {
        closes: Rc<Cell<usize>>,
        writes: Rc<Cell<usize>>,
    }
    impl Transport for CounterIo {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            self.writes.set(self.writes.get() + 1);
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn close(&mut self) {
            self.closes.set(self.closes.get() + 1);
        }
    }
    fn budget() -> Result<AttemptBudget, String> {
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(2))
            .ok_or("deadline")?;
        AttemptBudget::new(deadline, Cancellation::new()).map_err(|e| format!("{e:?}"))
    }
    #[test]
    fn cipher_eof_and_write_fault_retain_transport_only_under_opt_in() -> Result<(), String> {
        for retain in [false, true] {
            for write in [false, true] {
                let closes = Rc::new(Cell::new(0));
                let writes = Rc::new(Cell::new(0));
                let mut association = Association::new(CounterIo {
                    closes: closes.clone(),
                    writes: writes.clone(),
                });
                association.retain_cipher_terminal = retain;
                let budget = budget()?;
                let mut output = [9; 8];
                if write {
                    assert_eq!(
                        association.write_cipher(&[1], &budget),
                        Err(SocketError::Transport)
                    );
                    assert_eq!(writes.get(), 1);
                } else {
                    assert_eq!(
                        association.read_cipher(&mut output, &budget),
                        Err(SocketError::Eof)
                    );
                    assert_eq!(output, [0; 8]);
                    assert_eq!(writes.get(), 0);
                }
                assert_eq!(association.io.is_some(), retain);
                assert_eq!(closes.get(), usize::from(!retain));
                // Ordinary destructor cleanup remains best effort, never a
                // checked syscall witness, and still happens exactly once.
                drop(association);
                assert_eq!(closes.get(), 1);
            }
        }
        Ok(())
    }
    #[test]
    fn opt_in_does_not_change_budget_gate_or_legacy_prelude_cleanup() -> Result<(), String> {
        let closes = Rc::new(Cell::new(0));
        let writes = Rc::new(Cell::new(0));
        let mut association = Association::new(CounterIo {
            closes: closes.clone(),
            writes: writes.clone(),
        });
        association.retain_cipher_terminal = true;
        let cancellation = Cancellation::new();
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(2))
            .ok_or("deadline")?;
        let budget =
            AttemptBudget::new(deadline, cancellation.clone()).map_err(|e| format!("{e:?}"))?;
        cancellation.cancel();
        assert_eq!(
            association.write_cipher(&[1], &budget),
            Err(SocketError::Budget)
        );
        assert_eq!(writes.get(), 0);
        assert!(association.io.is_some());
        assert_eq!(closes.get(), 0);
        let mut prelude = crate::intro::Prelude::new();
        assert_eq!(
            association.read_prelude(&mut prelude, &budget),
            Err(SocketError::Budget)
        );
        assert!(association.io.is_none());
        assert_eq!(closes.get(), 1);
        Ok(())
    }
}
#[cfg(test)]
#[path = "socket_tests.rs"]
mod tests;
