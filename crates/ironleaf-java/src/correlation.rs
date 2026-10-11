//! Original caller-clock correlation, not identity or position authority.
use crate::delivery::{
    ConnectionGeneration, DeliveryError, DeliveryOwner, DeliveryProgress, DeliveryReceipt,
    DeliveryToken, DiscardReceipt,
};
use crate::play::{ClientboundPlay, PlayLimits, PositionCorrection, ServerboundPlay};
use crate::play_frame::{CandidatePlayFrameError, encode_candidate_clientbound_play_frame};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrelationKind {
    KeepAlive,
    Teleport,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrelationId {
    KeepAlive(i64),
    Teleport(i32),
}
impl CorrelationId {
    fn kind(self) -> CorrelationKind {
        match self {
            Self::KeepAlive(_) => CorrelationKind::KeepAlive,
            Self::Teleport(_) => CorrelationKind::Teleport,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrelationStatus {
    Queued,
    PartiallyWritten { written: usize },
    FullyWritten,
    Cancelled,
    ConnectionClosed,
    Expired,
    Accepted,
}
impl CorrelationStatus {
    fn active(self) -> bool {
        matches!(
            self,
            Self::Queued | Self::PartiallyWritten { .. } | Self::FullyWritten
        )
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorrelationView {
    pub id: CorrelationId,
    pub token: DeliveryToken,
    pub deadline: u64,
    pub status: CorrelationStatus,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrelationError {
    WrongGeneration,
    Closed,
    AlreadyBound,
    ClockRegression,
    InvalidTimeout,
    DeadlineOverflow,
    Occupied,
    IdNotIncreasing,
    MissingEvidence,
    UnknownReceipt,
    ReceiptMismatch,
    ReceiptPending,
    DuplicateCompletion,
    WrongId,
    Undelivered,
    Cancelled,
    Expired,
    AlreadyAccepted,
    NoRequest,
    Frame(CandidatePlayFrameError),
    Delivery(DeliveryError),
}
#[derive(Clone, Copy)]
struct Record {
    view: CorrelationView,
    total_bytes: usize,
    capacity: usize,
}
#[derive(Debug)]
pub struct CorrelationOwner {
    generation: ConnectionGeneration,
    records: [Option<Record>; 2],
    keepalive_highwater: Option<i64>,
    teleport_highwater: Option<i32>,
    clock: Option<u64>,
    closed: bool,
}
impl core::fmt::Debug for Record {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Record")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}
fn index(kind: CorrelationKind) -> usize {
    match kind {
        CorrelationKind::KeepAlive => 0,
        CorrelationKind::Teleport => 1,
    }
}
impl CorrelationOwner {
    /// Permanently claims this delivery generation, even if the correlator is
    /// later dropped. There is no history reset within one owner generation.
    pub fn new(owner: &mut DeliveryOwner) -> Result<Self, CorrelationError> {
        let generation = owner.claim_correlation().map_err(|error| match error {
            DeliveryError::Closed => CorrelationError::Closed,
            DeliveryError::CorrelationClaimed => CorrelationError::AlreadyBound,
            error => CorrelationError::Delivery(error),
        })?;
        Ok(Self {
            generation,
            records: [None; 2],
            keepalive_highwater: None,
            teleport_highwater: None,
            clock: None,
            closed: false,
        })
    }
    pub fn generation(&self) -> ConnectionGeneration {
        self.generation
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub fn clock(&self) -> Option<u64> {
        self.clock
    }
    pub fn view(&self, kind: CorrelationKind) -> Option<CorrelationView> {
        self.records[index(kind)].map(|r| r.view)
    }
    fn check_owner(&self, owner: &DeliveryOwner) -> Result<(), CorrelationError> {
        if owner.generation() != self.generation {
            Err(CorrelationError::WrongGeneration)
        } else {
            Ok(())
        }
    }
    fn check_open(&self, owner: &DeliveryOwner) -> Result<(), CorrelationError> {
        self.check_owner(owner)?;
        if self.closed || owner.is_closed() {
            Err(CorrelationError::Closed)
        } else {
            Ok(())
        }
    }
    fn check_clock(&self, now: u64) -> Result<(), CorrelationError> {
        if self.clock.is_some_and(|old| now < old) {
            Err(CorrelationError::ClockRegression)
        } else {
            Ok(())
        }
    }
    fn admission(
        &self,
        owner: &DeliveryOwner,
        id: CorrelationId,
        now: u64,
        timeout: u64,
    ) -> Result<u64, CorrelationError> {
        self.check_open(owner)?;
        self.check_clock(now)?;
        if timeout == 0 {
            return Err(CorrelationError::InvalidTimeout);
        }
        let deadline = now
            .checked_add(timeout)
            .ok_or(CorrelationError::DeadlineOverflow)?;
        if self.records[index(id.kind())].is_some_and(|r| r.view.status.active()) {
            return Err(CorrelationError::Occupied);
        }
        let increasing = match id {
            CorrelationId::KeepAlive(v) => self.keepalive_highwater.is_none_or(|old| v > old),
            CorrelationId::Teleport(v) => self.teleport_highwater.is_none_or(|old| v > old),
        };
        if !increasing {
            return Err(CorrelationError::IdNotIncreasing);
        }
        Ok(deadline)
    }
    pub fn queue_keepalive(
        &mut self,
        owner: &mut DeliveryOwner,
        id: i64,
        now: u64,
        timeout_ticks: u64,
        limits: PlayLimits,
    ) -> Result<DeliveryToken, CorrelationError> {
        self.queue(
            owner,
            CorrelationId::KeepAlive(id),
            ClientboundPlay::KeepAlive(id),
            now,
            timeout_ticks,
            limits,
        )
    }
    pub fn queue_teleport(
        &mut self,
        owner: &mut DeliveryOwner,
        correction: PositionCorrection,
        now: u64,
        timeout_ticks: u64,
        limits: PlayLimits,
    ) -> Result<DeliveryToken, CorrelationError> {
        self.queue(
            owner,
            CorrelationId::Teleport(correction.teleport_id),
            ClientboundPlay::Position(correction),
            now,
            timeout_ticks,
            limits,
        )
    }
    fn queue(
        &mut self,
        owner: &mut DeliveryOwner,
        id: CorrelationId,
        packet: ClientboundPlay<'_>,
        now: u64,
        timeout: u64,
        limits: PlayLimits,
    ) -> Result<DeliveryToken, CorrelationError> {
        let deadline = self.admission(owner, id, now, timeout)?;
        let frame = encode_candidate_clientbound_play_frame(&packet, owner.limits().frame, limits)
            .map_err(CorrelationError::Frame)?;
        let total_bytes = frame.len();
        let capacity = frame.capacity();
        let token = owner
            .push(frame)
            .map_err(|e| CorrelationError::Delivery(e.error))?;
        // Everything after delivery admission is fixed-size, allocation-free and
        // infallible: the record/highwater/clock are installed together.
        self.records[index(id.kind())] = Some(Record {
            view: CorrelationView {
                id,
                token,
                deadline,
                status: CorrelationStatus::Queued,
            },
            total_bytes,
            capacity,
        });
        match id {
            CorrelationId::KeepAlive(v) => self.keepalive_highwater = Some(v),
            CorrelationId::Teleport(v) => self.teleport_highwater = Some(v),
        }
        self.clock = Some(now);
        Ok(token)
    }
    /// Progress never infers complete delivery from missing rows. Any stale
    /// queued/partial record rejects the whole fixed-size synchronization.
    pub fn sync(
        &mut self,
        owner: &DeliveryOwner,
        now: u64,
    ) -> Result<[Option<CorrelationView>; 2], CorrelationError> {
        self.check_owner(owner)?;
        self.check_clock(now)?;
        let mut staged = self.records;
        if owner.is_closed() {
            for record in staged.iter_mut().flatten() {
                if record.view.status.active() {
                    record.view.status = CorrelationStatus::ConnectionClosed;
                }
            }
        } else {
            if self.closed {
                return Err(CorrelationError::Closed);
            }
            for record in staged.iter_mut().flatten() {
                if matches!(
                    record.view.status,
                    CorrelationStatus::Queued | CorrelationStatus::PartiallyWritten { .. }
                ) {
                    record.view.status = match owner.progress(record.view.token) {
                        Ok(DeliveryProgress::Queued { total_bytes })
                            if total_bytes == record.total_bytes =>
                        {
                            CorrelationStatus::Queued
                        }
                        Ok(DeliveryProgress::PartiallyWritten {
                            written,
                            total_bytes,
                        }) if total_bytes == record.total_bytes => {
                            CorrelationStatus::PartiallyWritten { written }
                        }
                        Ok(_) => return Err(CorrelationError::ReceiptMismatch),
                        Err(DeliveryError::StaleToken) => {
                            return Err(CorrelationError::MissingEvidence);
                        }
                        Err(DeliveryError::ForeignToken) => {
                            return Err(CorrelationError::WrongGeneration);
                        }
                        Err(error) => return Err(CorrelationError::Delivery(error)),
                    };
                }
            }
        }
        self.records = staged;
        self.closed = owner.is_closed();
        self.clock = Some(now);
        Ok(self.views())
    }
    fn views(&self) -> [Option<CorrelationView>; 2] {
        self.records.map(|r| r.map(|r| r.view))
    }
    /// Public receipts are trusted caller reports. Matching metadata AND a
    /// removed token in the same open owner are required; neither alone suffices.
    pub fn completion(
        &mut self,
        owner: &DeliveryOwner,
        receipt: DeliveryReceipt,
        now: u64,
    ) -> Result<CorrelationView, CorrelationError> {
        self.check_open(owner)?;
        self.check_clock(now)?;
        if !receipt.token.belongs_to(self.generation) {
            return Err(CorrelationError::WrongGeneration);
        }
        let slot = self
            .records
            .iter()
            .position(|r| r.is_some_and(|r| r.view.token == receipt.token))
            .ok_or(CorrelationError::UnknownReceipt)?;
        let record = self.records[slot].ok_or(CorrelationError::UnknownReceipt)?;
        match record.view.status {
            CorrelationStatus::Cancelled => return Err(CorrelationError::Cancelled),
            CorrelationStatus::ConnectionClosed => return Err(CorrelationError::Closed),
            CorrelationStatus::Expired => return Err(CorrelationError::Expired),
            CorrelationStatus::Accepted => return Err(CorrelationError::AlreadyAccepted),
            CorrelationStatus::FullyWritten => return Err(CorrelationError::DuplicateCompletion),
            _ => {}
        }
        if now >= record.view.deadline {
            return Err(CorrelationError::Expired);
        }
        if receipt.total_bytes != record.total_bytes || receipt.released_capacity != record.capacity
        {
            return Err(CorrelationError::ReceiptMismatch);
        }
        match owner.progress(receipt.token) {
            Err(DeliveryError::StaleToken) => {}
            Err(DeliveryError::ForeignToken) => return Err(CorrelationError::WrongGeneration),
            Err(error) => return Err(CorrelationError::Delivery(error)),
            Ok(_) => return Err(CorrelationError::ReceiptPending),
        }
        let view = CorrelationView {
            status: CorrelationStatus::FullyWritten,
            ..record.view
        };
        self.records[slot] = Some(Record { view, ..record });
        self.clock = Some(now);
        Ok(view)
    }
    pub fn accept_serverbound(
        &mut self,
        owner: &DeliveryOwner,
        packet: ServerboundPlay,
        now: u64,
    ) -> Result<CorrelationView, CorrelationError> {
        self.check_open(owner)?;
        self.check_clock(now)?;
        let id = match packet {
            ServerboundPlay::KeepAlive(v) => CorrelationId::KeepAlive(v),
            ServerboundPlay::AcceptPosition(v) => CorrelationId::Teleport(v.teleport_id),
        };
        let slot = index(id.kind());
        let record = self.records[slot].ok_or(CorrelationError::NoRequest)?;
        if record.view.id != id {
            return Err(CorrelationError::WrongId);
        }
        match record.view.status {
            CorrelationStatus::Cancelled => return Err(CorrelationError::Cancelled),
            CorrelationStatus::ConnectionClosed => return Err(CorrelationError::Closed),
            CorrelationStatus::Expired => return Err(CorrelationError::Expired),
            CorrelationStatus::Accepted => return Err(CorrelationError::AlreadyAccepted),
            _ => {}
        }
        if now >= record.view.deadline {
            return Err(CorrelationError::Expired);
        }
        if record.view.status != CorrelationStatus::FullyWritten {
            return Err(CorrelationError::Undelivered);
        }
        let view = CorrelationView {
            status: CorrelationStatus::Accepted,
            ..record.view
        };
        self.records[slot] = Some(Record { view, ..record });
        self.clock = Some(now);
        Ok(view)
    }
    pub fn expire(&mut self, now: u64) -> Result<[Option<CorrelationView>; 2], CorrelationError> {
        if self.closed {
            return Err(CorrelationError::Closed);
        }
        self.check_clock(now)?;
        let mut staged = self.records;
        for record in staged.iter_mut().flatten() {
            if record.view.status.active() && now >= record.view.deadline {
                record.view.status = CorrelationStatus::Expired;
            }
        }
        self.records = staged;
        self.clock = Some(now);
        Ok(self.views())
    }
    /// Logical correlation cancellation does not remove queued delivery bytes.
    pub fn cancel(
        &mut self,
        kind: CorrelationKind,
        now: u64,
    ) -> Result<CorrelationView, CorrelationError> {
        if self.closed {
            return Err(CorrelationError::Closed);
        }
        self.check_clock(now)?;
        let slot = index(kind);
        let record = self.records[slot].ok_or(CorrelationError::NoRequest)?;
        match record.view.status {
            CorrelationStatus::Cancelled => return Err(CorrelationError::Cancelled),
            CorrelationStatus::Expired => return Err(CorrelationError::Expired),
            CorrelationStatus::Accepted => return Err(CorrelationError::AlreadyAccepted),
            CorrelationStatus::ConnectionClosed => return Err(CorrelationError::Closed),
            _ => {}
        }
        let view = CorrelationView {
            status: CorrelationStatus::Cancelled,
            ..record.view
        };
        self.records[slot] = Some(Record { view, ..record });
        self.clock = Some(now);
        Ok(view)
    }
    pub fn close(
        &mut self,
        owner: &mut DeliveryOwner,
        now: u64,
    ) -> Result<DiscardReceipt, CorrelationError> {
        self.check_owner(owner)?;
        self.check_clock(now)?;
        let receipt = owner.abort();
        for record in self.records.iter_mut().flatten() {
            if record.view.status.active() {
                record.view.status = CorrelationStatus::ConnectionClosed;
            }
        }
        self.closed = true;
        self.clock = Some(now);
        Ok(receipt)
    }
}
const _: () = assert!(core::mem::size_of::<CorrelationOwner>() <= 512);
const _: () = assert!(core::mem::size_of::<CorrelationView>() <= 128);
