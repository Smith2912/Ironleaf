//! Inactive bounded queue experiment. This is not a connection or gameplay authority.
//! An owned local writer can drain frames; no authentication, encryption or peer delivery is proven.
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_RECIPIENTS: usize = 2;
const MAX_FRAME: usize = 4096;
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);
fn allocate_owner(counter: &AtomicU64) -> Result<u64, FanoutError> {
    let mut current = counter.load(Ordering::Relaxed);
    loop {
        let next = current.checked_add(1).ok_or(FanoutError::Exhausted)?;
        match counter.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Ok(current),
            Err(actual) => current = actual,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FanoutError {
    Exhausted,
    Full,
    Invalid,
    Busy,
}

// Process-local capability: copies remain bound to this owner and generation;
// fields are private and no serialization is provided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipient {
    owner: u64,
    slot: usize,
    generation: u64,
}

struct Slot {
    enrolled: bool,
    generation: u64,
    bytes: [u8; MAX_FRAME],
    len: usize,
    offset: usize,
}
impl Slot {
    fn new() -> Self {
        Self {
            enrolled: false,
            generation: 0,
            bytes: [0; MAX_FRAME],
            len: 0,
            offset: 0,
        }
    }
}

pub struct Fanout {
    owner: u64,
    slots: [Slot; MAX_RECIPIENTS],
    sequence: u64,
    frozen: bool,
}
pub struct Frame<'a> {
    pub recipient: Recipient,
    pub bytes: &'a [u8],
}
/// A guard exclusively borrows its queue until committed or dropped.
///
/// ```compile_fail
/// use ironleaf_java::shared_fanout::{Fanout, Frame};
/// # fn example() -> Result<(), Box<dyn std::error::Error>> {
/// # let Ok(mut queue) = Fanout::new() else { return Ok(()); };
/// # let Ok(recipient) = queue.enroll() else { return Ok(()); };
/// let frames = [Frame { recipient, bytes: &[1] }];
/// # let Ok(prepared) = queue.prepare_all(&frames) else { return Ok(()); };
/// let _ = queue.enroll();
/// prepared.commit();
/// # Ok(())
/// # }
/// ```
pub struct Prepared<'a> {
    queue: &'a mut Fanout,
    frames: [Option<&'a [u8]>; MAX_RECIPIENTS],
    next: u64,
}

impl Fanout {
    pub fn new() -> Result<Self, FanoutError> {
        let owner = allocate_owner(&NEXT_OWNER)?;
        Ok(Self {
            owner,
            slots: [Slot::new(), Slot::new()],
            sequence: 0,
            frozen: false,
        })
    }
    pub fn enroll(&mut self) -> Result<Recipient, FanoutError> {
        if self.frozen || self.slots.iter().any(|s| s.len != 0) {
            return Err(FanoutError::Busy);
        }
        let (slot, entry) = self
            .slots
            .iter_mut()
            .enumerate()
            .find(|(_, s)| !s.enrolled)
            .ok_or(FanoutError::Full)?;
        entry.generation = entry
            .generation
            .checked_add(1)
            .ok_or(FanoutError::Exhausted)?;
        entry.enrolled = true;
        Ok(Recipient {
            owner: self.owner,
            slot,
            generation: entry.generation,
        })
    }
    pub fn prepare_all<'a>(
        &'a mut self,
        input: &'a [Frame<'a>],
    ) -> Result<Prepared<'a>, FanoutError> {
        if self.frozen || self.slots.iter().any(|s| s.len != 0) {
            return Err(FanoutError::Busy);
        }
        let enrolled = self.slots.iter().filter(|s| s.enrolled).count();
        if enrolled == 0 || input.len() != enrolled {
            return Err(FanoutError::Invalid);
        }
        let mut frames = [None; MAX_RECIPIENTS];
        for frame in input {
            let h = frame.recipient;
            let s = self.slots.get(h.slot).ok_or(FanoutError::Invalid)?;
            if h.owner != self.owner
                || !s.enrolled
                || h.generation != s.generation
                || frames[h.slot].is_some()
                || frame.bytes.is_empty()
                || frame.bytes.len() > MAX_FRAME
            {
                return Err(FanoutError::Invalid);
            }
            frames[h.slot] = Some(frame.bytes);
        }
        let next = self.sequence.checked_add(1).ok_or(FanoutError::Exhausted)?;
        Ok(Prepared {
            queue: self,
            frames,
            next,
        })
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
}

impl Prepared<'_> {
    pub fn commit(self) {
        for (slot, frame) in self.queue.slots.iter_mut().zip(self.frames) {
            if let Some(bytes) = frame {
                slot.bytes[..bytes.len()].copy_from_slice(bytes);
                slot.len = bytes.len();
                slot.offset = 0;
            }
        }
        self.queue.sequence = self.next;
    }
}

/// Privately retains writers and frames. Writers may buffer/share; acceptance is
/// not flush, socket delivery, or peer receipt. Panic unwinding retains a frozen
/// queue if caught, but abort and dishonest writers are outside this contract.
pub struct OwnedFanout<W: std::io::Write> {
    queue: Fanout,
    writers: [Option<W>; MAX_RECIPIENTS],
}
#[derive(Debug, PartialEq, Eq)]
pub enum Drain {
    Pending,
    Progress(usize),
    Complete(usize),
    Frozen,
    Invalid,
}
impl<W: std::io::Write> OwnedFanout<W> {
    pub fn new() -> Result<Self, FanoutError> {
        Ok(Self {
            queue: Fanout::new()?,
            writers: std::array::from_fn(|_| None),
        })
    }
    /// On refusal the exact incoming writer remains with the caller.
    pub fn enroll(&mut self, writer: W) -> Result<Recipient, (FanoutError, W)> {
        match self.queue.enroll() {
            Ok(recipient) => {
                self.writers[recipient.slot] = Some(writer);
                Ok(recipient)
            }
            Err(error) => Err((error, writer)),
        }
    }
    pub fn prepare_all<'a>(
        &'a mut self,
        frames: &'a [Frame<'a>],
    ) -> Result<Prepared<'a>, FanoutError> {
        self.queue.prepare_all(frames)
    }
    pub fn drain(&mut self, recipient: Recipient) -> Drain {
        if self.queue.frozen {
            return Drain::Frozen;
        }
        let Some(slot) = self.queue.slots.get_mut(recipient.slot) else {
            return Drain::Invalid;
        };
        if recipient.owner != self.queue.owner
            || !slot.enrolled
            || recipient.generation != slot.generation
            || slot.len == 0
            || slot.offset == slot.len
        {
            return Drain::Invalid;
        }
        let Some(writer) = self.writers[recipient.slot].as_mut() else {
            self.queue.frozen = true;
            return Drain::Frozen;
        };
        let remaining = slot.len - slot.offset;
        // A panic leaves delivery uncertain even if an outer caller catches it.
        self.queue.frozen = true;
        match writer.write(&slot.bytes[slot.offset..slot.len]) {
            Ok(n) if n > 0 && n <= remaining => {
                self.queue.frozen = false;
                slot.offset += n;
                if slot.offset == slot.len {
                    // Retain completed frames until every member is locally accepted.
                    if self
                        .queue
                        .slots
                        .iter()
                        .all(|s| s.len == 0 || s.offset == s.len)
                    {
                        for completed in &mut self.queue.slots {
                            completed.len = 0;
                            completed.offset = 0;
                        }
                    }
                    Drain::Complete(n)
                } else {
                    Drain::Progress(n)
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) =>
            {
                self.queue.frozen = false;
                Drain::Pending
            }
            _ => {
                self.queue.frozen = true;
                Drain::Frozen
            }
        }
    }
}

// Test-only accounting is not a transport adapter and cannot establish delivery.
#[cfg(test)]
impl Fanout {
    fn synthetic_unknown(&mut self) {
        self.frozen = true;
    }
    fn synthetic_write(&mut self, slot: usize, n: usize) {
        if self.frozen {
            return;
        }
        let s = &mut self.slots[slot];
        let remaining = s.len - s.offset;
        if n == 0 || n > remaining {
            self.frozen = true;
            return;
        }
        s.offset += n;
        if n < remaining {
            self.frozen = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, io, rc::Rc};
    #[derive(Debug)]
    enum Step {
        Count(usize),
        Pending,
        Interrupted,
        Fail,
        Unwind,
    }
    #[derive(Debug)]
    struct Writer {
        steps: VecDeque<Step>,
        observed: Rc<RefCell<Vec<u8>>>,
    }
    impl io::Write for Writer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            match self.steps.pop_front().unwrap_or(Step::Count(bytes.len())) {
                Step::Count(n) => {
                    if n <= bytes.len() {
                        self.observed.borrow_mut().extend_from_slice(&bytes[..n]);
                    }
                    Ok(n)
                }
                Step::Pending => Err(io::ErrorKind::WouldBlock.into()),
                Step::Interrupted => Err(io::ErrorKind::Interrupted.into()),
                Step::Fail => Err(io::ErrorKind::BrokenPipe.into()),
                Step::Unwind => std::panic::resume_unwind(Box::new("synthetic writer panic")),
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn writer(steps: Vec<Step>) -> (Writer, Rc<RefCell<Vec<u8>>>) {
        let observed = Rc::new(RefCell::new(Vec::new()));
        (
            Writer {
                steps: steps.into(),
                observed: observed.clone(),
            },
            observed,
        )
    }
    #[test]
    fn owned_partial_pending_full_and_two_recipient_reuse() -> Result<(), String> {
        let mut q = OwnedFanout::new().map_err(|e| format!("{e:?}"))?;
        let (wa, a_bytes) = writer(vec![
            Step::Count(1),
            Step::Pending,
            Step::Interrupted,
            Step::Count(2),
        ]);
        let (wb, b_bytes) = writer(vec![Step::Count(3)]);
        let a = q.enroll(wa).map_err(|(e, _)| format!("{e:?}"))?;
        let b = q.enroll(wb).map_err(|(e, _)| format!("{e:?}"))?;
        let bytes = [3, 4, 5];
        let frames = [
            Frame {
                recipient: a,
                bytes: &bytes,
            },
            Frame {
                recipient: b,
                bytes: &bytes,
            },
        ];
        q.prepare_all(&frames)
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(q.drain(a), Drain::Progress(1));
        assert_eq!(q.queue.slots[a.slot].offset, 1);
        assert_eq!(q.drain(a), Drain::Pending);
        assert_eq!(&q.queue.slots[a.slot].bytes[..3], &bytes);
        assert_eq!(q.drain(a), Drain::Pending);
        assert_eq!(q.drain(b), Drain::Complete(3));
        assert!(matches!(q.prepare_all(&frames), Err(FanoutError::Busy)));
        assert_eq!(q.queue.slots[b.slot].len, 3);
        assert_eq!(q.queue.slots[b.slot].offset, 3);
        assert_eq!(q.drain(a), Drain::Complete(2));
        assert_eq!(&*a_bytes.borrow(), &bytes);
        assert_eq!(&*b_bytes.borrow(), &bytes);
        q.prepare_all(&frames)
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(q.queue.sequence(), 2);
        Ok(())
    }
    #[test]
    fn unwinding_writer_leaves_frozen_batch() -> Result<(), String> {
        let mut q = OwnedFanout::new().map_err(|e| format!("{e:?}"))?;
        let (w, _) = writer(vec![Step::Unwind]);
        let a = q.enroll(w).map_err(|(e, _)| format!("{e:?}"))?;
        let bytes = [9];
        let frames = [Frame {
            recipient: a,
            bytes: &bytes,
        }];
        q.prepare_all(&frames)
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| q.drain(a))).is_err());
        assert_eq!(q.drain(a), Drain::Frozen);
        assert_eq!(q.queue.slots[a.slot].offset, 0);
        assert_eq!(&q.queue.slots[a.slot].bytes[..1], &bytes);
        Ok(())
    }
    #[test]
    fn owned_failures_freeze_with_original_frame_and_offset() -> Result<(), String> {
        for failure in [Step::Count(0), Step::Count(99), Step::Fail] {
            let mut q = OwnedFanout::new().map_err(|e| format!("{e:?}"))?;
            let (w, _) = writer(vec![Step::Count(1), failure]);
            let a = q.enroll(w).map_err(|(e, _)| format!("{e:?}"))?;
            let bytes = [7, 8, 9];
            let frames = [Frame {
                recipient: a,
                bytes: &bytes,
            }];
            q.prepare_all(&frames)
                .map_err(|e| format!("{e:?}"))?
                .commit();
            assert_eq!(q.drain(a), Drain::Progress(1));
            assert_eq!(
                q.drain(Recipient {
                    generation: a.generation + 1,
                    ..a
                }),
                Drain::Invalid
            );
            assert_eq!(q.drain(a), Drain::Frozen);
            assert_eq!(q.queue.slots[a.slot].offset, 1);
            assert_eq!(&q.queue.slots[a.slot].bytes[..3], &bytes);
            assert_eq!(q.drain(a), Drain::Frozen);
            assert!(matches!(q.prepare_all(&frames), Err(FanoutError::Busy)));
        }
        Ok(())
    }
    #[test]
    fn completed_recipient_is_retained_when_peer_fails() -> Result<(), String> {
        let mut q = OwnedFanout::new().map_err(|e| format!("{e:?}"))?;
        let (wa, _) = writer(vec![Step::Count(2)]);
        let (wb, _) = writer(vec![Step::Fail]);
        let a = q.enroll(wa).map_err(|(e, _)| format!("{e:?}"))?;
        let b = q.enroll(wb).map_err(|(e, _)| format!("{e:?}"))?;
        let bytes = [1, 2];
        let frames = [
            Frame {
                recipient: a,
                bytes: &bytes,
            },
            Frame {
                recipient: b,
                bytes: &bytes,
            },
        ];
        q.prepare_all(&frames)
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(q.drain(a), Drain::Complete(2));
        assert_eq!(q.drain(b), Drain::Frozen);
        assert_eq!(
            (q.queue.slots[a.slot].len, q.queue.slots[a.slot].offset),
            (2, 2)
        );
        assert_eq!(
            (q.queue.slots[b.slot].len, q.queue.slots[b.slot].offset),
            (2, 0)
        );
        assert_eq!(&q.queue.slots[a.slot].bytes[..2], &bytes);
        assert_eq!(&q.queue.slots[b.slot].bytes[..2], &bytes);
        Ok(())
    }
    #[test]
    fn reservation_refuses_incomplete_empty_and_preserves_dropped_input() -> Result<(), String> {
        let mut q = Fanout::new().map_err(|e| format!("{e:?}"))?;
        assert!(matches!(q.prepare_all(&[]), Err(FanoutError::Invalid)));
        let a = q.enroll().map_err(|e| format!("{e:?}"))?;
        let b = q.enroll().map_err(|e| format!("{e:?}"))?;
        let bytes = [1, 2];
        assert!(matches!(
            q.prepare_all(&[Frame {
                recipient: a,
                bytes: &bytes
            }]),
            Err(FanoutError::Invalid)
        ));
        assert!(matches!(
            q.prepare_all(&[
                Frame {
                    recipient: a,
                    bytes: &bytes
                },
                Frame {
                    recipient: b,
                    bytes: &[]
                }
            ]),
            Err(FanoutError::Invalid)
        ));
        let frames = [
            Frame {
                recipient: a,
                bytes: &bytes,
            },
            Frame {
                recipient: b,
                bytes: &bytes,
            },
        ];
        {
            let _prepared = q.prepare_all(&frames).map_err(|e| format!("{e:?}"))?;
        }
        assert_eq!(bytes, [1, 2]);
        assert_eq!(q.sequence(), 0);
        q.prepare_all(&frames)
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(q.sequence(), 1);
        assert_eq!(&q.slots[0].bytes[..2], &bytes);
        assert_eq!(&q.slots[1].bytes[..2], &bytes);
        assert_eq!(q.slots[0].offset, 0);
        assert_eq!(q.slots[1].offset, 0);
        assert!(matches!(q.prepare_all(&frames), Err(FanoutError::Busy)));
        q.synthetic_write(0, 1);
        assert!(q.frozen);
        assert_eq!(q.slots[0].offset, 1);
        q.synthetic_write(0, 1);
        assert_eq!(q.slots[0].offset, 1);
        Ok(())
    }
    #[test]
    fn stale_foreign_duplicate_and_exhaustion_refuse() -> Result<(), String> {
        let exhausted = AtomicU64::new(u64::MAX);
        assert_eq!(allocate_owner(&exhausted), Err(FanoutError::Exhausted));
        assert_eq!(allocate_owner(&exhausted), Err(FanoutError::Exhausted));
        let mut q = Fanout::new().map_err(|e| format!("{e:?}"))?;
        let a = q.enroll().map_err(|e| format!("{e:?}"))?;
        let b = q.enroll().map_err(|e| format!("{e:?}"))?;
        let mut other = Fanout::new().map_err(|e| format!("{e:?}"))?;
        let foreign = other.enroll().map_err(|e| format!("{e:?}"))?;
        let x = [1];
        for h in [
            foreign,
            Recipient {
                generation: a.generation + 1,
                ..a
            },
        ] {
            assert!(matches!(
                q.prepare_all(&[
                    Frame {
                        recipient: h,
                        bytes: &x
                    },
                    Frame {
                        recipient: b,
                        bytes: &x
                    }
                ]),
                Err(FanoutError::Invalid)
            ));
        }
        assert!(matches!(
            q.prepare_all(&[
                Frame {
                    recipient: a,
                    bytes: &x
                },
                Frame {
                    recipient: a,
                    bytes: &x
                }
            ]),
            Err(FanoutError::Invalid)
        ));
        let oversized = [0; MAX_FRAME + 1];
        assert!(matches!(
            q.prepare_all(&[
                Frame {
                    recipient: a,
                    bytes: &oversized
                },
                Frame {
                    recipient: b,
                    bytes: &x
                }
            ]),
            Err(FanoutError::Invalid)
        ));
        q.sequence = u64::MAX;
        assert!(matches!(
            q.prepare_all(&[
                Frame {
                    recipient: a,
                    bytes: &x
                },
                Frame {
                    recipient: b,
                    bytes: &x
                }
            ]),
            Err(FanoutError::Exhausted)
        ));
        let mut q2 = Fanout::new().map_err(|e| format!("{e:?}"))?;
        q2.slots[0].generation = u64::MAX;
        assert!(matches!(q2.enroll(), Err(FanoutError::Exhausted)));
        Ok(())
    }
    #[test]
    fn zero_write_freezes_and_retains_frame() -> Result<(), String> {
        let mut q = Fanout::new().map_err(|e| format!("{e:?}"))?;
        let a = q.enroll().map_err(|e| format!("{e:?}"))?;
        let x = [7];
        q.prepare_all(&[Frame {
            recipient: a,
            bytes: &x,
        }])
        .map_err(|e| format!("{e:?}"))?
        .commit();
        q.synthetic_write(0, 0);
        assert!(q.frozen);
        assert_eq!(q.slots[0].offset, 0);
        assert_eq!(q.slots[0].bytes[0], 7);
        Ok(())
    }
    #[test]
    fn full_invalid_and_unknown_accounting_preserves_custody() -> Result<(), String> {
        let mut q = Fanout::new().map_err(|e| format!("{e:?}"))?;
        let a = q.enroll().map_err(|e| format!("{e:?}"))?;
        let b = q.enroll().map_err(|e| format!("{e:?}"))?;
        let x = [3, 4];
        let y = [8, 9, 10];
        let frames = [
            Frame {
                recipient: a,
                bytes: &x,
            },
            Frame {
                recipient: b,
                bytes: &y,
            },
        ];
        q.prepare_all(&frames)
            .map_err(|e| format!("{e:?}"))?
            .commit();
        q.synthetic_write(0, 2);
        assert!(!q.frozen);
        assert_eq!(q.slots[0].offset, 2);
        assert_eq!(q.slots[1].offset, 0);
        assert_eq!(&q.slots[0].bytes[..2], &x);
        assert_eq!(&q.slots[1].bytes[..3], &y);
        q.synthetic_write(1, 4);
        assert!(q.frozen);
        assert_eq!(q.slots[1].offset, 0);
        q.synthetic_write(1, 3);
        assert_eq!(q.slots[1].offset, 0);
        let mut other = Fanout::new().map_err(|e| format!("{e:?}"))?;
        let c = other.enroll().map_err(|e| format!("{e:?}"))?;
        other
            .prepare_all(&[Frame {
                recipient: c,
                bytes: &x,
            }])
            .map_err(|e| format!("{e:?}"))?
            .commit();
        other.synthetic_unknown();
        other.synthetic_write(0, 2);
        assert!(other.frozen);
        assert_eq!(other.slots[0].offset, 0);
        assert_eq!(&other.slots[0].bytes[..2], &x);
        Ok(())
    }
    #[test]
    fn concurrent_nonce_allocator_never_duplicates() -> Result<(), String> {
        let counter = std::sync::Arc::new(AtomicU64::new(1));
        let mut threads = Vec::new();
        for _ in 0..8 {
            let shared = counter.clone();
            threads.push(std::thread::spawn(move || allocate_owner(&shared)));
        }
        let mut issued = Vec::new();
        for thread in threads {
            issued.push(
                thread
                    .join()
                    .map_err(|_| "thread panic")?
                    .map_err(|e| format!("{e:?}"))?,
            );
        }
        issued.sort_unstable();
        issued.dedup();
        assert_eq!(issued.len(), 8);
        Ok(())
    }
}
