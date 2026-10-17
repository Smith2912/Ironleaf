//! Original private syscall/cutover mocks, not TCP delivery or native proof.
use super::*;
use ironleaf_attempt_budget_candidate::Cancellation;
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};
#[derive(Debug, PartialEq, Eq)]
enum Call {
    Write(Vec<u8>),
    Read(usize),
    Close,
}
enum ReadPlan {
    Data(Vec<u8>),
    Count(usize),
    Error(io::ErrorKind),
}
enum WritePlan {
    Count(usize),
    Error(io::ErrorKind),
}
struct MockIo {
    trace: Rc<RefCell<Vec<Call>>>,
    reads: VecDeque<ReadPlan>,
    writes: VecDeque<WritePlan>,
    cancel_write: Option<Cancellation>,
    cancel_read: Option<Cancellation>,
}
impl Transport for MockIo {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.trace.borrow_mut().push(Call::Read(bytes.len()));
        if let Some(cancel) = &self.cancel_read {
            cancel.cancel();
        }
        match self
            .reads
            .pop_front()
            .unwrap_or(ReadPlan::Error(io::ErrorKind::WouldBlock))
        {
            ReadPlan::Data(data) => {
                let n = data.len().min(bytes.len());
                bytes[..n].copy_from_slice(&data[..n]);
                Ok(n)
            }
            ReadPlan::Count(n) => Ok(n),
            ReadPlan::Error(kind) => Err(io::Error::from(kind)),
        }
    }
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.trace.borrow_mut().push(Call::Write(bytes.to_vec()));
        if let Some(cancel) = &self.cancel_write {
            cancel.cancel();
        }
        match self
            .writes
            .pop_front()
            .unwrap_or(WritePlan::Error(io::ErrorKind::WouldBlock))
        {
            WritePlan::Count(n) => Ok(n),
            WritePlan::Error(kind) => Err(io::Error::from(kind)),
        }
    }
    fn close(&mut self) {
        self.trace.borrow_mut().push(Call::Close);
    }
}
struct MockControl {
    output: Vec<u8>,
    written: usize,
    consumed: Vec<usize>,
    input: Vec<u8>,
    plain: Vec<u8>,
    key_calls: usize,
    ready: bool,
    faults: usize,
    closed: bool,
    refusal: bool,
    fail: Option<&'static str>,
}
impl MockControl {
    fn new(output: Vec<u8>) -> Self {
        Self {
            output,
            written: 0,
            consumed: Vec::new(),
            input: Vec::new(),
            plain: Vec::new(),
            key_calls: 0,
            ready: false,
            faults: 0,
            closed: false,
            refusal: false,
            fail: None,
        }
    }
    fn check(&self, stage: &str) -> Result<(), SocketError> {
        if self.fail == Some(stage) {
            Err(SocketError::Cutover)
        } else if self.closed {
            Err(SocketError::Closed)
        } else {
            Ok(())
        }
    }
}
impl CutoverIo for MockControl {
    fn poll_deadline(&mut self) -> Result<(), SocketError> {
        self.check("deadline")
    }
    fn output(&self) -> Result<&[u8], SocketError> {
        self.check("output")?;
        Ok(&self.output[self.written..])
    }
    fn consume_output(&mut self, n: usize) -> Result<(), SocketError> {
        self.check("consume")?;
        if n > self.output.len() - self.written {
            return Err(SocketError::Count);
        }
        self.consumed.push(n);
        self.written += n;
        if self.refusal && self.written == self.output.len() {
            self.closed = true;
        }
        Ok(())
    }
    fn receive(&mut self, bytes: &[u8]) -> Result<(), SocketError> {
        self.check("receive")?;
        if self.ready {
            self.plain.extend_from_slice(bytes)
        } else {
            self.input.extend_from_slice(bytes)
        }
        Ok(())
    }
    fn process_key(&mut self) -> Result<bool, SocketError> {
        self.check("key")?;
        self.key_calls += 1;
        if self.input.len() >= 4 {
            self.ready = true;
            self.plain.extend_from_slice(&self.input[4..]);
            self.input.clear();
        }
        Ok(self.ready)
    }
    fn plaintext(&self) -> Result<&[u8], SocketError> {
        self.check("plain")?;
        Ok(&self.plain)
    }
    fn transport_fault(&mut self) {
        self.faults += 1;
        self.closed = true;
        self.output.clear();
        self.input.clear();
        self.plain.clear();
    }
}
fn fixture(
    output: Vec<u8>,
    reads: Vec<ReadPlan>,
    writes: Vec<WritePlan>,
) -> (Association<MockIo>, MockControl, Rc<RefCell<Vec<Call>>>) {
    let trace = Rc::new(RefCell::new(Vec::new()));
    (
        Association::new(MockIo {
            trace: trace.clone(),
            reads: reads.into(),
            writes: writes.into(),
            cancel_write: None,
            cancel_read: None,
        }),
        MockControl::new(output),
        trace,
    )
}
fn budget() -> Result<AttemptBudget, SocketError> {
    AttemptBudget::new(Instant::now() + Duration::from_secs(5), Cancellation::new())
        .map_err(|_| SocketError::Budget)
}

#[test]
fn output_first_partial_writes_only_consume_actual_counts() -> Result<(), SocketError> {
    let (mut a, mut c, t) = fixture(
        vec![7; 5000],
        vec![ReadPlan::Data(vec![1, 2])],
        vec![WritePlan::Count(3), WritePlan::Count(2)],
    );
    let b = budget()?;
    let first = a.poll(&mut c, &b, false)?;
    assert_eq!(
        (first.written, first.read, first.cipher_ready),
        (3, 2, false)
    );
    assert_eq!(c.consumed, [3]);
    assert_eq!(c.input, [1, 2]);
    assert_eq!(c.key_calls, 0);
    assert_eq!(
        t.borrow().as_slice(),
        [Call::Write(vec![7; 4096]), Call::Read(4096)]
    );
    let second = a.poll(&mut c, &b, false)?;
    assert_eq!((second.written, second.read), (2, 0));
    assert_eq!(c.consumed, [3, 2]);
    assert_eq!(c.written, 5);
    assert_eq!(t.borrow().len(), 4);
    assert!(a.scratch.iter().all(|v| *v == 0));
    a.close();
    a.close();
    assert_eq!(t.borrow().iter().filter(|v| **v == Call::Close).count(), 1);
    Ok(())
}
#[test]
fn pending_and_interrupted_syscalls_preserve_output_and_key_custody() -> Result<(), SocketError> {
    for kind in [io::ErrorKind::WouldBlock, io::ErrorKind::Interrupted] {
        let (mut a, mut c, t) = fixture(
            vec![8, 9],
            vec![ReadPlan::Error(kind)],
            vec![WritePlan::Error(kind)],
        );
        let step = a.poll(&mut c, &budget()?, false)?;
        assert_eq!((step.written, step.read, step.closed), (0, 0, false));
        assert_eq!(c.output()?, [8, 9]);
        assert!(c.consumed.is_empty());
        assert_eq!(c.key_calls, 0);
        assert_eq!(t.borrow().len(), 2);
        assert_eq!(c.faults, 0);
    }
    Ok(())
}
#[test]
fn fragmented_key_and_coalesced_tail_use_one_retained_pair() -> Result<(), SocketError> {
    let (mut a, mut c, t) = fixture(
        Vec::new(),
        vec![
            ReadPlan::Data(vec![1, 2]),
            ReadPlan::Data(vec![3, 4, 10, 11]),
            ReadPlan::Data(vec![12]),
        ],
        Vec::new(),
    );
    let b = budget()?;
    assert!(!a.poll(&mut c, &b, false)?.cipher_ready);
    assert_eq!(c.key_calls, 1);
    assert!(a.poll(&mut c, &b, false)?.cipher_ready);
    assert_eq!(c.key_calls, 2);
    assert_eq!(c.plain, [10, 11]);
    let before = t.borrow().len();
    assert_eq!(a.poll(&mut c, &b, false)?.read, 0);
    assert_eq!(t.borrow().len(), before);
    assert_eq!(c.key_calls, 2);
    c.plain.clear();
    assert_eq!(a.poll(&mut c, &b, false)?.read, 1);
    assert_eq!(c.plain, [12]);
    assert_eq!(c.key_calls, 2);
    assert!(a.cipher_ready);
    Ok(())
}
#[test]
fn retained_plaintext_blocks_read_but_allows_one_output_write() -> Result<(), SocketError> {
    let (mut a, mut c, t) = fixture(
        vec![1, 2],
        vec![ReadPlan::Data(vec![99])],
        vec![WritePlan::Count(1)],
    );
    c.plain = vec![42];
    let step = a.poll(&mut c, &budget()?, false)?;
    assert_eq!((step.written, step.read), (1, 0));
    assert_eq!(c.plain, [42]);
    assert_eq!(t.borrow().as_slice(), [Call::Write(vec![1, 2])]);
    Ok(())
}
#[test]
fn eof_zero_write_invalid_counts_and_faults_close_socket_and_control() -> Result<(), SocketError> {
    for (read, write, output, expected) in [
        (
            ReadPlan::Count(0),
            WritePlan::Error(io::ErrorKind::WouldBlock),
            Vec::new(),
            SocketError::Transport,
        ),
        (
            ReadPlan::Count(4097),
            WritePlan::Error(io::ErrorKind::WouldBlock),
            Vec::new(),
            SocketError::Count,
        ),
        (
            ReadPlan::Error(io::ErrorKind::ConnectionReset),
            WritePlan::Error(io::ErrorKind::WouldBlock),
            Vec::new(),
            SocketError::Transport,
        ),
        (
            ReadPlan::Error(io::ErrorKind::WouldBlock),
            WritePlan::Count(0),
            vec![1],
            SocketError::Transport,
        ),
        (
            ReadPlan::Error(io::ErrorKind::WouldBlock),
            WritePlan::Count(2),
            vec![1],
            SocketError::Count,
        ),
        (
            ReadPlan::Error(io::ErrorKind::WouldBlock),
            WritePlan::Error(io::ErrorKind::BrokenPipe),
            vec![1],
            SocketError::Transport,
        ),
    ] {
        let (mut a, mut c, t) = fixture(output, vec![read], vec![write]);
        assert_eq!(a.poll(&mut c, &budget()?, false), Err(expected));
        assert!(!a.is_open());
        assert!(c.closed);
        assert_eq!(c.faults, 1);
        assert!(a.scratch.iter().all(|v| *v == 0));
        assert_eq!(t.borrow().iter().filter(|v| **v == Call::Close).count(), 1);
        assert!(c.consumed.is_empty());
    }
    Ok(())
}
#[test]
fn cancellation_before_or_during_syscall_prevents_control_publication() -> Result<(), SocketError> {
    for phase in 0..3 {
        let cancel = Cancellation::new();
        let b = AttemptBudget::new(Instant::now() + Duration::from_secs(5), cancel.clone())
            .map_err(|_| SocketError::Budget)?;
        let (mut a, mut c, t) = fixture(
            vec![1],
            vec![ReadPlan::Data(vec![5])],
            vec![WritePlan::Count(1)],
        );
        match phase {
            0 => cancel.cancel(),
            1 => {
                if let Some(io) = a.io.as_mut() {
                    io.cancel_write = Some(cancel.clone());
                }
            }
            _ => {
                c.output.clear();
                if let Some(io) = a.io.as_mut() {
                    io.cancel_read = Some(cancel.clone());
                }
            }
        }
        assert_eq!(a.poll(&mut c, &b, false), Err(SocketError::Budget));
        assert!(!a.is_open());
        assert!(c.consumed.is_empty());
        assert!(c.input.is_empty());
        assert_eq!(c.faults, 1);
        assert!(a.scratch.iter().all(|v| *v == 0));
        if phase == 0 {
            assert_eq!(t.borrow().as_slice(), [Call::Close]);
        }
    }
    Ok(())
}
#[test]
fn cutover_failures_close_both_without_later_syscalls() -> Result<(), SocketError> {
    for stage in ["deadline", "output", "consume", "plain", "receive", "key"] {
        let (mut a, mut c, t) = fixture(
            if matches!(stage, "consume") {
                vec![1]
            } else {
                Vec::new()
            },
            vec![ReadPlan::Data(vec![1, 2, 3, 4])],
            vec![WritePlan::Count(1)],
        );
        c.fail = Some(stage);
        assert_eq!(a.poll(&mut c, &budget()?, false), Err(SocketError::Cutover));
        assert!(!a.is_open());
        assert_eq!(c.faults, 1);
        assert_eq!(t.borrow().iter().filter(|v| **v == Call::Close).count(), 1);
        assert!(a.scratch.iter().all(|v| *v == 0));
    }
    Ok(())
}
#[test]
fn refusal_only_writes_and_closes_after_actual_final_drain() -> Result<(), SocketError> {
    let (mut a, mut c, t) = fixture(
        vec![6, 7, 8],
        vec![ReadPlan::Data(vec![99])],
        vec![
            WritePlan::Count(1),
            WritePlan::Error(io::ErrorKind::Interrupted),
            WritePlan::Count(2),
        ],
    );
    c.refusal = true;
    let b = budget()?;
    let first = a.poll(&mut c, &b, true)?;
    assert_eq!((first.written, first.read, first.closed), (1, 0, false));
    assert_eq!(a.poll(&mut c, &b, true)?.written, 0);
    assert_eq!(c.consumed, [1]);
    let last = a.poll(&mut c, &b, true)?;
    assert_eq!((last.written, last.read, last.closed), (2, 0, true));
    assert!(!a.is_open());
    assert_eq!(c.consumed, [1, 2]);
    assert_eq!(c.key_calls, 0);
    assert_eq!(c.faults, 0);
    assert_eq!(
        t.borrow().as_slice(),
        [
            Call::Write(vec![6, 7, 8]),
            Call::Write(vec![7, 8]),
            Call::Write(vec![7, 8]),
            Call::Close
        ]
    );
    Ok(())
}

#[test]
fn prelude_reads_only_this_transport_and_keeps_opaque_tail() -> Result<(), SocketError> {
    use ironleaf_java::login::{self, LoginLimits, ServerboundLogin};
    use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};
    let limits = FrameLimits {
        maximum_body_bytes: 1024,
        maximum_length_prefix_bytes: 3,
    };
    let mut payload = vec![0x89, 6, 9];
    payload.extend_from_slice(b"localhost");
    payload.extend([0x63, 0xe7, 2]);
    let mut bytes = encode_uncompressed(0, &payload, limits).map_err(|_| SocketError::Cutover)?;
    let hello = login::encode_serverbound(
        &ServerboundLogin::Hello {
            name: "Fixture77",
            profile_id: [0x42; 16],
        },
        LoginLimits {
            maximum_payload_bytes: 127,
            maximum_array_bytes: 0,
            maximum_rest_bytes: 0,
        },
    )
    .map_err(|_| SocketError::Cutover)?;
    bytes.extend(encode_uncompressed(0, &hello, limits).map_err(|_| SocketError::Cutover)?);
    bytes.extend([9, 1, 0xff, 0x81, 0]);
    let (mut owner, _, trace) = fixture(vec![], vec![ReadPlan::Data(bytes)], vec![]);
    let mut prelude = crate::intro::Prelude::new();
    let budget = budget()?;
    assert_eq!(
        owner.read_prelude(&mut prelude, &budget)?,
        crate::intro::HelloStep::Parsed
    );
    assert_eq!(
        owner.read_prelude(&mut prelude, &budget)?,
        crate::intro::HelloStep::Parsed
    );
    assert_eq!(trace.borrow().as_slice(), [Call::Read(4096)]);
    let ready = prelude.take_ready().map_err(|_| SocketError::Cutover)?;
    assert_eq!(ready.name(), "Fixture77");
    assert_eq!(ready.tail(), [9, 1, 0xff, 0x81, 0]);
    assert!(owner.scratch.iter().all(|byte| *byte == 0));
    owner.close();
    Ok(())
}

#[test]
fn private_cipher_syscalls_report_only_validated_counts_and_close_on_fault()
-> Result<(), SocketError> {
    let (mut owner, _, trace) = fixture(
        vec![],
        vec![
            ReadPlan::Error(io::ErrorKind::Interrupted),
            ReadPlan::Data(vec![7, 8]),
        ],
        vec![
            WritePlan::Error(io::ErrorKind::WouldBlock),
            WritePlan::Count(2),
            WritePlan::Count(4),
        ],
    );
    let budget = budget()?;
    let mut input = [0; 4];
    assert_eq!(owner.write_cipher(&[1, 2, 3], &budget)?, None);
    assert_eq!(owner.write_cipher(&[1, 2, 3], &budget)?, Some(2));
    assert_eq!(owner.read_cipher(&mut input, &budget)?, None);
    assert_eq!(owner.read_cipher(&mut input, &budget)?, Some(2));
    assert_eq!(&input[..2], &[7, 8]);
    assert_eq!(owner.write_cipher(&[3], &budget), Err(SocketError::Count));
    assert!(!owner.is_open());
    assert_eq!(trace.borrow().last(), Some(&Call::Close));
    let (mut over, _, _) = fixture(vec![], vec![ReadPlan::Count(5)], vec![]);
    assert_eq!(
        over.read_cipher(&mut input, &budget),
        Err(SocketError::Count)
    );
    assert!(input.iter().all(|b| *b == 0));
    assert!(!over.is_open());
    let (mut eof, _, _) = fixture(vec![], vec![ReadPlan::Count(0)], vec![]);
    input.fill(9);
    assert_eq!(eof.read_cipher(&mut input, &budget), Err(SocketError::Eof));
    assert!(input.iter().all(|b| *b == 0));
    assert!(!eof.is_open());
    let (mut zero, _, _) = fixture(vec![], vec![], vec![WritePlan::Count(0)]);
    assert_eq!(zero.write_cipher(&[1], &budget), Err(SocketError::Count));
    assert!(!zero.is_open());
    Ok(())
}
