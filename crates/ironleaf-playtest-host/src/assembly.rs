//! Original fixed core profile and finite single-chunk playtest assembly.
//! Internal model IDs below are local mapping keys, not account identity.
use ironleaf_host::{
    candidate_bootstrap::*,
    gameplay_slice::*,
    session_custody::{MAXIMUM_WORLD_ENTRIES, PLAYER_CUSTODY_SLOTS},
    slice::SliceHost,
};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    configuration::{ClientboundConfiguration, ConfigurationLimits, Identifiers},
    configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::NestedLimits,
    gameplay::GameplayLimits,
    gameplay_inventory::InventoryLimits,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::NbtLimits;
use ironleaf_sim::inventory::ItemId;
use ironleaf_wire::frame::FrameLimits;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
#[cfg(any(feature = "railway-playtest", test))]
#[path = "normal_surface_playtest.rs"]
mod normal_surface_playtest;
#[path = "resource_yard.rs"]
mod resource_yard;
#[cfg(any(feature = "railway-playtest", test))]
pub(crate) use normal_surface_playtest::{
    assemble_normal_region_from_checkpoint, assemble_normal_region_preview,
    assemble_normal_surface_preview, assemble_overworld_streaming,
    assemble_overworld_streaming_from_checkpoint, capture_region_checkpoint,
};
#[cfg(test)]
pub(crate) use normal_surface_playtest::{
    assemble_overworld_streaming_from_checkpoint_with_radius,
    assemble_overworld_streaming_with_radius,
};
pub use resource_yard::{
    assemble_resource_yard, assemble_resource_yard_with_policy, resource_yard_config,
    resource_yard_config_for, resource_yard_motion_profile,
};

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

/// Pure model construction for the caller's fixed session policy. The gameplay
/// choice cannot supply authentication, membership, deadlines or process limits.
pub fn assemble_gameplay(
    policy: ironleaf_session_policy::SessionPolicy,
    gameplay: crate::gameplay_mode::GameplayMode,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    use crate::gameplay_mode::GameplayMode;
    match gameplay {
        GameplayMode::GroundOnly => match policy {
            ironleaf_session_policy::SessionPolicy::Diagnostic => assemble(),
            ironleaf_session_policy::SessionPolicy::Railway60 => assemble_railway60(),
            ironleaf_session_policy::SessionPolicy::Alpha30 => Ok((
                exchange()?,
                bootstrap_with_policy(ironleaf_session_policy::SessionPolicy::Alpha30)?,
            )),
            ironleaf_session_policy::SessionPolicy::Multiplayer => Ok((
                exchange()?,
                bootstrap_with_policy(ironleaf_session_policy::SessionPolicy::Multiplayer)?,
            )),
        },
        GameplayMode::Motion { profile } => assemble_motion(policy, profile),
        GameplayMode::ResourceHand { profile, resources } => {
            assemble_resource_hand_motion(policy, profile, resources)
        }
        GameplayMode::ResourceYard { profile } => assemble_resource_yard(policy, profile),
        GameplayMode::ResourceYardLegacy8 { profile } => assemble_resource_yard_with_policy(
            policy,
            profile,
            crate::yard_policy::YardPolicy::Legacy8,
        ),
    }
}

/// Trusted explicit configuration, with no production default. The profile
/// stays inside the bootstrap's motion owner through reservation and admission.
pub fn assemble_motion(
    policy: ironleaf_session_policy::SessionPolicy,
    profile: ironleaf_sim::player_motion::MotionProfile,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let mut host = host()?;
    host.enable_motion(profile).map_err(show)?;
    let bootstrap = CandidateBootstrap::new_motion(
        host.with_policy(policy).map_err(show)?,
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
    Ok((exchange()?, bootstrap))
}

/// Explicit original hand-only resource policy. No binary argument, environment
/// value or default selects it. Budgets start only from the complete fresh yard.
pub fn assemble_resource_hand_motion(
    policy: ironleaf_session_policy::SessionPolicy,
    profile: ironleaf_sim::player_motion::MotionProfile,
    config: ironleaf_integration::fractional_survival::ResourceModeConfig,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    validate_hand_config(config)?;
    let mut parts = host()?.into_motion_session_parts().map_err(show)?;
    let ground = ironleaf_sim::ground_items::GroundItems::new(0, 0).map_err(show)?;
    let ledger = ironleaf_integration::mining_resources::MiningResources::fresh(
        config.profile(),
        ironleaf_integration::mining_resources::ResourceView {
            editor: &parts.editor,
            inventory: &parts.actor.inventory,
            cursor: parts.cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    parts.resources = Some(
        ironleaf_integration::resource_custody::ResourceSessionSnapshot::capture(&ground, &ledger)
            .map_err(show)?,
    );
    let host = SliceHost::restore_resource_mode(parts, hand_context(), config, Some((profile, 0)))
        .map_err(show)?
        .with_policy(policy)
        .map_err(show)?;
    let bootstrap = CandidateBootstrap::new_resource_hand_motion(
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
    Ok((exchange()?, bootstrap))
}

fn validate_hand_config(
    config: ironleaf_integration::fractional_survival::ResourceModeConfig,
) -> Result<(), String> {
    if config.profile().material() != BlockState(9)
        || config.profile().resource() != ItemId(23)
        || config.profile().resource_stack_limit() != 8
    {
        return Err("unsupported hand resource profile".into());
    }
    Ok(())
}
fn hand_context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    }
}

/// Borrow-preserving private projection. It never derives a fresh budget and
/// uses the saved resource clock for both resource and motion restoration.
pub fn bootstrap_from_resource_hand_session(
    saved: &ironleaf_host::session_custody::SessionCustody,
    policy: ironleaf_session_policy::SessionPolicy,
    profile: ironleaf_sim::player_motion::MotionProfile,
    config: ironleaf_integration::fractional_survival::ResourceModeConfig,
) -> Result<CandidateBootstrap, String> {
    validate_hand_config(config)?;
    let resources = saved
        .resource_snapshot()
        .ok_or("resource custody missing")?;
    if resources.ledger.profile != config.profile()
        || resources.ledger.tool_budget != 0
        || !resources.ground.entries.is_empty()
        || saved.motion_snapshot().is_none()
    {
        return Err("unsupported hand resource custody".into());
    }
    let parts = resource_parts_from_saved(saved)?;
    let host = SliceHost::restore_resource_mode(
        parts,
        hand_context(),
        config,
        Some((profile, resources.ground.tick)),
    )
    .map_err(show)?
    .with_policy(policy)
    .map_err(show)?;
    CandidateBootstrap::new_resource_hand_motion(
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

fn resource_parts_from_saved(
    saved: &ironleaf_host::session_custody::SessionCustody,
) -> Result<ironleaf_integration::fractional_survival::FractionalSessionParts, String> {
    let resources = saved
        .resource_snapshot()
        .ok_or("resource custody missing")?;
    let capacity = saved.actor().inventory.max_count();
    if capacity != resources.ledger.profile.resource_stack_limit() {
        return Err("saved resource capacity mismatch".into());
    }
    // Preserve the validated recorded capacity. The caller already requires an
    // exact configured profile; a legacy eight-unit yard is never upgraded here.
    let mut inventory = ironleaf_sim::inventory::Inventory::new(
        PLAYER_CUSTODY_SLOTS,
        PLAYER_CUSTODY_SLOTS,
        capacity,
    )
    .map_err(show)?;
    if !matches!(
        saved.actor().inventory.slots().len(),
        36 | PLAYER_CUSTODY_SLOTS
    ) {
        return Err("saved storage shape".into());
    }
    for (index, stack) in saved.actor().inventory.slots().iter().copied().enumerate() {
        inventory.set_slot(index, stack).map_err(show)?;
    }
    let checkpoint = saved.editor().prepare_checkpoint().map_err(show)?;
    let editor = ironleaf_integration::edit_owner::ChunkEditor::from_stored(
        checkpoint.snapshot().clone(),
        saved
            .editor()
            .persisted_generation()
            .ok_or("unconfirmed saved epoch")?,
        MAXIMUM_WORLD_ENTRIES,
    )
    .map_err(show)?;
    let parts = ironleaf_integration::fractional_survival::FractionalSessionParts {
        editor,
        actor: ironleaf_integration::actors::ActorState {
            position: saved.actor().position,
            inventory,
        },
        cursor: saved.cursor().clone(),
        motion: saved.motion_snapshot(),
        resources: Some(resources.clone()),
    };
    Ok(parts)
}

/// Preauthentication reservation and postauthentication projection derive their
/// mode from the same untouched template owner. This grants no identity evidence.
pub(crate) fn bootstrap_from_template(
    saved: &ironleaf_host::session_custody::SessionCustody,
    template: &CandidateBootstrap,
) -> Result<CandidateBootstrap, String> {
    if template.queued_bootstrap() != BOOTSTRAP_PACKETS
        || template.loaded()
        || template.batch_received()
    {
        return Err("movement template is not initial".into());
    }
    if let Some(config) = template.gameplay().host().resource_config() {
        let profile = template
            .gameplay()
            .host()
            .motion_profile()
            .ok_or("resource motion missing")?;
        if template.gameplay().tool_projection().is_some() {
            return resource_yard::bootstrap_from_resource_yard_session(
                saved,
                template.policy(),
                profile,
                config,
            );
        }
        return bootstrap_from_resource_hand_session(saved, template.policy(), profile, config);
    }
    match template.gameplay().host().motion_profile() {
        Some(profile) => bootstrap_from_motion_session(
            saved,
            template.policy(),
            profile,
            template.gameplay().ground_tick(),
        ),
        None => bootstrap_from_session(saved, template.policy()),
    }
}

/// Re-project a private saved actor only after the caller matches sealed service
/// identity. All new bootstrap packets and byte/work bounds are rebuilt before
/// any Play output; the borrowed original remains available on failure.
pub fn bootstrap_from_session(
    saved: &ironleaf_host::session_custody::SessionCustody,
    policy: ironleaf_session_policy::SessionPolicy,
) -> Result<CandidateBootstrap, String> {
    bootstrap_from_session_inner(saved, policy, None)
}

/// Explicit trusted motion projection. A caller must use the same profile and
/// trusted clock for reservation and sealed-identity projection. This does not
/// select a production profile or change the native service's ground-only path.
pub fn bootstrap_from_motion_session(
    saved: &ironleaf_host::session_custody::SessionCustody,
    policy: ironleaf_session_policy::SessionPolicy,
    profile: ironleaf_sim::player_motion::MotionProfile,
    trusted_tick: u64,
) -> Result<CandidateBootstrap, String> {
    bootstrap_from_session_inner(saved, policy, Some((profile, trusted_tick)))
}

fn bootstrap_from_session_inner(
    saved: &ironleaf_host::session_custody::SessionCustody,
    policy: ironleaf_session_policy::SessionPolicy,
    motion: Option<(ironleaf_sim::player_motion::MotionProfile, u64)>,
) -> Result<CandidateBootstrap, String> {
    // Exact motion is retained by custody, but the active bootstrap has not yet
    // selected a qualified profile or motion controller. Preserve the borrowed
    // saved owner and refuse projection rather than centering/grounding it.
    if saved.resource_snapshot().is_some() {
        return Err("resource bootstrap is not configured".into());
    }
    if saved.motion_snapshot().is_some() && motion.is_none() {
        return Err("motion bootstrap is not configured".into());
    }
    use ironleaf_integration::{actors::ActorState, edit_owner::ChunkEditor};
    use ironleaf_sim::inventory::Inventory;
    let prepared = saved.editor().prepare_checkpoint().map_err(show)?;
    let editor = ChunkEditor::from_stored(
        prepared.snapshot().clone(),
        saved
            .editor()
            .persisted_generation()
            .ok_or("unconfirmed saved epoch")?,
        MAXIMUM_WORLD_ENTRIES,
    )
    .map_err(show)?;
    // Projection copies private staging. Failure leaves the borrowed saved owner
    // intact; the legacy cursor is already separated by the record decoder.
    let mut inventory =
        Inventory::new(PLAYER_CUSTODY_SLOTS, PLAYER_CUSTODY_SLOTS, 8).map_err(show)?;
    if !matches!(
        saved.actor().inventory.slots().len(),
        36 | PLAYER_CUSTODY_SLOTS
    ) {
        return Err("saved storage shape".into());
    }
    for (index, stack) in saved.actor().inventory.slots().iter().copied().enumerate() {
        inventory.set_slot(index, stack).map_err(show)?;
    }
    let parts = ironleaf_integration::fractional_survival::FractionalSessionParts {
        editor,
        actor: ActorState {
            position: saved.actor().position,
            inventory,
        },
        cursor: saved.cursor().clone(),
        motion: saved.motion_snapshot(),
        resources: None,
    };
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let host = match motion {
        Some((profile, tick)) => {
            SliceHost::restore_with_motion(parts, context, BlockState(9), ItemId(23), profile, tick)
        }
        None => SliceHost::restore(
            (parts.editor, parts.actor, parts.cursor),
            context,
            BlockState(9),
            ItemId(23),
        ),
    }
    .map_err(show)?
    .with_policy(policy)
    .map_err(show)?;
    let build = if motion.is_some() {
        CandidateBootstrap::new_motion
    } else {
        CandidateBootstrap::new
    };
    build(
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
    // An explicitly constructed digging yard, not a vanilla generation result.
    // Keep feet at y=1 while giving side digs depth and reachable standing targets.
    let (mut editor, actor) = initialize_survival_slice(
        FlatSpec {
            position: ChunkPos { x: 0, z: 0 },
            base_y: -2,
            height: 3,
            default_state: BlockState(2),
            fill_state: BlockState(9),
        },
        context,
        &map,
        ItemId(23),
        FlatLimits {
            maximum_cells: 768,
            maximum_entries: MAXIMUM_WORLD_ENTRIES,
        },
        &mut FlatCredits {
            cells: 768,
            entries: 768,
        },
    )
    .map_err(show)?;
    for z in 6..=10 {
        for y in 1..=3 {
            editor
                .apply(ironleaf_sim::BlockCommand {
                    position: ironleaf_model::BlockPos { x: 11, y, z },
                    expected: BlockState(2),
                    replacement: BlockState(9),
                })
                .map_err(show)?;
        }
    }
    // Construction precedes actor admission. Publish the complete fresh world
    // as its baseline, so target-building is not counted as player edits. This
    // path never handles a stored world or resets an admitted owner's revision.
    let snapshot = editor
        .prepare_checkpoint()
        .map_err(show)?
        .snapshot()
        .clone();
    let editor =
        ironleaf_integration::edit_owner::ChunkEditor::new(snapshot, MAXIMUM_WORLD_ENTRIES)
            .map_err(show)?;
    SliceHost::new_player_custody((editor, actor), context, BlockState(9), ItemId(23)).map_err(show)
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

/// Construct the controlled-entry candidate from caller-owned preamble values.
/// This supplies no qualification, identity, or factory authority. Connecting
/// production entry awaits independently qualified preamble values and producer.
pub fn controlled_exchange_with_preamble(
    brand_payload: &[u8],
    features: Identifiers<'_>,
) -> Result<ConfigurationExchange, String> {
    let mut limits = exchange_limits();
    limits.maximum_plan_frames = 35;
    let preamble = [
        CandidateConfigurationPayload::Simple(ClientboundConfiguration::CustomPayload {
            identifier: "minecraft:brand",
            payload: brand_payload,
        }),
        CandidateConfigurationPayload::Simple(ClientboundConfiguration::Features(features)),
    ];
    ConfigurationExchange::new_core_profile_with_preamble(&preamble, limits).map_err(show)
}

#[cfg(any(test, feature = "native-http"))]
fn fixed_bootstrap_reservation(
    configuration_bytes: usize,
    staged_bytes: usize,
) -> Result<(), &'static str> {
    let total = configuration_bytes
        .checked_add(staged_bytes)
        .and_then(|n| n.checked_add(10 * (BOOTSTRAP_PACKETS + 1)))
        .ok_or("bootstrap bound overflow")?;
    if total > 256 * 1024 {
        return Err("bootstrap bytes exceed fixed reservation");
    }
    Ok(())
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
    if bootstrap.has_ordered_region_loading() {
        let configuration = configuration.output_plan();
        let packets = bootstrap.initial_packet_count() + 1; // includes held health
        let framed = bootstrap.staged_bytes() + 10 * packets;
        // At most a partial update at the end of each frame. Reserve one
        // bounded update separately for the authenticated LoginFinished.
        let updates = framed.div_ceil(4096)
            + packets
            + configuration.maximum_cipher_updates(4096).map_err(show)?
            + 1;
        let bytes = configuration.total_bytes + framed + 4096;
        return match bootstrap.policy() {
            ironleaf_session_policy::SessionPolicy::Railway60 => {
                SessionPlan::railway60_region_loading(auth_deadline, whole_deadline, bytes, updates)
            }
            ironleaf_session_policy::SessionPolicy::Alpha30 => {
                SessionPlan::alpha30_region_loading(auth_deadline, whole_deadline, bytes, updates)
            }
            ironleaf_session_policy::SessionPolicy::Multiplayer => {
                SessionPlan::multiplayer_region_loading(
                    auth_deadline,
                    whole_deadline,
                    bytes,
                    updates,
                )
            }
            ironleaf_session_policy::SessionPolicy::Diagnostic => {
                return Err(
                    "ordered region loading requires the Railway60, Alpha30 or Multiplayer policy"
                        .into(),
                );
            }
        }
        .map_err(show);
    }
    if matches!(
        bootstrap.policy(),
        ironleaf_session_policy::SessionPolicy::Railway60
            | ironleaf_session_policy::SessionPolicy::Alpha30
            | ironleaf_session_policy::SessionPolicy::Multiplayer
    ) {
        // Both policies retain the same bounded bootstrap reservation.
        fixed_bootstrap_reservation(
            configuration.output_plan().total_bytes,
            bootstrap.staged_bytes(),
        )?;
        return match bootstrap.policy() {
            ironleaf_session_policy::SessionPolicy::Railway60 => {
                SessionPlan::railway60(auth_deadline, whole_deadline)
            }
            ironleaf_session_policy::SessionPolicy::Alpha30 => {
                SessionPlan::alpha30(auth_deadline, whole_deadline)
            }
            ironleaf_session_policy::SessionPolicy::Multiplayer => {
                SessionPlan::multiplayer(auth_deadline, whole_deadline)
            }
            ironleaf_session_policy::SessionPolicy::Diagnostic => unreachable!(),
        }
        .map_err(show);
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
        || snapshot.entries.len() > MAXIMUM_WORLD_ENTRIES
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
        MAXIMUM_WORLD_ENTRIES,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(1, 1, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let host = SliceHost::new_player_custody(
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

/// Bounded host display/work policy only. No registry IDs or account identity.
#[cfg(feature = "native-http")]
pub struct ControlledConnectionPlan {
    pub spec: BootstrapSpec,
    pub limits: BootstrapLimits,
    pub finite: ironleaf_host::candidate_chunk::FiniteCandidateChunkLimits,
}

/// Check pure byte/update upper bounds; return only the needed update count.
/// This supplies no registry, identity, model or native admission proof.
#[cfg(any(feature = "native-http", test))]
fn controlled_reservation_bounds(
    profile: ironleaf_session_policy::SessionPolicy,
    maximum_bootstrap_bytes: usize,
    output: ironleaf_java::configuration_exchange::ExchangeOutputPlan,
) -> Result<usize, &'static str> {
    use ironleaf_session_policy::SessionPolicy;
    if maximum_bootstrap_bytes == 0 || maximum_bootstrap_bytes > MAXIMUM_BOOTSTRAP_BYTES {
        return Err("controlled bootstrap byte bound rejected");
    }
    let configuration_bytes = output
        .offer_bytes
        .checked_add(output.data_bytes)
        .and_then(|n| n.checked_add(output.finish_bytes))
        .ok_or("controlled configuration byte bound overflow")?;
    if configuration_bytes != output.total_bytes {
        return Err("controlled configuration byte total mismatch");
    }
    // build_shared emits the original24 packets, at most one Recovery open,
    // and the separately staged health packet. No ground-entity packet is
    // admitted in its initial queue. Include10 framing bytes for each, then
    // one4096-byte update for the actual bounded LoginFinished frame.
    let packets = BOOTSTRAP_PACKETS
        .checked_add(2)
        .ok_or("controlled bootstrap packet bound overflow")?;
    let framing_bytes = packets
        .checked_mul(10)
        .ok_or("controlled bootstrap framing bound overflow")?;
    let framed = maximum_bootstrap_bytes
        .checked_add(framing_bytes)
        .ok_or("controlled bootstrap byte bound overflow")?;
    let outgoing_bytes = framed
        .checked_add(configuration_bytes)
        .and_then(|n| n.checked_add(4096))
        .ok_or("controlled outgoing byte bound overflow")?;
    // Both current profiles have the same fixed256KiB bootstrap phase cap;
    // Railway's larger Play/whole allowance cannot be borrowed for bootstrap.
    if outgoing_bytes > 256 * 1024 {
        return Err("controlled bootstrap exceeds fixed byte reservation");
    }
    let chunks = framed
        .checked_add(4095)
        .ok_or("controlled bootstrap chunk bound overflow")?
        / 4096;
    let configuration_updates = output
        .maximum_cipher_updates(4096)
        .map_err(|_| "controlled configuration update bound overflow")?;
    // One extra update per separately staged packet bounds segment tails;
    // partial socket writes retain the same pending native update.
    let outgoing_updates = chunks
        .checked_add(packets)
        .and_then(|n| n.checked_add(1))
        .and_then(|n| n.checked_add(configuration_updates))
        .ok_or("controlled outgoing update bound overflow")?;
    let maximum_updates = match profile {
        SessionPolicy::Diagnostic => 47,
        SessionPolicy::Railway60 | SessionPolicy::Alpha30 | SessionPolicy::Multiplayer => 64,
    };
    if outgoing_updates > maximum_updates {
        return Err("controlled bootstrap exceeds fixed update reservation");
    }
    Ok(outgoing_updates)
}

/// Reserve only immutable declared bounds before native login. This never
/// stages a template/fixture bootstrap, borrows a resident, selects native IDs
/// or changes the refused binding factory. Actual staged bytes and profile
/// must still pass the existing finish_bounded checks after authentication.
#[cfg(feature = "native-http")]
pub fn controlled_session_plan(
    started: std::time::Instant,
    auth_deadline: std::time::Instant,
    whole_deadline: std::time::Instant,
    profile: ironleaf_session_policy::SessionPolicy,
    configuration: &ConfigurationExchange,
    declared: &ControlledConnectionPlan,
) -> Result<ironleaf_cipher_cutover_candidate::SessionPlan, String> {
    use ironleaf_cipher_cutover_candidate::{CompressionPolicy, SessionPlan, StageSegments};
    if !configuration.is_initial_output_boundary() {
        return Err("controlled configuration is not at its original boundary".into());
    }
    crate::session_window::SessionWindow::checked(
        started,
        auth_deadline,
        whole_deadline,
        profile,
        std::time::Instant::now(),
    )
    .map_err(|_| "controlled original session window rejected")?;
    let original_auth = auth_deadline
        .checked_duration_since(started)
        .ok_or("controlled original auth window rejected")?;
    if original_auth > crate::config::FinitePolicy::FIXED.auth_limit {
        return Err("controlled original auth window exceeds fixed limit".into());
    }
    let caps = limits();
    let finite = declared.finite;
    if declared.limits.chunk.maximum_output_bytes == 0
        || declared.limits.chunk.maximum_output_bytes > caps.chunk.maximum_output_bytes
        || declared.limits.chunk.maximum_cells == 0
        || declared.limits.chunk.maximum_cells > caps.chunk.maximum_cells
        || declared.limits.chunk.maximum_comparisons == 0
        || declared.limits.chunk.maximum_comparisons > caps.chunk.maximum_comparisons
        || finite.maximum_output_bytes == 0
        || finite.maximum_output_bytes > caps.chunk.maximum_output_bytes
        || finite.maximum_cells == 0
        || finite.maximum_cells > caps.chunk.maximum_cells
        || finite.maximum_comparisons == 0
        || finite.maximum_comparisons > caps.chunk.maximum_comparisons
        || declared.limits.gameplay.gameplay.maximum_payload_bytes == 0
        || declared.limits.gameplay.gameplay.maximum_payload_bytes
            > caps.gameplay.gameplay.maximum_payload_bytes
        || declared.limits.gameplay.inventory.maximum_payload_bytes == 0
        || declared.limits.gameplay.inventory.maximum_payload_bytes
            > caps.gameplay.inventory.maximum_payload_bytes
    {
        return Err("controlled work limits exceed original finite caps".into());
    }
    let outgoing_updates = controlled_reservation_bounds(
        profile,
        declared.limits.maximum_bytes,
        configuration.output_plan(),
    )?;
    if profile == ironleaf_session_policy::SessionPolicy::Multiplayer {
        return SessionPlan::multiplayer(auth_deadline, whole_deadline).map_err(show);
    }
    if profile == ironleaf_session_policy::SessionPolicy::Alpha30 {
        return SessionPlan::alpha30(auth_deadline, whole_deadline).map_err(show);
    }
    if profile == ironleaf_session_policy::SessionPolicy::Railway60 {
        return SessionPlan::railway60(auth_deadline, whole_deadline).map_err(show);
    }
    // The existing Diagnostic reservations leave exactly47 of64 outgoing
    // updates for bootstrap, retaining16 Play updates and one shutdown update.
    let bootstrap_out = [4096usize; 47];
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
                outgoing: &bootstrap_out[..outgoing_updates],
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

/// Retained facts have not qualified all native packet/menu/item/block words.
/// Keep that absence explicit: no defaults, caller registry words, fixtures or
/// synthetic lower-codec declarations can activate this native route.
#[cfg(feature = "native-http")]
pub(crate) fn qualified_controlled_bindings() -> Result<
    (
        ironleaf_host::survival_projection::FiniteSurvivalBindings,
        MenuWireDeclaration,
    ),
    ironleaf_auth_admission_candidate::AdmissionError,
> {
    Err(ironleaf_auth_admission_candidate::AdmissionError::Refused)
}

#[cfg(test)]
mod controlled_reservation_tests {
    use super::*;
    use ironleaf_java::configuration_exchange::ExchangeOutputPlan;
    use ironleaf_session_policy::SessionPolicy;

    #[test]
    fn supplied_preamble_order_limits_and_reservation() -> Result<(), String> {
        use ironleaf_wire::frame::decode_uncompressed;
        let feature_bytes = [1, 1, b'f'];
        let features = Identifiers::from_encoded(&feature_bytes, 64).map_err(show)?;
        let candidate = controlled_exchange_with_preamble(&[4, b'f', b'a', b'k', b'e'], features)?;
        let baseline = exchange()?;
        let mut remaining = candidate.peek_output().ok_or("missing output")?;
        let mut ids = Vec::new();
        while !remaining.is_empty() {
            let frame = decode_uncompressed(remaining, exchange_limits().frame)
                .map_err(show)?
                .ok_or("partial frame")?;
            ids.push(frame.id);
            remaining = &remaining[frame.consumed..];
        }
        assert_eq!(ids, [1, 13, 15]);
        let out = candidate.output_plan();
        let base = baseline.output_plan();
        assert!(out.offer_bytes > base.offer_bytes);
        assert_eq!(out.data_bytes, base.data_bytes);
        assert_eq!(out.finish_bytes, base.finish_bytes);
        assert_eq!(
            out.total_bytes,
            out.offer_bytes + out.data_bytes + out.finish_bytes
        );
        let updates = controlled_reservation_bounds(SessionPolicy::Railway60, 1, out)?;
        let base_updates = controlled_reservation_bounds(SessionPolicy::Railway60, 1, base)?;
        assert!(updates >= base_updates);
        let features = Identifiers::from_encoded(&feature_bytes, 64).map_err(show)?;
        assert!(controlled_exchange_with_preamble(&vec![0; 4097], features).is_err());
        let features = Identifiers::from_encoded(&feature_bytes, 64).map_err(show)?;
        let preamble = [
            CandidateConfigurationPayload::Simple(ClientboundConfiguration::CustomPayload {
                identifier: "minecraft:brand",
                payload: &[0],
            }),
            CandidateConfigurationPayload::Simple(ClientboundConfiguration::Features(features)),
        ];
        let mut limits = exchange_limits();
        limits.maximum_plan_frames = 34;
        assert!(ConfigurationExchange::new_core_profile_with_preamble(&preamble, limits).is_err());
        Ok(())
    }

    fn output(offer_bytes: usize, data_bytes: usize, finish_bytes: usize) -> ExchangeOutputPlan {
        ExchangeOutputPlan {
            offer_bytes,
            data_bytes,
            finish_bytes,
            total_bytes: offer_bytes + data_bytes + finish_bytes,
        }
    }

    #[test]
    fn fixed_bootstrap_reservation_refuses_first_excess_byte_and_overflow() {
        let headroom = 10 * (BOOTSTRAP_PACKETS + 1);
        assert_eq!(
            fixed_bootstrap_reservation(1, 256 * 1024 - headroom - 1),
            Ok(())
        );
        assert!(fixed_bootstrap_reservation(1, 256 * 1024 - headroom).is_err());
        assert!(fixed_bootstrap_reservation(usize::MAX, 1).is_err());
    }

    #[test]
    fn diagnostic_exact_47_updates_and_one_more_byte_keep_play_and_shutdown_reserved() {
        //26 packet tails, one Finished update, three configuration updates,
        // and17 full chunks exactly consume the existing47-update allowance.
        let exact = 17 * 4096 - 260;
        assert_eq!(
            controlled_reservation_bounds(SessionPolicy::Diagnostic, exact, output(1, 1, 1)),
            Ok(47)
        );
        assert_eq!(
            controlled_reservation_bounds(SessionPolicy::Diagnostic, exact + 1, output(1, 1, 1)),
            Err("controlled bootstrap exceeds fixed update reservation")
        );
    }

    #[test]
    fn railway_exact_64_updates_and_one_more_byte_refuse_phase_borrowing() {
        let exact = 34 * 4096 - 260;
        assert_eq!(
            controlled_reservation_bounds(SessionPolicy::Railway60, exact, output(1, 1, 1)),
            Ok(64)
        );
        assert_eq!(
            controlled_reservation_bounds(SessionPolicy::Railway60, exact + 1, output(1, 1, 1)),
            Err("controlled bootstrap exceeds fixed update reservation")
        );
    }

    #[test]
    fn configuration_groups_round_separately_with_recovery_health_and_finished_tails() {
        for (offer, data, finish, updates) in [
            (0, 0, 0, 28),
            (1, 1, 1, 31),
            (4096, 0, 0, 29),
            (4097, 0, 0, 30),
            (4096, 4096, 4096, 31),
        ] {
            assert_eq!(
                controlled_reservation_bounds(
                    SessionPolicy::Diagnostic,
                    1,
                    output(offer, data, finish)
                ),
                Ok(updates)
            );
        }
    }

    #[test]
    fn payload_zero_and_one_over_existing_maximum_are_rejected() {
        for bytes in [0, MAXIMUM_BOOTSTRAP_BYTES + 1, usize::MAX] {
            assert_eq!(
                controlled_reservation_bounds(SessionPolicy::Railway60, bytes, output(1, 1, 1)),
                Err("controlled bootstrap byte bound rejected")
            );
        }
    }

    #[test]
    fn exact_byte_cap_still_needs_update_credit_and_one_over_fails_byte_credit() {
        // Independently reach the byte boundary; it cannot waive the stricter
        // update bound. One more byte must fail the byte bound itself.
        let exact = 256 * 1024 - 260 - 4096 - 3;
        assert_eq!(
            controlled_reservation_bounds(SessionPolicy::Railway60, exact, output(1, 1, 1)),
            Err("controlled bootstrap exceeds fixed update reservation")
        );
        assert_eq!(
            controlled_reservation_bounds(SessionPolicy::Railway60, exact + 1, output(1, 1, 1)),
            Err("controlled bootstrap exceeds fixed byte reservation")
        );
    }

    #[test]
    fn configuration_total_and_both_checked_additions_reject_incoherent_or_overflowing_bounds() {
        for (plan, error) in [
            (
                ExchangeOutputPlan {
                    offer_bytes: 1,
                    data_bytes: 1,
                    finish_bytes: 1,
                    total_bytes: 2,
                },
                "controlled configuration byte total mismatch",
            ),
            (
                ExchangeOutputPlan {
                    offer_bytes: usize::MAX,
                    data_bytes: 1,
                    finish_bytes: 0,
                    total_bytes: 0,
                },
                "controlled configuration byte bound overflow",
            ),
            (
                ExchangeOutputPlan {
                    offer_bytes: usize::MAX,
                    data_bytes: 0,
                    finish_bytes: 0,
                    total_bytes: usize::MAX,
                },
                "controlled outgoing byte bound overflow",
            ),
        ] {
            assert_eq!(
                controlled_reservation_bounds(SessionPolicy::Railway60, 1, plan),
                Err(error)
            );
        }
    }

    #[test]
    fn railway_play_allowance_cannot_expand_bootstrap_or_diagnostic_credit() {
        let next_chunk = 17 * 4096 - 260 + 1;
        assert_eq!(
            controlled_reservation_bounds(SessionPolicy::Railway60, next_chunk, output(1, 1, 1)),
            Ok(48)
        );
        assert!(
            controlled_reservation_bounds(SessionPolicy::Diagnostic, next_chunk, output(1, 1, 1))
                .is_err()
        );
        assert!(
            controlled_reservation_bounds(
                SessionPolicy::Railway60,
                MAXIMUM_BOOTSTRAP_BYTES,
                output(1, 1, 1)
            )
            .is_err()
        );
    }

    #[cfg(feature = "native-http")]
    fn declared() -> ControlledConnectionPlan {
        let mut limits = limits();
        // A declared reservation is metadata, not a claimed actual bootstrap.
        // Actual construction/finish still independently enforce this bound.
        limits.maximum_bytes = 4096;
        ControlledConnectionPlan {
            spec: BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: 0,
            },
            finite: ironleaf_host::candidate_chunk::FiniteCandidateChunkLimits {
                maximum_output_bytes: limits.chunk.maximum_output_bytes,
                maximum_cells: limits.chunk.maximum_cells,
                maximum_comparisons: limits.chunk.maximum_comparisons,
            },
            limits,
        }
    }

    #[cfg(feature = "native-http")]
    #[test]
    fn actual_configuration_metadata_preserves_both_original_plan_profiles_and_deadlines()
    -> Result<(), String> {
        use std::time::{Duration, Instant};
        let configuration = exchange()?;
        for profile in [SessionPolicy::Diagnostic, SessionPolicy::Railway60] {
            let started = Instant::now();
            let auth = started + Duration::from_secs(9);
            let whole = started + Duration::from_secs(profile.whole_seconds() - 1);
            let plan = controlled_session_plan(
                started,
                auth,
                whole,
                profile,
                &configuration,
                &declared(),
            )?;
            assert_eq!(plan.profile(), profile);
            assert_eq!(plan.auth_deadline(), auth);
            assert_eq!(plan.whole_deadline(), whole);
            assert!(configuration.is_initial_output_boundary());
        }
        Ok(())
    }

    #[cfg(feature = "native-http")]
    #[test]
    fn progressed_configuration_and_one_over_finite_work_caps_refuse_before_native_setup()
    -> Result<(), String> {
        use std::time::{Duration, Instant};
        let mut configuration = exchange()?;
        let started = Instant::now();
        let auth = started + Duration::from_secs(9);
        let whole = started + Duration::from_secs(29);
        let mut declaration = declared();
        declaration.finite.maximum_cells += 1;
        assert!(
            controlled_session_plan(
                started,
                auth,
                whole,
                SessionPolicy::Diagnostic,
                &configuration,
                &declaration
            )
            .is_err()
        );
        let at = Instant::now();
        let past_started = at
            .checked_sub(Duration::from_secs(6))
            .ok_or("past-start test instant unavailable")?;
        let long_auth = past_started + Duration::from_secs(15);
        let original_whole = past_started + Duration::from_secs(29);
        assert_eq!(
            long_auth.checked_duration_since(past_started),
            Some(Duration::from_secs(15))
        );
        assert_eq!(
            long_auth.checked_duration_since(at),
            Some(Duration::from_secs(9))
        );
        assert!(long_auth > Instant::now());
        assert_eq!(
            controlled_session_plan(
                past_started,
                long_auth,
                original_whole,
                SessionPolicy::Diagnostic,
                &configuration,
                &declared()
            )
            .err()
            .as_deref(),
            Some("controlled original auth window exceeds fixed limit")
        );
        configuration.consume_written(1).map_err(show)?;
        assert!(!configuration.is_initial_output_boundary());
        assert!(
            controlled_session_plan(
                started,
                auth,
                whole,
                SessionPolicy::Diagnostic,
                &configuration,
                &declared()
            )
            .is_err()
        );
        assert!(
            controlled_session_plan(
                started,
                auth,
                whole + Duration::from_secs(2),
                SessionPolicy::Diagnostic,
                &exchange()?,
                &declared()
            )
            .is_err()
        );
        Ok(())
    }

    #[cfg(feature = "native-http")]
    #[test]
    fn initialized_binding_absence_still_refuses_without_an_identity_or_model() {
        assert!(matches!(
            qualified_controlled_bindings(),
            Err(ironleaf_auth_admission_candidate::AdmissionError::Refused)
        ));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn resource_projection_refuses_both_modes_without_losing_ground_budget_or_cursor()
    -> Result<(), String> {
        use super::*;
        use ironleaf_host::session_custody::SessionCustody;
        use ironleaf_integration::{
            mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
            resource_custody::ResourceSessionSnapshot,
        };
        use ironleaf_sim::{
            ground_items::GroundItems,
            inventory::{ItemId, Stack},
            player_motion::MotionProfile,
        };
        let (_, bootstrap) = assemble()?;
        let mut parts = bootstrap.into_session_parts().map_err(show)?;
        let mut ground = GroundItems::new(8, 64).map_err(show)?;
        ground
            .prepare_spawn(
                0,
                parts.actor.position,
                Stack::new(ItemId(23), 2).map_err(show)?,
                7,
            )
            .map_err(show)?
            .commit();
        ground.advance_tick(1).map_err(show)?;
        let profile = MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10)
            .map_err(show)?;
        let ledger = MiningResources::fresh(
            profile,
            ResourceView {
                editor: &parts.editor,
                inventory: &parts.actor.inventory,
                cursor: parts.cursor.cursor(),
                ground: ground.items(),
            },
        )
        .map_err(show)?;
        parts.resources = Some(ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?);
        let saved = SessionCustody::from_motion_parts(parts, [7; 16]);
        let record = saved.record([4; 16]).map_err(show)?;
        let saved = SessionCustody::from_record(&record, 1).map_err(show)?;
        assert!(
            bootstrap_from_session(&saved, ironleaf_session_policy::SessionPolicy::Railway60)
                .is_err()
        );
        assert!(
            bootstrap_from_motion_session(
                &saved,
                ironleaf_session_policy::SessionPolicy::Railway60,
                MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?,
                1
            )
            .is_err()
        );
        assert_eq!(saved.record([4; 16]).map_err(show)?, record);
        assert_eq!(
            saved
                .resource_snapshot()
                .ok_or("lost resources")?
                .ground
                .tick,
            1
        );
        assert_eq!(
            saved
                .resource_snapshot()
                .ok_or("lost resources")?
                .ground
                .entries[0]
                .available_at,
            7
        );
        assert!(saved.matches_identity(&[7; 16]));
        Ok(())
    }
    #[test]
    fn explicit_motion_projection_preserves_midair_bits_and_loading_ack_freeze()
    -> Result<(), String> {
        use super::*;
        use ironleaf_host::{motion_checkpoint::capture_snapshot, session_custody::SessionCustody};
        use ironleaf_sim::{
            ground_locomotion::GroundControls,
            player_motion::{MotionProfile, MotionSnapshot},
        };
        let (_, original) = assemble()?;
        let parts = original.into_session_parts().map_err(show)?;
        let custody = SessionCustody::from_motion_parts(parts, [7; 16]);
        let mut record = custody.record([4; 16]).map_err(show)?;
        // Every role and the cursor accompany motion through projection; no
        // separate cursor file or starter refill can mask a missing slot.
        record.actors.entries[0].inventory.fill(None);
        for (slot, count) in [(0, 2), (36, 1), (39, 1), (40, 2), (41, 2)] {
            record.actors.entries[0].inventory[slot] =
                Some(ironleaf_storage::actors::StoredStack {
                    item: 23,
                    count,
                    wear: None,
                });
        }
        let anchor = record.actors.entries[0].position;
        let snapshot = MotionSnapshot {
            position: [
                f64::from(anchor.x) + 0.5,
                f64::from(anchor.y) + 0.5,
                f64::from(anchor.z) + 0.5,
            ],
            vertical_velocity: -0.125,
            grounded: false,
            jump_held: true,
            jump_delay: 0,
            controls: GroundControls {
                crouching: true,
                sprinting: false,
                jump_requested: false,
            },
        };
        record.motions.push(capture_snapshot(0, 0, snapshot));
        let saved = SessionCustody::from_record(&record, 1).map_err(show)?;
        let before = saved.record([4; 16]).map_err(show)?;
        assert!(
            bootstrap_from_session(&saved, ironleaf_session_policy::SessionPolicy::Diagnostic)
                .is_err()
        );
        let profile = MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?;
        let mut projected = bootstrap_from_motion_session(
            &saved,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
            profile,
            100,
        )?;
        assert_eq!(
            projected.gameplay().host().motion_snapshot(),
            Some(snapshot)
        );
        assert_eq!(projected.gameplay().ground_tick(), 100);
        assert_eq!(
            projected.gameplay().host().actor().map_err(show)?.inventory,
            &saved.actor().inventory
        );
        assert_eq!(
            projected.gameplay().host().cursor(),
            saved.cursor().cursor()
        );
        assert!(projected.tick().is_err()); // Bootstrap output is still retained.
        while projected.pop_output().is_some() {}
        let movement =
            ironleaf_java::gameplay::ServerboundGameplay::Move(ironleaf_java::gameplay::Movement {
                position: Some(snapshot.position),
                rotation: None,
                flags: 0,
            });
        let bytes =
            ironleaf_java::gameplay::encode_serverbound(&movement, limits().gameplay.gameplay)
                .map_err(show)?;
        assert!(matches!(
            projected
                .trusted_payload(movement.id(), bytes.as_bytes())
                .map_err(show)?,
            BootstrapReport::Gameplay(GameplayReport::DeferredMovement {
                reason: MovementDeferral::Loading
            })
        ));
        assert!(projected.tick().is_err());
        projected
            .trusted_payload(0x0b, &1.0f32.to_be_bytes())
            .map_err(show)?;
        projected.trusted_payload(0x2c, &[]).map_err(show)?;
        assert!(projected.tick().is_err()); // Initial correction remains pending.
        let pending = projected
            .gameplay()
            .pending_teleport()
            .ok_or("initialpending")?;
        let ack = ironleaf_java::teleport::encode_accept(
            ironleaf_java::teleport::TeleportAccept {
                id: pending.id(),
                position: snapshot.position,
                yaw: 0.0,
                pitch: 0.0,
            },
            ironleaf_java::teleport::TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(show)?;
        projected.trusted_payload(0, ack.as_bytes()).map_err(show)?;
        assert_eq!(projected.gameplay().ground_tick(), 100);
        projected.tick().map_err(show)?;
        assert_eq!(projected.gameplay().ground_tick(), 101);
        assert_eq!(
            projected.gameplay().host().position()[1],
            snapshot.position[1] - 0.125
        );
        assert_eq!(saved.record([4; 16]).map_err(show)?, before);
        assert_eq!(saved.item_count(), 8);
        Ok(())
    }
    use super::*;
    use ironleaf_java::configuration::{
        self, ClientboundConfiguration, KnownPacks, ServerboundConfiguration,
    };
    use ironleaf_wire::frame::{decode_uncompressed, encode_uncompressed};

    #[test]
    fn digging_yard_has_depth_targets_and_placement_capacity_without_changing_spawn()
    -> Result<(), String> {
        use ironleaf_model::BlockPos;
        let host = host()?;
        assert_eq!(host.position(), [8.0, 1.0, 8.0]);
        assert_eq!(host.editor().revision(), 0);
        assert_eq!(host.editor().persisted_generation(), None);
        let snapshot = host.editor().prepare_checkpoint().map_err(show)?;
        assert_eq!(snapshot.snapshot().entries.len(), 768 + 15);
        assert!(snapshot.snapshot().entries.len() + 8 <= MAXIMUM_WORLD_ENTRIES);
        for z in 0..16 {
            for x in 0..16 {
                for y in -2..=0 {
                    assert_eq!(host.editor().block(BlockPos { x, y, z }), Ok(BlockState(9)));
                }
            }
        }
        for z in 6..=10 {
            for y in 1..=3 {
                assert_eq!(
                    host.editor().block(BlockPos { x: 11, y, z }),
                    Ok(BlockState(9))
                );
            }
        }
        assert_eq!(
            host.editor().block(BlockPos { x: 8, y: 1, z: 8 }),
            Ok(BlockState(2))
        );
        assert_eq!(
            supported_spawn(host.editor())?,
            BlockPos { x: 8, y: 1, z: 8 }
        );
        Ok(())
    }

    #[test]
    fn digging_yard_start_cancel_finish_place_and_custody_roundtrip() -> Result<(), String> {
        use ironleaf_host::{session_custody::SessionCustody, slice::SliceOutcome};
        use ironleaf_java::{
            gameplay::{self, PlayerAction, ServerboundGameplay, UseItemOn},
            packed_position,
        };
        use ironleaf_model::BlockPos;
        let mut gameplay =
            GameplaySlice::new(host()?, mapping(), limits().gameplay).map_err(show)?;
        let drain = |g: &mut GameplaySlice| {
            while g.pop_output().is_some() {}
        };
        drain(&mut gameplay);
        let send = |g: &mut GameplaySlice, value: ServerboundGameplay| {
            let encoded =
                gameplay::encode_serverbound(&value, limits().gameplay.gameplay).map_err(show)?;
            g.trusted_payload(value.id(), encoded.as_bytes())
                .map_err(show)
        };
        let target = BlockPos { x: 11, y: 1, z: 8 };
        let packed_target = packed_position::pack(target.x, target.y, target.z).map_err(show)?;
        let action = |status, sequence| {
            ServerboundGameplay::Action(PlayerAction {
                action: status,
                packed_position: packed_target,
                face: 4,
                sequence,
            })
        };
        // Finite target from the same fresh assembly used by the worker.
        send(&mut gameplay, action(0, 1))?;
        drain(&mut gameplay);
        send(&mut gameplay, action(2, 0))?;
        drain(&mut gameplay);
        assert_eq!(gameplay.host().editor().block(target), Ok(BlockState(9)));
        send(&mut gameplay, action(0, 2))?;
        drain(&mut gameplay);
        assert!(matches!(
            send(&mut gameplay, action(3, 3))?,
            GameplayReport::Action {
                result: Ok(Some(SliceOutcome::Broken(_))),
                ..
            }
        ));
        drain(&mut gameplay);
        assert_eq!(gameplay.host().editor().block(target), Ok(BlockState(2)));
        assert_eq!(
            gameplay.host().actor().map_err(show)?.inventory.slots()[0].map(|s| s.count()),
            Some(8)
        );
        let revision = gameplay.host().editor().revision();
        assert!(send(&mut gameplay, action(3, 3)).is_err()); // replay cannot mutate or award anything
        drain(&mut gameplay);
        assert_eq!(gameplay.host().editor().revision(), revision);
        let place = ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(11, 0, 8).map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: 4,
        });
        assert!(matches!(
            send(&mut gameplay, place)?,
            GameplayReport::Action {
                result: Ok(Some(SliceOutcome::Placed(_))),
                ..
            }
        ));
        drain(&mut gameplay);
        assert_eq!(gameplay.host().editor().block(target), Ok(BlockState(9)));
        assert_eq!(
            gameplay.host().actor().map_err(show)?.inventory.slots()[0].map(|s| s.count()),
            Some(7)
        );
        let parts = gameplay.into_session_parts().map_err(show)?;
        assert!(parts.motion.is_none());
        let custody = SessionCustody::from_motion_parts(parts, [3; 16]);
        let record = custody.record([4; 16]).map_err(show)?;
        let restored = SessionCustody::from_record(&record, 1).map_err(show)?;
        assert_eq!(restored.item_count(), 7);
        assert_eq!(restored.editor().block(target), Ok(BlockState(9)));
        assert_eq!(
            restored.editor().block(BlockPos { x: 11, y: -2, z: 8 }),
            Ok(BlockState(9))
        );
        assert_eq!(record.world.entries.len(), 783);
        Ok(())
    }

    #[test]
    fn supported_spawn_checks_adjacent_head_and_support_without_editing_world() -> Result<(), String>
    {
        use ironleaf_model::BlockPos;
        use ironleaf_sim::{BlockCommand, ground_locomotion::GroundMotionState};
        let (_, bootstrap) = assemble()?;
        let mut editor = bootstrap.into_world_editor().map_err(show)?;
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
    fn alpha30_session_plan_uses_fixed_bootstrap_reservation() -> Result<(), String> {
        let (configuration, bootstrap) = assemble_gameplay(
            ironleaf_session_policy::SessionPolicy::Alpha30,
            crate::gameplay_mode::GameplayMode::GroundOnly,
        )?;
        let now = std::time::Instant::now();
        let plan = session_plan(
            now + std::time::Duration::from_secs(5),
            now + std::time::Duration::from_secs(1830),
            &configuration,
            &bootstrap,
        )?;
        assert_eq!(
            plan.profile(),
            ironleaf_session_policy::SessionPolicy::Alpha30
        );
        fixed_bootstrap_reservation(
            configuration.output_plan().total_bytes,
            bootstrap.staged_bytes(),
        )?;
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
