//! Private lower-driver fixtures. No service UUID, native registry qualification,
//! confirmed directory durability or real-client acceptance is manufactured.
use super::*;
use ironleaf_host::session_authority::{AuthorityError, SessionAuthority};
use std::{
    fs,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
fn show(error: impl fmt::Debug) -> String {
    format!("{error:?}")
}
fn store() -> Result<HostStore, String> {
    let base = std::env::temp_dir();
    for _ in 0..32 {
        let path = base.join(format!(
            "ironleaf-controlled-{}-{}",
            std::process::id(),
            NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&path) {
            Ok(()) => {
                return HostStore::open(
                    &path,
                    ironleaf_storage::RecordLimits {
                        maximum_bytes: 1_048_576,
                        maximum_entries: 4096,
                    },
                )
                .map_err(show);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(show(error)),
        }
    }
    Err("bounded fixture root allocation exhausted".into())
}
#[test]
fn resident_borrow_rejects_wrong_identity_and_freeze_without_extracting_owner() -> Result<(), String>
{
    let (owner, policy) = saved_stamp_tests::fixture()?;
    let profile = owner.policy();
    let mut resident = ResidentSurvivalSession::adopt_initial(
        store()?,
        owner,
        policy,
        Instant::now() + Duration::from_secs(20),
    )
    .map_err(show)?;
    let before = SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    assert!(matches!(
        resident.borrow_checked([0; 16], profile),
        Err(AuthorityError::Identity)
    ));
    {
        let authority = resident.borrow_checked([92; 16], profile).map_err(show)?;
        authority.check_mutation().map_err(show)?;
        assert_eq!(
            SavedSourceStamp::observe(&authority.borrow_controlled_snapshot().map_err(show)?),
            before
        );
    }
    assert!(resident.parts.owner.is_some());
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    resident.parts.frozen = true;
    assert!(matches!(
        resident.borrow_checked([92; 16], profile),
        Err(AuthorityError::Frozen)
    ));
    assert!(resident.parts.owner.is_some());
    Ok(())
}

use ironleaf_host::{
    candidate_bootstrap::{
        BootstrapLimits, BootstrapSpec, CandidateBootstrap, MAXIMUM_BOOTSTRAP_BYTES,
    },
    candidate_chunk::{
        CHUNK_CELLS, CandidateChunkLimits, FINITE_CHUNK_COMPARISONS, FiniteCandidateChunkLimits,
    },
    diagnostic_connection::{BoundedConnection, DiagnosticProgress},
    gameplay_slice::{GameplaySliceLimits, MenuWireDeclaration},
    survival_projection::FiniteSurvivalBindings,
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{ControlledMiningRules, ControlledSurvivalConfig},
    mining_progress::MiningTiming,
    section_projection::{ProjectionCredits, StateMapping},
    survival_resources::{MaterialUnits, SurvivalResourceProfile},
};
use ironleaf_java::{
    configuration::ConfigurationLimits,
    configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
    driver::{BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult},
    gameplay::{self, GameplayLimits, PlayerAction, ServerboundGameplay, UseItemOn},
    gameplay_inventory::{self, ContainerContentEnvelope, InventoryLimits, InventoryStack},
    teleport::{self, TeleportAccept, TeleportLimits},
};
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::{Inventory, ItemId},
};
use ironleaf_wire::{
    frame::{FrameLimits, decode_uncompressed, encode_uncompressed},
    primitive::encode_varint,
};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
type Connection<'a> = BoundedConnection<Script, ResidentAuthority<'a>>;

#[test]
fn resident_binding_profile_preflight_preserves_state_and_rejects_mismatch() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let before = SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    let profile = resident.shared_snapshot().map_err(show)?.config().profile();
    let different =
        SurvivalResourceProfile::new(profile.items(), profile.states(), profile.rules(), 63)
            .map_err(show)?
            .with_protected_solid(BlockState(99))
            .map_err(show)?;
    let states: Vec<_> = [0, 10, 11, 12, 13, 14, 99]
        .map(|state| StateMapping {
            state: BlockState(state),
            external_id: state as i32,
        })
        .into();
    let ids = [101, 102, 103, 104, 105, 106, 107];
    let matching = FiniteSurvivalBindings::new(profile, ids, &states).map_err(show)?;
    let mismatching = FiniteSurvivalBindings::new(different, ids, &states).map_err(show)?;
    let generation = resident.last_confirmed_generation();
    {
        let authority = resident
            .borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60)
            .map_err(show)?;
        authority.check_binding_profile(&matching).map_err(show)?;
        assert!(matches!(
            authority.check_binding_profile(&mismatching),
            Err(AuthorityError::Policy)
        ));
        assert_eq!(
            SavedSourceStamp::observe(&authority.borrow_controlled_snapshot().map_err(show)?),
            before
        );
    }
    assert_eq!(resident.last_confirmed_generation(), generation);
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    resident.parts.frozen = true;
    assert!(matches!(
        resident.borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60),
        Err(AuthorityError::Frozen)
    ));
    Ok(())
}

fn position(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn earned_resident() -> Result<ResidentSurvivalSession, String> {
    earned_resident_with_delayed(false)
}
fn earned_resident_with_delayed(delayed: bool) -> Result<ResidentSurvivalSession, String> {
    earned_resident_from_source(
        delayed,
        &[(1, 1, 2), (1, 2, 2), (2, 1, 1)],
        &[(3, 1, 2), (3, 2, 2), (3, 1, 3), (3, 1, 1)],
    )
}
fn earned_resident_from_source(
    delayed: bool,
    logs: &[(u8, i32, u8)],
    stone: &[(u8, i32, u8)],
) -> Result<ResidentSurvivalSession, String> {
    earned_resident_from_source_with_store(delayed, logs, stone, store)
}
fn earned_resident_from_source_with_store(
    delayed: bool,
    logs: &[(u8, i32, u8)],
    stone: &[(u8, i32, u8)],
    make_store: impl FnOnce() -> Result<HostStore, String>,
) -> Result<ResidentSurvivalSession, String> {
    let items = SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    };
    let profile = SurvivalResourceProfile::new(
        items,
        [0, 10, 11, 12, 13, 14].map(BlockState),
        RecipeRules::new(11, 19, 23).map_err(show)?,
        64,
    )
    .map_err(show)?
    .with_protected_solid(BlockState(99))
    .map_err(show)?;
    let timing = MiningTiming::new(1, 1).map_err(show)?;
    let timing = if delayed {
        timing.with_delayed_completion(2, 2).map_err(show)?
    } else {
        timing
    };
    let config = ControlledSurvivalConfig::new(profile).with_mining(ControlledMiningRules {
        log: timing,
        wooden_stone: timing,
        stone_stone: timing,
        pickup_delay: 0,
    });
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 15,
    };
    let protected: Vec<_> = (0..16)
        .flat_map(|x| (0..16).map(move |z| (LocalBlockPos { x, y: 0, z }, BlockState(99))))
        .filter(|(p, _)| !logs.contains(&(p.x, p.y, p.z)))
        .collect();
    let mut entries = protected.clone();
    entries.extend(
        logs.iter()
            .map(|&(x, y, z)| (LocalBlockPos { x, y, z }, BlockState(10))),
    );
    entries.extend(
        stone
            .iter()
            .map(|&(x, y, z)| (LocalBlockPos { x, y, z }, BlockState(11))),
    );
    entries.sort_by_key(|entry| entry.0);
    let source_budget = entries
        .iter()
        .try_fold(MaterialUnits::default(), |sum, (_, state)| {
            let units = profile.block_units(*state);
            Ok::<_, String>(MaterialUnits {
                wood: sum
                    .wood
                    .checked_add(units.wood)
                    .ok_or("source wood overflow")?,
                stone: sum
                    .stone
                    .checked_add(units.stone)
                    .ok_or("source stone overflow")?,
            })
        })?;
    let editor = ChunkEditor::new(
        ironleaf_world::ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    let mut owner = FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: position(2, 1, 2),
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context,
        config,
    )
    .map_err(show)?;
    let motion = MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?;
    owner.enable_motion(motion).map_err(show)?;
    let owner = SliceHost::from_controlled_owner(owner)
        .map_err(|_| "controlled adoption")?
        .with_policy(ironleaf_session_policy::SessionPolicy::Railway60)
        .map_err(show)?;
    let (_, template) = saved_stamp_tests::fixture()?;
    let policy = SurvivalSessionPolicy::try_new(
        TrustedBridgeInput {
            world_id: [91; 16],
            identity: [92; 16],
            rule_binding: [93; 16],
            config,
            context,
            chunk: ChunkPos { x: 0, z: 0 },
            source_budget,
        },
        &protected,
        template.limits,
        Some(motion),
    )
    .map_err(show)?;
    assert_eq!(
        owner
            .borrow_controlled_snapshot()
            .map_err(show)?
            .resources()
            .source,
        source_budget
    );
    ResidentSurvivalSession::adopt_initial(
        make_store()?,
        owner,
        policy,
        Instant::now() + Duration::from_secs(20),
    )
    .map_err(show)
}
fn inventory_limits() -> InventoryLimits {
    InventoryLimits {
        maximum_payload_bytes: 512,
    }
}
fn exchange() -> Result<ConfigurationExchange, String> {
    let nbt = ironleaf_nbt::NbtLimits {
        maximum_bytes: 512,
        maximum_depth: 8,
        maximum_tags: 64,
        maximum_collection_length: 64,
        maximum_string_bytes: 256,
    };
    let limits = ExchangeLimits {
        frame: FrameLimits {
            maximum_body_bytes: 1024,
            maximum_length_prefix_bytes: 3,
        },
        simple: ConfigurationLimits {
            maximum_payload_bytes: 1024,
            maximum_rest_bytes: 1024,
            maximum_cookie_bytes: 512,
            maximum_list_entries: 64,
        },
        nested: NestedLimits {
            maximum_payload_bytes: 1024,
            maximum_entries: 64,
            maximum_text_bytes: 512,
            maximum_nbt_bytes: 512,
            maximum_nbt_nodes: 64,
            maximum_work_units: 100000,
            nbt,
        },
        maximum_plan_frames: 32,
        maximum_queued_bytes: 1024,
        maximum_inbound_frames: 64,
        maximum_validation_work: 1048576,
    };
    let packet = configuration_nested::decode_clientbound(
        7,
        &[1, b'r', 1, 1, b'a', 1, 10, 0],
        limits.nested,
    )
    .map_err(show)?;
    ConfigurationExchange::new(&[CandidateConfigurationPayload::Nested(packet)], limits)
        .map_err(show)
}
#[derive(Default)]
struct Trace {
    incoming: VecDeque<Vec<u8>>,
    output: Vec<u8>,
    write_cap: usize,
    fail_writes: bool,
    eof: bool,
    actions: usize,
    play: usize,
}
struct Script(Rc<RefCell<Trace>>);
impl CandidateTransport for Script {
    fn read(&mut self, to: &mut [u8]) -> Result<ReadResult, TransportFault> {
        let mut trace = self.0.borrow_mut();
        let Some(mut bytes) = trace.incoming.pop_front() else {
            return Ok(if trace.eof {
                ReadResult::Eof
            } else {
                ReadResult::Pending
            });
        };
        let n = to.len().min(bytes.len()).min(3);
        to[..n].copy_from_slice(&bytes[..n]);
        bytes.drain(..n);
        if !bytes.is_empty() {
            trace.incoming.push_front(bytes);
        }
        Ok(ReadResult::Bytes(n))
    }
    fn write(&mut self, bytes: &[u8]) -> Result<WriteResult, TransportFault> {
        let mut trace = self.0.borrow_mut();
        if trace.fail_writes {
            return Err(TransportFault);
        }
        let n = bytes.len().min(trace.write_cap);
        if n == 0 {
            return Ok(WriteResult::Pending);
        }
        trace.output.extend_from_slice(&bytes[..n]);
        Ok(WriteResult::Bytes(n))
    }
}
impl BoundedTransport for Script {
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        self.0.borrow_mut().play += 1;
        Ok(())
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        self.0.borrow_mut().actions += 1;
        Ok(())
    }
}
fn pump(connection: &mut Connection<'_>) -> Result<(), String> {
    for _ in 0..4096 {
        if matches!(
            connection.poll().map_err(show)?,
            DiagnosticProgress::Pending
        ) && connection.diagnostics().buffered_input_bytes == 0
            && connection.observation().pending_output_bytes == 0
            && connection.bootstrap().gameplay().queued_outputs() == 0
        {
            return Ok(());
        }
    }
    Err(format!(
        "bounded controlled framed pump exhausted: {:?}, {:?}",
        connection.observation(),
        connection.diagnostics()
    ))
}
fn inject(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    id: i32,
    payload: &[u8],
) -> Result<(), String> {
    trace.borrow_mut().incoming.push_back(
        encode_uncompressed(
            id,
            payload,
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?,
    );
    pump(connection).map_err(|error| format!("frame {id}: {error}"))
}
fn connect(
    resident: &mut ResidentSurvivalSession,
) -> Result<(Connection<'_>, Rc<RefCell<Trace>>), String> {
    #[cfg(feature = "native-http")]
    {
        connect_impl(resident, None)
    }
    #[cfg(not(feature = "native-http"))]
    {
        connect_impl(resident)
    }
}
fn connect_impl(
    resident: &mut ResidentSurvivalSession,
    #[cfg(feature = "native-http")] arm: Option<crate::controlled_resident_loop::ReleaseArm>,
) -> Result<(Connection<'_>, Rc<RefCell<Trace>>), String> {
    let profile = resident.shared_snapshot().map_err(show)?.config().profile();
    let states: Vec<_> = [0, 10, 11, 12, 13, 14, 99]
        .map(|state| StateMapping {
            state: BlockState(state),
            external_id: state as i32,
        })
        .into();
    let bindings =
        FiniteSurvivalBindings::new(profile, [101, 102, 103, 104, 105, 106, 107], &states)
            .map_err(show)?;
    let authority = resident
        .borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60)
        .map_err(show)?;
    #[cfg(feature = "native-http")]
    let authority = {
        let mut authority = authority;
        if let Some(arm) = arm {
            authority.attach_test_arm(arm).map_err(show)?;
        }
        authority
    };
    let bootstrap = CandidateBootstrap::new_controlled_motion(
        authority,
        bindings,
        MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?,
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 0,
        },
        BootstrapLimits {
            maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
            chunk: CandidateChunkLimits {
                maximum_output_bytes: 131072,
                maximum_cells: CHUNK_CELLS,
                maximum_comparisons: 196608,
            },
            gameplay: GameplaySliceLimits {
                gameplay: GameplayLimits {
                    maximum_payload_bytes: 64,
                },
                inventory: inventory_limits(),
            },
        },
        FiniteCandidateChunkLimits {
            maximum_output_bytes: 131072,
            maximum_cells: CHUNK_CELLS,
            maximum_comparisons: FINITE_CHUNK_COMPARISONS,
        },
        &mut ProjectionCredits {
            cells: CHUNK_CELLS,
            comparisons: FINITE_CHUNK_COMPARISONS,
        },
    )
    .map_err(show)?;
    let trace = Rc::new(RefCell::new(Trace {
        write_cap: 257,
        ..Trace::default()
    }));
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange()?,
        bootstrap,
        Instant::now() + Duration::from_secs(77),
    )
    .map_err(show)?;
    pump(&mut connection)?;
    inject(&mut connection, &trace, 7, &[0])?;
    inject(&mut connection, &trace, 3, &[])?;
    inject(&mut connection, &trace, 0x0b, &1f32.to_be_bytes())?;
    inject(&mut connection, &trace, 0x2c, &[])?;
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial position")?;
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut connection, &trace, teleport::ACCEPT_ID, ack.as_bytes())?;
    assert!(connection.bootstrap().ready_for_actions());
    assert_eq!(trace.borrow().play, 1);
    Ok((connection, trace))
}

#[cfg(feature = "native-http")]
#[test]
fn preattachment_arm_loss_disarms_without_freezing() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let (receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(30));
    resident.reserve_release_arm(&arm).map_err(show)?;
    assert!(resident.is_frozen());
    drop(arm);
    drop(receiver);
    assert!(!resident.is_frozen());
    assert_eq!(resident.outcome(), PublicationOutcome::NeverAttempted);
    assert_eq!(resident.last_confirmed_generation(), None);
    Ok(())
}

#[cfg(feature = "native-http")]
#[test]
fn attached_authority_drop_freezes_without_checkpoint() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let (receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(30));
    let (connection, _trace) = connect_impl(&mut resident, Some(arm))?;
    drop(connection);
    drop(receiver);
    assert!(resident.is_frozen());
    assert_eq!(resident.outcome(), PublicationOutcome::ReleaseAbandoned);
    assert_eq!(resident.last_confirmed_generation(), None);
    assert!(matches!(
        resident.controlled_request(),
        Err(SessionError::Frozen)
    ));
    Ok(())
}

#[cfg(feature = "native-http")]
#[test]
fn armed_raw_end_cannot_checkpoint_or_release() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let (receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(30));
    {
        let mut authority = resident
            .borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60)
            .map_err(show)?;
        authority.attach_test_arm(arm).map_err(show)?;
        assert!(matches!(
            SessionAuthority::end_controlled_connection(&mut authority),
            Err(AuthorityError::Policy)
        ));
    }
    drop(receiver);
    assert!(resident.is_frozen());
    assert_eq!(resident.last_confirmed_generation(), None);
    Ok(())
}

#[cfg(feature = "native-http")]
#[test]
fn actual_closed_release_checkpoints_or_preserves_unconfirmed_custody() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let (receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(30));
    let (connection, _trace) = connect_impl(&mut resident, Some(arm))?;
    let (mut connection, error) = connection
        .release_closed()
        .err()
        .ok_or("open release succeeded")?;
    assert!(error.is_none());
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    let delivered = receiver.take().ok_or("missing checkpoint result")?;
    #[cfg(unix)]
    {
        let ticket = delivered.map_err(show)?;
        assert!(resident.is_frozen());
        // This lower-driver fixture has no authenticated admission owner. It
        // cannot perform fused retirement; dropping the ticket stays fenced.
        drop(ticket);
        assert!(resident.last_confirmed_generation().is_some());
        assert!(resident.is_frozen());
    }
    #[cfg(not(unix))]
    {
        assert!(matches!(delivered, Err(SessionError::Unconfirmed)));
        assert!(resident.is_frozen());
        assert_eq!(resident.last_confirmed_generation(), None);
    }
    Ok(())
}

#[cfg(all(feature = "native-http", unix))]
#[test]
fn receiver_loss_after_checkpoint_blocks_reuse() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let (receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(30));
    let (mut connection, _trace) = connect_impl(&mut resident, Some(arm))?;
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    assert!(resident.last_confirmed_generation().is_some());
    drop(receiver);
    assert!(resident.is_frozen());
    assert!(matches!(
        resident.controlled_request(),
        Err(SessionError::Frozen)
    ));
    Ok(())
}

#[cfg(all(feature = "native-http", unix))]
#[test]
fn delivered_ticket_loss_blocks_same_resident_reuse() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let (receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(30));
    let (mut connection, _trace) = connect_impl(&mut resident, Some(arm))?;
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    let ticket = receiver
        .take()
        .ok_or("missing checkpoint result")?
        .map_err(show)?;
    drop(ticket);
    assert!(resident.is_frozen());
    assert!(matches!(
        resident.controlled_request(),
        Err(SessionError::Frozen)
    ));
    assert!(matches!(
        resident.checkpoint(Instant::now() + Duration::from_secs(30)),
        Err(SessionError::Frozen)
    ));
    Ok(())
}

#[cfg(all(feature = "native-http", unix))]
#[test]
fn actual_release_ticket_rejects_different_resident() -> Result<(), String> {
    let mut original = earned_resident()?;
    let other = earned_resident()?;
    let (receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(30));
    let binding = arm.state().clone();
    let (mut connection, _trace) = connect_impl(&mut original, Some(arm))?;
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    let ticket = receiver
        .take()
        .ok_or("missing checkpoint result")?
        .map_err(show)?;
    // No admission owner is fabricated here: the permit only exposes the
    // resident-side rejection and cannot finish or retire anything.
    assert!(matches!(
        other.begin_delivery_retirement(
            &ticket,
            &binding,
            crate::session_pipeline::test_retirement_permit(),
        ),
        Err(SessionError::Policy)
    ));
    drop(ticket);
    assert!(original.is_frozen());
    assert!(!other.is_frozen());
    Ok(())
}

fn content(trace: &Rc<RefCell<Trace>>) -> Result<ContainerContentEnvelope, String> {
    let trace = trace.borrow();
    let mut bytes = &trace.output[..];
    let mut latest = None;
    while !bytes.is_empty() {
        let frame = decode_uncompressed(
            bytes,
            FrameLimits {
                maximum_body_bytes: 262144,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("partial server frame")?;
        if frame.id == 0x12 {
            latest = Some(
                gameplay_inventory::decode_container_content(frame.payload, inventory_limits())
                    .map_err(show)?,
            );
        }
        bytes = &bytes[frame.consumed..];
    }
    latest.ok_or("no inventory content".into())
}
fn varint(bytes: &mut Vec<u8>, value: i32) {
    let (encoded, n) = encode_varint(value);
    bytes.extend_from_slice(&encoded[..n]);
}
fn hashed(bytes: &mut Vec<u8>, stack: Option<InventoryStack>) {
    let Some(stack) = stack else {
        bytes.push(0);
        return;
    };
    bytes.push(1);
    varint(bytes, stack.item_id);
    varint(bytes, i32::from(stack.count));
    varint(bytes, i32::from(stack.damage.is_some()));
    if let Some(damage) = stack.damage {
        varint(bytes, 3);
        bytes.extend_from_slice(
            &ironleaf_java::play_inventory_request::damage_hash(damage).to_be_bytes(),
        );
    }
    varint(bytes, 0);
}
fn item(id: i32, count: u8) -> Option<InventoryStack> {
    Some(InventoryStack {
        item_id: id,
        count,
        damage: None,
    })
}
fn click(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    slot: i16,
    button: i8,
    mode: i32,
    edits: &[(usize, Option<InventoryStack>)],
    cursor: Option<InventoryStack>,
) -> Result<Vec<u8>, String> {
    let before = content(trace)?;
    let (bytes, expected) = predicted_click(&before, slot, button, mode, edits, cursor);
    inject(connection, trace, 0x12, &bytes)?;
    let actual = content(trace)?;
    assert_eq!(actual.container_id, before.container_id);
    assert_eq!(
        actual.content.slots, expected.slots,
        "click slot{slot} mode{mode}"
    );
    assert_eq!(actual.content.carried, cursor);
    Ok(bytes)
}
fn predicted_click(
    before: &ContainerContentEnvelope,
    slot: i16,
    button: i8,
    mode: i32,
    edits: &[(usize, Option<InventoryStack>)],
    cursor: Option<InventoryStack>,
) -> (Vec<u8>, gameplay_inventory::ContainerContent) {
    let mut expected = before.content.clone();
    for &(slot, stack) in edits {
        expected.slots[slot] = stack;
    }
    expected.carried = cursor;
    let mut bytes = Vec::new();
    varint(&mut bytes, before.container_id);
    varint(&mut bytes, before.content.state_id);
    bytes.extend_from_slice(&slot.to_be_bytes());
    bytes.push(button as u8);
    varint(&mut bytes, mode);
    let changed: Vec<_> = before
        .content
        .slots
        .iter()
        .zip(expected.slots)
        .enumerate()
        .filter(|(_, (a, b))| **a != *b)
        .map(|(slot, (_, stack))| (slot, stack))
        .collect();
    varint(&mut bytes, changed.len() as i32);
    for (slot, stack) in changed {
        bytes.extend_from_slice(&(slot as i16).to_be_bytes());
        hashed(&mut bytes, stack);
    }
    hashed(&mut bytes, cursor);
    (bytes, expected)
}
fn gameplay(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    value: ServerboundGameplay,
) -> Result<(), String> {
    let payload = gameplay::encode_serverbound(
        &value,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    inject(connection, trace, value.id(), payload.as_bytes())
}
fn mine(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    target: BlockPos,
    sequence: &mut i32,
) -> Result<(), String> {
    let packed =
        ironleaf_java::packed_position::pack(target.x, target.y, target.z).map_err(show)?;
    *sequence += 1;
    gameplay(
        connection,
        trace,
        ServerboundGameplay::Action(PlayerAction {
            action: 0,
            packed_position: packed,
            face: 1,
            sequence: *sequence,
        }),
    )?;
    connection.tick().map_err(show)?;
    pump(connection)?;
    *sequence += 1;
    gameplay(
        connection,
        trace,
        ServerboundGameplay::Action(PlayerAction {
            action: 3,
            packed_position: packed,
            face: 1,
            sequence: *sequence,
        }),
    )?;
    connection.tick().map_err(show)?;
    pump(connection)?;
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(view.world().block(target).map_err(show)?, BlockState(0));
    assert!(view.ground().items().is_empty());
    Ok(())
}
fn place(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    target: BlockPos,
    sequence: &mut i32,
) -> Result<(), String> {
    *sequence += 1;
    gameplay(
        connection,
        trace,
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 0,
            packed_position: ironleaf_java::packed_position::pack(target.x, target.y, target.z)
                .map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: *sequence,
        }),
    )
}
fn close_menu(connection: &mut Connection<'_>, trace: &Rc<RefCell<Trace>>) -> Result<(), String> {
    let mut bytes = Vec::new();
    varint(&mut bytes, content(trace)?.container_id);
    inject(connection, trace, 0x13, &bytes)
}

fn earn_table(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    sequence: &mut i32,
) -> Result<(), String> {
    for p in [position(1, 1, 2), position(1, 2, 2), position(2, 1, 1)] {
        mine(connection, trace, p, sequence)?;
    }
    assert_eq!(content(trace)?.content.slots[36], item(101, 3));
    click(connection, trace, 36, 0, 0, &[(36, None)], item(101, 3))?;
    click(
        connection,
        trace,
        1,
        0,
        0,
        &[(1, item(101, 3)), (0, item(102, 4))],
        None,
    )?;
    for remaining in [2, 1, 0] {
        click(
            connection,
            trace,
            0,
            0,
            0,
            &[
                (
                    1,
                    if remaining == 0 {
                        None
                    } else {
                        item(101, remaining)
                    },
                ),
                (0, if remaining == 0 { None } else { item(102, 4) }),
            ],
            item(102, (3 - remaining) * 4),
        )?;
    }
    click(connection, trace, 36, 0, 0, &[(36, item(102, 12))], None)?;
    // Two planks -> four sticks. Four further planks -> one table.
    click(connection, trace, 36, 0, 0, &[(36, None)], item(102, 12))?;
    // The earned full progression now uses an actual right-drag recipe input
    // transaction: intent packets own nothing, END inserts exactly two planks.
    drag_intent(connection, trace, -999, 4)?;
    for slot in [1, 3] {
        drag_intent(connection, trace, slot, 5)?;
    }
    click(
        connection,
        trace,
        -999,
        6,
        5,
        &[(1, item(102, 1)), (3, item(102, 1)), (0, item(103, 4))],
        item(102, 10),
    )?;
    click(connection, trace, 36, 0, 0, &[(36, item(102, 10))], None)?;
    click(
        connection,
        trace,
        0,
        0,
        0,
        &[(1, None), (3, None), (0, None)],
        item(103, 4),
    )?;
    click(connection, trace, 37, 0, 0, &[(37, item(103, 4))], None)?;
    click(connection, trace, 36, 0, 0, &[(36, None)], item(102, 10))?;
    for cell in 1..=4 {
        let mut edits = vec![(cell, item(102, 1))];
        if cell == 4 {
            edits.push((0, item(104, 1)));
        }
        click(
            connection,
            trace,
            cell as i16,
            1,
            0,
            &edits,
            item(102, 10 - cell as u8),
        )?;
    }
    click(connection, trace, 36, 0, 0, &[(36, item(102, 6))], None)?;
    click(
        connection,
        trace,
        0,
        0,
        0,
        &[(0, None), (1, None), (2, None), (3, None), (4, None)],
        item(104, 1),
    )?;
    click(connection, trace, 38, 0, 0, &[(38, item(104, 1))], None)?;
    gameplay(connection, trace, ServerboundGameplay::SelectedSlot(2))?;
    place(connection, trace, position(2, 0, 3), sequence)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?
            .world()
            .block(position(2, 1, 3))
            .map_err(show)?,
        BlockState(14)
    );
    Ok(())
}
#[test]
fn framed_empty_inventory_earns_both_pickaxes_builds_and_reconnects_same_resident()
-> Result<(), String> {
    let mut resident = earned_resident()?;
    let mut sequence = 0;
    let (mut connection, trace) = connect(&mut resident)?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?
            .actor()
            .inventory
            .slots()
            .iter()
            .all(Option::is_none)
    );
    earn_table(&mut connection, &trace, &mut sequence)?;
    // Empty main hand opens the actual placed table, then consumes a 3x3 recipe.
    place(&mut connection, &trace, position(2, 1, 3), &mut sequence)?;
    assert!(content(&trace)?.container_id > 0);
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, None)],
        item(102, 6),
    )?;
    for cell in 1..=3 {
        click(
            &mut connection,
            &trace,
            cell,
            1,
            0,
            &[(cell as usize, item(102, 1))],
            item(102, 6 - cell as u8),
        )?;
    }
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, item(102, 3))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        38,
        0,
        0,
        &[(38, None)],
        item(103, 4),
    )?;
    click(
        &mut connection,
        &trace,
        5,
        1,
        0,
        &[(5, item(103, 1))],
        item(103, 3),
    )?;
    click(
        &mut connection,
        &trace,
        8,
        1,
        0,
        &[(8, item(103, 1)), (0, item(106, 1))],
        item(103, 2),
    )?;
    click(
        &mut connection,
        &trace,
        38,
        0,
        0,
        &[(38, item(103, 2))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        0,
        0,
        0,
        &[
            (0, None),
            (1, None),
            (2, None),
            (3, None),
            (5, None),
            (8, None),
        ],
        item(106, 1),
    )?;
    click(
        &mut connection,
        &trace,
        40,
        0,
        0,
        &[(40, item(106, 1))],
        None,
    )?;
    close_menu(&mut connection, &trace)?;
    assert_eq!(content(&trace)?.container_id, 0);
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(3),
    )?;
    for p in [position(3, 1, 2), position(3, 2, 2), position(3, 1, 3)] {
        mine(&mut connection, &trace, p, &mut sequence)?;
    }
    assert_eq!(content(&trace)?.content.slots[38], item(105, 3));
    assert_eq!(
        content(&trace)?.content.slots[39],
        Some(InventoryStack {
            item_id: 106,
            count: 1,
            damage: Some(3)
        })
    );
    place(&mut connection, &trace, position(2, 1, 3), &mut sequence)?;
    click(
        &mut connection,
        &trace,
        39,
        0,
        0,
        &[(39, None)],
        item(105, 3),
    )?;
    for cell in 1..=3 {
        click(
            &mut connection,
            &trace,
            cell,
            1,
            0,
            &[(cell as usize, item(105, 1))],
            if cell == 3 {
                None
            } else {
                item(105, 3 - cell as u8)
            },
        )?;
    }
    click(
        &mut connection,
        &trace,
        38,
        0,
        0,
        &[(38, None)],
        item(103, 2),
    )?;
    click(
        &mut connection,
        &trace,
        5,
        1,
        0,
        &[(5, item(103, 1))],
        item(103, 1),
    )?;
    click(
        &mut connection,
        &trace,
        8,
        1,
        0,
        &[(8, item(103, 1)), (0, item(107, 1))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        0,
        0,
        0,
        &[
            (0, None),
            (1, None),
            (2, None),
            (3, None),
            (5, None),
            (8, None),
        ],
        item(107, 1),
    )?;
    click(
        &mut connection,
        &trace,
        41,
        0,
        0,
        &[(41, item(107, 1))],
        None,
    )?;
    close_menu(&mut connection, &trace)?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(4),
    )?;
    mine(&mut connection, &trace, position(3, 1, 1), &mut sequence)?;
    assert_eq!(content(&trace)?.content.slots[37], item(105, 1));
    assert_two_hand_swaps(&mut connection, &trace)?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(3),
    )?;
    assert_two_hand_swaps(&mut connection, &trace)?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    let support = position(2, 0, 4);
    let target = position(2, 1, 4);
    let before_world = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?
        .world()
        .capture_projection_source(4096)
        .map_err(show)?;
    let placement_output_start = trace.borrow().output.len();
    place(&mut connection, &trace, support, &mut sequence)?;
    let output = trace.borrow();
    let mut bytes = &output.output[placement_output_start..];
    let mut updates = Vec::new();
    while !bytes.is_empty() {
        let frame = decode_uncompressed(
            bytes,
            FrameLimits {
                maximum_body_bytes: 262144,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("partial placement frame")?;
        if frame.id == 0x08 {
            if let gameplay::ClientboundGameplay::BlockUpdate {
                packed_position,
                state_id,
            } = gameplay::decode_clientbound(
                frame.id,
                frame.payload,
                GameplayLimits {
                    maximum_payload_bytes: 64,
                },
            )
            .map_err(show)?
            {
                updates.push((packed_position, state_id));
            }
        }
        bytes = &bytes[frame.consumed..];
    }
    assert_eq!(
        updates,
        vec![(
            ironleaf_java::packed_position::pack(target.x, target.y, target.z).map_err(show)?,
            12
        )]
    );
    drop(output);
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(view.world().block(support).map_err(show)?, BlockState(99));
    assert_eq!(view.world().block(target).map_err(show)?, BlockState(12));
    let after_world = view.world().capture_projection_source(4096).map_err(show)?;
    assert_eq!(after_world.entries.len(), before_world.entries.len() + 1);
    for &(cell, state) in &before_world.entries {
        assert_eq!(
            after_world
                .entries
                .iter()
                .find(|entry| entry.0 == cell)
                .map(|entry| entry.1),
            Some(state)
        );
    }
    assert_eq!(view.actor().inventory.slots()[1], None);
    assert_eq!(view.actor().inventory.slots()[2], None);
    assert_eq!(
        view.actor().inventory.slots()[3]
            .and_then(|stack| stack.wear())
            .map(|wear| wear.damage()),
        Some(3)
    );
    assert_eq!(
        view.actor().inventory.slots()[4]
            .and_then(|stack| stack.wear())
            .map(|wear| wear.damage()),
        Some(1)
    );
    let before = SavedSourceStamp::observe(&view);
    drop(view);
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    assert!(resident.parts.owner.is_some());
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    let (mut reconnected, retrace) = connect(&mut resident)?;
    let view = reconnected
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(
        view.world().capture_projection_source(4096).map_err(show)?,
        after_world
    );
    assert_eq!(view.actor().inventory.slots()[2], None);
    assert_eq!(
        view.actor().inventory.slots()[0].map(|stack| stack.count()),
        Some(3)
    );
    assert_eq!(
        content(&retrace)?.content.slots[40],
        Some(InventoryStack {
            item_id: 107,
            count: 1,
            damage: Some(1)
        })
    );
    drop(view);
    reconnected.close();
    reconnected
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    // Original checkpoint path: Windows must report unconfirmed directory
    // durability and freeze, rather than fabricate a confirmed reopen proof.
    let checkpoint = resident.checkpoint(Instant::now() + Duration::from_secs(20));
    #[cfg(windows)]
    {
        assert!(matches!(checkpoint, Err(SessionError::Unconfirmed)));
        assert!(resident.is_frozen());
    }
    #[cfg(not(windows))]
    {
        checkpoint.map_err(show)?;
    }
    Ok(())
}

fn unchanged_click(content: &ContainerContentEnvelope, slot: i16, state: i32) -> Vec<u8> {
    let mut bytes = Vec::new();
    varint(&mut bytes, content.container_id);
    varint(&mut bytes, state);
    bytes.extend_from_slice(&slot.to_be_bytes());
    bytes.push(0);
    varint(&mut bytes, 0);
    varint(&mut bytes, 0);
    hashed(&mut bytes, content.content.carried);
    bytes
}
#[test]
fn framed_refusal_replay_and_future_state_resync_without_model_mutation() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    let initial = SavedSourceStamp::observe(
        &connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?,
    );
    // Deliberately wrong full prediction: empty hotbar cannot provide a log.
    let before = content(&trace)?;
    let mut wrong = Vec::new();
    varint(&mut wrong, 0);
    varint(&mut wrong, before.content.state_id);
    wrong.extend_from_slice(&36i16.to_be_bytes());
    wrong.push(0);
    varint(&mut wrong, 0);
    varint(&mut wrong, 0);
    hashed(&mut wrong, item(101, 1));
    inject(&mut connection, &trace, 0x12, &wrong)?;
    assert_eq!(
        connection.bootstrap().gameplay().last_inventory_refusal(),
        Some(ironleaf_host::gameplay_slice::InventoryRefusal::PredictionMismatch)
    );
    assert_eq!(
        SavedSourceStamp::observe(
            &connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        initial
    );
    let refused = content(&trace)?;
    assert!(refused.content.state_id > before.content.state_id);
    // A legitimate empty click establishes the original bounded replay key.
    let packet = unchanged_click(&refused, 36, refused.content.state_id);
    inject(&mut connection, &trace, 0x12, &packet)?;
    let committed = SavedSourceStamp::observe(
        &connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?,
    );
    inject(&mut connection, &trace, 0x12, &packet)?;
    assert_eq!(
        connection.bootstrap().gameplay().last_inventory_refusal(),
        Some(ironleaf_host::gameplay_slice::InventoryRefusal::Replay)
    );
    assert_eq!(
        SavedSourceStamp::observe(
            &connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        committed
    );
    let current = content(&trace)?;
    let future = unchanged_click(&current, 36, current.content.state_id + 10);
    inject(&mut connection, &trace, 0x12, &future)?;
    assert_eq!(
        connection.bootstrap().gameplay().last_inventory_refusal(),
        Some(ironleaf_host::gameplay_slice::InventoryRefusal::FutureState)
    );
    assert_eq!(
        SavedSourceStamp::observe(
            &connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        committed
    );
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    Ok(())
}
#[test]
fn framed_eof_retains_table_and_cursor_then_recovery_only_withdraws_before_close()
-> Result<(), String> {
    let mut resident = earned_resident()?;
    let mut sequence = 0;
    let (mut connection, trace) = connect(&mut resident)?;
    earn_table(&mut connection, &trace, &mut sequence)?;
    place(&mut connection, &trace, position(2, 1, 3), &mut sequence)?;
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, None)],
        item(102, 6),
    )?;
    for (index, cell) in [1, 2, 4, 5].into_iter().enumerate() {
        let mut edits = vec![(cell, item(102, 1))];
        if cell == 5 {
            edits.push((0, item(104, 1)));
        }
        click(
            &mut connection,
            &trace,
            cell as i16,
            1,
            0,
            &edits,
            item(102, 5 - index as u8),
        )?;
    }
    let request = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?
        .menu()
        .revision();
    let before = SavedSourceStamp::observe(
        &connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?,
    );
    trace.borrow_mut().eof = true;
    for _ in 0..16 {
        if connection.is_closed() {
            break;
        }
        match connection.poll() {
            Ok(_) => {}
            Err(ironleaf_host::diagnostic_connection::DiagnosticError::Eof) => {}
            Err(error) => return Err(show(error)),
        }
    }

    assert!(connection.is_closed());
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    let retained = resident.shared_snapshot().map_err(show)?;
    assert_eq!(
        retained.context(),
        ironleaf_integration::fractional_survival::ControlledMenuContext::RetainedTable
    );
    assert_eq!(retained.menu().revision(), request);
    assert_eq!(SavedSourceStamp::observe(&retained), before);
    drop(retained);
    let (mut recovery, retrace) = connect(&mut resident)?;
    let initial = content(&retrace)?;
    assert!(initial.container_id > 0);
    assert_eq!(initial.content.slots[0], None);
    assert_eq!(initial.content.carried, item(102, 2));
    for cell in [1, 2, 4, 5] {
        assert_eq!(initial.content.slots[cell], item(102, 1));
    }
    // Correct would-be insertion prediction: ordinary left click would merge
    // cursor2 into input1 to make3. Recovery itself must refuse that candidate.
    let insertion = predicted_click(&content(&retrace)?, 1, 0, 0, &[(1, item(102, 3))], None).0;
    inject(&mut recovery, &retrace, 0x12, &insertion)?;
    assert_eq!(
        recovery.bootstrap().gameplay().last_inventory_refusal(),
        Some(ironleaf_host::gameplay_slice::InventoryRefusal::RecoveryPolicy)
    );
    assert_eq!(
        SavedSourceStamp::observe(
            &recovery
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        before
    );
    // Remove cursor incompatibility from the recipe-denial oracle. These four
    // inputs would make a table in an ordinary live table with an empty cursor.
    click(
        &mut recovery,
        &retrace,
        37,
        0,
        0,
        &[(37, item(102, 2))],
        None,
    )?;
    let before_recipe = SavedSourceStamp::observe(
        &recovery
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?,
    );
    let recipe = predicted_click(
        &content(&retrace)?,
        0,
        0,
        0,
        &[(1, None), (2, None), (4, None), (5, None)],
        item(104, 1),
    )
    .0;
    inject(&mut recovery, &retrace, 0x12, &recipe)?;
    assert_eq!(
        recovery.bootstrap().gameplay().last_inventory_refusal(),
        Some(ironleaf_host::gameplay_slice::InventoryRefusal::RecoveryPolicy)
    );
    let view = recovery
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(
        view.context(),
        ironleaf_integration::fractional_survival::ControlledMenuContext::RetainedTable
    );
    assert_eq!(SavedSourceStamp::observe(&view), before_recipe);
    drop(view);
    assert_eq!(content(&retrace)?.content.slots[0], None);
    close_menu(&mut recovery, &retrace)?;
    assert!(content(&retrace)?.container_id > 0);
    for (index, cell) in [1, 2, 4, 5].into_iter().enumerate() {
        click(
            &mut recovery,
            &retrace,
            cell,
            0,
            1,
            &[(cell as usize, None), (37, item(102, 3 + index as u8))],
            None,
        )?;
    }
    close_menu(&mut recovery, &retrace)?;
    assert_eq!(content(&retrace)?.container_id, 0);
    let view = recovery
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert!(view.table().is_empty());
    assert!(view.menu().cursor().is_none());
    assert_eq!(
        view.actor().inventory.slots()[0].map(|stack| stack.count()),
        Some(6)
    );
    drop(view);
    recovery.close();
    recovery
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    Ok(())
}

#[test]
fn framed_early_finish_without_delayed_policy_consumes_one_receipt_and_keeps_next_sequence_usable()
-> Result<(), String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    let target = position(1, 1, 2);
    let packed =
        ironleaf_java::packed_position::pack(target.x, target.y, target.z).map_err(show)?;
    let initial = SavedSourceStamp::observe(
        &connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?,
    );
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::Action(PlayerAction {
            action: 0,
            packed_position: packed,
            face: 1,
            sequence: 1,
        }),
    )?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::Action(PlayerAction {
            action: 3,
            packed_position: packed,
            face: 1,
            sequence: 2,
        }),
    )?;
    assert_eq!(connection.bootstrap().gameplay().pending_ack(), Some(2));
    assert_eq!(
        SavedSourceStamp::observe(
            &connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        initial
    );
    connection.tick().map_err(show)?;
    pump(&mut connection)?;
    let output = trace.borrow();
    let mut bytes = &output.output[..];
    let mut received = 0;
    while !bytes.is_empty() {
        let frame = decode_uncompressed(
            bytes,
            FrameLimits {
                maximum_body_bytes: 262144,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("partial ACK frame")?;
        if frame.id == gameplay::ClientboundGameplay::Acknowledgement(2).id()
            && matches!(
                gameplay::decode_clientbound(
                    frame.id,
                    frame.payload,
                    GameplayLimits {
                        maximum_payload_bytes: 64
                    }
                )
                .map_err(show)?,
                gameplay::ClientboundGameplay::Acknowledgement(2)
            )
        {
            received += 1;
        }
        bytes = &bytes[frame.consumed..];
    }
    assert_eq!(received, 1);
    drop(output);
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::Action(PlayerAction {
            action: 0,
            packed_position: packed,
            face: 1,
            sequence: 3,
        }),
    )?;
    assert_eq!(connection.bootstrap().gameplay().pending_ack(), Some(3));
    connection.tick().map_err(show)?;
    pump(&mut connection)?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::Action(PlayerAction {
            action: 3,
            packed_position: packed,
            face: 1,
            sequence: 4,
        }),
    )?;
    connection.tick().map_err(show)?;
    pump(&mut connection)?;
    assert_eq!(content(&trace)?.content.slots[36], item(101, 1));
    assert_eq!(trace.borrow().actions, 4);
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    Ok(())
}

mod fault_authority {
    use ironleaf_host::{
        motion_transaction as MT,
        slice::{OperatorIntent, SliceOutcome},
    };
    use ironleaf_integration::{
        actors::ActorView,
        edit_owner::ChunkEditor,
        flat_initialization::FlatContext,
        fractional_survival::{
            self as F, ControlledAction, ControlledError, ControlledRequest, ControlledSnapshot,
            FractionalAction, PreparedControlledInventory, PreparedSurvivalInventory,
            PreparedSurvivalMiningMotion, PreparedSurvivalMotion,
        },
        ground_pickup as GP, mining_harvest as MH,
        mining_progress::{self as MP, MiningProgress, PreparedMiningChange},
        teleport_pending as TP,
    };
    use ironleaf_model::{BlockPos, BlockState};
    use ironleaf_sim::{
        crafting::MatchedRecipe,
        ground_items::GroundItem,
        ground_locomotion::GroundControls,
        inventory::{InventoryAction, InventoryLayout, ItemId, Stack},
        player_motion::{MotionProfile, MotionSnapshot, PreparedMotionChange},
    };

    use ironleaf_host::session_authority::{AuthorityError as AE, SessionAuthority};

    use std::{cell::Cell, rc::Rc};
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum Point {
        Inventory,
        Placement,
        Harvest,
        #[cfg(feature = "native-http")]
        Retirement,
    }
    #[derive(Debug, Clone, Copy)]
    pub(super) enum Fault {
        Source,
        Frozen,
        Stale,
        Overflow,
        Allocation,
        Revision,
    }
    impl Fault {
        fn error(self) -> AE {
            use ironleaf_sim::inventory::{InventoryError, InventoryTransactionError};
            match self {
                Self::Source => AE::Source,
                Self::Frozen => AE::Frozen,
                Self::Stale => AE::Controlled(ControlledError::Stale),
                Self::Overflow => AE::Controlled(ControlledError::Overflow),
                Self::Allocation => AE::Controlled(ControlledError::Inventory(
                    InventoryError::AllocationCapacity,
                )),
                Self::Revision => AE::Controlled(ControlledError::Transaction(
                    InventoryTransactionError::StaleRevision {
                        expected: 1,
                        actual: 2,
                    },
                )),
            }
        }
    }
    #[derive(Debug)]
    pub(super) struct Gate<A: SessionAuthority> {
        inner: A,
        point: Point,
        fault: Fault,
        armed: Rc<Cell<bool>>,
        requests: Rc<Cell<usize>>,
        #[cfg(feature = "native-http")]
        retirement_request: Option<Rc<Cell<Option<ControlledRequest>>>>,
        #[cfg(feature = "native-http")]
        release_hook_calls: Option<Rc<Cell<usize>>>,
        #[cfg(feature = "native-http")]
        release_end_calls: Option<Rc<Cell<usize>>>,
    }
    impl<A: SessionAuthority> Gate<A> {
        pub(super) fn new(
            inner: A,
            point: Point,
            fault: Fault,
            armed: Rc<Cell<bool>>,
            requests: Rc<Cell<usize>>,
        ) -> Self {
            Self {
                inner,
                point,
                fault,
                armed,
                requests,
                #[cfg(feature = "native-http")]
                retirement_request: None,
                #[cfg(feature = "native-http")]
                release_hook_calls: None,
                #[cfg(feature = "native-http")]
                release_end_calls: None,
            }
        }
        #[cfg(feature = "native-http")]
        pub(super) fn observe_retirement_request(
            mut self,
            request: Rc<Cell<Option<ControlledRequest>>>,
        ) -> Self {
            self.retirement_request = Some(request);
            self
        }
        #[cfg(feature = "native-http")]
        pub(super) fn observe_release_calls(
            mut self,
            hook: Rc<Cell<usize>>,
            end: Rc<Cell<usize>>,
        ) -> Self {
            self.release_hook_calls = Some(hook);
            self.release_end_calls = Some(end);
            self
        }
    }
    impl<A: SessionAuthority> SessionAuthority for Gate<A> {
        fn apply_controlled_peer_inventory(
            &mut self,
            peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
            input: ironleaf_integration::peer_inventory::ControlledPeerInput<'_>,
            context: ironleaf_integration::peer_inventory::ControlledPeerContext<'_>,
        ) -> Result<
            Result<
                ironleaf_integration::peer_inventory::ControlledPeerTransition,
                ironleaf_integration::peer_inventory::ControlledPeerError,
            >,
            AE,
        > {
            SessionAuthority::apply_controlled_peer_inventory(&mut self.inner, peer, input, context)
        }
        fn apply_legacy_peer_inventory(
            &mut self,
            peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
            visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
            input: ironleaf_integration::peer_inventory::LegacyInventoryInput<'_>,
            wire: ironleaf_integration::peer_inventory::LegacyWireContext,
        ) -> Result<
            Result<
                ironleaf_integration::peer_inventory::LegacyInventoryTransition,
                ironleaf_integration::peer_inventory::LegacyPeerError,
            >,
            AE,
        > {
            SessionAuthority::apply_legacy_peer_inventory(
                &mut self.inner,
                peer,
                visible,
                input,
                wire,
            )
        }
        fn region_table(&self) -> Option<(i32, BlockPos, &[Option<Stack>; 9])> {
            SessionAuthority::region_table(&self.inner)
        }
        fn apply_region_table_open(
            &mut self,
            peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
            visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
            target: BlockPos,
            wire: ironleaf_integration::peer_inventory::LegacyWireContext,
        ) -> Result<Result<i32, ironleaf_integration::peer_inventory::LegacyPeerError>, AE>
        {
            SessionAuthority::apply_region_table_open(&mut self.inner, peer, visible, target, wire)
        }
        fn apply_region_table_close(
            &mut self,
            peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
            visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
            wire: ironleaf_integration::peer_inventory::LegacyWireContext,
        ) -> Result<
            Result<
                ironleaf_integration::peer_inventory::LegacyInventoryTransition,
                ironleaf_integration::peer_inventory::LegacyPeerError,
            >,
            AE,
        > {
            SessionAuthority::apply_region_table_close(&mut self.inner, peer, visible, wire)
        }
        fn end_controlled_connection(&mut self) -> Result<(), AE> {
            #[cfg(feature = "native-http")]
            if let Some(calls) = &self.release_end_calls {
                calls.set(calls.get() + 1);
            }
            #[cfg(feature = "native-http")]
            if self.point == Point::Retirement && self.armed.get() {
                return Err(self.fault.error());
            }
            SessionAuthority::end_controlled_connection(&mut self.inner)
        }
        #[cfg(feature = "native-http")]
        fn end_on_closed_release(
            &mut self,
            _proof: ironleaf_host::diagnostic_connection::ClosedReleaseProof<'_, Self>,
        ) -> Result<(), AE> {
            if let Some(calls) = &self.release_hook_calls {
                calls.set(calls.get() + 1);
            }
            self.end_controlled_connection()
        }
        fn legacy_intent(&mut self, intent: OperatorIntent) -> Result<SliceOutcome, AE> {
            SessionAuthority::legacy_intent(&mut self.inner, intent)
        }
        fn borrow_controlled_snapshot(&self) -> Result<ControlledSnapshot<'_>, AE> {
            #[cfg(feature = "native-http")]
            if let Some(request) = &self.retirement_request {
                request.set(Some(SessionAuthority::controlled_request(&self.inner)?));
            }
            SessionAuthority::borrow_controlled_snapshot(&self.inner)
        }
        fn controlled_request(&self) -> Result<ControlledRequest, AE> {
            let result = SessionAuthority::controlled_request(&self.inner);
            if result.is_ok() {
                self.requests.set(self.requests.get() + 1);
            }
            result
        }
        fn controlled_recipe_preview(&self) -> Result<Option<MatchedRecipe>, AE> {
            SessionAuthority::controlled_recipe_preview(&self.inner)
        }
        fn prepare_controlled_inventory(
            &mut self,
            request: ControlledRequest,
            action: ControlledAction,
        ) -> Result<PreparedControlledInventory<'_>, AE> {
            if self.armed.get() && self.point == Point::Inventory {
                return Err(self.fault.error());
            }
            SessionAuthority::prepare_controlled_inventory(&mut self.inner, request, action)
        }
        fn controlled_mining_progress(&self) -> Result<MiningProgress, AE> {
            SessionAuthority::controlled_mining_progress(&self.inner)
        }
        fn prepare_controlled_start<'a>(
            &'a self,
            progress: &'a mut MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<PreparedMiningChange<'a>, AE> {
            SessionAuthority::prepare_controlled_start(&self.inner, progress, sequence, target)
        }
        fn prepare_controlled_pending_finish<'a>(
            &'a self,
            progress: &'a mut MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<PreparedMiningChange<'a>, AE> {
            SessionAuthority::prepare_controlled_pending_finish(
                &self.inner,
                progress,
                sequence,
                target,
            )
        }
        fn prepare_controlled_cancel<'a>(
            &'a self,
            progress: &'a mut MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<PreparedMiningChange<'a>, AE> {
            SessionAuthority::prepare_controlled_cancel(&self.inner, progress, sequence, target)
        }
        fn prepare_controlled_harvest<'a>(
            &'a mut self,
            progress: &'a mut MiningProgress,
            request: ControlledRequest,
            sequence: Option<i32>,
            target: BlockPos,
        ) -> Result<PreparedControlledInventory<'a>, AE> {
            if self.armed.get() && self.point == Point::Harvest {
                return Err(self.fault.error());
            }
            SessionAuthority::prepare_controlled_harvest(
                &mut self.inner,
                progress,
                request,
                sequence,
                target,
            )
        }
        fn prepare_controlled_pickup<'a>(
            &'a mut self,
            progress: &'a mut MiningProgress,
            request: ControlledRequest,
            id: u64,
        ) -> Result<PreparedControlledInventory<'a>, AE> {
            SessionAuthority::prepare_controlled_pickup(&mut self.inner, progress, request, id)
        }
        fn prepare_controlled_placement<'a>(
            &'a mut self,
            progress: &'a mut MiningProgress,
            request: ControlledRequest,
            sequence: i32,
            support: BlockPos,
            face: u8,
            offhand: bool,
        ) -> Result<PreparedControlledInventory<'a>, AE> {
            if self.armed.get() && self.point == Point::Placement {
                return Err(self.fault.error());
            }
            SessionAuthority::prepare_controlled_placement(
                &mut self.inner,
                progress,
                request,
                sequence,
                support,
                face,
                offhand,
            )
        }
        fn resource_config(&self) -> Option<F::ResourceModeConfig> {
            SessionAuthority::resource_config(&self.inner)
        }
        fn ground_items(&self) -> Result<&[GroundItem], AE> {
            SessionAuthority::ground_items(&self.inner)
        }
        fn prepare_mining_start<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<MP::PreparedMiningChange<'a>, AE> {
            SessionAuthority::prepare_mining_start(&mut self.inner, progress, sequence, target)
        }
        fn prepare_mining_cancel<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<MP::PreparedMiningChange<'a>, AE> {
            SessionAuthority::prepare_mining_cancel(&mut self.inner, progress, sequence, target)
        }
        fn harvest_intent(&self, sequence: i32, target: BlockPos) -> Result<MH::HarvestIntent, AE> {
            SessionAuthority::harvest_intent(&self.inner, sequence, target)
        }
        fn prepare_pending_mining_finish<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<MP::PreparedMiningChange<'a>, AE> {
            SessionAuthority::prepare_pending_mining_finish(
                &mut self.inner,
                progress,
                sequence,
                target,
            )
        }
        fn prepare_resource_harvest<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            intent: MH::HarvestIntent,
        ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
            SessionAuthority::prepare_resource_harvest(&mut self.inner, progress, intent)
        }
        fn prepare_delayed_resource_harvest<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            intent: MH::HarvestIntent,
        ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
            SessionAuthority::prepare_delayed_resource_harvest(&mut self.inner, progress, intent)
        }
        fn prepare_instant_resource_harvest<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            intent: MH::HarvestIntent,
        ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
            SessionAuthority::prepare_instant_resource_harvest(&mut self.inner, progress, intent)
        }
        fn pickup_intent(&self, id: u64) -> Result<GP::PickupIntent, AE> {
            SessionAuthority::pickup_intent(&self.inner, id)
        }
        fn prepare_resource_pickup(
            &mut self,
            intent: GP::PickupIntent,
        ) -> Result<F::PreparedResourcePickup<'_>, AE> {
            SessionAuthority::prepare_resource_pickup(&mut self.inner, intent)
        }
        fn prepare_resource_pickup_with_mining<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            intent: GP::PickupIntent,
        ) -> Result<F::PreparedResourcePickup<'a>, AE> {
            SessionAuthority::prepare_resource_pickup_with_mining(&mut self.inner, progress, intent)
        }
        fn drop_intent(
            &self,
            source: ironleaf_sim::inventory::InventorySource,
            count: u32,
        ) -> Result<F::ResourceDropIntent, AE> {
            SessionAuthority::drop_intent(&self.inner, source, count)
        }
        fn prepare_resource_drop(
            &mut self,
            intent: F::ResourceDropIntent,
        ) -> Result<F::PreparedResourceDrop<'_>, AE> {
            SessionAuthority::prepare_resource_drop(&mut self.inner, intent)
        }
        fn prepare_resource_placement(
            &mut self,
            actor_revision: u64,
            world_revision: u64,
            p: BlockPos,
            expected: BlockState,
            slot: usize,
        ) -> Result<F::PreparedResourcePlacement<'_>, AE> {
            SessionAuthority::prepare_resource_placement(
                &mut self.inner,
                actor_revision,
                world_revision,
                p,
                expected,
                slot,
            )
        }
        fn motion_snapshot(&self) -> Option<MotionSnapshot> {
            SessionAuthority::motion_snapshot(&self.inner)
        }
        fn motion_profile(&self) -> Option<MotionProfile> {
            SessionAuthority::motion_profile(&self.inner)
        }
        fn motion_tick(&self) -> Option<u64> {
            SessionAuthority::motion_tick(&self.inner)
        }
        fn prepare_motion_controls(
            &mut self,
            controls: GroundControls,
        ) -> Result<PreparedMotionChange<'_>, AE> {
            SessionAuthority::prepare_motion_controls(&mut self.inner, controls)
        }
        fn prepare_motion_step(
            &mut self,
            expected_actor: u64,
            expected_world: u64,
            next_tick: u64,
            horizontal: [f64; 2],
            maximum_queries: usize,
        ) -> Result<PreparedSurvivalMotion<'_>, AE> {
            SessionAuthority::prepare_motion_step(
                &mut self.inner,
                expected_actor,
                expected_world,
                next_tick,
                horizontal,
                maximum_queries,
            )
        }
        fn prepare_ordered_motion_step(
            &mut self,
            expected_actor: u64,
            expected_world: u64,
            next_tick: u64,
            horizontal: [f64; 2],
            maximum_queries: usize,
            controls: GroundControls,
        ) -> Result<PreparedSurvivalMotion<'_>, AE> {
            SessionAuthority::prepare_ordered_motion_step(
                &mut self.inner,
                expected_actor,
                expected_world,
                next_tick,
                horizontal,
                maximum_queries,
                controls,
            )
        }
        fn prepare_motion_step_with_mining<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            revisions: (u64, u64),
            next_tick: u64,
            horizontal: [f64; 2],
            maximum_queries: usize,
            controls: Option<GroundControls>,
        ) -> Result<PreparedSurvivalMiningMotion<'a>, AE> {
            SessionAuthority::prepare_motion_step_with_mining(
                &mut self.inner,
                progress,
                revisions,
                next_tick,
                horizontal,
                maximum_queries,
                controls,
            )
        }
        fn policy(&self) -> ironleaf_session_policy::SessionPolicy {
            SessionAuthority::policy(&self.inner)
        }
        fn editor(&self) -> &ChunkEditor {
            SessionAuthority::editor(&self.inner)
        }
        fn context(&self) -> FlatContext {
            SessionAuthority::context(&self.inner)
        }
        fn actor(&self) -> Result<ActorView<'_>, AE> {
            SessionAuthority::actor(&self.inner)
        }
        fn cursor(&self) -> Option<Stack> {
            SessionAuthority::cursor(&self.inner)
        }
        fn inventory_layout(&self) -> InventoryLayout {
            SessionAuthority::inventory_layout(&self.inner)
        }
        fn inventory_session_revision(&self) -> u64 {
            SessionAuthority::inventory_session_revision(&self.inner)
        }
        fn prepare_inventory(
            &mut self,
            action: InventoryAction,
        ) -> Result<PreparedSurvivalInventory<'_>, AE> {
            SessionAuthority::prepare_inventory(&mut self.inner, action)
        }
        fn place_from_slot(
            &mut self,
            actor_revision: u64,
            world_revision: u64,
            p: BlockPos,
            expected: BlockState,
            slot: usize,
        ) -> Result<FractionalAction, AE> {
            SessionAuthority::place_from_slot(
                &mut self.inner,
                actor_revision,
                world_revision,
                p,
                expected,
                slot,
            )
        }
        fn position(&self) -> [f64; 3] {
            SessionAuthority::position(&self.inner)
        }
        fn fill_state(&self) -> BlockState {
            SessionAuthority::fill_state(&self.inner)
        }
        fn starter_item(&self) -> ItemId {
            SessionAuthority::starter_item(&self.inner)
        }
        fn network_input(&self, _input: &[u8]) -> Result<(), AE> {
            SessionAuthority::network_input(&self.inner, _input)
        }
        fn check_mutation(&self) -> Result<(), AE> {
            SessionAuthority::check_mutation(&self.inner)
        }
        fn prepare_current_correction<'op>(
            &'op self,
            pending: &'op mut TP::TeleportPending,
            rotation: [f32; 2],
            intent: MT::CurrentCorrection,
        ) -> Result<MT::PreparedCurrentCorrection<'op>, AE> {
            SessionAuthority::prepare_current_correction(&self.inner, pending, rotation, intent)
        }
        fn prepare_motion_ack<'op>(
            &'op self,
            pending: &'op mut TP::TeleportPending,
            value: ironleaf_java::teleport::TeleportAccept,
        ) -> Result<MT::PreparedMotionAck<'op>, AE> {
            SessionAuthority::prepare_motion_ack(&self.inner, pending, value)
        }
        fn prepare_controlled_start_in_motion<'op>(
            &'op self,
            progress: &'op mut MP::MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<MP::PreparedMiningChange<'op>, AE> {
            SessionAuthority::prepare_controlled_start_in_motion(
                &self.inner,
                progress,
                sequence,
                target,
            )
        }
        fn prepare_controlled_motion_step_with_mining<'op>(
            &'op mut self,
            progress: &'op mut MP::MiningProgress,
            revisions: (u64, u64),
            next_tick: u64,
            horizontal: [f64; 2],
            maximum_queries: usize,
            controls: Option<GroundControls>,
        ) -> Result<F::PreparedSurvivalMiningMotion<'op>, AE> {
            SessionAuthority::prepare_controlled_motion_step_with_mining(
                &mut self.inner,
                progress,
                revisions,
                next_tick,
                horizontal,
                maximum_queries,
                controls,
            )
        }
        fn shift_streaming_window(
            &mut self,
            new_center: ironleaf_model::ChunkPos,
            leaving: &[ironleaf_model::ChunkPos],
            entering: Vec<ironleaf_world::ChunkSnapshot>,
        ) -> Result<(), AE> {
            SessionAuthority::shift_streaming_window(&mut self.inner, new_center, leaving, entering)
        }
    }
}

fn lower_fault_controller<'a>(
    resident: &'a mut ResidentSurvivalSession,
    point: fault_authority::Point,
    fault: fault_authority::Fault,
    armed: Rc<std::cell::Cell<bool>>,
    requests: Rc<std::cell::Cell<usize>>,
) -> Result<
    ironleaf_host::gameplay_slice::GameplaySlice<fault_authority::Gate<ResidentAuthority<'a>>>,
    String,
> {
    lower_fault_controller_with_inventory_limit(
        resident,
        point,
        fault,
        armed,
        requests,
        inventory_limits(),
    )
}
fn lower_fault_controller_with_inventory_limit<'a>(
    resident: &'a mut ResidentSurvivalSession,
    point: fault_authority::Point,
    fault: fault_authority::Fault,
    armed: Rc<std::cell::Cell<bool>>,
    requests: Rc<std::cell::Cell<usize>>,
    inventory: InventoryLimits,
) -> Result<
    ironleaf_host::gameplay_slice::GameplaySlice<fault_authority::Gate<ResidentAuthority<'a>>>,
    String,
> {
    let profile = resident.shared_snapshot().map_err(show)?.config().profile();
    let states: Vec<_> = [0, 10, 11, 12, 13, 14, 99]
        .map(|state| StateMapping {
            state: BlockState(state),
            external_id: state as i32,
        })
        .into();
    let bindings =
        FiniteSurvivalBindings::new(profile, [101, 102, 103, 104, 105, 106, 107], &states)
            .map_err(show)?;
    let authority = resident
        .borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60)
        .map_err(show)?;
    let mut controller = ironleaf_host::gameplay_slice::GameplaySlice::new_controlled_motion(
        fault_authority::Gate::new(authority, point, fault, armed, requests),
        bindings,
        MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?,
        GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 64,
            },
            inventory,
        },
        1,
    )
    .map_err(show)?;
    while controller.pop_output().is_some() {}
    Ok(controller)
}
#[test]
fn controlled_empty_click_then_outer_busy_gate_preserves_custody() -> Result<(), String> {
    use fault_authority::{Fault, Point};
    use ironleaf_host::gameplay_slice::{GameplayReport, GameplaySliceError};
    use std::cell::Cell;
    let mut resident = earned_resident()?;
    let armed = Rc::new(Cell::new(false));
    let requests = Rc::new(Cell::new(0));
    let mut controller = lower_fault_controller(
        &mut resident,
        Point::Inventory,
        Fault::Source,
        armed,
        requests.clone(),
    )?;
    let initial = controller.controlled_snapshot().map_err(show)?;
    assert!(
        initial
            .actor()
            .inventory
            .slots()
            .iter()
            .all(Option::is_none)
    );
    assert!(initial.menu().cursor().is_none());
    let mut click = Vec::new();
    varint(&mut click, 0); // player container
    varint(&mut click, controller.inventory_state());
    click.extend_from_slice(&9i16.to_be_bytes());
    click.push(0); // left pickup
    varint(&mut click, 0); // pickup mode
    varint(&mut click, 0); // no predicted slot changes
    hashed(&mut click, None);
    assert!(matches!(
        controller.trusted_payload(0x12, &click),
        Ok(GameplayReport::InventoryApplied { .. })
    ));
    assert_eq!(controller.queued_outputs(), 1);
    let state = controller.inventory_state();
    let inputs = controller.accepted_inputs();
    let calls = requests.get();
    let before = SavedSourceStamp::observe(&controller.controlled_snapshot().map_err(show)?);
    let before_slots = controller
        .controlled_snapshot()
        .map_err(show)?
        .actor()
        .inventory
        .slots()
        .to_vec();
    // This is the public entry gate, not a direct test of the internal guard.
    assert!(matches!(
        controller.trusted_payload(0x12, &click),
        Err(GameplaySliceError::OutputPending)
    ));
    assert_eq!(controller.inventory_state(), state);
    assert_eq!(controller.accepted_inputs(), inputs);
    assert_eq!(requests.get(), calls);
    assert_eq!(controller.queued_outputs(), 1);
    let after = controller.controlled_snapshot().map_err(show)?;
    assert_eq!(SavedSourceStamp::observe(&after), before);
    assert_eq!(after.actor().inventory.slots(), before_slots.as_slice());
    assert!(after.menu().cursor().is_none());
    Ok(())
}
#[test]
fn placement_and_harvest_preparation_faults_after_request_publish_nothing() -> Result<(), String> {
    use fault_authority::{Fault, Point};
    use std::cell::Cell;
    for point in [Point::Placement, Point::Harvest] {
        for fault in [
            Fault::Source,
            Fault::Frozen,
            Fault::Stale,
            Fault::Overflow,
            Fault::Allocation,
            Fault::Revision,
        ] {
            let mut resident = earned_resident()?;
            let armed = Rc::new(Cell::new(false));
            let requests = Rc::new(Cell::new(0));
            let mut controller = lower_fault_controller(
                &mut resident,
                point,
                fault,
                armed.clone(),
                requests.clone(),
            )?;
            let packed = ironleaf_java::packed_position::pack(1, 1, 2).map_err(show)?;
            if point == Point::Harvest {
                let start = ServerboundGameplay::Action(PlayerAction {
                    action: 0,
                    packed_position: packed,
                    face: 1,
                    sequence: 1,
                });
                controller
                    .trusted_payload(
                        start.id(),
                        gameplay::encode_serverbound(
                            &start,
                            GameplayLimits {
                                maximum_payload_bytes: 64,
                            },
                        )
                        .map_err(show)?
                        .as_bytes(),
                    )
                    .map_err(show)?;
                controller.tick().map_err(show)?;
                while controller.pop_output().is_some() {}
            }
            let before =
                SavedSourceStamp::observe(&controller.controlled_snapshot().map_err(show)?);
            let state = controller.inventory_state();
            let inputs = controller.accepted_inputs();
            let ack = controller.pending_ack();
            let attempt = controller.mining_attempt();
            armed.set(true);
            let result = match point {
                Point::Inventory => {
                    return Err(
                        "inventory preparation faults are tested in the integration owner".into(),
                    );
                }
                Point::Placement => {
                    let value = ServerboundGameplay::UseItemOn(UseItemOn {
                        hand: 0,
                        packed_position: ironleaf_java::packed_position::pack(2, 0, 3)
                            .map_err(show)?,
                        face: 1,
                        relative_hit: [0.5; 3],
                        inside: false,
                        world_border_hit: false,
                        sequence: 1,
                    });
                    controller.trusted_payload(
                        value.id(),
                        gameplay::encode_serverbound(
                            &value,
                            GameplayLimits {
                                maximum_payload_bytes: 64,
                            },
                        )
                        .map_err(show)?
                        .as_bytes(),
                    )
                }
                Point::Harvest => {
                    let value = ServerboundGameplay::Action(PlayerAction {
                        action: 3,
                        packed_position: packed,
                        face: 1,
                        sequence: 2,
                    });
                    controller.trusted_payload(
                        value.id(),
                        gameplay::encode_serverbound(
                            &value,
                            GameplayLimits {
                                maximum_payload_bytes: 64,
                            },
                        )
                        .map_err(show)?
                        .as_bytes(),
                    )
                }
                #[cfg(feature = "native-http")]
                Point::Retirement => {
                    return Err("retirement belongs to the closed-release fault matrix".into());
                }
            };
            assert!(result.is_err(), "{point:?}/{fault:?}");
            assert_eq!(requests.get(), 1);
            assert_eq!(controller.inventory_state(), state);
            assert_eq!(controller.accepted_inputs(), inputs);
            assert_eq!(controller.pending_ack(), ack);
            assert_eq!(controller.mining_attempt(), attempt);
            assert_eq!(controller.queued_outputs(), 0);
            assert_eq!(
                SavedSourceStamp::observe(&controller.controlled_snapshot().map_err(show)?),
                before
            );
        }
    }
    Ok(())
}
#[test]
fn internal_delayed_harvest_tick_failure_keeps_pending_attempt_and_clock() -> Result<(), String> {
    use fault_authority::{Fault, Point};
    use std::cell::Cell;
    for fault in [
        Fault::Stale,
        Fault::Overflow,
        Fault::Allocation,
        Fault::Revision,
    ] {
        let mut resident = earned_resident_with_delayed(true)?;
        let armed = Rc::new(Cell::new(false));
        let requests = Rc::new(Cell::new(0));
        let mut controller = lower_fault_controller(
            &mut resident,
            Point::Harvest,
            fault,
            armed.clone(),
            requests,
        )?;
        let packed = ironleaf_java::packed_position::pack(1, 1, 2).map_err(show)?;
        for (action, sequence) in [(0, 1), (3, 2)] {
            let value = ServerboundGameplay::Action(PlayerAction {
                action,
                packed_position: packed,
                face: 1,
                sequence,
            });
            controller
                .trusted_payload(
                    value.id(),
                    gameplay::encode_serverbound(
                        &value,
                        GameplayLimits {
                            maximum_payload_bytes: 64,
                        },
                    )
                    .map_err(show)?
                    .as_bytes(),
                )
                .map_err(show)?;
            while controller.pop_output().is_some() {}
        }
        assert!(controller.pending_mining_finish().is_some());
        for _ in 0..2 {
            controller.tick().map_err(show)?;
            while controller.pop_output().is_some() {}
        }
        armed.set(true);
        let before = SavedSourceStamp::observe(&controller.controlled_snapshot().map_err(show)?);
        let attempt = controller.mining_attempt();
        let pending = controller.pending_mining_finish();
        let ack = controller.pending_ack();
        let state = controller.inventory_state();
        assert!(controller.tick().is_err());
        assert_eq!(controller.queued_outputs(), 0);
        assert_eq!(controller.mining_attempt(), attempt);
        assert_eq!(controller.pending_mining_finish(), pending);
        assert_eq!(controller.pending_ack(), ack);
        assert_eq!(controller.inventory_state(), state);
        assert_eq!(
            SavedSourceStamp::observe(&controller.controlled_snapshot().map_err(show)?),
            before
        );
    }
    Ok(())
}

#[test]
fn framed_partial_output_failure_keeps_committed_ground_item_for_reconnect_pickup()
-> Result<(), String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    let target = position(1, 1, 2);
    let packed =
        ironleaf_java::packed_position::pack(target.x, target.y, target.z).map_err(show)?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::Action(PlayerAction {
            action: 0,
            packed_position: packed,
            face: 1,
            sequence: 1,
        }),
    )?;
    connection.tick().map_err(show)?;
    pump(&mut connection)?;
    let finish = ServerboundGameplay::Action(PlayerAction {
        action: 3,
        packed_position: packed,
        face: 1,
        sequence: 2,
    });
    let bytes = gameplay::encode_serverbound(
        &finish,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    let framed = encode_uncompressed(
        finish.id(),
        bytes.as_bytes(),
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    let drained = trace.borrow().output.len();
    trace.borrow_mut().write_cap = 1;
    trace.borrow_mut().incoming.push_back(framed);
    // Stop after the semantic effect and one byte of the original output plan.
    for _ in 0..64 {
        connection.poll().map_err(show)?;
        if connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?
            .world()
            .block(target)
            .map_err(show)?
            == BlockState(0)
        {
            break;
        }
    }
    // Dispatch can commit before the next poll stages output. Independently
    // require a positive partial write, not only pending output or world state.
    for _ in 0..64 {
        if trace.borrow().output.len() > drained {
            break;
        }
        connection.poll().map_err(show)?;
    }
    assert_eq!(trace.borrow().output.len() - drained, 1);
    trace.borrow_mut().write_cap = 0;
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(view.world().block(target).map_err(show)?, BlockState(0));
    assert_eq!(view.ground().items().len(), 1);
    assert!(view.actor().inventory.slots().iter().all(Option::is_none));
    let committed = SavedSourceStamp::observe(&view);
    drop(view);
    for _ in 0..8 {
        connection.poll().map_err(show)?;
    }
    assert!(connection.observation().pending_output_bytes > 0);
    assert!(trace.borrow().output.len() - drained < 64);
    assert_eq!(
        SavedSourceStamp::observe(
            &connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        committed
    );
    trace.borrow_mut().fail_writes = true;
    assert!(connection.poll().is_err());
    assert!(connection.is_closed());
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        committed
    );
    let (mut resumed, retrace) = connect(&mut resident)?;
    for _ in 0..3 {
        resumed.tick().map_err(show)?;
        pump(&mut resumed)?;
    }
    let view = resumed
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(view.world().block(target).map_err(show)?, BlockState(0));
    assert!(view.ground().items().is_empty());
    assert_eq!(
        view.actor()
            .inventory
            .slots()
            .iter()
            .flatten()
            .map(|stack| stack.count())
            .sum::<u32>(),
        1
    );
    assert_eq!(content(&retrace)?.content.slots[36], item(101, 1));
    drop(view);
    resumed.close();
    resumed.release_closed().map_err(|(_, error)| show(error))?;
    Ok(())
}

#[test]
fn framed_full_sixteen_entry_pipeline_preserves_one_earned_item_and_refuses_seventeenth()
-> Result<(), String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    let mut sequence = 0;
    mine(&mut connection, &trace, position(1, 1, 2), &mut sequence)?;
    let base_state = content(&trace)?.content.state_id;
    let mut occupied = 36i16;
    for step in 0..16 {
        let mut before = content(&trace)?;
        before.content.state_id = base_state; // One original pipelined window.
        let (slot, edits, cursor) = if step % 2 == 0 {
            (occupied, vec![(occupied as usize, None)], item(101, 1))
        } else {
            occupied = 9 + (step / 2) as i16;
            (occupied, vec![(occupied as usize, item(101, 1))], None)
        };
        let packet = predicted_click(&before, slot, 0, 0, &edits, cursor).0;
        inject(&mut connection, &trace, 0x12, &packet)?;
        assert_eq!(
            connection.bootstrap().gameplay().inventory_state(),
            base_state + step + 1
        );
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(
            view.actor()
                .inventory
                .slots()
                .iter()
                .flatten()
                .map(|stack| stack.count())
                .sum::<u32>()
                + view.menu().cursor().map_or(0, |stack| stack.count()),
            1
        );
    }
    let before = SavedSourceStamp::observe(
        &connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?,
    );
    let mut old = content(&trace)?;
    old.content.state_id = base_state;
    let packet = predicted_click(
        &old,
        occupied,
        0,
        0,
        &[(occupied as usize, None)],
        item(101, 1),
    )
    .0;
    inject(&mut connection, &trace, 0x12, &packet)?;
    assert_eq!(
        connection.bootstrap().gameplay().last_inventory_refusal(),
        Some(ironleaf_host::gameplay_slice::InventoryRefusal::HistoryExhausted)
    );
    assert_eq!(
        SavedSourceStamp::observe(
            &connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        before
    );
    // A fresh publication starts the next valid window; no key was evicted to
    // accept the old seventeenth request and no earned item was duplicated.
    click(
        &mut connection,
        &trace,
        occupied,
        0,
        0,
        &[(occupied as usize, None)],
        item(101, 1),
    )?;
    close_menu(&mut connection, &trace)?;
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert!(view.menu().cursor().is_none());
    assert_eq!(
        view.actor()
            .inventory
            .slots()
            .iter()
            .flatten()
            .map(|stack| stack.count())
            .sum::<u32>(),
        1
    );
    drop(view);
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    Ok(())
}

fn drag_stamp(connection: &Connection<'_>) -> Result<SavedSourceStamp, String> {
    Ok(SavedSourceStamp::observe(
        &connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?,
    ))
}
/// Exercise genuine framed phase packets and prove they stage no custody or
/// publication. Repeating a target is intentional and must remain item-free.
fn drag_intent(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    slot: i16,
    button: i8,
) -> Result<(), String> {
    let before = content(trace)?;
    let stamp = drag_stamp(connection)?;
    let output = trace.borrow().output.len();
    let packet = predicted_click(&before, slot, button, 5, &[], before.content.carried).0;
    inject(connection, trace, 0x12, &packet)?;
    assert_eq!(drag_stamp(connection)?, stamp);
    assert_eq!(content(trace)?, before);
    assert_eq!(trace.borrow().output.len(), output);
    Ok(())
}
#[test]
fn framed_controlled_drag_left_right_inputs_offhand_duplicate_and_replayed_end()
-> Result<(), String> {
    use ironleaf_host::gameplay_slice::InventoryRefusal;
    for (button, portion, remainder) in [(0, 2, None), (4, 1, item(102, 3))] {
        let mut resident = earned_resident()?;
        let (mut connection, trace) = connect(&mut resident)?;
        earn_table(&mut connection, &trace, &mut 0)?;
        click(
            &mut connection,
            &trace,
            36,
            0,
            0,
            &[(36, None)],
            item(102, 6),
        )?;
        drag_intent(&mut connection, &trace, -999, button)?;
        for slot in [1, 3, 45, 1] {
            drag_intent(&mut connection, &trace, slot, button + 1)?;
        }
        let before = connection.bootstrap().gameplay().inventory_state();
        let end = click(
            &mut connection,
            &trace,
            -999,
            button + 2,
            5,
            &[
                (1, item(102, portion)),
                (3, item(102, portion)),
                (45, item(102, portion)),
                (0, item(103, 4)),
            ],
            remainder,
        )?;
        assert_eq!(
            connection.bootstrap().gameplay().inventory_state(),
            before + 1
        );
        let committed = drag_stamp(&connection)?;
        // Old END cannot distribute a second time even with a remaining cursor.
        inject(&mut connection, &trace, 0x12, &end)?;
        assert_eq!(
            connection.bootstrap().gameplay().last_inventory_refusal(),
            Some(InventoryRefusal::DragPhase)
        );
        assert_eq!(drag_stamp(&connection)?, committed);
        close_menu(&mut connection, &trace)?;
        assert_eq!(content(&trace)?.content.carried, None);
        let inventory = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?
            .actor()
            .inventory
            .clone();
        connection.close();
        connection.release_closed().map_err(|(_, e)| show(e))?;
        let (mut resumed, retrace) = connect(&mut resident)?;
        assert_eq!(
            resumed
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
                .actor()
                .inventory,
            &inventory
        );
        assert_eq!(content(&retrace)?.content.carried, None);
        resumed.close();
        resumed.release_closed().map_err(|(_, e)| show(e))?;
    }
    Ok(())
}
#[test]
fn framed_controlled_drag_table_preview_eof_unfinished_intent_and_recovery() -> Result<(), String> {
    use ironleaf_host::gameplay_slice::InventoryRefusal;
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    let mut sequence = 0;
    earn_table(&mut connection, &trace, &mut sequence)?;
    place(&mut connection, &trace, position(2, 1, 3), &mut sequence)?;
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, None)],
        item(102, 6),
    )?;
    drag_intent(&mut connection, &trace, -999, 0)?;
    for slot in [1, 2, 4, 5, 1] {
        drag_intent(&mut connection, &trace, slot, 1)?;
    }
    click(
        &mut connection,
        &trace,
        -999,
        2,
        5,
        &[
            (1, item(102, 1)),
            (2, item(102, 1)),
            (4, item(102, 1)),
            (5, item(102, 1)),
            (0, item(104, 1)),
        ],
        item(102, 2),
    )?;
    // EOF discards this next item-free gesture, retaining cursor/table custody.
    drag_intent(&mut connection, &trace, -999, 4)?;
    drag_intent(&mut connection, &trace, 10, 5)?;
    let before = drag_stamp(&connection)?;
    trace.borrow_mut().eof = true;
    for _ in 0..16 {
        if connection.is_closed() {
            break;
        }
        match connection.poll() {
            Ok(_) | Err(ironleaf_host::diagnostic_connection::DiagnosticError::Eof) => {}
            Err(e) => return Err(show(e)),
        }
    }
    assert!(connection.is_closed());
    connection.release_closed().map_err(|(_, e)| show(e))?;
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    let (mut recovery, retrace) = connect(&mut resident)?;
    let initial = content(&retrace)?;
    assert!(initial.container_id > 0);
    assert_eq!(initial.content.slots[0], None);
    assert_eq!(initial.content.carried, item(102, 2));
    for slot in [1, 2, 4, 5] {
        assert_eq!(initial.content.slots[slot], item(102, 1));
    }
    // Unfinished old gesture does not survive the new connection.
    let end = predicted_click(&initial, -999, 6, 5, &[], item(102, 2)).0;
    inject(&mut recovery, &retrace, 0x12, &end)?;
    assert_eq!(
        recovery.bootstrap().gameplay().last_inventory_refusal(),
        Some(InventoryRefusal::DragPhase)
    );
    assert_eq!(drag_stamp(&recovery)?, before);
    drag_intent(&mut recovery, &retrace, -999, 4)?;
    let collect = predicted_click(&content(&retrace)?, 1, 5, 5, &[], item(102, 2)).0;
    inject(&mut recovery, &retrace, 0x12, &collect)?;
    assert_eq!(
        recovery.bootstrap().gameplay().last_inventory_refusal(),
        Some(InventoryRefusal::RecoveryPolicy)
    );
    assert_eq!(drag_stamp(&recovery)?, before);
    drag_intent(&mut recovery, &retrace, -999, 4)?;
    drag_intent(&mut recovery, &retrace, 10, 5)?;
    click(
        &mut recovery,
        &retrace,
        -999,
        6,
        5,
        &[(10, item(102, 1))],
        item(102, 1),
    )?;
    for slot in [1, 2, 4, 5] {
        assert_eq!(content(&retrace)?.content.slots[slot], item(102, 1));
    }
    recovery.close();
    recovery.release_closed().map_err(|(_, e)| show(e))?;
    Ok(())
}
#[test]
fn framed_controlled_drag_refusals_interruption_expiry_prediction_and_close_conserve()
-> Result<(), String> {
    use ironleaf_host::gameplay_slice::InventoryRefusal as R;
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    earn_table(&mut connection, &trace, &mut 0)?;
    click(
        &mut connection,
        &trace,
        36,
        0,
        0,
        &[(36, None)],
        item(102, 6),
    )?;
    for (begin, button, slot, expected) in [
        (false, 8, -999, R::UnsupportedMode),
        (false, 9, 9, R::UnsupportedMode),
        (false, 10, -999, R::UnsupportedMode),
        (false, 1, 9, R::DragPhase),
        (false, 2, -999, R::DragPhase),
        (true, 0, -999, R::DragPhase),
        (true, 5, 9, R::DragInterrupted),
        (true, 1, 0, R::DragTarget),
        (true, 1, 5, R::DragTarget),
        (true, 1, 37, R::DragTarget),
        (true, 2, -999, R::DragTarget),
    ] {
        let before = drag_stamp(&connection)?;
        if begin {
            drag_intent(&mut connection, &trace, -999, 0)?;
        }
        let packet = predicted_click(&content(&trace)?, slot, button, 5, &[], item(102, 6)).0;
        inject(&mut connection, &trace, 0x12, &packet)?;
        assert_eq!(
            connection.bootstrap().gameplay().last_inventory_refusal(),
            Some(expected)
        );
        assert_eq!(drag_stamp(&connection)?, before);
    }
    // The placement fixture owes a real receipt. An ACK publication deliberately
    // cancels intent; isolate that event before testing ordinary idle time.
    let receipt = connection
        .bootstrap()
        .gameplay()
        .pending_ack()
        .ok_or("placement receipt")?;
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    let custody = (
        view.actor().inventory.clone(),
        view.menu().clone(),
        view.table().clone(),
        view.resources(),
        view.ground().items().to_vec(),
        view.world().capture_projection_source(4096).map_err(show)?,
    );
    drop(view);
    drag_intent(&mut connection, &trace, -999, 0)?;
    drag_intent(&mut connection, &trace, 9, 1)?;
    let output_start = trace.borrow().output.len();
    assert!(connection.tick().map_err(show)?);
    pump(&mut connection)?;
    assert_eq!(connection.bootstrap().gameplay().pending_ack(), None);
    let output = trace.borrow();
    let mut bytes = &output.output[output_start..];
    let mut acknowledgements = 0;
    while !bytes.is_empty() {
        let frame = decode_uncompressed(
            bytes,
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("partial drag-interruption ACK")?;
        assert_eq!(
            frame.id,
            gameplay::ClientboundGameplay::Acknowledgement(receipt).id()
        );
        assert!(
            matches!(gameplay::decode_clientbound(frame.id, frame.payload,
            GameplayLimits { maximum_payload_bytes: 64 }).map_err(show)?,
            gameplay::ClientboundGameplay::Acknowledgement(value) if value == receipt)
        );
        acknowledgements += 1;
        bytes = &bytes[frame.consumed..];
    }
    assert_eq!(acknowledgements, 1);
    drop(output);
    let end = predicted_click(&content(&trace)?, -999, 2, 5, &[], item(102, 6)).0;
    inject(&mut connection, &trace, 0x12, &end)?;
    assert_eq!(
        connection.bootstrap().gameplay().last_inventory_refusal(),
        Some(R::DragPhase)
    );
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(
        (
            view.actor().inventory.clone(),
            view.menu().clone(),
            view.table().clone(),
            view.resources(),
            view.ground().items().to_vec(),
            view.world().capture_projection_source(4096).map_err(show)?
        ),
        custody
    );
    drop(view);

    // Normal stationary intervals publish nothing and retain the exact actor,
    // menu and resource revisions. A full200 ticks is still a valid gesture.
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_none()
    );
    assert_eq!(connection.bootstrap().gameplay().pending_ack(), None);
    drag_intent(&mut connection, &trace, -999, 0)?;
    for slot in [9, 10] {
        drag_intent(&mut connection, &trace, slot, 1)?;
    }
    let output_start = trace.borrow().output.len();
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    let actor_revision = view.actor().revision;
    let tick_before = view.ground().tick();
    let motion_before = view.motion();
    let custody = (
        view.actor().inventory.clone(),
        view.menu().clone(),
        view.table().clone(),
        view.resources(),
        view.ground().items().to_vec(),
        view.world().capture_projection_source(4096).map_err(show)?,
    );
    drop(view);
    for tick in 1..=200 {
        assert!(
            !connection.tick().map_err(show)?,
            "idle drag tick{tick} published output"
        );
        pump(&mut connection)?;
    }
    assert_eq!(trace.borrow().output.len(), output_start);
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(view.actor().revision, actor_revision);
    assert_eq!(view.ground().tick(), tick_before + 200);
    assert_eq!(view.motion(), motion_before);
    assert_eq!(
        (
            view.actor().inventory.clone(),
            view.menu().clone(),
            view.table().clone(),
            view.resources(),
            view.ground().items().to_vec(),
            view.world().capture_projection_source(4096).map_err(show)?
        ),
        custody
    );
    drop(view);
    click(
        &mut connection,
        &trace,
        -999,
        2,
        5,
        &[(9, item(102, 3)), (10, item(102, 3))],
        None,
    )?;
    // Recover the same six earned planks by legitimate clicks for refusal cases.
    click(&mut connection, &trace, 9, 0, 0, &[(9, None)], item(102, 3))?;
    click(
        &mut connection,
        &trace,
        10,
        0,
        0,
        &[(10, item(102, 6))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        10,
        0,
        0,
        &[(10, None)],
        item(102, 6),
    )?;

    for fault in 0..5 {
        drag_intent(&mut connection, &trace, -999, 0)?;
        drag_intent(&mut connection, &trace, 9, 1)?;
        let before = drag_stamp(&connection)?;
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        let tick_before = view.ground().tick();
        let custody = (
            view.actor().inventory.clone(),
            view.menu().clone(),
            view.table().clone(),
            view.resources(),
            view.ground().items().to_vec(),
            view.world().capture_projection_source(4096).map_err(show)?,
        );
        drop(view);
        let mut snapshot = content(&trace)?;
        let expected = match fault {
            0 => R::PredictionMismatch,
            1 => {
                snapshot.content.state_id += 1;
                R::FutureState
            }
            2 => R::DragInterrupted,
            4 => {
                snapshot.content.state_id = 0;
                R::UnknownOrExpiredState
            }
            _ => {
                for _ in 0..201 {
                    connection.tick().map_err(show)?;
                    pump(&mut connection)?;
                }
                R::DragInterrupted
            }
        };
        let (slot, button, mode) = if fault == 2 { (9, 0, 0) } else { (-999, 2, 5) };
        let packet = predicted_click(&snapshot, slot, button, mode, &[], item(102, 6)).0;
        inject(&mut connection, &trace, 0x12, &packet)?;
        assert_eq!(
            connection.bootstrap().gameplay().last_inventory_refusal(),
            Some(expected),
            "controlled drag fault{fault}"
        );
        // Scheduler time can advance in the expiry case; physical owned custody
        // and resource state remain unchanged there as well.
        if fault != 3 {
            assert_eq!(drag_stamp(&connection)?, before);
        }
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(
            view.menu().cursor().map(|s| (s.item(), s.count())),
            Some((ItemId(102), 6))
        );
        assert!(view.actor().inventory.slots()[9].is_none());
        assert_eq!(
            view.ground().tick(),
            tick_before + if fault == 3 { 201 } else { 0 }
        );
        assert_eq!(
            (
                view.actor().inventory.clone(),
                view.menu().clone(),
                view.table().clone(),
                view.resources(),
                view.ground().items().to_vec(),
                view.world().capture_projection_source(4096).map_err(show)?
            ),
            custody
        );
    }
    drag_intent(&mut connection, &trace, -999, 4)?;
    drag_intent(&mut connection, &trace, 9, 5)?;
    close_menu(&mut connection, &trace)?;
    assert_eq!(content(&trace)?.content.carried, None);
    let before = drag_stamp(&connection)?;
    let packet = predicted_click(&content(&trace)?, -999, 6, 5, &[], None).0;
    inject(&mut connection, &trace, 0x12, &packet)?;
    assert_eq!(
        connection.bootstrap().gameplay().last_inventory_refusal(),
        Some(R::DragPhase)
    );
    assert_eq!(drag_stamp(&connection)?, before);
    connection.close();
    connection.release_closed().map_err(|(_, e)| show(e))?;
    Ok(())
}
#[test]
fn framed_controlled_drag_partial_output_failure_reconnect_retains_exact_committed_distribution()
-> Result<(), String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    earn_table(&mut connection, &trace, &mut 0)?;
    click(
        &mut connection,
        &trace,
        36,
        0,
        0,
        &[(36, None)],
        item(102, 6),
    )?;
    drag_intent(&mut connection, &trace, -999, 4)?;
    for slot in [9, 10] {
        drag_intent(&mut connection, &trace, slot, 5)?;
    }
    let end = predicted_click(
        &content(&trace)?,
        -999,
        6,
        5,
        &[(9, item(102, 1)), (10, item(102, 1))],
        item(102, 4),
    )
    .0;
    let frame = encode_uncompressed(
        0x12,
        &end,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    let drained = trace.borrow().output.len();
    trace.borrow_mut().write_cap = 1;
    trace.borrow_mut().incoming.push_back(frame);
    for _ in 0..64 {
        if trace.borrow().output.len() > drained {
            break;
        }
        connection.poll().map_err(show)?;
    }
    assert_eq!(trace.borrow().output.len() - drained, 1);
    trace.borrow_mut().write_cap = 0;
    let committed = drag_stamp(&connection)?;
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(
        view.actor().inventory.slots()[9].map(|s| (s.item(), s.count())),
        Some((ItemId(102), 1))
    );
    assert_eq!(
        view.actor().inventory.slots()[10].map(|s| (s.item(), s.count())),
        Some((ItemId(102), 1))
    );
    assert_eq!(
        view.menu().cursor().map(|s| (s.item(), s.count())),
        Some((ItemId(102), 4))
    );
    drop(view);
    trace.borrow_mut().fail_writes = true;
    assert!(connection.poll().is_err());
    assert!(connection.is_closed());
    connection.release_closed().map_err(|(_, e)| show(e))?;
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        committed
    );
    let (mut resumed, retrace) = connect(&mut resident)?;
    assert_eq!(content(&retrace)?.content.slots[9], item(102, 1));
    assert_eq!(content(&retrace)?.content.slots[10], item(102, 1));
    assert_eq!(content(&retrace)?.content.carried, item(102, 4));
    let before = drag_stamp(&resumed)?;
    inject(&mut resumed, &retrace, 0x12, &end)?;
    assert_eq!(drag_stamp(&resumed)?, before);
    resumed.close();
    resumed.release_closed().map_err(|(_, e)| show(e))?;
    Ok(())
}

// D02 is Ironleaf's declared16-entry semantic window, not a claimed universal
// vanilla queue capacity. Every packet below uses the original bounded driver.
fn drag_history_intent(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    base: i32,
    slot: i16,
    button: i8,
) -> Result<(), String> {
    let current = content(trace)?;
    let stamp = drag_stamp(connection)?;
    let output = trace.borrow().output.len();
    let mut old = current.clone();
    old.content.state_id = base;
    let packet = predicted_click(&old, slot, button, 5, &[], current.content.carried).0;
    inject(connection, trace, 0x12, &packet)?;
    assert_eq!(drag_stamp(connection)?, stamp);
    assert_eq!(content(trace)?, current);
    assert_eq!(trace.borrow().output.len(), output);
    Ok(())
}
#[test]
fn framed_controlled_drag_history_fifteen_sixteen_seventeen_and_failed_end_keep_earned_item()
-> Result<(), String> {
    use ironleaf_host::gameplay_slice::InventoryRefusal as R;
    for case in 0..3 {
        let mut resident = earned_resident()?;
        let (mut connection, trace) = connect(&mut resident)?;
        mine(&mut connection, &trace, position(1, 1, 2), &mut 0)?;
        assert_eq!(content(&trace)?.content.slots[36], item(101, 1));
        click(
            &mut connection,
            &trace,
            36,
            0,
            0,
            &[(36, None)],
            item(101, 1),
        )?;
        let base = content(&trace)?.content.state_id;
        let menu_base = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?
            .menu()
            .revision();
        let transactions = if case == 1 { 16 } else { 15 };
        // Distinct legitimate empty-slot hotbar swaps keep the one earned log
        // on the cursor, while retaining all old-base semantic history entries.
        for index in 0..transactions {
            let mut old = content(&trace)?;
            old.content.state_id = base;
            let packet = predicted_click(&old, 9 + index as i16, 1, 2, &[], item(101, 1)).0;
            inject(&mut connection, &trace, 0x12, &packet)?;
            assert_eq!(
                connection.bootstrap().gameplay().inventory_state(),
                base + index + 1
            );
            let view = connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?;
            assert!(view.actor().inventory.slots().iter().all(Option::is_none));
            assert_eq!(
                view.menu().cursor().map(|s| (s.item(), s.count())),
                Some((ItemId(101), 1))
            );
            assert_eq!(view.menu().revision(), menu_base + index as u64 + 1);
        }
        let (failed_packet, expected_refusal) = if case == 1 {
            // Old-base START itself is request17 after16 actual transactions.
            let mut old = content(&trace)?;
            old.content.state_id = base;
            (
                predicted_click(&old, -999, 4, 5, &[], item(101, 1)).0,
                R::HistoryExhausted,
            )
        } else {
            let inputs = connection.bootstrap().gameplay().accepted_inputs();
            let before = drag_stamp(&connection)?;
            drag_history_intent(&mut connection, &trace, base, -999, 4)?;
            drag_history_intent(&mut connection, &trace, base, 9, 5)?;
            drag_history_intent(&mut connection, &trace, base, 9, 5)?;
            assert_eq!(
                connection.bootstrap().gameplay().accepted_inputs(),
                inputs + 3
            );
            assert_eq!(
                connection.bootstrap().gameplay().inventory_state(),
                base + 15
            );
            assert_eq!(drag_stamp(&connection)?, before);
            let mut old = content(&trace)?;
            old.content.state_id = base;
            if case == 0 {
                let end = predicted_click(&old, -999, 6, 5, &[(9, item(101, 1))], None).0;
                inject(&mut connection, &trace, 0x12, &end)?;
                assert_eq!(
                    connection.bootstrap().gameplay().accepted_inputs(),
                    inputs + 4
                );
                assert_eq!(
                    connection.bootstrap().gameplay().inventory_state(),
                    base + 16
                );
                let view = connection
                    .bootstrap()
                    .gameplay()
                    .controlled_snapshot()
                    .map_err(show)?;
                assert_eq!(view.menu().revision(), menu_base + 16);
                assert_eq!(view.menu().cursor(), None);
                assert_eq!(
                    view.actor().inventory.slots()[9].map(|s| (s.item(), s.count())),
                    Some((ItemId(101), 1))
                );
                // Repeated END is semantic attempt17, separately from phase packets.
                // No history key is evicted.
                (end, R::HistoryExhausted)
            } else {
                // Correct target, deliberately wrong END prediction at15:
                // candidate discard must keep every legitimate prior state.
                (
                    predicted_click(&old, -999, 6, 5, &[], item(101, 1)).0,
                    R::PredictionMismatch,
                )
            }
        };
        let stamp = drag_stamp(&connection)?;
        let wire_state = connection.bootstrap().gameplay().inventory_state();
        let inputs = connection.bootstrap().gameplay().accepted_inputs();
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        let inventory = view.actor().inventory.clone();
        let menu = view.menu().clone();
        let table = view.table().clone();
        let resources = view.resources();
        let ground = view.ground().try_snapshot().map_err(show)?;
        let world = view.world().capture_projection_source(4096).map_err(show)?;
        let motion = view.motion();
        drop(view);
        inject(&mut connection, &trace, 0x12, &failed_packet)?;
        assert_eq!(
            connection.bootstrap().gameplay().last_inventory_refusal(),
            Some(expected_refusal),
            "D02case{case}"
        );
        assert_eq!(
            connection.bootstrap().gameplay().accepted_inputs(),
            inputs + 1
        );
        // Correction publishes a new wire state, without a model transaction.
        assert_eq!(
            connection.bootstrap().gameplay().inventory_state(),
            wire_state + 1
        );
        assert_eq!(drag_stamp(&connection)?, stamp);
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(view.actor().inventory, &inventory);
        assert_eq!(view.menu(), &menu);
        assert_eq!(view.table(), &table);
        assert_eq!(view.resources(), resources);
        assert_eq!(view.ground().try_snapshot().map_err(show)?, ground);
        assert_eq!(
            view.world().capture_projection_source(4096).map_err(show)?,
            world
        );
        assert_eq!(view.motion(), motion);
        drop(view);
        if case != 0 {
            // A legitimate new publication/window remains usable. Cursor and
            // inventory were preserved; no reset/refill makes this possible.
            drag_intent(&mut connection, &trace, -999, 4)?;
            for _ in 0..2 {
                drag_intent(&mut connection, &trace, 9, 5)?;
            }
            click(
                &mut connection,
                &trace,
                -999,
                6,
                5,
                &[(9, item(101, 1))],
                None,
            )?;
        }
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(view.menu().cursor(), None);
        assert!(view.table().is_empty());
        assert!(view.ground().items().is_empty());
        assert_eq!(
            view.actor()
                .inventory
                .slots()
                .iter()
                .flatten()
                .map(|s| s.count())
                .sum::<u32>(),
            1
        );
        assert_eq!(
            view.actor().inventory.slots()[9].map(|s| (s.item(), s.count())),
            Some((ItemId(101), 1))
        );
        assert_eq!(view.menu().revision(), menu_base + transactions as u64 + 1);
        drop(view);
        connection.close();
        connection.release_closed().map_err(|(_, e)| show(e))?;
    }
    Ok(())
}

// D01 count oracles. Authored world cells are the only material source; each
// resulting stack is earned through the existing framed mining/crafting driver.
fn assert_drag_count_materials(
    connection: &Connection<'_>,
    expected: MaterialUnits,
) -> Result<(), String> {
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    let resources = view.resources();
    assert_eq!(resources.source, expected);
    assert_eq!(resources.destroyed, MaterialUnits::default());
    assert_eq!(resources.tools, [Default::default(); 2]);
    assert_eq!(view.actor().inventory.max_count(), 64);
    let world = view.world().capture_projection_source(4096).map_err(show)?;
    assert_eq!(world.default_state, BlockState(0));
    let mut actual = MaterialUnits::default();
    let mut add = |units: MaterialUnits| -> Result<(), String> {
        actual.wood = actual
            .wood
            .checked_add(units.wood)
            .ok_or("wood sum overflow")?;
        actual.stone = actual
            .stone
            .checked_add(units.stone)
            .ok_or("stone sum overflow")?;
        Ok(())
    };
    for (_, state) in world.entries {
        add(resources.profile.block_units(state))?;
    }
    for stack in view
        .actor()
        .inventory
        .slots()
        .iter()
        .copied()
        .chain([view.menu().cursor()])
        .chain(view.table().cells().iter().copied())
        .chain(
            view.ground()
                .items()
                .iter()
                .map(|ground| Some(ground.stack)),
        )
        .flatten()
    {
        add(resources.profile.stack_units(stack).map_err(show)?)?;
    }
    assert_eq!(actual, expected);
    Ok(())
}

#[test]
fn framed_controlled_drag_source_variant_preserves_original_default_fixture() -> Result<(), String>
{
    // Independent original literals: the source parameterization must not
    // change any of the old fourteen tests' default source or protected floor.
    let mut entries: Vec<_> = (0..16)
        .flat_map(|x| (0..16).map(move |z| (LocalBlockPos { x, y: 0, z }, BlockState(99))))
        .collect();
    entries.extend(
        [(1, 1, 2), (1, 2, 2), (2, 1, 1)]
            .map(|(x, y, z)| (LocalBlockPos { x, y, z }, BlockState(10))),
    );
    entries.extend(
        [(3, 1, 2), (3, 2, 2), (3, 1, 3), (3, 1, 1)]
            .map(|(x, y, z)| (LocalBlockPos { x, y, z }, BlockState(11))),
    );
    entries.sort_by_key(|entry| entry.0);
    let expected = ironleaf_world::ChunkSnapshot {
        position: ChunkPos { x: 0, z: 0 },
        default_state: BlockState(0),
        entries,
    };
    for delayed in [false, true] {
        let mut resident = earned_resident_with_delayed(delayed)?;
        let (mut connection, trace) = connect(&mut resident)?;
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(
            view.world().capture_projection_source(4096).map_err(show)?,
            expected
        );
        assert_eq!(view.actor().position, position(2, 1, 2));
        assert_eq!(
            view.actor().inventory,
            &Inventory::new(41, 41, 64).map_err(show)?
        );
        assert_eq!(view.menu().cursor(), None);
        assert!(view.table().is_empty());
        assert!(view.ground().items().is_empty());
        assert!(view.motion().is_some());
        let timing = MiningTiming::new(1, 1).map_err(show)?;
        let timing = if delayed {
            timing.with_delayed_completion(2, 2).map_err(show)?
        } else {
            timing
        };
        assert_eq!(
            view.config(),
            ControlledSurvivalConfig::new(view.resources().profile).with_mining(
                ControlledMiningRules {
                    log: timing,
                    wooden_stone: timing,
                    stone_stone: timing,
                    pickup_delay: 0
                }
            )
        );
        drop(view);
        assert!(content(&trace)?.content.slots.iter().all(Option::is_none));
        assert_drag_count_materials(&connection, MaterialUnits { wood: 24, stone: 4 })?;
        connection.close();
        connection.release_closed().map_err(|(_, e)| show(e))?;
    }
    Ok(())
}

#[test]
fn framed_controlled_drag_five_over_three_keeps_literal_remainder() -> Result<(), String> {
    for button in [0, 4] {
        let mut resident = earned_resident()?;
        let (mut connection, trace) = connect(&mut resident)?;
        assert_drag_count_materials(&connection, MaterialUnits { wood: 24, stone: 4 })?;
        earn_table(&mut connection, &trace, &mut 0)?;
        click(
            &mut connection,
            &trace,
            36,
            0,
            0,
            &[(36, None)],
            item(102, 6),
        )?;
        click(
            &mut connection,
            &trace,
            9,
            1,
            0,
            &[(9, item(102, 1))],
            item(102, 5),
        )?;
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        let world = view.world().capture_projection_source(4096).map_err(show)?;
        let ground = view.ground().try_snapshot().map_err(show)?;
        let table = view.table().clone();
        let resources = view.resources();
        drop(view);
        drag_intent(&mut connection, &trace, -999, button)?;
        for slot in [1, 3, 45] {
            drag_intent(&mut connection, &trace, slot, button + 1)?;
        }
        click(
            &mut connection,
            &trace,
            -999,
            button + 2,
            5,
            &[
                (1, item(102, 1)),
                (3, item(102, 1)),
                (45, item(102, 1)),
                (0, item(103, 4)),
            ],
            item(102, 2),
        )?;
        let wire = content(&trace)?;
        assert_eq!(wire.content.slots[9], item(102, 1));
        assert_eq!(wire.content.slots[37], item(103, 4));
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(
            view.world().capture_projection_source(4096).map_err(show)?,
            world
        );
        assert_eq!(view.ground().try_snapshot().map_err(show)?, ground);
        assert_eq!(view.table(), &table);
        assert_eq!(view.resources().source, resources.source);
        assert_eq!(view.resources().destroyed, resources.destroyed);
        assert_eq!(view.resources().tools, resources.tools);
        assert_eq!(
            view.actor()
                .inventory
                .slots()
                .iter()
                .flatten()
                .filter(|s| s.item() == ItemId(102))
                .map(|s| s.count())
                .sum::<u32>(),
            4
        );
        assert_eq!(
            view.menu().cursor().map(|s| (s.item(), s.count())),
            Some((ItemId(102), 2))
        );
        drop(view);
        assert_drag_count_materials(&connection, MaterialUnits { wood: 24, stone: 4 })?;
        connection.close();
        connection.release_closed().map_err(|(_, e)| show(e))?;
    }
    Ok(())
}

#[test]
fn framed_controlled_drag_earned_sixty_eight_planks_clips_without_redistribution()
-> Result<(), String> {
    let mut logs = Vec::new();
    for y in 0..=1 {
        for x in 1..=3 {
            for z in 1..=3 {
                if (x, z) != (2, 2) {
                    logs.push((x, y, z));
                }
            }
        }
    }
    logs.push((1, 2, 2));
    assert_eq!(logs.len(), 17);
    let mut resident = earned_resident_from_source(false, &logs, &[])?;
    let (mut connection, trace) = connect(&mut resident)?;
    assert_drag_count_materials(
        &connection,
        MaterialUnits {
            wood: 136,
            stone: 0,
        },
    )?;
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(view.actor().position, position(2, 1, 2));
    assert!(view.actor().inventory.slots().iter().all(Option::is_none));
    assert_eq!(
        view.motion().ok_or("source motion")?.position,
        [2.5, 1.0, 2.5]
    );
    assert_eq!(view.menu().cursor(), None);
    assert!(view.table().is_empty());
    assert!(view.ground().items().is_empty());
    assert_eq!(
        view.world().block(position(2, 0, 2)).map_err(show)?,
        BlockState(99)
    );
    let initial_world = view.world().capture_projection_source(4096).map_err(show)?;
    assert_eq!(
        initial_world
            .entries
            .iter()
            .filter(|(_, s)| *s == BlockState(10))
            .count(),
        17
    );
    assert_eq!(
        initial_world
            .entries
            .iter()
            .filter(|(_, s)| *s == BlockState(99))
            .count(),
        248
    );
    drop(view);
    let mut sequence = 0;
    for &(x, y, z) in &logs {
        // Existing pickup radius is 2 from fractional spawn [2.5, 1.0, 2.5].
        let d2 = (f64::from(x) - 2.0).powi(2)
            + (f64::from(y) - 0.5).powi(2)
            + (f64::from(z) - 2.0).powi(2);
        assert!(d2 <= 3.25);
        mine(
            &mut connection,
            &trace,
            position(i32::from(x), y, i32::from(z)),
            &mut sequence,
        )?;
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(
            view.motion().ok_or("mining motion")?.position,
            [2.5, 1.0, 2.5]
        );
    }
    assert_eq!(content(&trace)?.content.slots[36], item(101, 17));
    assert_drag_count_materials(
        &connection,
        MaterialUnits {
            wood: 136,
            stone: 0,
        },
    )?;
    click(
        &mut connection,
        &trace,
        36,
        0,
        0,
        &[(36, None)],
        item(101, 17),
    )?;
    click(
        &mut connection,
        &trace,
        1,
        0,
        0,
        &[(1, item(101, 17)), (0, item(102, 4))],
        None,
    )?;
    for remaining in (1..=16).rev() {
        click(
            &mut connection,
            &trace,
            0,
            0,
            0,
            &[(1, item(101, remaining))],
            item(102, (17 - remaining) * 4),
        )?;
    }
    // Sixteen genuine recipe takes fill the cursor to64. Store that before the
    // seventeenth take: neither packet prediction nor owner ever holds68 in one cell.
    click(
        &mut connection,
        &trace,
        36,
        0,
        0,
        &[(36, item(102, 64))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        0,
        0,
        0,
        &[(1, None), (0, None)],
        item(102, 4),
    )?;
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, item(102, 4))],
        None,
    )?;
    assert_drag_count_materials(
        &connection,
        MaterialUnits {
            wood: 136,
            stone: 0,
        },
    )?;
    click(
        &mut connection,
        &trace,
        36,
        1,
        0,
        &[(36, item(102, 32))],
        item(102, 32),
    )?;
    for count in 33..=63 {
        click(
            &mut connection,
            &trace,
            36,
            1,
            0,
            &[(36, item(102, count))],
            item(102, 64 - count),
        )?;
    }
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, item(102, 5))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, None)],
        item(102, 5),
    )?;
    let wire = content(&trace)?;
    assert_eq!(wire.content.slots[36], item(102, 63));
    assert_eq!(wire.content.carried, item(102, 5));
    assert!(
        wire.content
            .slots
            .iter()
            .enumerate()
            .all(|(slot, stack)| slot == 36 || stack.is_none())
    );
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    let resources = view.resources();
    let world = view.world().capture_projection_source(4096).map_err(show)?;
    assert!(world.entries.iter().all(|(_, s)| *s == BlockState(99)));
    assert_eq!(world.entries.len(), 248);
    drop(view);
    drag_intent(&mut connection, &trace, -999, 0)?;
    for slot in [36, 38] {
        drag_intent(&mut connection, &trace, slot, 1)?;
    }
    // floor(5/2)=2 per target. The63 stack accepts only1; that clipped1 is
    // retained on the cursor, never redistributed to the other target.
    click(
        &mut connection,
        &trace,
        -999,
        2,
        5,
        &[(36, item(102, 64)), (38, item(102, 2))],
        item(102, 2),
    )?;
    let wire = content(&trace)?;
    assert_eq!(wire.content.slots[36], item(102, 64));
    assert_eq!(wire.content.slots[38], item(102, 2));
    assert_eq!(wire.content.carried, item(102, 2));
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(
        view.actor().inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((ItemId(102), 64))
    );
    assert_eq!(
        view.actor().inventory.slots()[2].map(|s| (s.item(), s.count())),
        Some((ItemId(102), 2))
    );
    assert_eq!(
        view.actor()
            .inventory
            .slots()
            .iter()
            .flatten()
            .map(|s| s.count())
            .sum::<u32>(),
        66
    );
    assert_eq!(
        view.menu().cursor().map(|s| (s.item(), s.count())),
        Some((ItemId(102), 2))
    );
    assert!(view.table().is_empty());
    assert!(view.ground().items().is_empty());
    assert_eq!(view.resources().source, resources.source);
    assert_eq!(view.resources().destroyed, resources.destroyed);
    assert_eq!(view.resources().tools, resources.tools);
    assert_eq!(
        view.world().capture_projection_source(4096).map_err(show)?,
        world
    );
    assert_eq!(
        view.world().block(position(2, 0, 2)).map_err(show)?,
        BlockState(99)
    );
    drop(view);
    assert_drag_count_materials(
        &connection,
        MaterialUnits {
            wood: 136,
            stone: 0,
        },
    )?;
    connection.close();
    connection.release_closed().map_err(|(_, e)| show(e))?;
    Ok(())
}

// Paired caller release tests use synthetic lower transport and the existing
// real resident/fault delegate. No sealed authentication or native mapping is made.
#[cfg(feature = "native-http")]
macro_rules! retirement_physical {
    ($snapshot:expr) => {{
        let view = $snapshot.map_err(show)?;
        (
            SavedSourceStamp::observe(&view),
            view.actor().position,
            view.actor().inventory.clone(),
            view.menu().clone(),
            view.table().clone(),
            view.resources(),
            view.ground().try_snapshot().map_err(show)?,
            view.world().capture_projection_source(4096).map_err(show)?,
            view.motion(),
            view.config(),
            view.context(),
        )
    }};
}

#[cfg(feature = "native-http")]
struct RetirementTransport {
    drops: Rc<std::cell::Cell<usize>>,
    io: Rc<std::cell::Cell<usize>>,
}
#[cfg(feature = "native-http")]
impl Drop for RetirementTransport {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}
#[cfg(feature = "native-http")]
impl CandidateTransport for RetirementTransport {
    fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.io.set(self.io.get() + 1);
        Err(TransportFault)
    }
    fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
        self.io.set(self.io.get() + 1);
        Err(TransportFault)
    }
}
#[cfg(feature = "native-http")]
impl BoundedTransport for RetirementTransport {
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        Err(TransportFault)
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        Err(TransportFault)
    }
}

#[cfg(feature = "native-http")]
fn earned_retirement_resident() -> Result<ResidentSurvivalSession, String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    let mut sequence = 0;
    earn_table(&mut connection, &trace, &mut sequence)?;
    place(&mut connection, &trace, position(2, 1, 3), &mut sequence)?;
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, None)],
        item(102, 6),
    )?;
    click(
        &mut connection,
        &trace,
        1,
        1,
        0,
        &[(1, item(102, 1))],
        item(102, 5),
    )?;
    assert_drag_count_materials(&connection, MaterialUnits { wood: 24, stone: 4 })?;
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    let view = resident.shared_snapshot().map_err(show)?;
    assert_eq!(
        view.context(),
        ironleaf_integration::fractional_survival::ControlledMenuContext::RetainedTable
    );
    assert_eq!(
        view.table().cells()[0].map(|s| (s.item(), s.count())),
        Some((ItemId(102), 1))
    );
    assert_eq!(
        view.menu().cursor().map(|s| (s.item(), s.count())),
        Some((ItemId(102), 5))
    );
    drop(view);
    Ok(resident)
}

#[cfg(feature = "native-http")]
fn retirement_connection<'a>(
    resident: &'a mut ResidentSurvivalSession,
    armed: Rc<std::cell::Cell<bool>>,
    drops: Rc<std::cell::Cell<usize>>,
    io: Rc<std::cell::Cell<usize>>,
    request: Rc<std::cell::Cell<Option<ControlledRequest>>>,
    hook_calls: Rc<std::cell::Cell<usize>>,
    end_calls: Rc<std::cell::Cell<usize>>,
) -> Result<
    BoundedConnection<RetirementTransport, fault_authority::Gate<ResidentAuthority<'a>>>,
    String,
> {
    use fault_authority::{Fault, Gate, Point};
    let profile = resident.shared_snapshot().map_err(show)?.config().profile();
    let states: Vec<_> = [0, 10, 11, 12, 13, 14, 99]
        .map(|state| StateMapping {
            state: BlockState(state),
            external_id: state as i32,
        })
        .into();
    let bindings =
        FiniteSurvivalBindings::new(profile, [101, 102, 103, 104, 105, 106, 107], &states)
            .map_err(show)?;
    let authority = resident
        .borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60)
        .map_err(show)?;
    let gate = Gate::new(
        authority,
        Point::Retirement,
        Fault::Frozen,
        armed,
        Rc::new(std::cell::Cell::new(0)),
    )
    .observe_retirement_request(request)
    .observe_release_calls(hook_calls, end_calls);
    let bootstrap = CandidateBootstrap::new_controlled_motion(
        gate,
        bindings,
        MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?,
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 0,
        },
        BootstrapLimits {
            maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
            chunk: CandidateChunkLimits {
                maximum_output_bytes: 131072,
                maximum_cells: CHUNK_CELLS,
                maximum_comparisons: 196608,
            },
            gameplay: GameplaySliceLimits {
                gameplay: GameplayLimits {
                    maximum_payload_bytes: 64,
                },
                inventory: inventory_limits(),
            },
        },
        FiniteCandidateChunkLimits {
            maximum_output_bytes: 131072,
            maximum_cells: CHUNK_CELLS,
            maximum_comparisons: FINITE_CHUNK_COMPARISONS,
        },
        &mut ProjectionCredits {
            cells: CHUNK_CELLS,
            comparisons: FINITE_CHUNK_COMPARISONS,
        },
    )
    .map_err(show)?;
    BoundedConnection::new_bounded(
        RetirementTransport { drops, io },
        exchange()?,
        bootstrap,
        Instant::now()
            + Duration::from_secs(
                ironleaf_session_policy::SessionPolicy::Railway60.whole_seconds(),
            ),
    )
    .map_err(show)
}

#[cfg(feature = "native-http")]
#[test]
fn typed_release_open_and_retirement_failure_retain_complete_earned_custody_and_prior_result()
-> Result<(), String> {
    use crate::session_loop::{
        ControlledConnectionOutcome as Outcome, release_controlled_connection,
    };
    use std::cell::Cell;
    for closed in [false, true] {
        for prior_refused in [false, true] {
            let mut resident = earned_retirement_resident()?;
            let armed = Rc::new(Cell::new(true));
            let drops = Rc::new(Cell::new(0));
            let io = Rc::new(Cell::new(0));
            let observed_request = Rc::new(Cell::new(None));
            let hook_calls = Rc::new(Cell::new(0));
            let end_calls = Rc::new(Cell::new(0));
            let mut connection = retirement_connection(
                &mut resident,
                armed.clone(),
                drops.clone(),
                io.clone(),
                observed_request.clone(),
                hook_calls.clone(),
                end_calls.clone(),
            )?;
            let physical =
                retirement_physical!(connection.bootstrap().gameplay().controlled_snapshot());
            let request = observed_request
                .get()
                .ok_or("initial actual authority request was not observed")?;
            if closed {
                connection.close();
            }
            let protocol = (connection.observation(), connection.diagnostics());
            let prior = if prior_refused {
                Err(crate::launch::LaunchError::Runtime(
                    "prior semantic refusal",
                ))
            } else {
                Ok(())
            };
            let (mut connection, result) = match release_controlled_connection(connection, prior) {
                Outcome::ReleaseBlocked {
                    connection,
                    error,
                    result,
                } => {
                    if closed {
                        assert!(matches!(error, Some(ironleaf_host::candidate_bootstrap::BootstrapError::Gameplay(
                            ironleaf_host::gameplay_slice::GameplaySliceError::AuthorityFrozen
                        ))));
                    } else {
                        assert!(error.is_none());
                    }
                    (connection, result)
                }
                _ => return Err("release failure did not retain complete connection".into()),
            };
            assert_eq!(hook_calls.get(), usize::from(closed));
            assert_eq!(end_calls.get(), usize::from(closed));
            let expected = if prior_refused {
                Err(crate::launch::LaunchError::Runtime(
                    "prior semantic refusal",
                ))
            } else {
                Ok(())
            };
            assert_eq!(result, expected);
            assert_eq!(connection.is_closed(), closed);
            assert_eq!(connection.transport().is_some(), !closed);
            assert_eq!(
                (connection.observation(), connection.diagnostics()),
                protocol
            );
            assert_eq!(drops.get(), usize::from(closed));
            assert_eq!(io.get(), 0);
            observed_request.set(None);
            assert_eq!(
                retirement_physical!(connection.bootstrap().gameplay().controlled_snapshot()),
                physical
            );
            assert_eq!(observed_request.get(), Some(request));
            // Only the explicit test fault is disarmed. Legitimate custody was
            // never repaired, reloaded, refilled or replaced to allow release.
            armed.set(false);
            connection.close();
            match release_controlled_connection(connection, result) {
                Outcome::Released { result } => assert_eq!(result, expected),
                _ => return Err("explicit fault-free release did not complete".into()),
            }
            assert_eq!(hook_calls.get(), usize::from(closed) + 1);
            assert_eq!(end_calls.get(), usize::from(closed) + 1);
            assert_eq!(drops.get(), 1);
            assert_eq!(io.get(), 0);
            assert_eq!(retirement_physical!(resident.shared_snapshot()), physical);
            assert_ne!(resident.controlled_request().map_err(show)?, request);
            assert_eq!(resident.last_confirmed_generation(), None);
        }
    }
    Ok(())
}

// F is an unsequenced control. Its target cannot choose a hand or consume a
// block prediction receipt. Repeated controls are ordered swaps, not new grants.
fn hand_control() -> ServerboundGameplay {
    ServerboundGameplay::Action(PlayerAction {
        action: 7,
        sequence: 0,
        packed_position: 0,
        face: 0,
    })
}
fn swap_hands(connection: &mut Connection<'_>, trace: &Rc<RefCell<Trace>>) -> Result<(), String> {
    gameplay(connection, trace, hand_control())
}
fn assert_two_hand_swaps(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
) -> Result<(), String> {
    let before = content(trace)?;
    assert_eq!(before.container_id, 0);
    let selected = connection.bootstrap().gameplay().selected();
    let (world_revision, world, ground, resources, table, position, tick) = {
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        (
            view.world().revision(),
            view.world()
                .capture_projection_source(4096)
                .map_err(show)?
                .entries,
            view.ground().items().to_vec(),
            view.resources(),
            *view.table().cells(),
            view.actor().position,
            view.ground().tick(),
        )
    };
    let mut expected = before.content.slots;
    expected.swap(36 + usize::from(selected), 45);
    swap_hands(connection, trace)?;
    let swapped = content(trace)?;
    assert_eq!(swapped.content.slots, expected);
    assert_eq!(swapped.content.carried, before.content.carried);
    assert_eq!(swapped.content.state_id, before.content.state_id + 1);
    assert_eq!(connection.bootstrap().gameplay().selected(), selected);
    swap_hands(connection, trace)?;
    let restored = content(trace)?;
    assert_eq!(restored.content.slots, before.content.slots);
    assert_eq!(restored.content.carried, before.content.carried);
    assert_eq!(restored.content.state_id, swapped.content.state_id + 1);
    let view = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?;
    assert_eq!(view.world().revision(), world_revision);
    assert_eq!(
        view.world()
            .capture_projection_source(4096)
            .map_err(show)?
            .entries,
        world
    );
    assert_eq!(view.ground().items(), ground);
    let after_resources = view.resources();
    assert_eq!(after_resources.revision, resources.revision + 2);
    assert_eq!(after_resources.profile, resources.profile);
    assert_eq!(after_resources.source, resources.source);
    assert_eq!(after_resources.destroyed, resources.destroyed);
    assert_eq!(after_resources.tools, resources.tools);
    assert_eq!(*view.table().cells(), table);
    assert_eq!(view.actor().position, position);
    assert_eq!(view.ground().tick(), tick);
    Ok(())
}
#[test]
fn framed_controlled_hand_swap_two_controls_cursor_counts_and_old_clicks() -> Result<(), String> {
    use ironleaf_host::gameplay_slice::InventoryRefusal as R;
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    assert_two_hand_swaps(&mut connection, &trace)?; // both empty, complete publication
    let mut sequence = 0;
    earn_table(&mut connection, &trace, &mut sequence)?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(0),
    )?;
    // Reuse the real inventory offhand click, then retain a different cursor stack.
    click(
        &mut connection,
        &trace,
        37,
        40,
        2,
        &[(37, None), (45, item(103, 4))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        36,
        1,
        0,
        &[(36, item(102, 3))],
        item(102, 3),
    )?;
    let before = content(&trace)?;
    let old = unchanged_click(&before, 9, before.content.state_id);
    assert_two_hand_swaps(&mut connection, &trace)?;
    // F moves the selected planks into the real offhand placement source.
    swap_hands(&mut connection, &trace)?;
    sequence += 1;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 1,
            packed_position: ironleaf_java::packed_position::pack(2, 0, 4).map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence,
        }),
    )?;
    assert_eq!(content(&trace)?.content.slots[36], item(103, 4));
    assert_eq!(content(&trace)?.content.slots[45], item(102, 2));
    assert_eq!(content(&trace)?.content.carried, item(102, 3));
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?
            .world()
            .block(position(2, 1, 4))
            .map_err(show)?,
        BlockState(13)
    );
    let stamp = drag_stamp(&connection)?;
    inject(&mut connection, &trace, 0x12, &old)?;
    assert_eq!(
        connection.bootstrap().gameplay().last_inventory_refusal(),
        Some(R::UnknownOrExpiredState)
    );
    assert_eq!(drag_stamp(&connection)?, stamp);
    let current = content(&trace)?;
    let future = unchanged_click(&current, 9, current.content.state_id + 1);
    inject(&mut connection, &trace, 0x12, &future)?;
    assert_eq!(
        connection.bootstrap().gameplay().last_inventory_refusal(),
        Some(R::FutureState)
    );
    assert_eq!(drag_stamp(&connection)?, stamp);
    assert_two_hand_swaps(&mut connection, &trace)?;
    connection.close();
    connection.release_closed().map_err(|(_, e)| show(e))?;
    Ok(())
}
#[test]
fn framed_controlled_hand_swap_refuses_drag_correction_close_table_and_recovery()
-> Result<(), String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    let mut sequence = 0;
    earn_table(&mut connection, &trace, &mut sequence)?;
    click(
        &mut connection,
        &trace,
        36,
        0,
        0,
        &[(36, None)],
        item(102, 6),
    )?;
    drag_intent(&mut connection, &trace, -999, 4)?;
    let stamp = drag_stamp(&connection)?;
    let before = content(&trace)?;
    let output = trace.borrow().output.len();
    swap_hands(&mut connection, &trace)?;
    assert_eq!(drag_stamp(&connection)?, stamp);
    assert_eq!(content(&trace)?, before);
    assert_eq!(trace.borrow().output.len(), output);
    // The rejected F did not erase the legitimate unfinished gesture.
    drag_intent(&mut connection, &trace, 9, 5)?;
    click(
        &mut connection,
        &trace,
        -999,
        6,
        5,
        &[(9, item(102, 1))],
        item(102, 5),
    )?;
    click(
        &mut connection,
        &trace,
        36,
        0,
        0,
        &[(36, item(102, 5))],
        None,
    )?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([2.5, 100.0, 2.5]),
            rotation: None,
            flags: 0,
        }),
    )?;
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("correction")?;
    let stamp = drag_stamp(&connection)?;
    let before = content(&trace)?;
    let output = trace.borrow().output.len();
    swap_hands(&mut connection, &trace)?;
    assert_eq!(drag_stamp(&connection)?, stamp);
    assert_eq!(content(&trace)?, before);
    assert_eq!(trace.borrow().output.len(), output);
    assert_eq!(
        connection.bootstrap().gameplay().pending_teleport(),
        Some(pending)
    );
    close_menu(&mut connection, &trace)?; // close is deferred while the correction is owned
    swap_hands(&mut connection, &trace)?;
    assert_eq!(drag_stamp(&connection)?, stamp);
    assert_eq!(content(&trace)?, before);
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut connection, &trace, teleport::ACCEPT_ID, ack.as_bytes())?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_none()
    );
    // ACK does not earn time or finish the deferred close. F must still refuse
    // until the host completes that separately owned interval.
    let after_ack = content(&trace)?;
    let stamp = drag_stamp(&connection)?;
    swap_hands(&mut connection, &trace)?;
    assert_eq!(drag_stamp(&connection)?, stamp);
    assert_eq!(content(&trace)?, after_ack);
    let resources = connection
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?
        .resources();
    let close_tick = connection.bootstrap().gameplay().ground_tick();
    assert!(connection.tick().map_err(show)?);
    pump(&mut connection)?;
    for _ in 0..8 {
        if !connection.bootstrap().gameplay().tick_pending() {
            break;
        }
        connection.poll().map_err(show)?;
        pump(&mut connection)?;
    }
    assert!(!connection.bootstrap().gameplay().tick_pending());
    assert_eq!(
        connection.bootstrap().gameplay().ground_tick(),
        close_tick + 1
    );
    let closed = content(&trace)?;
    assert_eq!(closed.container_id, 0);
    assert!(closed.content.state_id > after_ack.content.state_id);
    assert_eq!(closed.content.slots, after_ack.content.slots);
    assert_eq!(closed.content.carried, after_ack.content.carried);
    {
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(
            view.context(),
            ironleaf_integration::fractional_survival::ControlledMenuContext::Player
        );
        assert!(view.table().is_empty());
        assert_eq!(view.resources().source, resources.source);
        assert_eq!(view.resources().destroyed, resources.destroyed);
        assert_eq!(view.resources().tools, resources.tools);
    }
    place(&mut connection, &trace, position(2, 1, 3), &mut sequence)?;
    assert!(content(&trace)?.container_id > 0);
    let stamp = drag_stamp(&connection)?;
    let before = content(&trace)?;
    let output = trace.borrow().output.len();
    swap_hands(&mut connection, &trace)?;
    assert_eq!(drag_stamp(&connection)?, stamp);
    assert_eq!(content(&trace)?, before);
    assert_eq!(trace.borrow().output.len(), output);
    // Retain a real cursor and table input through EOF, then exercise recovery refusal.
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, None)],
        item(102, 5),
    )?;
    click(
        &mut connection,
        &trace,
        1,
        1,
        0,
        &[(1, item(102, 1))],
        item(102, 4),
    )?;
    connection.close();
    connection.release_closed().map_err(|(_, e)| show(e))?;
    let (mut resumed, retrace) = connect(&mut resident)?;
    let stamp = drag_stamp(&resumed)?;
    let before = content(&retrace)?;
    let output = retrace.borrow().output.len();
    swap_hands(&mut resumed, &retrace)?;
    assert_eq!(drag_stamp(&resumed)?, stamp);
    assert_eq!(content(&retrace)?, before);
    assert_eq!(retrace.borrow().output.len(), output);
    resumed.close();
    resumed.release_closed().map_err(|(_, e)| show(e))?;
    Ok(())
}
#[test]
fn controlled_hand_swap_encoding_capacity_failure_preserves_mining_and_every_owner()
-> Result<(), String> {
    use fault_authority::{Fault, Point};
    use std::cell::Cell;
    let empty = ContainerContentEnvelope {
        container_id: 0,
        content: gameplay_inventory::ContainerContent {
            state_id: 127,
            slots: [None; 46],
            carried: None,
        },
    };
    let maximum_payload_bytes =
        gameplay_inventory::encode_container_content(&empty, inventory_limits())
            .map_err(show)?
            .len();
    let mut resident = earned_resident()?;
    let mut controller = lower_fault_controller_with_inventory_limit(
        &mut resident,
        Point::Inventory,
        Fault::Source,
        Rc::new(Cell::new(false)),
        Rc::new(Cell::new(0)),
        InventoryLimits {
            maximum_payload_bytes,
        },
    )?;
    let swap = gameplay::encode_serverbound(
        &hand_control(),
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    // State127 fits. State128 needs one more real VarInt byte: encoding must fail
    // after preparation, before inventory/publication/mining/history commits.
    for _ in 0..128 {
        if controller.inventory_state() == 127 {
            break;
        }
        controller
            .trusted_payload(hand_control().id(), swap.as_bytes())
            .map_err(show)?;
        while controller.pop_output().is_some() {}
    }
    assert_eq!(controller.inventory_state(), 127);
    let start = ServerboundGameplay::Action(PlayerAction {
        action: 0,
        sequence: 1,
        face: 1,
        packed_position: ironleaf_java::packed_position::pack(1, 1, 2).map_err(show)?,
    });
    let bytes = gameplay::encode_serverbound(
        &start,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    controller
        .trusted_payload(start.id(), bytes.as_bytes())
        .map_err(show)?;
    while controller.pop_output().is_some() {}
    assert!(controller.mining_attempt().is_some());
    let before = SavedSourceStamp::observe(&controller.controlled_snapshot().map_err(show)?);
    let attempt = controller.mining_attempt();
    let ack = controller.pending_ack();
    let inputs = controller.accepted_inputs();
    let tick = controller.ground_tick();
    assert!(
        controller
            .trusted_payload(hand_control().id(), swap.as_bytes())
            .is_err()
    );
    assert_eq!(controller.inventory_state(), 127);
    assert_eq!(controller.accepted_inputs(), inputs);
    assert_eq!(controller.mining_attempt(), attempt);
    assert_eq!(controller.pending_ack(), ack);
    assert_eq!(controller.ground_tick(), tick);
    assert_eq!(controller.queued_outputs(), 0);
    assert_eq!(
        SavedSourceStamp::observe(&controller.controlled_snapshot().map_err(show)?),
        before
    );
    Ok(())
}
// Actual resident authority checks; preparation-specific synthetic denials are
// exercised at the private integration preparation seam, not this host Gate.
#[test]
fn resident_source_and_frozen_refusals_preserve_custody() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let before = SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    let generation = resident.last_confirmed_generation();
    let original_wood = resident.parts.policy.input.source_budget.wood;
    resident.parts.policy.input.source_budget.wood = original_wood ^ 1;
    let source_refused = matches!(
        resident.borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60),
        Err(AuthorityError::Source)
    );
    resident.parts.policy.input.source_budget.wood = original_wood;
    assert!(source_refused);
    assert!(resident.parts.owner.is_some());
    assert_eq!(resident.last_confirmed_generation(), generation);
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );

    resident.parts.frozen = true;
    let frozen_refused = matches!(
        resident.borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60),
        Err(AuthorityError::Frozen)
    );
    resident.parts.frozen = false;
    assert!(frozen_refused);
    assert!(resident.parts.owner.is_some());
    assert_eq!(resident.last_confirmed_generation(), generation);
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    Ok(())
}
#[test]
fn framed_worn_tool_hand_swap_partial_failure_reconnect_preserves_wear() -> Result<(), String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    let mut sequence = 0;
    earn_table(&mut connection, &trace, &mut sequence)?;
    place(&mut connection, &trace, position(2, 1, 3), &mut sequence)?;
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, None)],
        item(102, 6),
    )?;
    for cell in 1..=3 {
        click(
            &mut connection,
            &trace,
            cell,
            1,
            0,
            &[(cell as usize, item(102, 1))],
            item(102, 6 - cell as u8),
        )?;
    }
    click(
        &mut connection,
        &trace,
        37,
        0,
        0,
        &[(37, item(102, 3))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        38,
        0,
        0,
        &[(38, None)],
        item(103, 4),
    )?;
    click(
        &mut connection,
        &trace,
        5,
        1,
        0,
        &[(5, item(103, 1))],
        item(103, 3),
    )?;
    click(
        &mut connection,
        &trace,
        8,
        1,
        0,
        &[(8, item(103, 1)), (0, item(106, 1))],
        item(103, 2),
    )?;
    click(
        &mut connection,
        &trace,
        38,
        0,
        0,
        &[(38, item(103, 2))],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        0,
        0,
        0,
        &[
            (0, None),
            (1, None),
            (2, None),
            (3, None),
            (5, None),
            (8, None),
        ],
        item(106, 1),
    )?;
    click(
        &mut connection,
        &trace,
        40,
        0,
        0,
        &[(40, item(106, 1))],
        None,
    )?;
    close_menu(&mut connection, &trace)?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(3),
    )?;
    mine(&mut connection, &trace, position(3, 1, 2), &mut sequence)?;
    let worn = Some(InventoryStack {
        item_id: 106,
        count: 1,
        damage: Some(1),
    });
    assert_eq!(content(&trace)?.content.slots[39], worn);
    assert_eq!(content(&trace)?.content.slots[45], None);
    let before = content(&trace)?.content;
    let payload = gameplay::encode_serverbound(
        &hand_control(),
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    let frame = encode_uncompressed(
        hand_control().id(),
        payload.as_bytes(),
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    let drained = trace.borrow().output.len();
    trace.borrow_mut().write_cap = 1;
    trace.borrow_mut().incoming.push_back(frame);
    for _ in 0..64 {
        if trace.borrow().output.len() > drained {
            break;
        }
        connection.poll().map_err(show)?;
    }
    assert_eq!(trace.borrow().output.len() - drained, 1);
    trace.borrow_mut().write_cap = 0;
    let committed = drag_stamp(&connection)?;
    let committed_world = {
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        let slots = view.actor().inventory.slots();
        assert!(slots[3].is_none());
        let tool = slots[40].ok_or("worn offhand")?;
        assert_eq!((tool.item(), tool.count()), (ItemId(106), 1));
        assert_eq!(
            tool.wear().map(|wear| (wear.damage(), wear.maximum())),
            Some((1, 11))
        );
        assert_eq!(
            slots
                .iter()
                .flatten()
                .filter(|stack| stack.item() == ItemId(106))
                .count(),
            1
        );
        view.world().capture_projection_source(4096).map_err(show)?
    };
    trace.borrow_mut().fail_writes = true;
    assert!(connection.poll().is_err());
    assert!(connection.is_closed());
    connection.release_closed().map_err(|(_, e)| show(e))?;
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        committed
    );
    let (mut resumed, retrace) = connect(&mut resident)?;
    let restored = content(&retrace)?.content;
    let mut expected = before.slots;
    expected.swap(39, 45);
    assert_eq!(restored.slots, expected);
    assert_eq!(restored.carried, before.carried);
    assert_eq!(restored.slots[45], worn);
    let world = resumed
        .bootstrap()
        .gameplay()
        .controlled_snapshot()
        .map_err(show)?
        .world()
        .capture_projection_source(4096)
        .map_err(show)?;
    assert_eq!(world, committed_world);
    resumed.close();
    resumed.release_closed().map_err(|(_, e)| show(e))?;
    Ok(())
}

#[test]
fn framed_controlled_hand_swap_partial_output_failure_reconnect_keeps_exact_hands()
-> Result<(), String> {
    let mut resident = earned_resident()?;
    let (mut connection, trace) = connect(&mut resident)?;
    earn_table(&mut connection, &trace, &mut 0)?;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(0),
    )?;
    click(
        &mut connection,
        &trace,
        37,
        40,
        2,
        &[(37, None), (45, item(103, 4))],
        None,
    )?;
    let payload = gameplay::encode_serverbound(
        &hand_control(),
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    let frame = encode_uncompressed(
        hand_control().id(),
        payload.as_bytes(),
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    let drained = trace.borrow().output.len();
    trace.borrow_mut().write_cap = 1;
    trace.borrow_mut().incoming.push_back(frame);
    for _ in 0..64 {
        if trace.borrow().output.len() > drained {
            break;
        }
        connection.poll().map_err(show)?;
    }
    assert_eq!(trace.borrow().output.len() - drained, 1);
    trace.borrow_mut().write_cap = 0;
    let committed = drag_stamp(&connection)?;
    {
        let view = connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?;
        assert_eq!(
            view.actor().inventory.slots()[0].map(|s| (s.item(), s.count())),
            Some((ItemId(103), 4))
        );
        assert_eq!(
            view.actor().inventory.slots()[40].map(|s| (s.item(), s.count())),
            Some((ItemId(102), 6))
        );
    }
    trace.borrow_mut().fail_writes = true;
    assert!(connection.poll().is_err());
    assert!(connection.is_closed());
    connection.release_closed().map_err(|(_, e)| show(e))?;
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        committed
    );
    let (mut resumed, retrace) = connect(&mut resident)?;
    assert_eq!(content(&retrace)?.content.slots[36], item(103, 4));
    assert_eq!(content(&retrace)?.content.slots[45], item(102, 6));
    assert_two_hand_swaps(&mut resumed, &retrace)?;
    resumed.close();
    resumed.release_closed().map_err(|(_, e)| show(e))?;
    Ok(())
}

#[test]
fn controlled_hand_swap_success_cancels_mining_without_time_or_prediction_receipts()
-> Result<(), String> {
    use fault_authority::{Fault, Point};
    use std::cell::Cell;
    let mut resident = earned_resident()?;
    let mut controller = lower_fault_controller(
        &mut resident,
        Point::Inventory,
        Fault::Source,
        Rc::new(Cell::new(false)),
        Rc::new(Cell::new(0)),
    )?;
    let target = ironleaf_java::packed_position::pack(1, 1, 2).map_err(show)?;
    let start = ServerboundGameplay::Action(PlayerAction {
        action: 0,
        sequence: 1,
        face: 1,
        packed_position: target,
    });
    let bytes = gameplay::encode_serverbound(
        &start,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    controller
        .trusted_payload(start.id(), bytes.as_bytes())
        .map_err(show)?;
    while controller.pop_output().is_some() {}
    assert!(controller.mining_attempt().is_some());
    let tick = controller.ground_tick();
    let ack = controller.pending_ack();
    let world = controller
        .controlled_snapshot()
        .map_err(show)?
        .world()
        .revision();
    let swap = gameplay::encode_serverbound(
        &hand_control(),
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    controller
        .trusted_payload(hand_control().id(), swap.as_bytes())
        .map_err(show)?;
    assert!(controller.mining_attempt().is_none());
    assert_eq!(controller.pending_ack(), ack);
    assert_eq!(controller.ground_tick(), tick);
    assert_eq!(
        controller
            .controlled_snapshot()
            .map_err(show)?
            .world()
            .revision(),
        world
    );
    while controller.pop_output().is_some() {}
    let finish = ServerboundGameplay::Action(PlayerAction {
        action: 3,
        sequence: 2,
        face: 1,
        packed_position: target,
    });
    let bytes = gameplay::encode_serverbound(
        &finish,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    controller
        .trusted_payload(finish.id(), bytes.as_bytes())
        .map_err(show)?;
    assert_eq!(
        controller
            .controlled_snapshot()
            .map_err(show)?
            .world()
            .revision(),
        world
    );
    assert_eq!(controller.ground_tick(), tick);
    while controller.pop_output().is_some() {}
    let selected = ServerboundGameplay::SelectedSlot(1);
    let bytes = gameplay::encode_serverbound(
        &selected,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    controller
        .trusted_payload(selected.id(), bytes.as_bytes())
        .map_err(show)?;
    assert_eq!(controller.selected(), 1);
    assert_eq!(controller.ground_tick(), tick);
    Ok(())
}

#[cfg(feature = "native-http")]
#[path = "controlled_checkpoint_reconnect_tests.rs"]
mod controlled_checkpoint_reconnect_tests;
