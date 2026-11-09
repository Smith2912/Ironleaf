//! Actual B producer and retained C core with scripted I/O and simulated hooks.
//! These tests establish neither native authentication nor socket/client proof.
#![cfg(unix)]
use super::*;
use crate::shared_loading::tests as stored;
use ironleaf_integration::{
    bindings::HostPlayerKey,
    fractional_survival::{ControlledBreakability, ControlledMiningCell, ControlledMiningPolicy},
    loading_chunk::{
        CHUNK_CELLS, CandidateChunkLimits, FINITE_CHUNK_COMPARISONS, FiniteCandidateChunkLimits,
    },
    peer_inventory::MenuWireDeclaration,
    section_projection::{ProjectionCredits, StateMapping},
    shared_alpha_owner::{SharedAlphaOwner, SharedResidentDeclaration, SharedV2LoadingHandle},
    shared_initial_plan::InitialPlanLimits,
    survival_projection::FiniteSurvivalBindings,
    survival_resources::SurvivalResourceProfile,
};
use ironleaf_java::{
    core_profile::CandidateCoreProfile,
    gameplay::GameplayLimits,
    gameplay_inventory::InventoryLimits,
    teleport::{self, TeleportAccept, TeleportLimits},
};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::ItemId,
};
use ironleaf_storage::{
    host::shared_alpha::shared_alpha_v2::{SharedV2Inputs, open_fresh_v2},
    shared_alpha_v2::{
        AlphaBiomeV2, AlphaDimensionV2, AlphaWorldPolicyV2, OriginalGenerationV2, ResidentTickV2,
        SharedAlphaRecordV2,
    },
};
use std::{cell::RefCell, collections::VecDeque, path::PathBuf, rc::Rc};

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
const FRAME: FrameLimits = FrameLimits {
    maximum_body_bytes: 131_077,
    maximum_length_prefix_bytes: 5,
};
const TELEPORT: TeleportLimits = TeleportLimits {
    maximum_payload_bytes: 80,
};

#[derive(Default)]
struct Trace {
    reads: usize,
    writes: usize,
    begin: usize,
    actions: usize,
    accepted: Vec<u8>,
    incoming: VecDeque<Vec<u8>>,
    eof: bool,
    unknown_after_first: bool,
    expire_in_action: Option<Instant>,
    expire_after_bytes: Option<(usize, Instant)>,
}
struct Script(Rc<RefCell<Trace>>);
impl CandidateTransport for Script {
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
        let mut state = self.0.borrow_mut();
        state.reads += 1;
        if let Some(mut bytes) = state.incoming.pop_front() {
            let count = bytes.len().min(destination.len());
            destination[..count].copy_from_slice(&bytes[..count]);
            bytes.drain(..count);
            if !bytes.is_empty() {
                state.incoming.push_front(bytes);
            }
            return Ok(ReadResult::Bytes(count));
        }
        Ok(if state.eof {
            ReadResult::Eof
        } else {
            ReadResult::Pending
        })
    }
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        let mut state = self.0.borrow_mut();
        state.writes += 1;
        if state.unknown_after_first && state.writes > 1 {
            return Err(TransportFault);
        }
        let count = source
            .len()
            .min(if state.unknown_after_first { 1 } else { 1021 });
        state.accepted.extend_from_slice(&source[..count]);
        let expiry = state
            .expire_after_bytes
            .filter(|(total, _)| state.accepted.len() == *total)
            .map(|(_, deadline)| deadline);
        drop(state);
        // Only the final successful write in the dedicated expiry test waits.
        if let Some(deadline) = expiry {
            wait_until(deadline);
        }
        Ok(WriteResult::Bytes(count))
    }
}
impl BoundedTransport for Script {
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        self.0.borrow_mut().begin += 1;
        Ok(())
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        let deadline = {
            let mut state = self.0.borrow_mut();
            state.actions += 1;
            state.expire_in_action
        };
        // Deliberately adversarial simulated hook: prove the post-hook deadline
        // recheck rather than claiming the callback is a production transport.
        if let Some(deadline) = deadline {
            wait_until(deadline);
        }
        Ok(())
    }
}
fn wait_until(deadline: Instant) {
    if let Some(left) = deadline.checked_duration_since(Instant::now()) {
        std::thread::sleep(left);
    }
}

fn fixture(
    recovery: bool,
) -> Result<
    (
        PathBuf,
        SharedAlphaOwner,
        SharedV2LoadingHandle,
        FiniteSurvivalBindings,
    ),
    String,
> {
    let root = stored::temp_root()?;
    let mut record = stored::fixture();
    if !recovery {
        // Preserve material before the isolated store exists, not by changing a
        // live recovery/table-owner gate.
        let table = record.table[0].take().ok_or("table source")?;
        assert!(record.playable.actors.entries[0].inventory[1].is_none());
        record.playable.actors.entries[0].inventory[1] = Some(table);
        record.table_owner = None;
    }
    let ids = record.profile.items;
    let profile = SurvivalResourceProfile::new(
        SurvivalItems {
            log: ItemId(ids[0]),
            planks: ItemId(ids[1]),
            stick: ItemId(ids[2]),
            table: ItemId(ids[3]),
            cobblestone: ItemId(ids[4]),
            wooden_pickaxe: ItemId(ids[5]),
            stone_pickaxe: ItemId(ids[6]),
        },
        record.profile.states,
        RecipeRules::new(11, 19, 19).map_err(show)?,
        64,
    )
    .map_err(show)?;
    let cell =
        ControlledMiningCell::new(ControlledBreakability::Break, true, 2, 3, 0).map_err(show)?;
    let policy = ControlledMiningPolicy::new(profile, [[cell; 4]; 5], 10, 40).map_err(show)?;
    let map = record
        .profile
        .states
        .iter()
        .enumerate()
        .map(|(index, state)| {
            Ok(StateMapping {
                state: *state,
                external_id: i32::try_from(index).map_err(show)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let bindings = FiniteSurvivalBindings::new(profile, [201, 202, 203, 204, 205, 206, 207], &map)
        .map_err(show)?;
    let core = CandidateCoreProfile::new().map_err(show)?;
    let saved = SharedAlphaRecordV2 {
        policy: AlphaWorldPolicyV2 {
            world_id: record.playable.world_id,
            policy_id: [6; 16],
            protocol_version: 777,
            dimension: AlphaDimensionV2::Overworld,
            biome: AlphaBiomeV2::Plains,
            dimension_id: core
                .id("minecraft:dimension_type", "minecraft:overworld")
                .map_err(show)?
                .wire_id(),
            biome_id: core
                .id("minecraft:worldgen/biome", "minecraft:plains")
                .map_err(show)?
                .wire_id(),
            minimum_y: -64,
            height: 384,
            sea_level: 63,
            join_seed: 7,
            generation_kind: OriginalGenerationV2::FixedYardV1,
            generation_seed: None,
            generation_settings: [8; 32],
            motion_profile_bits: [0.42f64, 0.08, 0.98, 1.2].map(f64::to_bits),
            scheduler_version: 1,
        },
        resident_ticks: record
            .playable
            .identities
            .iter()
            .map(|entry| ResidentTickV2 {
                identity: entry.key,
                actor_slot: entry.slot,
                tick: record.ground.tick,
            })
            .collect(),
        record,
    };
    let bundle = open_fresh_v2(SharedV2Inputs {
        shared: stored::input(root.clone()),
        policy: saved.policy.clone(),
    })
    .map_err(show)?
    .initialize(saved)
    .map_err(show)?;
    let (mut owner, issuer) =
        SharedAlphaOwner::resume_v2_loading(bundle, policy).map_err(|_| "resume")?;
    let mut declaration = SharedResidentDeclaration::new(
        HostPlayerKey([1; 16]),
        3,
        [201, 202, 203, 204, 205, 206, 207],
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    );
    if recovery {
        declaration = declaration
            .with_recovery_wire(MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?);
    }
    let handle = owner
        .reserve_v2_loading_peer(&issuer, declaration)
        .map_err(show)?;
    Ok((root, owner, handle, bindings))
}
fn snapshot(owner: &mut SharedAlphaOwner) -> Result<SharedAlphaRecordV2, String> {
    Ok(owner
        .prepare_v2_checkpoint_capture()
        .map_err(show)?
        .proposed()
        .clone())
}
fn configured(
    trace: Rc<RefCell<Trace>>,
    lifetime: Duration,
) -> Result<(ConfigurationOnly<Script>, HostTerminalResolver, Instant), String> {
    // Derive the comparison transcript from the existing synthetic exchange,
    // then attach a fresh exchange at its required initial output boundary.
    let mut expected = super::configuration_only_core_tests::exchange()?;
    let offer = expected
        .peek_output()
        .ok_or("configuration offer")?
        .to_vec();
    expected.consume_written(offer.len()).map_err(show)?;
    expected
        .receive(&[2, 7, 0])
        .map_err(show)?
        .ok_or("known packs")?;
    let mut data = Vec::new();
    while let Some(frame) = expected.peek_output() {
        let count = frame.len();
        data.extend_from_slice(frame);
        expected.consume_written(count).map_err(show)?;
    }
    let expected_output: Vec<_> = offer.iter().chain(&data).copied().collect();
    // Fault injection and Trace counters belong to the loading/input phase.
    // Configuration itself still uses the actual core and the same transport;
    // its internal input, deadlines, byte/poll counters and fence are retained.
    let loading_trace = std::mem::take(&mut *trace.borrow_mut());
    let (fence, resolver) = host_terminal_pair();
    let deadline = Instant::now() + lifetime;
    let mut core = VacantFencedCore::try_reserve(64 * 1024)
        .map_err(show)?
        .fill(FencedCoreInputs {
            transport: Script(Rc::clone(&trace)),
            configuration: super::configuration_only_core_tests::exchange()?,
            policy: SessionPolicy::Diagnostic,
            deadline,
            tail: RetainedLoginTail::new([0; 4096], 0, 0),
            plan: Some(GuardedConfigurationPlan::new(offer, data).map_err(show)?),
            fence,
        })
        .prepare()
        .map_err(|failure| show(failure.error()))?;
    for _ in 0..64 {
        match core.core.configuration.phase() {
            ExchangePhase::AwaitKnownPacks => trace.borrow_mut().incoming.push_back(vec![2, 7, 0]),
            ExchangePhase::AwaitFinishAck => trace.borrow_mut().incoming.push_back(vec![1, 3]),
            ExchangePhase::CandidateComplete => break,
            _ => {}
        }
        core.poll().map_err(show)?;
    }
    if core.core.configuration.phase() != ExchangePhase::CandidateComplete {
        return Err("bounded actual configuration completion exhausted".into());
    }
    assert_eq!(
        core.core.configuration_plan_mode,
        ConfigurationPlanMode::GuardedMatched
    );
    assert_eq!(trace.borrow().accepted, expected_output);
    assert!(trace.borrow().incoming.is_empty() && core.core.input.is_empty());
    assert_eq!((trace.borrow().begin, trace.borrow().actions), (0, 0));
    *trace.borrow_mut() = loading_trace;
    Ok((core, resolver, deadline))
}
struct Started {
    loading: SharedLoading<Script>,
    resolver: HostTerminalResolver,
    deadline: Instant,
    ack: TeleportAccept,
    frames: Vec<Vec<u8>>,
}
fn start(
    owner: &mut SharedAlphaOwner,
    handle: &SharedV2LoadingHandle,
    bindings: &FiniteSurvivalBindings,
    trace: Rc<RefCell<Trace>>,
    lifetime: Duration,
) -> Result<Started, String> {
    let mut guard = owner.prepare_v2_loading_guard(handle).map_err(show)?;
    let plan = guard
        .prepare_initial_plan(
            bindings,
            InitialPlanLimits {
                maximum_frames: 25,
                maximum_framed_bytes: 2_000_000,
                maximum_frame_body_bytes: FRAME.maximum_body_bytes,
                maximum_length_prefix_bytes: 5,
                center: FiniteCandidateChunkLimits {
                    maximum_output_bytes: 131_072,
                    maximum_cells: CHUNK_CELLS,
                    maximum_comparisons: FINITE_CHUNK_COMPARISONS,
                },
                neighbor: CandidateChunkLimits {
                    maximum_output_bytes: 131_072,
                    maximum_cells: 4160,
                    maximum_comparisons: 1_049_088,
                },
            },
            ProjectionCredits {
                cells: CHUNK_CELLS + 4160,
                comparisons: CHUNK_CELLS * bindings.map().len() + 1_049_088,
            },
        )
        .map_err(show)?;
    let frames = plan.frames().to_vec();
    let packet = decode_uncompressed(frames.get(4).ok_or("correction frame")?, FRAME)
        .map_err(show)?
        .ok_or("correction")?;
    assert_eq!(packet.id, teleport::CORRECTION_ID);
    let value = teleport::decode_correction(packet.payload, TELEPORT).map_err(show)?;
    let ack = TeleportAccept {
        id: value.id,
        position: value.state.position,
        yaw: value.state.yaw,
        pitch: value.state.pitch,
    };
    // The only model commit in this fixture is the production host start API.
    let (core, resolver, deadline) = configured(trace, lifetime)?;
    let loading = core
        .start_shared_loading(
            plan,
            SharedLoadingLimits {
                maximum_frames: 25,
                maximum_bytes: 2_000_000,
            },
        )
        .map_err(|failure| failure.error().to_owned())?;
    Ok(Started {
        loading,
        resolver,
        deadline,
        ack,
        frames,
    })
}
fn complete(mut loading: SharedLoading<Script>) -> Result<CompletedSharedLoading<Script>, String> {
    for _ in 0..4096 {
        loading.poll_loading().map_err(show)?;
        match loading.finish() {
            Ok(done) => return Ok(done),
            Err(retained) => loading = retained,
        }
    }
    Err("bounded scripted completion exhausted".into())
}
fn input_frame(id: i32, payload: &[u8]) -> Result<Vec<u8>, String> {
    ironleaf_wire::frame::encode_uncompressed(id, payload, FRAME).map_err(show)
}

#[test]
fn actual_24_and_recovery_25_frame_producers_reach_same_core_model_activation() -> Result<(), String>
{
    for recovery in [false, true] {
        let (root, mut owner, handle, bindings) = fixture(recovery)?;
        let before = snapshot(&mut owner)?;
        let trace = Rc::new(RefCell::new(Trace::default()));
        let started = start(
            &mut owner,
            &handle,
            &bindings,
            Rc::clone(&trace),
            Duration::from_secs(20),
        )?;
        assert_eq!(started.frames.len(), if recovery { 25 } else { 24 });
        let ids = started
            .frames
            .iter()
            .map(|frame| {
                Ok(decode_uncompressed(frame, FRAME)
                    .map_err(show)?
                    .ok_or("frame")?
                    .id)
            })
            .collect::<Result<Vec<_>, String>>()?;
        assert_eq!(
            &ids[..12],
            &[
                0x32, 0x0a, 0x41, 0x6b, 0x49, 0x2c, 0x73, 0x63, 0x27, 0x82, 0x83, 0x60
            ]
        );
        assert_eq!(ids.iter().filter(|id| **id == 0x2e).count(), 9);
        assert_eq!(ids.last(), Some(&0x0b));
        assert_eq!(ids.contains(&0x7e), recovery);
        let mut columns = Vec::new();
        for frame in &started.frames {
            let packet = decode_uncompressed(frame, FRAME)
                .map_err(show)?
                .ok_or("frame")?;
            if packet.id == 0x2e {
                let x = i32::from_be_bytes(
                    packet
                        .payload
                        .get(..4)
                        .ok_or("chunk x")?
                        .try_into()
                        .map_err(show)?,
                );
                let z = i32::from_be_bytes(
                    packet
                        .payload
                        .get(4..8)
                        .ok_or("chunk z")?
                        .try_into()
                        .map_err(show)?,
                );
                columns.push((x, z));
            }
        }
        columns.sort_unstable();
        assert_eq!(
            columns,
            vec![
                (-1, -1),
                (-1, 0),
                (-1, 1),
                (0, -1),
                (0, 0),
                (0, 1),
                (1, -1),
                (1, 0),
                (1, 1)
            ]
        );
        let bytes: Vec<_> = started.frames.iter().flatten().copied().collect();
        let mut done = complete(started.loading)?;
        assert!(done.matches_terminal_resolver(&started.resolver));
        assert_eq!(done.completion_counts(), (ids.len(), bytes.len()));
        assert_eq!(trace.borrow().accepted, bytes);
        assert_eq!((trace.borrow().reads, trace.borrow().begin), (0, 0));
        assert_eq!(snapshot(&mut owner)?, before);
        assert!(
            owner
                .accept_v2_loading_correction(&handle, started.ack)
                .is_err()
        );
        let receipt = done.model_receipt().ok_or("receipt")? as *const _;
        assert!(
            done.handoff_model_receipt(|_| Err::<(), _>("simulated compositor refusal"))
                .is_err()
        );
        assert_eq!(
            done.model_receipt().ok_or("retained receipt")? as *const _,
            receipt
        );
        done.handoff_model_receipt(|receipt| owner.accept_v2_loading_receipt(&handle, receipt))
            .map_err(show)?;
        assert!(done.model_receipt().is_none());
        assert!(
            done.handoff_model_receipt(|_| Ok::<(), String>(()))
                .is_err()
        );
        let mut handle = Some(handle);
        assert!(owner.activate_v2_play(&mut handle).is_err());
        let mut wrong_position = started.ack;
        wrong_position.position[0] += 1.0;
        assert!(
            owner
                .accept_v2_loading_correction(handle.as_ref().ok_or("handle")?, wrong_position)
                .is_err()
        );
        // Synthetic control time only; real transport/session deadline remains.
        done.set_scripted_control_time(0);
        done.begin_play().map_err(show)?;
        assert!(done.begin_play().is_err());
        let ack_payload = teleport::encode_accept(started.ack, TELEPORT).map_err(show)?;
        trace.borrow_mut().incoming.extend([
            input_frame(0, ack_payload.as_bytes())?,
            input_frame(0x0b, &1.0f32.to_be_bytes())?,
            input_frame(0x2c, &[])?,
        ]);
        for expected in [0, 0x0b, 0x2c] {
            assert!(matches!(
                done.poll_input().map_err(show)?,
                DiagnosticProgress::Input
            ));
            let (id, payload) = done.packet().map_err(show)?.ok_or("input")?;
            assert_eq!(id, expected);
            let source = handle.as_ref().ok_or("actual handle")?;
            match crate::shared_play_ingress::decode_shared_play(id, payload, 3).map_err(show)? {
                ironleaf_integration::shared_alpha_owner::SharedPlayInput::Accept(value) => owner
                    .accept_v2_loading_correction(source, value)
                    .map_err(show)?,
                ironleaf_integration::shared_alpha_owner::SharedPlayInput::BatchReceived(rate) => {
                    owner.record_v2_loading_batch(source, rate).map_err(show)?
                }
                ironleaf_integration::shared_alpha_owner::SharedPlayInput::Loaded => {
                    owner.record_v2_loaded(source).map_err(show)?
                }
                _ => return Err("unexpected loading input".into()),
            }
            done.consume_packet().map_err(show)?;
            if expected != 0x2c {
                assert!(owner.activate_v2_play(&mut handle).is_err());
            }
        }
        let mut permit = owner.activate_v2_play(&mut handle).map_err(show)?;
        assert!(handle.is_none());
        let motion = owner.v2_play_motion(&permit).map_err(show)?;
        assert_eq!(
            motion.snapshot.position.map(f64::to_bits),
            started.ack.position.map(f64::to_bits)
        );
        assert_eq!(
            (
                trace.borrow().begin,
                trace.borrow().actions,
                trace.borrow().reads
            ),
            (1, 3, 3)
        );
        assert_eq!(snapshot(&mut owner)?, before);
        // Use the same correlated control owner and retained packet API that C
        // invokes in both pre-activation and operational keepalive branches.
        // One actual model group step produces credit; this does not qualify
        // elapsed time or execute the concrete native group scheduler.
        let source_tick = owner.v2_group_tick().map_err(show)?;
        // Scripted scheduler times, actual model guards and same I/O core. This
        // qualifies owed-step accounting, not real elapsed/native authority.
        let mut driver =
            crate::tick_scheduler::SessionTickDriver::new(0, 1_000_000_000, 50_000_000)
                .map_err(show)?;
        assert!(matches!(
            driver.poll(0, true, source_tick).map_err(show)?,
            crate::tick_scheduler::TickDecision::Wait { .. }
        ));
        let due = driver.poll(50_000_000, true, source_tick).map_err(show)?;
        assert!(matches!(due, crate::tick_scheduler::TickDecision::Ready(_)));
        if !recovery {
            owner.resync_v2_item_inventory(&permit).map_err(show)?;
            let queued = snapshot(&mut owner)?;
            assert!(matches!(
                owner
                    .prepare_v2_group_motion(
                        &[&permit],
                        [ironleaf_integration::shared_alpha_owner::SharedGroupMotionInput::default(
                        ); 2]
                    )
                    .map_err(show)?
                    .prepare_outputs([None; 2]),
                Err(
                    ironleaf_integration::shared_alpha_owner::SharedPlayError::Owner(
                        ironleaf_integration::shared_alpha_owner::SharedOperationError::Busy
                    )
                )
            ));
            assert_eq!(snapshot(&mut owner)?, queued);
            assert_eq!(owner.v2_group_tick().map_err(show)?, source_tick);
            assert_eq!(
                driver.poll(50_000_000, true, source_tick).map_err(show)?,
                due
            );
            assert_eq!(driver.counters().committed, 0);
            let mut drained = false;
            for _ in 0..512 {
                if let Some((offset, length, fault)) = done.shared_output_position() {
                    assert!(!fault);
                    if offset == length {
                        done.handoff_shared_output(|receipt| {
                            owner.complete_v2_output(&permit, receipt)
                        })
                        .map_err(show)?;
                    } else {
                        done.poll_shared_output().map_err(show)?;
                    }
                } else if let Some(prepared) = owner.prepare_output(&mut permit).map_err(show)? {
                    done.queue_shared_output(prepared)
                        .map_err(|(error, _guard)| show(error))?;
                } else {
                    drained = true;
                    break;
                }
            }
            assert!(drained);
            assert_eq!(
                driver.poll(50_000_000, true, source_tick).map_err(show)?,
                due
            );
        }
        let mut motion_commit = Some(
            owner
                .prepare_v2_group_motion(
                    &[&permit],
                    [ironleaf_integration::shared_alpha_owner::SharedGroupMotionInput::default();
                        2],
                )
                .map_err(show)?
                .prepare_outputs([None; 2])
                .map_err(show)?
                .commit(),
        );
        let mut item_credit = Some(
            owner
                .finish_v2_group_motion_with_item_credit(&mut motion_commit)
                .map_err(show)?,
        );
        assert!(motion_commit.is_none());
        assert_eq!(owner.v2_group_tick().map_err(show)?, source_tick + 1);
        assert!(matches!(
            driver
                .poll(50_000_000, true, source_tick + 1)
                .map_err(show)?,
            crate::tick_scheduler::TickDecision::Wait { .. }
        ));
        assert_eq!(driver.counters().committed, 1);
        assert_eq!(driver.counters().pending, 0);
        let after_earned = snapshot(&mut owner)?;
        owner
            .check_v2_item_credit(
                item_credit.as_ref().ok_or("actual earned credit")?,
                &[&permit],
            )
            .map_err(show)?;
        assert!(matches!(
            done.consume_keepalive(),
            Err(DiagnosticError::EarlyControl)
        ));
        done.set_scripted_control_time(crate::keepalive::FIRST_NS);
        let probe_start = trace.borrow().accepted.len();
        assert!(matches!(
            done.poll_keepalive().map_err(show)?,
            DiagnosticProgress::Output
        ));
        let reply = {
            let state = trace.borrow();
            let probe = decode_uncompressed(&state.accepted[probe_start..], FRAME)
                .map_err(show)?
                .ok_or("keepalive probe")?;
            assert_eq!(probe.id, 0x2d);
            assert_eq!(probe.payload.len(), 8);
            input_frame(0x1c, probe.payload)?
        };
        trace.borrow_mut().incoming.push_back(reply.clone());
        assert!(matches!(
            done.poll_input().map_err(show)?,
            DiagnosticProgress::Input
        ));
        assert_eq!(
            done.packet().map_err(show)?.ok_or("keepalive reply")?.0,
            0x1c
        );
        done.consume_keepalive().map_err(show)?;
        assert!(done.packet().map_err(show)?.is_none());
        assert!(item_credit.is_some());
        assert_eq!(owner.v2_group_tick().map_err(show)?, source_tick + 1);
        assert_eq!(snapshot(&mut owner)?, after_earned);
        owner
            .check_v2_item_credit(
                item_credit
                    .as_ref()
                    .ok_or("same pending credit after heartbeat")?,
                &[&permit],
            )
            .map_err(show)?;
        let mut item_commit = Some(
            owner
                .prepare_v2_item_step(&mut item_credit, &[&permit])
                .map_err(show)?
                .commit(),
        );
        owner.finish_v2_item_step(&mut item_commit).map_err(show)?;
        assert!(item_credit.is_none() && item_commit.is_none());
        let after_item = snapshot(&mut owner)?;
        trace.borrow_mut().incoming.push_back(reply);
        done.poll_input().map_err(show)?;
        let retained = done
            .packet()
            .map_err(show)?
            .map(|(id, payload)| (id, payload.to_vec()));
        assert!(retained.is_some());
        assert!(matches!(
            done.consume_keepalive(),
            Err(DiagnosticError::Control(_))
        ));
        assert_eq!(
            done.packet()
                .map_err(show)?
                .map(|(id, payload)| (id, payload.to_vec())),
            retained
        );
        assert_eq!(snapshot(&mut owner)?, after_item);
        drop((done, owner, permit));
        stored::remove_fixture(&root)?;
    }
    Ok(())
}

#[test]
fn actual_partial_then_unknown_output_retains_offset_fence_and_model() -> Result<(), String> {
    let (root, mut owner, handle, bindings) = fixture(false)?;
    let before = snapshot(&mut owner)?;
    let trace = Rc::new(RefCell::new(Trace {
        unknown_after_first: true,
        ..Trace::default()
    }));
    let mut started = start(
        &mut owner,
        &handle,
        &bindings,
        Rc::clone(&trace),
        Duration::from_secs(20),
    )?;
    started.loading.poll_loading().map_err(show)?;
    assert_eq!(started.loading.position(), (0, 1));
    assert!(matches!(
        started.loading.poll_loading(),
        Err(DiagnosticError::Transport)
    ));
    assert_eq!(started.loading.position(), (0, 1));
    assert!(started.loading.faulted());
    let writes = trace.borrow().writes;
    assert!(started.loading.poll_loading().is_err());
    assert_eq!(trace.borrow().writes, writes);
    assert_eq!(trace.borrow().accepted.len(), 1);
    assert_eq!(snapshot(&mut owner)?, before);
    let frozen = started.loading.freeze();
    assert!(frozen.matches_terminal_resolver(&started.resolver));
    assert_eq!(frozen.position(), (0, 1));
    let mut handle = Some(handle);
    assert!(owner.activate_v2_play(&mut handle).is_err());
    assert!(handle.is_some());
    drop((frozen, owner, handle));
    stored::remove_fixture(&root)
}

#[test]
fn actual_completed_core_input_eof_and_malformed_are_sticky() -> Result<(), String> {
    for malformed in [false, true] {
        let (root, mut owner, handle, bindings) = fixture(false)?;
        let before = snapshot(&mut owner)?;
        let trace = Rc::new(RefCell::new(Trace {
            eof: !malformed,
            ..Trace::default()
        }));
        if malformed {
            trace.borrow_mut().incoming.push_back(vec![0]);
        }
        let started = start(
            &mut owner,
            &handle,
            &bindings,
            Rc::clone(&trace),
            Duration::from_secs(20),
        )?;
        let mut done = complete(started.loading)?;
        done.begin_play().map_err(show)?;
        let result = done.poll_input();
        if malformed {
            assert!(matches!(result, Err(DiagnosticError::Frame(_))));
        } else {
            assert!(matches!(result, Err(DiagnosticError::Eof)));
        }
        let reads = trace.borrow().reads;
        assert!(done.poll_input().is_err());
        assert!(done.packet().is_err());
        assert!(done.consume_packet().is_err());
        assert_eq!(trace.borrow().reads, reads);
        assert_eq!(trace.borrow().actions, 0);
        assert!(done.model_receipt().is_some());
        let frozen = done.freeze();
        assert!(frozen.input_faulted());
        assert!(frozen.matches_terminal_resolver(&started.resolver));
        assert_eq!(snapshot(&mut owner)?, before);
        drop((frozen, owner, handle));
        stored::remove_fixture(&root)?;
    }
    Ok(())
}

#[test]
fn actual_final_successful_write_crossing_deadline_retains_completion_without_play()
-> Result<(), String> {
    let (root, mut owner, handle, bindings) = fixture(false)?;
    let before = snapshot(&mut owner)?;
    let trace = Rc::new(RefCell::new(Trace::default()));
    let mut started = start(
        &mut owner,
        &handle,
        &bindings,
        Rc::clone(&trace),
        Duration::from_secs(2),
    )?;
    let expected: Vec<_> = started.frames.iter().flatten().copied().collect();
    let frames = started.frames.len();
    trace.borrow_mut().expire_after_bytes = Some((expected.len(), started.deadline));
    let mut expired = false;
    for _ in 0..4096 {
        match started.loading.poll_loading() {
            Ok(_) => {}
            Err(DiagnosticError::Expired) => {
                expired = true;
                break;
            }
            Err(error) => return Err(show(error)),
        }
    }
    assert!(expired, "final scripted write must report expiry");
    // The known final count must be applied before expiry is reported. The
    // cursor is complete, rather than rolled back to the last offered offset.
    assert_eq!(started.loading.position(), (frames, 0));
    assert!(!started.loading.faulted());
    assert_eq!(trace.borrow().accepted, expected);
    let writes = trace.borrow().writes;
    assert!(matches!(
        started.loading.poll_loading(),
        Err(DiagnosticError::Expired)
    ));
    assert_eq!(trace.borrow().writes, writes);
    let mut done = started
        .loading
        .finish()
        .map_err(|_| "completed segment retained as incomplete")?;
    assert_eq!(done.completion_counts(), (frames, expected.len()));
    assert!(done.matches_terminal_resolver(&started.resolver));
    let receipt = done.model_receipt().ok_or("retained local model receipt")? as *const _;
    assert!(matches!(done.begin_play(), Err(DiagnosticError::Expired)));
    assert_eq!(trace.borrow().begin, 0);
    assert!(done.poll_input().is_err());
    assert_eq!((trace.borrow().reads, trace.borrow().actions), (0, 0));
    assert_eq!(trace.borrow().writes, writes);
    assert_eq!(
        done.model_receipt().ok_or("receipt after expiry")? as *const _,
        receipt
    );
    let mut handle = Some(handle);
    assert!(owner.activate_v2_play(&mut handle).is_err());
    assert!(handle.is_some());
    assert_eq!(snapshot(&mut owner)?, before);
    let frozen = done.freeze();
    assert!(!frozen.play_attempted());
    assert!(frozen.matches_terminal_resolver(&started.resolver));
    drop((frozen, owner, handle));
    stored::remove_fixture(&root)
}

#[test]
fn actual_deadline_refuses_before_play_and_after_input_hook_without_more_reads()
-> Result<(), String> {
    for expire_in_hook in [false, true] {
        let (root, mut owner, handle, bindings) = fixture(false)?;
        let before = snapshot(&mut owner)?;
        let trace = Rc::new(RefCell::new(Trace::default()));
        // Deadline begins AFTER rendering the actual plan. Only these two
        // focused negative cases deliberately consume two seconds each.
        let started = start(
            &mut owner,
            &handle,
            &bindings,
            Rc::clone(&trace),
            Duration::from_secs(2),
        )?;
        let mut done = complete(started.loading)?;
        if expire_in_hook {
            done.begin_play().map_err(show)?;
            trace.borrow_mut().expire_in_action = Some(started.deadline);
            trace
                .borrow_mut()
                .incoming
                .push_back(input_frame(0x2c, &[])?);
            assert!(matches!(done.poll_input(), Err(DiagnosticError::Expired)));
            assert_eq!(trace.borrow().actions, 1);
        } else {
            wait_until(started.deadline);
            assert!(matches!(done.begin_play(), Err(DiagnosticError::Expired)));
            assert_eq!(trace.borrow().begin, 0);
        }
        let reads = trace.borrow().reads;
        assert!(done.poll_input().is_err());
        assert!(done.packet().is_err());
        assert!(done.consume_packet().is_err());
        assert_eq!(trace.borrow().reads, reads);
        let frozen = done.freeze();
        assert_eq!(frozen.has_pending_input(), expire_in_hook);
        assert!(frozen.matches_terminal_resolver(&started.resolver));
        assert_eq!(snapshot(&mut owner)?, before);
        drop((frozen, owner, handle));
        stored::remove_fixture(&root)?;
    }
    Ok(())
}
