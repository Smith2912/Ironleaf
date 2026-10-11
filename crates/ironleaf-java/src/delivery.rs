//! Original owned frame custody; acknowledgements are caller reports, not delivery proof.
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
};
use std::sync::atomic::{AtomicU64, Ordering};
pub const MAXIMUM_FRAMES: usize = 16;
pub const MAXIMUM_RETAINED_BYTES: usize = 65536;
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);
#[derive(Debug, Clone, Copy)]
pub struct DeliveryLimits {
    pub maximum_frames: usize,
    pub maximum_retained_bytes: usize,
    pub frame: FrameLimits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryError {
    InvalidLimits,
    AllocationCapacity,
    OwnerExhausted,
    SequenceExhausted,
    Closed,
    CorrelationClaimed,
    FrameLimit,
    RetainedLimit,
    CapacityOverflow,
    Malformed(WireError),
    IncompleteFrame,
    TrailingFrame,
    ForeignToken,
    StaleToken,
    NotFront,
    OverAcknowledgement,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DeliveryToken {
    owner: u64,
    sequence: u64,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ConnectionGeneration {
    owner: u64,
}
impl core::fmt::Debug for ConnectionGeneration {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ConnectionGeneration")
            .finish_non_exhaustive()
    }
}
impl DeliveryToken {
    pub fn belongs_to(self, generation: ConnectionGeneration) -> bool {
        self.owner == generation.owner
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryProgress {
    Queued { total_bytes: usize },
    PartiallyWritten { written: usize, total_bytes: usize },
}
impl core::fmt::Debug for DeliveryToken {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DeliveryToken").finish_non_exhaustive()
    }
}
pub struct DeliveryAdmissionError {
    pub frame: Vec<u8>,
    pub error: DeliveryError,
}
#[derive(Clone, Copy)]
pub struct DeliveryFront<'a> {
    pub token: DeliveryToken,
    pub remaining: &'a [u8],
    pub offset: usize,
    pub total_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryReceipt {
    pub token: DeliveryToken,
    pub total_bytes: usize,
    pub released_capacity: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscardReceipt {
    pub frames: usize,
    pub original_bytes: usize,
    pub remaining_bytes: usize,
    pub released_capacity: usize,
}
#[derive(Debug)]
struct Row {
    token: DeliveryToken,
    frame: Vec<u8>,
    offset: usize,
}
pub struct DeliveryOwner {
    owner: u64,
    next_sequence: Option<u64>,
    limits: DeliveryLimits,
    rows: Vec<Option<Row>>,
    head: usize,
    length: usize,
    retained: usize,
    closed: bool,
    correlation_claimed: bool,
}
impl core::fmt::Debug for DeliveryOwner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DeliveryOwner")
            .field("length", &self.length)
            .field("retained", &self.retained)
            .field("closed", &self.closed)
            .finish_non_exhaustive()
    }
}
impl core::fmt::Debug for DeliveryAdmissionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DeliveryAdmissionError")
            .field("error", &self.error)
            .field("length", &self.frame.len())
            .field("capacity", &self.frame.capacity())
            .finish_non_exhaustive()
    }
}
impl core::fmt::Debug for DeliveryFront<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DeliveryFront")
            .field("token", &self.token)
            .field("offset", &self.offset)
            .field("total_bytes", &self.total_bytes)
            .finish_non_exhaustive()
    }
}
impl DeliveryOwner {
    /// One original correlation history per generation. Dropping its owner
    /// cannot reopen this claim or permit signed-ID highwater reset.
    pub(crate) fn claim_correlation(&mut self) -> Result<ConnectionGeneration, DeliveryError> {
        if self.closed {
            return Err(DeliveryError::Closed);
        }
        if self.correlation_claimed {
            return Err(DeliveryError::CorrelationClaimed);
        }
        self.correlation_claimed = true;
        Ok(self.generation())
    }
    pub fn generation(&self) -> ConnectionGeneration {
        ConnectionGeneration { owner: self.owner }
    }
    /// Local retained-row state only. Removed tokens never imply delivery.
    pub fn progress(&self, token: DeliveryToken) -> Result<DeliveryProgress, DeliveryError> {
        if !token.belongs_to(self.generation()) {
            return Err(DeliveryError::ForeignToken);
        }
        let row = self
            .rows
            .iter()
            .filter_map(Option::as_ref)
            .find(|row| row.token == token)
            .ok_or(DeliveryError::StaleToken)?;
        if row.offset == 0 {
            Ok(DeliveryProgress::Queued {
                total_bytes: row.frame.len(),
            })
        } else {
            Ok(DeliveryProgress::PartiallyWritten {
                written: row.offset,
                total_bytes: row.frame.len(),
            })
        }
    }
    pub fn new(limits: DeliveryLimits) -> Result<Self, DeliveryError> {
        if !(1..=MAXIMUM_FRAMES).contains(&limits.maximum_frames)
            || !(1..=MAXIMUM_RETAINED_BYTES).contains(&limits.maximum_retained_bytes)
            || limits.frame.maximum_body_bytes == 0
            || limits.frame.maximum_body_bytes > limits.maximum_retained_bytes
            || !(1..=5).contains(&limits.frame.maximum_length_prefix_bytes)
        {
            return Err(DeliveryError::InvalidLimits);
        }
        #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
        let owner = NEXT_OWNER
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| DeliveryError::OwnerExhausted)?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(limits.maximum_frames)
            .map_err(|_| DeliveryError::AllocationCapacity)?;
        rows.resize_with(limits.maximum_frames, || None);
        Ok(Self {
            owner,
            next_sequence: Some(1),
            limits,
            rows,
            head: 0,
            length: 0,
            retained: 0,
            closed: false,
            correlation_claimed: false,
        })
    }
    pub fn limits(&self) -> DeliveryLimits {
        self.limits
    }
    pub fn len(&self) -> usize {
        self.length
    }
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub fn retained_bytes(&self) -> usize {
        self.retained
    }
    fn preflight(
        &self,
        frame: &[u8],
        capacity: usize,
    ) -> Result<(DeliveryToken, usize), DeliveryError> {
        if self.closed {
            return Err(DeliveryError::Closed);
        }
        if self.length == self.rows.len() {
            return Err(DeliveryError::FrameLimit);
        }
        let retained = self
            .retained
            .checked_add(capacity)
            .ok_or(DeliveryError::CapacityOverflow)?;
        if retained > self.limits.maximum_retained_bytes {
            return Err(DeliveryError::RetainedLimit);
        }
        let maximum = self
            .limits
            .frame
            .maximum_body_bytes
            .checked_add(self.limits.frame.maximum_length_prefix_bytes)
            .ok_or(DeliveryError::CapacityOverflow)?;
        if frame.len() > maximum {
            return Err(DeliveryError::FrameLimit);
        }
        let packet = decode_uncompressed(frame, self.limits.frame)
            .map_err(DeliveryError::Malformed)?
            .ok_or(DeliveryError::IncompleteFrame)?;
        if packet.consumed != frame.len() {
            return Err(DeliveryError::TrailingFrame);
        }
        let sequence = self.next_sequence.ok_or(DeliveryError::SequenceExhausted)?;
        Ok((
            DeliveryToken {
                owner: self.owner,
                sequence,
            },
            retained,
        ))
    }
    /// Takes an existing allocation; every refusal returns its original ownership.
    pub fn push(&mut self, frame: Vec<u8>) -> Result<DeliveryToken, DeliveryAdmissionError> {
        let (token, retained) = match self.preflight(&frame, frame.capacity()) {
            Ok(v) => v,
            Err(error) => return Err(DeliveryAdmissionError { frame, error }),
        };
        let index = (self.head + self.length) % self.rows.len();
        self.rows[index] = Some(Row {
            token,
            frame,
            offset: 0,
        });
        self.next_sequence = token.sequence.checked_add(1);
        self.retained = retained;
        self.length += 1;
        Ok(token)
    }
    pub fn front(&self) -> Option<DeliveryFront<'_>> {
        if self.length == 0 {
            return None;
        }
        self.rows[self.head].as_ref().map(|r| DeliveryFront {
            token: r.token,
            remaining: &r.frame[r.offset..],
            offset: r.offset,
            total_bytes: r.frame.len(),
        })
    }
    /// Only whole-front completion releases retained Vec capacity. Zero is a no-op.
    pub fn acknowledge(
        &mut self,
        token: DeliveryToken,
        n: usize,
    ) -> Result<Option<DeliveryReceipt>, DeliveryError> {
        if token.owner != self.owner {
            return Err(DeliveryError::ForeignToken);
        }
        let index = self
            .rows
            .iter()
            .position(|r| r.as_ref().is_some_and(|r| r.token == token))
            .ok_or(DeliveryError::StaleToken)?;
        if index != self.head {
            return Err(DeliveryError::NotFront);
        }
        let row = self.rows[index].as_ref().ok_or(DeliveryError::StaleToken)?;
        let remaining = row.frame.len() - row.offset;
        if n > remaining {
            return Err(DeliveryError::OverAcknowledgement);
        }
        if n == 0 {
            return Ok(None);
        }
        if n < remaining {
            let row = self.rows[index].as_mut().ok_or(DeliveryError::StaleToken)?;
            row.offset += n;
            return Ok(None);
        }
        let receipt = DeliveryReceipt {
            token,
            total_bytes: row.frame.len(),
            released_capacity: row.frame.capacity(),
        };
        let retained = self
            .retained
            .checked_sub(receipt.released_capacity)
            .ok_or(DeliveryError::CapacityOverflow)?;
        let removed = self.rows[index].take().ok_or(DeliveryError::StaleToken)?;
        self.head = (self.head + 1) % self.rows.len();
        self.length -= 1;
        self.retained = retained;
        drop(removed);
        Ok(Some(receipt))
    }
    fn discard(&mut self) -> DiscardReceipt {
        let mut receipt = DiscardReceipt {
            frames: self.length,
            original_bytes: 0,
            remaining_bytes: 0,
            released_capacity: self.retained,
        };
        for row in &mut self.rows {
            if let Some(row) = row.take() {
                receipt.original_bytes += row.frame.len();
                receipt.remaining_bytes += row.frame.len() - row.offset;
            }
        }
        self.head = 0;
        self.length = 0;
        self.retained = 0;
        self.closed = true;
        receipt
    }
    pub fn cancel(&mut self) -> DiscardReceipt {
        self.discard()
    }
    pub fn abort(&mut self) -> DiscardReceipt {
        self.discard()
    }
}
