//! Original fixed core profile and finite single-chunk playtest assembly.
//! Internal model IDs below are local mapping keys, not account identity.
use ironleaf_host::{candidate_bootstrap::*, gameplay_slice::*, slice::SliceHost};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    configuration::ConfigurationLimits,
    configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_nested::NestedLimits,
    gameplay::GameplayLimits,
    gameplay_inventory::InventoryLimits,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::NbtLimits;
use ironleaf_sim::inventory::ItemId;
use ironleaf_wire::frame::FrameLimits;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};

/// Build the fixed minecraft/core/26.3 exchange and twenty-four original bootstrap
/// roles. Incoming KnownPacks must match its exact tuple before omitted registry
/// data is released; Finish ACK follows actual output drain. No network is used.
pub fn assemble() -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    Ok((exchange()?, bootstrap()?))
}

/// Fixed Railway profile is selected before authentication; no runtime policy input.
pub fn assemble_railway60() -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    Ok((
        exchange()?,
        bootstrap_with_policy(ironleaf_session_policy::SessionPolicy::Railway60)?,
    ))
}

/// Re-project a private saved actor only after the caller matches sealed service
/// identity. All new bootstrap packets and byte/work bounds are rebuilt before
/// any Play output; the borrowed original remains available on failure.
pub fn bootstrap_from_session(
    saved: &ironleaf_host::session_custody::SessionCustody,
    policy: ironleaf_session_policy::SessionPolicy,
) -> Result<CandidateBootstrap, String> {
    use ironleaf_integration::{actors::ActorState, edit_owner::ChunkEditor};
    use ironleaf_sim::inventory::Inventory;
    let prepared = saved.editor().prepare_checkpoint().map_err(show)?;
    let editor = ChunkEditor::from_stored(
        prepared.snapshot().clone(),
        saved
            .editor()
            .persisted_generation()
            .ok_or("unconfirmed saved epoch")?,
        264,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(36, 36, 8).map_err(show)?;
    if saved.actor().inventory.slots().len() != 36 {
        return Err("saved storage shape".into());
    }
    for (index, stack) in saved.actor().inventory.slots().iter().copied().enumerate() {
        inventory.set_slot(index, stack).map_err(show)?;
    }
    let host = SliceHost::restore(
        (
            editor,
            ActorState {
                position: saved.actor().position,
                inventory,
            },
            saved.cursor().clone(),
        ),
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        },
        BlockState(9),
        ItemId(23),
    )
    .map_err(show)?
    .with_policy(policy)
    .map_err(show)?;
    CandidateBootstrap::new(
        host,
        mapping(),
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        limits(),
        &mut budget(),
    )
    .map_err(show)
}

fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn mapping() -> GameplayMapping {
    GameplayMapping {
        default_state: BlockState(2),
        fill_state: BlockState(9),
        default_id: 0,
        fill_id: 1,
        item: ItemId(23),
        item_id: 1,
    }
}
fn limits() -> BootstrapLimits {
    BootstrapLimits {
        maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
        chunk: ironleaf_host::candidate_chunk::CandidateChunkLimits {
            maximum_output_bytes: 131072,
            maximum_cells: 98304,
            maximum_comparisons: 196608,
        },
        gameplay: GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 64,
            },
            inventory: InventoryLimits {
                maximum_payload_bytes: 512,
            },
        },
    }
}
fn budget() -> ProjectionCredits {
    ProjectionCredits {
        cells: 98304,
        comparisons: 196608,
    }
}
fn host() -> Result<SliceHost, String> {
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(2),
                external_id: 0,
            },
            StateMapping {
                state: BlockState(9),
                external_id: 1,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)?;
    let pair = initialize_survival_slice(
        FlatSpec {
            position: ChunkPos { x: 0, z: 0 },
            base_y: 0,
            height: 1,
            default_state: BlockState(2),
            fill_state: BlockState(9),
        },
        context,
        &map,
        ItemId(23),
        FlatLimits {
            maximum_cells: 256,
            maximum_entries: 264,
        },
        &mut FlatCredits {
            cells: 256,
            entries: 256,
        },
    )
    .map_err(show)?;
    SliceHost::new(pair, context, BlockState(9), ItemId(23)).map_err(show)
}
fn bootstrap() -> Result<CandidateBootstrap, String> {
    bootstrap_with_policy(ironleaf_session_policy::SessionPolicy::Diagnostic)
}
fn bootstrap_with_policy(
    policy: ironleaf_session_policy::SessionPolicy,
) -> Result<CandidateBootstrap, String> {
    CandidateBootstrap::new(
        host()?.with_policy(policy).map_err(show)?,
        mapping(),
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        limits(),
        &mut budget(),
    )
    .map_err(show)
}
fn exchange_limits() -> ExchangeLimits {
    ExchangeLimits {
        frame: FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 3,
        },
        simple: ConfigurationLimits {
            maximum_payload_bytes: 4096,
            maximum_rest_bytes: 1024,
            maximum_cookie_bytes: 512,
            maximum_list_entries: 64,
        },
        nested: NestedLimits {
            maximum_payload_bytes: 4096,
            maximum_entries: 256,
            maximum_text_bytes: 4096,
            maximum_nbt_bytes: 512,
            maximum_nbt_nodes: 64,
            maximum_work_units: 100000,
            nbt: NbtLimits {
                maximum_bytes: 512,
                maximum_depth: 8,
                maximum_tags: 64,
                maximum_collection_length: 64,
                maximum_string_bytes: 256,
            },
        },
        maximum_plan_frames: 33,
        maximum_queued_bytes: 65536,
        maximum_inbound_frames: 64,
        maximum_validation_work: 1_048_576,
    }
}

fn exchange() -> Result<ConfigurationExchange, String> {
    ConfigurationExchange::new_core_profile(exchange_limits()).map_err(show)
}

/// Predeclare actual directional stage limits before the first native call.
/// This metadata supplies no helper cleanup, auth or launch authority.
#[cfg(feature = "native-http")]
pub fn session_plan(
    auth_deadline: std::time::Instant,
    whole_deadline: std::time::Instant,
    configuration: &ConfigurationExchange,
    bootstrap: &CandidateBootstrap,
) -> Result<ironleaf_cipher_cutover_candidate::SessionPlan, String> {
    use ironleaf_cipher_cutover_candidate::{CompressionPolicy, SessionPlan, StageSegments};
    if bootstrap.policy() == ironleaf_session_policy::SessionPolicy::Railway60 {
        // Independently bounded updates and bytes, never arrays of fictitious full segments.
        let output = configuration.output_plan();
        if output.total_bytes + bootstrap.staged_bytes() + 10 * (BOOTSTRAP_PACKETS + 1) > 256 * 1024
        {
            return Err("Railway bootstrap bytes exceed fixed reservation".into());
        }
        return SessionPlan::railway60(auth_deadline, whole_deadline).map_err(show);
    }
    let output = configuration.output_plan();
    let framed = bootstrap
        .staged_bytes()
        .checked_add(10 * (BOOTSTRAP_PACKETS + 1))
        .ok_or("bootstrap bound overflow")?;
    let chunks = framed.checked_add(4095).ok_or("bootstrap chunk overflow")? / 4096;
    let outgoing_updates = chunks
        .checked_add(BOOTSTRAP_PACKETS + 1 + 1)
        .and_then(|n| {
            output
                .maximum_cipher_updates(4096)
                .ok()
                .and_then(|calls| n.checked_add(calls))
        })
        .ok_or("configuration update bound overflow")?;
    if outgoing_updates > 47 {
        return Err("bootstrap leaves no play/shutdown reserve".into());
    }
    let bootstrap_out = vec![4096usize; outgoing_updates];
    SessionPlan::new(
        auth_deadline,
        whole_deadline,
        [
            StageSegments {
                incoming: &[4096; 2],
                outgoing: &[],
            },
            StageSegments {
                incoming: &[4096; 32],
                outgoing: &bootstrap_out,
            },
            StageSegments {
                incoming: &[4096; 16],
                outgoing: &[4096; 16],
            },
            StageSegments {
                incoming: &[],
                outgoing: &[512],
            },
        ],
        CompressionPolicy::NoCompression,
    )
    .map_err(show)
}

/// Stage disposable player/bootstrap data from the already loaded world. The
/// original owner remains untouched until caller accepts this equivalent preview.
pub fn assemble_from_world(
    editor: &ironleaf_integration::edit_owner::ChunkEditor,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    use ironleaf_integration::{actors::ActorState, edit_owner::ChunkEditor};
    use ironleaf_sim::inventory::{Inventory, Stack};
    let prepared = editor.prepare_checkpoint().map_err(show)?;
    let snapshot = prepared.snapshot();
    if editor.is_dirty()
        || editor.revision() != 0
        || editor.persisted_generation().is_none()
        || snapshot.position != (ChunkPos { x: 0, z: 0 })
        || snapshot.default_state != BlockState(2)
        || snapshot.entries.len() > 264
        || snapshot
            .entries
            .iter()
            .any(|(p, state)| !(-64..=319).contains(&p.y) || *state != BlockState(9))
    {
        return Err("unsupported or unconfirmed saved world semantics".into());
    }
    let spawn = supported_spawn(editor)?;
    let copy = ChunkEditor::from_stored(
        snapshot.clone(),
        editor.persisted_generation().ok_or("missing epoch")?,
        264,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(1, 1, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let host = SliceHost::new(
        (
            copy,
            ActorState {
                position: spawn,
                inventory,
            },
        ),
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        },
        BlockState(9),
        ItemId(23),
    )
    .map_err(show)?;
    let bootstrap = CandidateBootstrap::new(
        host,
        mapping(),
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        limits(),
        &mut budget(),
    )
    .map_err(show)?;
    if bootstrap
        .gameplay()
        .host()
        .editor()
        .prepare_checkpoint()
        .map_err(show)?
        != prepared
    {
        return Err("saved world staging changed checkpoint witness".into());
    }
    Ok((exchange()?, bootstrap))
}
/// Original fixed-height ground policy: center first, then row-major scan of
/// all256 cells. Validate the same full standing body/support as bootstrap, with
/// exact air/fill states and at most12 queries per candidate. Never moves blocks
/// or searches another chunk/dimension/height.
pub fn supported_spawn(
    editor: &ironleaf_integration::edit_owner::ChunkEditor,
) -> Result<ironleaf_model::BlockPos, String> {
    use ironleaf_model::BlockPos;
    use ironleaf_sim::ground_locomotion::GroundMotionState;
    let supported = |x, z| -> Result<bool, String> {
        let ground = GroundMotionState::new([f64::from(x), 1.0, f64::from(z)], 0).map_err(show)?;
        Ok(ground
            .validate_body(|cell| {
                if cell.y == 0 {
                    editor.block(cell) == Ok(BlockState(9))
                } else {
                    editor.block(cell) != Ok(BlockState(2))
                }
            })
            .is_ok())
    };
    if supported(8, 8)? {
        return Ok(BlockPos { x: 8, y: 1, z: 8 });
    }
    for z in 0..16 {
        for x in 0..16 {
            if (x, z) != (8, 8) && supported(x, z)? {
                return Ok(BlockPos { x, y: 1, z });
            }
        }
    }
    Err("no supported spawn in bounded saved chunk".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_java::configuration::{
        self, ClientboundConfiguration, KnownPacks, ServerboundConfiguration,
    };
    use ironleaf_wire::frame::{decode_uncompressed, encode_uncompressed};

    #[test]
    fn supported_spawn_checks_adjacent_head_and_support_without_editing_world() -> Result<(), String>
    {
        use ironleaf_model::BlockPos;
        use ironleaf_sim::{BlockCommand, ground_locomotion::GroundMotionState};
        let (_, bootstrap) = assemble()?;
        let mut editor = bootstrap.into_world_editor();
        assert_eq!(supported_spawn(&editor)?, BlockPos { x: 8, y: 1, z: 8 });
        editor
            .apply(BlockCommand {
                position: BlockPos { x: 7, y: 2, z: 8 },
                expected: BlockState(2),
                replacement: BlockState(9),
            })
            .map_err(show)?;
        let before = editor.prepare_checkpoint().map_err(show)?;
        let spawn = supported_spawn(&editor)?;
        assert_eq!(spawn, BlockPos { x: 1, y: 1, z: 1 });
        GroundMotionState::new([1.0, 1.0, 1.0], 0)
            .map_err(show)?
            .validate_body(|cell| editor.block(cell) != Ok(BlockState(2)))
            .map_err(show)?;
        assert_eq!(editor.prepare_checkpoint().map_err(show)?, before);
        editor
            .apply(BlockCommand {
                position: BlockPos { x: 0, y: 0, z: 1 },
                expected: BlockState(9),
                replacement: BlockState(2),
            })
            .map_err(show)?;
        let before = editor.prepare_checkpoint().map_err(show)?;
        assert_eq!(supported_spawn(&editor)?, BlockPos { x: 2, y: 1, z: 1 });
        assert_eq!(editor.prepare_checkpoint().map_err(show)?, before);
        Ok(())
    }

    #[test]
    fn supported_spawn_refuses_missing_or_unknown_footprint_support() -> Result<(), String> {
        use ironleaf_integration::edit_owner::ChunkEditor;
        use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
        for state in [BlockState(2), BlockState(99)] {
            let mut entries = vec![
                (LocalBlockPos { x: 0, y: 0, z: 1 }, BlockState(9)),
                (LocalBlockPos { x: 1, y: 0, z: 0 }, BlockState(9)),
                (LocalBlockPos { x: 1, y: 0, z: 1 }, BlockState(9)),
            ];
            if state != BlockState(2) {
                entries.insert(0, (LocalBlockPos { x: 0, y: 0, z: 0 }, state));
            }
            let editor = ChunkEditor::new(
                ChunkSnapshot {
                    position: ChunkPos { x: 0, z: 0 },
                    default_state: BlockState(2),
                    entries,
                },
                264,
            )
            .map_err(show)?;
            let before = editor.prepare_checkpoint().map_err(show)?;
            assert!(supported_spawn(&editor).is_err());
            assert_eq!(editor.prepare_checkpoint().map_err(show)?, before);
        }
        Ok(())
    }

    #[test]
    fn supported_spawn_keeps_valid_far_edge_candidate() -> Result<(), String> {
        use ironleaf_integration::edit_owner::ChunkEditor;
        use ironleaf_model::BlockPos;
        use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
        let mut entries = Vec::new();
        for x in 14..=15 {
            for z in 14..=15 {
                entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
            }
        }
        let editor = ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(2),
                entries,
            },
            264,
        )
        .map_err(show)?;
        let before = editor.prepare_checkpoint().map_err(show)?;
        assert_eq!(supported_spawn(&editor)?, BlockPos { x: 15, y: 1, z: 15 });
        assert_eq!(editor.prepare_checkpoint().map_err(show)?, before);
        Ok(())
    }

    #[cfg(feature = "native-http")]
    #[test]
    fn railway60_assembly_and_plan_share_fixed_profile_before_auth() -> Result<(), String> {
        let (configuration, bootstrap) = assemble_railway60()?;
        assert_eq!(
            bootstrap.policy(),
            ironleaf_session_policy::SessionPolicy::Railway60
        );
        let now = std::time::Instant::now();
        let plan = session_plan(
            now + std::time::Duration::from_secs(10),
            now + std::time::Duration::from_secs(78),
            &configuration,
            &bootstrap,
        )?;
        assert_eq!(plan.profile(), bootstrap.policy());
        assert_eq!(
            plan.whole_deadline(),
            now + std::time::Duration::from_secs(78)
        );
        assert_eq!(bootstrap.queued_bootstrap(), 24);
        Ok(())
    }

    #[cfg(feature = "native-http")]
    #[test]
    fn nine_column_bootstrap_fits_existing_cipher_caps() -> Result<(), String> {
        let (configuration, bootstrap) = assemble()?;
        let now = std::time::Instant::now();
        session_plan(
            now + std::time::Duration::from_secs(5),
            now + std::time::Duration::from_secs(20),
            &configuration,
            &bootstrap,
        )?;
        assert_eq!(bootstrap.queued_bootstrap(), 24);
        assert!(bootstrap.staged_bytes() < 80_000);
        Ok(())
    }

    #[test]
    fn assembled_core_offer_rejects_empty_selection_before_releasing_data() -> Result<(), String> {
        let (mut configuration, bootstrap) = assemble()?;
        assert_eq!(bootstrap.queued_bootstrap(), BOOTSTRAP_PACKETS);
        assert!(!bootstrap.loaded());
        assert!(!bootstrap.batch_received());
        let limits = exchange_limits();
        let offer = configuration.peek_output().ok_or("missing core offer")?;
        let frame = decode_uncompressed(offer, limits.frame)
            .map_err(show)?
            .ok_or("incomplete core offer")?;
        assert_eq!(frame.consumed, offer.len());
        let ClientboundConfiguration::KnownPacks(packs) =
            configuration::decode_clientbound(frame.id, frame.payload, limits.simple)
                .map_err(show)?
        else {
            return Err("assembly did not offer KnownPacks".to_owned());
        };
        let selected: Vec<_> = packs.iter().collect();
        assert_eq!(selected.len(), 1);
        assert_eq!(
            (selected[0].namespace, selected[0].id, selected[0].version),
            ("minecraft", "core", "26.3")
        );
        let length = offer.len();
        configuration.consume_written(length).map_err(show)?;
        assert!(configuration.peek_output().is_none());
        let empty = KnownPacks::from_encoded(&[0], 0).map_err(show)?;
        let payload = configuration::encode_serverbound(
            &ServerboundConfiguration::KnownPacks(empty),
            limits.simple,
        )
        .map_err(show)?;
        let reply = encode_uncompressed(7, &payload, limits.frame).map_err(show)?;
        assert!(configuration.receive(&reply).is_err());
        assert!(configuration.peek_output().is_none());
        assert_eq!(configuration.accepted_frames(), 0);
        Ok(())
    }
}
