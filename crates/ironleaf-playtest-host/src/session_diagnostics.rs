//! Closed diagnostic vocabulary and numeric counters, never payload/peer dumps.
use ironleaf_host::diagnostic_connection::{
    BoundedDiagnostics, BoundedObservation, DiagnosticError,
};
use ironleaf_java::configuration_exchange::ExchangePhase;

#[cfg(feature = "native-http")]
pub(crate) fn verbose_diagnostics_enabled() -> bool {
    std::env::var_os(crate::railway_config::VERBOSE_DIAGNOSTICS_ENV)
        .is_some_and(|value| value == "1")
}

fn phase(phase: ExchangePhase) -> &'static str {
    match phase {
        ExchangePhase::SendingOffer => "sending-offer",
        ExchangePhase::AwaitKnownPacks => "await-known-packs",
        ExchangePhase::SendingDataAndFinish => "sending-data-and-finish",
        ExchangePhase::AwaitFinishAck => "await-finish-ack",
        ExchangePhase::CandidateComplete => "configuration-acknowledged",
    }
}

pub(crate) fn line(
    event: &'static str,
    error: Option<&DiagnosticError>,
    state: BoundedObservation,
    counters: BoundedDiagnostics,
) -> String {
    let last = counters.last_frame;
    let inventory = counters.last_inventory_refusal_request;
    let mining = counters.last_mining_action;
    let attempt = mining.and_then(|m| m.attempt);
    format!(
        "Original session diagnostic event={} reason={} budget={} phase={} play_started={} ready={} loaded={} batch_received={} actions={} polls={} frames={} bytes={} buffered_input={} input_at_close={:?} bootstrap_queued={} gameplay_queued={} pending_output={} last_frame_phase={} last_packet_id={:?} last_payload_bytes={:?} last_movement_refusal={} inventory_refusals={} last_inventory_refusal={} inventory_mode={:?} inventory_button={:?} inventory_slot={:?} inventory_changed_slots={:?} inventory_state_relation={} mining_actions={} mining_action={:?} mining_sequence={:?} mining_tick={:?} mining_selected={:?} mining_item={:?} mining_wear={:?} mining_grounded={:?} mining_started={:?} mining_ready={:?} mining_full={:?} mining_outcome={} mining_correction={:?} closed={}",
        event,
        error.map_or("none", DiagnosticError::category),
        counters.budget.map_or("none", |b| b.label()),
        phase(state.configuration_phase),
        state.play_started,
        state.ready_for_actions,
        counters.loaded,
        counters.batch_received,
        state.actions,
        counters.polls,
        counters.frames,
        counters.bytes,
        counters.buffered_input_bytes,
        counters.input_bytes_at_close,
        counters.bootstrap_queued,
        counters.gameplay_queued,
        state.pending_output_bytes,
        last.map_or("none", |p| if p.configuration {
            "configuration"
        } else {
            "play"
        }),
        last.map(|p| p.id),
        last.map(|p| p.payload_bytes),
        counters.last_movement_refusal.map_or("none", |r| r.label()),
        counters.inventory_refusals,
        counters
            .last_inventory_refusal
            .map_or("none", |r| r.label()),
        inventory.map(|r| r.mode),
        inventory.map(|r| r.button),
        inventory.map(|r| r.slot),
        inventory.map(|r| r.changed_slots),
        inventory.map_or("none", |r| r.state_relation.label()),
        counters.mining_actions,
        mining.map(|m| m.action),
        mining.map(|m| m.sequence),
        mining.and_then(|m| m.tick),
        mining.map(|m| m.selected),
        mining.and_then(|m| m.held).map(|s| s.item().0),
        mining
            .and_then(|m| m.held)
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        mining.and_then(|m| m.grounded),
        attempt.map(|a| a.started_at()),
        attempt.map(|a| a.ready_at()),
        attempt.and_then(|a| a.completion_at()),
        mining.map_or("none", |m| m.outcome),
        mining.map(|m| m.correction_pending),
        state.closed,
    )
}

pub(crate) fn changed(
    before: (BoundedObservation, BoundedDiagnostics),
    after: (BoundedObservation, BoundedDiagnostics),
) -> bool {
    before.0.configuration_phase != after.0.configuration_phase
        || before.0.play_started != after.0.play_started
        || before.0.ready_for_actions != after.0.ready_for_actions
        || before.1.loaded != after.1.loaded
        || before.1.batch_received != after.1.batch_received
        // At most eight additional progress lines per connection. Later refusal
        // counts and the last static label remain visible in terminal diagnostics.
        || (before.1.mining_actions != after.1.mining_actions && (1..=8).contains(&after.1.mining_actions))
        || (before.1.inventory_refusals != after.1.inventory_refusals
            && (1..=8).contains(&after.1.inventory_refusals))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_host::diagnostic_connection::{DiagnosticBudget, InboundFrameMetadata};
    fn state() -> BoundedObservation {
        BoundedObservation {
            configuration_phase: ExchangePhase::AwaitFinishAck,
            play_started: false,
            ready_for_actions: false,
            actions: 0,
            keepalives_issued: 0,
            keepalives_accepted: 0,
            pending_output_bytes: 0,
            quiescing: false,
            quiesce_drained: false,
            closed: false,
        }
    }
    fn counters() -> BoundedDiagnostics {
        BoundedDiagnostics {
            mining_actions: 0,
            last_mining_action: None,
            last_movement_refusal: None,
            last_inventory_refusal: None,
            last_inventory_refusal_request: None,
            inventory_refusals: 0,
            polls: 30,
            frames: 2,
            bytes: 128,
            buffered_input_bytes: 0,
            input_bytes_at_close: None,
            bootstrap_queued: 16,
            gameplay_queued: 0,
            loaded: false,
            batch_received: false,
            last_frame: None,
            budget: None,
        }
    }
    #[test]
    fn safe_failure_distinguishes_phase_budget_and_numeric_frame_without_error_dump() {
        let mut state = state();
        state.configuration_phase = ExchangePhase::CandidateComplete;
        state.play_started = true;
        state.ready_for_actions = true;
        state.actions = 16;
        state.closed = true;
        let mut counts = counters();
        counts.budget = Some(DiagnosticBudget::PlayEnvelopes);
        counts.last_movement_refusal =
            Some(ironleaf_host::gameplay_slice::MovementRefusal::GroundHeight);
        counts.last_frame = Some(InboundFrameMetadata {
            configuration: false,
            id: 13,
            payload_bytes: 0,
        });
        let text = line(
            "poll-refused",
            Some(&DiagnosticError::Budget),
            state,
            counts,
        );
        assert!(
            text.contains("reason=budget budget=play-envelopes phase=configuration-acknowledged")
        );
        assert!(text.contains("actions=16"));
        assert!(text.contains("last_movement_refusal=ground-height"));
        assert!(text.contains("last_packet_id=Some(13) last_payload_bytes=Some(0)"));
        assert!(text.len() < 1024);
        assert!(!text.contains('\n'));
        let text = line(
            "poll-refused",
            Some(&DiagnosticError::Eof),
            self::state(),
            counters(),
        );
        assert!(
            text.contains("reason=peer-eof budget=none phase=await-finish-ack play_started=false")
        );
        assert!(!text.contains("configuration-acknowledged"));
    }
    #[test]
    fn only_protocol_progress_changes_emit_stage_lines() {
        let before = (state(), counters());
        let mut after = before;
        after.1.polls += 1;
        after.1.frames += 1;
        after.1.bytes += 20;
        assert!(!changed(before, after));
        after.1.loaded = true;
        assert!(changed(before, after));
        after = before;
        after.0.configuration_phase = ExchangePhase::CandidateComplete;
        assert!(changed(before, after));
        after = before;
        after.0.play_started = true;
        assert!(changed(before, after));
    }

    #[test]
    fn inventory_refusals_emit_only_eight_bounded_labels_without_payloads() {
        use ironleaf_host::gameplay_slice::InventoryRefusal;
        let mut before = (state(), counters());
        for count in 1..=12 {
            let mut after = before;
            after.1.inventory_refusals = count;
            after.1.last_inventory_refusal = Some(InventoryRefusal::DeferredClose);
            assert_eq!(changed(before, after), count <= 8);
            let text = line("progress", None, after.0, after.1);
            assert!(text.contains("last_inventory_refusal=deferred-close"));
            assert!(text.contains(&format!("inventory_refusals={count}")));
            assert!(text.len() < 1024);
            assert!(!text.contains('\n'));
            before = after;
        }
    }

    #[test]
    fn refused_gesture_metadata_is_numeric_bounded_and_has_no_item_data() {
        use ironleaf_host::gameplay_slice::{InventoryRefusalRequest, InventoryStateRelation};
        let mut counters = counters();
        counters.last_inventory_refusal_request = Some(InventoryRefusalRequest {
            mode: 5,
            button: 2,
            slot: -999,
            changed_slots: 36,
            state_relation: InventoryStateRelation::Older,
        });
        let text = line("progress", None, state(), counters);
        for expected in [
            "inventory_mode=Some(5)",
            "inventory_button=Some(2)",
            "inventory_slot=Some(-999)",
            "inventory_changed_slots=Some(36)",
            "inventory_state_relation=older",
        ] {
            assert!(text.contains(expected));
        }
        assert!(text.len() < 1024);
        assert!(!text.contains('\n'));
        assert!(!text.contains("item_id"));
        assert!(!text.contains("hash"));
    }
}
