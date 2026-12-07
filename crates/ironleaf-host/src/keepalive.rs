//! Finite caller-clock control custody, never gameplay or identity authority.
use ironleaf_java::{
    configuration_nested::NestedLimits,
    correlation::{CorrelationError, CorrelationKind, CorrelationOwner, CorrelationStatus},
    delivery::{DeliveryError, DeliveryLimits, DeliveryOwner},
    play::{self, PlayLimits},
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::frame::FrameLimits;
pub(crate) const FIRST_NS: u64 = 5_000_000_000;
const CADENCE_NS: u64 = 10_000_000_000;
const TIMEOUT_NS: u64 = 3_000_000_000;
const ALPHA30_TIMEOUT_NS: u64 = 15_000_000_000;
#[derive(Debug)]
pub enum ControlError {
    Correlation(CorrelationError),
    Delivery(DeliveryError),
    Payload(play::PlayError),
    Expired,
}
fn limits() -> PlayLimits {
    PlayLimits {
        nested: NestedLimits {
            maximum_payload_bytes: 8,
            maximum_entries: 0,
            maximum_text_bytes: 0,
            maximum_nbt_bytes: 0,
            maximum_nbt_nodes: 0,
            maximum_work_units: 0,
            nbt: NbtLimits {
                maximum_bytes: 0,
                maximum_depth: 1,
                maximum_tags: 0,
                maximum_collection_length: 0,
                maximum_string_bytes: 0,
            },
        },
        maximum_sections_bytes: 0,
        maximum_light_array_bytes: 0,
    }
}
pub(crate) struct KeepAlive {
    delivery: DeliveryOwner,
    correlation: CorrelationOwner,
    next: Option<u64>,
    issued: u8,
    maximum: u8,
    accepted: u8,
    timeout_ns: u64,
}
impl KeepAlive {
    #[cfg(test)]
    pub(crate) fn new() -> Result<Self, ControlError> {
        Self::with_policy(ironleaf_session_policy::SessionPolicy::Diagnostic)
    }
    pub(crate) fn with_policy(
        policy: ironleaf_session_policy::SessionPolicy,
    ) -> Result<Self, ControlError> {
        let mut delivery = DeliveryOwner::new(DeliveryLimits {
            maximum_frames: 1,
            maximum_retained_bytes: 64,
            frame: FrameLimits {
                maximum_body_bytes: 64,
                maximum_length_prefix_bytes: 3,
            },
        })
        .map_err(ControlError::Delivery)?;
        let correlation =
            CorrelationOwner::new(&mut delivery).map_err(ControlError::Correlation)?;
        let timeout_ns = match policy {
            ironleaf_session_policy::SessionPolicy::Alpha30
            | ironleaf_session_policy::SessionPolicy::Multiplayer => ALPHA30_TIMEOUT_NS,
            ironleaf_session_policy::SessionPolicy::Railway60
            | ironleaf_session_policy::SessionPolicy::Diagnostic => TIMEOUT_NS,
        };
        Ok(Self {
            delivery,
            correlation,
            next: None,
            issued: 0,
            maximum: policy.keepalives(),
            accepted: 0,
            timeout_ns,
        })
    }
    pub(crate) fn begin(&mut self, now: u64) {
        if self.next.is_none() && self.issued == 0 {
            self.next = now.checked_add(FIRST_NS);
        }
    }
    pub(crate) fn poll(
        &mut self,
        now: u64,
        remaining_ns: u64,
        output_ready: bool,
    ) -> Result<(), ControlError> {
        let views = self
            .correlation
            .expire(now)
            .map_err(ControlError::Correlation)?;
        if views
            .iter()
            .flatten()
            .any(|v| v.status == CorrelationStatus::Expired)
        {
            return Err(ControlError::Expired);
        }
        let occupied = self
            .correlation
            .view(CorrelationKind::KeepAlive)
            .is_some_and(|v| {
                matches!(
                    v.status,
                    CorrelationStatus::Queued
                        | CorrelationStatus::PartiallyWritten { .. }
                        | CorrelationStatus::FullyWritten
                )
            });
        if output_ready
            && !occupied
            && self.issued < self.maximum
            && self.next.is_some_and(|due| now >= due)
            && remaining_ns > 0
        {
            let id = i64::from(self.issued) + 1;
            self.correlation
                .queue_keepalive(
                    &mut self.delivery,
                    id,
                    now,
                    self.timeout_ns.min(remaining_ns),
                    limits(),
                )
                .map_err(ControlError::Correlation)?;
            self.issued += 1;
            self.next = now.checked_add(CADENCE_NS);
        }
        Ok(())
    }
    pub(crate) fn output(&self) -> Option<&[u8]> {
        self.delivery.front().map(|front| front.remaining)
    }
    /// Caller must supply ONLY its validated actual write count for this front.
    pub(crate) fn written(&mut self, count: usize, now: u64) -> Result<(), ControlError> {
        let token = self
            .delivery
            .front()
            .ok_or(ControlError::Delivery(DeliveryError::StaleToken))?
            .token;
        if let Some(receipt) = self
            .delivery
            .acknowledge(token, count)
            .map_err(ControlError::Delivery)?
        {
            self.correlation
                .completion(&self.delivery, receipt, now)
                .map_err(ControlError::Correlation)?;
        }
        Ok(())
    }
    pub(crate) fn accept(&mut self, payload: &[u8], now: u64) -> Result<(), ControlError> {
        let packet =
            play::decode_serverbound(0x1c, payload, limits()).map_err(ControlError::Payload)?;
        self.correlation
            .accept_serverbound(&self.delivery, packet, now)
            .map_err(ControlError::Correlation)?;
        self.accepted = self.accepted.checked_add(1).ok_or(ControlError::Expired)?;
        Ok(())
    }
    pub(crate) fn issued(&self) -> u8 {
        self.issued
    }
    pub(crate) fn accepted(&self) -> u8 {
        self.accepted
    }
    pub(crate) fn close(&mut self, now: u64) {
        let _ = self.correlation.close(&mut self.delivery, now);
        self.delivery.abort();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha30_correlates_all_240_requests_without_reset() -> Result<(), ControlError> {
        let mut control = KeepAlive::with_policy(ironleaf_session_policy::SessionPolicy::Alpha30)?;
        control.begin(0);
        for id in 1..=240_i64 {
            let now = FIRST_NS + (id as u64 - 1) * CADENCE_NS;
            control.poll(now, 3_000_000_000, true)?;
            let length = control.output().ok_or(ControlError::Expired)?.len();
            control.written(length, now)?;
            control.accept(&id.to_be_bytes(), now)?;
        }
        control.poll(FIRST_NS + 240 * CADENCE_NS, 3_000_000_000, true)?;
        assert!(control.output().is_none());
        assert_eq!((control.issued(), control.accepted()), (240, 240));
        Ok(())
    }
    #[test]
    fn railway_keepalive_remains_finite_at_eight_with_one_pending_reply() -> Result<(), ControlError>
    {
        let mut control =
            KeepAlive::with_policy(ironleaf_session_policy::SessionPolicy::Railway60)?;
        control.begin(0);
        for id in 1..=8_i64 {
            let now = FIRST_NS + (id as u64 - 1) * CADENCE_NS;
            control.poll(now, 3_000_000_000, true)?;
            let length = control.output().ok_or(ControlError::Expired)?.len();
            control.written(length, now)?;
            control.accept(&id.to_be_bytes(), now)?;
        }
        control.poll(85_000_000_000, 3_000_000_000, true)?;
        assert!(control.output().is_none());
        assert_eq!(control.issued(), 8);
        assert_eq!(control.accepted(), 8);
        Ok(())
    }
    #[test]
    fn actual_front_counts_require_whole_frame_before_acceptance() -> Result<(), ControlError> {
        let mut control = KeepAlive::new()?;
        control.begin(0);
        control.poll(FIRST_NS, 20_000_000_000, true)?;
        assert!(matches!(
            control.accept(&1_i64.to_be_bytes(), FIRST_NS),
            Err(ControlError::Correlation(CorrelationError::Undelivered))
        ));
        let length = control.output().ok_or(ControlError::Expired)?.len();
        control.written(length - 1, FIRST_NS)?;
        assert!(matches!(
            control.accept(&1_i64.to_be_bytes(), FIRST_NS),
            Err(ControlError::Correlation(CorrelationError::Undelivered))
        ));
        control.written(1, FIRST_NS)?;
        assert!(matches!(
            control.accept(&2_i64.to_be_bytes(), FIRST_NS),
            Err(ControlError::Correlation(CorrelationError::WrongId))
        ));
        control.accept(&1_i64.to_be_bytes(), FIRST_NS)?;
        assert!(matches!(
            control.accept(&1_i64.to_be_bytes(), FIRST_NS),
            Err(ControlError::Correlation(CorrelationError::AlreadyAccepted))
        ));
        assert!(matches!(
            control.accept(&[0; 7], FIRST_NS),
            Err(ControlError::Payload(_))
        ));
        Ok(())
    }
    #[test]
    fn loading_timeout_partial_stall_close_and_three_request_limit() -> Result<(), ControlError> {
        let mut control = KeepAlive::new()?;
        control.poll(FIRST_NS, 20_000_000_000, true)?;
        assert!(control.output().is_none());
        control.begin(FIRST_NS);
        control.poll(FIRST_NS * 2, 20_000_000_000, false)?;
        assert!(control.output().is_none());
        for id in 1..=3_i64 {
            let now = FIRST_NS * 2 + (id as u64 - 1) * CADENCE_NS;
            control.poll(now, 3_000_000_000, true)?;
            let length = control.output().ok_or(ControlError::Expired)?.len();
            control.written(length, now)?;
            control.accept(&id.to_be_bytes(), now)?;
        }
        control.poll(40_000_000_000, 3_000_000_000, true)?;
        assert!(control.output().is_none());
        let mut stalled = KeepAlive::new()?;
        stalled.begin(0);
        stalled.poll(FIRST_NS, 1_000_000_000, true)?;
        stalled.written(1, FIRST_NS)?;
        assert!(matches!(
            stalled.poll(FIRST_NS + 1_000_000_000, 0, true),
            Err(ControlError::Expired)
        ));
        stalled.close(FIRST_NS + 1_000_000_000);
        assert!(stalled.output().is_none());
        Ok(())
    }

    #[test]
    fn alpha30_accepts_reply_through_15s_and_expires_past_15s() -> Result<(), ControlError> {
        let mut control = KeepAlive::with_policy(ironleaf_session_policy::SessionPolicy::Alpha30)?;
        control.begin(0);
        control.poll(FIRST_NS, 60_000_000_000, true)?;
        let length = control.output().ok_or(ControlError::Expired)?.len();
        control.written(length, FIRST_NS)?;
        // Reply after >3s (5s) and before 15s succeeds in Alpha30.
        let reply_5s = FIRST_NS + 5_000_000_000;
        control.poll(reply_5s, 55_000_000_000, true)?;
        control.accept(&1_i64.to_be_bytes(), reply_5s)?;
        assert_eq!(control.accepted(), 1);

        // Second request at FIRST_NS + CADENCE_NS, accepted just inside 15s.
        let second = FIRST_NS + CADENCE_NS;
        control.poll(second, 50_000_000_000, true)?;
        let length = control.output().ok_or(ControlError::Expired)?.len();
        control.written(length, second)?;
        let reply_just_before_15s = second + ALPHA30_TIMEOUT_NS - 1;
        control.poll(reply_just_before_15s, 35_000_000_000, true)?;
        control.accept(&2_i64.to_be_bytes(), reply_just_before_15s)?;
        assert_eq!(control.accepted(), 2);

        // Third request expires once elapsed reaches/exceeds 15s.
        let third = FIRST_NS + 2 * CADENCE_NS + 10_000_000_000;
        control.poll(third, 30_000_000_000, true)?;
        let length = control.output().ok_or(ControlError::Expired)?.len();
        control.written(length, third)?;
        assert!(matches!(
            control.poll(third + ALPHA30_TIMEOUT_NS + 1, 15_000_000_000, true),
            Err(ControlError::Expired)
        ));
        Ok(())
    }
}
