//! Internal building blocks for a guarded initial plan. These functions grant
//! no output, readiness, commit, acknowledgement, or registry qualification.
//!
//! The complete plan must be returned only by the actual V2 owner guard. In
//! particular, none of the internal assembly inputs are a public intake API.

use ironleaf_java::{
    core_profile::ScopedId,
    join::{CommonSpawnInfo, JoinError, JoinFields, JoinInput, JoinLimits, encode_join},
};

/// Parameters must be derived from the held owner and qualified context. This
/// function is crate-private so it is not a way to construct a guarded plan.
pub(crate) fn encode_shared_join(
    entity_id: i32,
    maximum_players: i32,
    seed: i64,
    sea_level: i32,
    dimension: ScopedId,
) -> Result<Vec<u8>, JoinError> {
    encode_join(
        JoinInput {
            dimensions: &["minecraft:overworld"],
            fields: JoinFields {
                player_id: entity_id,
                hardcore: false,
                maximum_players,
                chunk_radius: 1,
                simulation_distance: 1,
                reduced_debug_info: false,
                show_death_screen: true,
                limited_crafting: false,
                spawn: CommonSpawnInfo {
                    dimension_type: dimension.wire_id(),
                    dimension_key: "minecraft:overworld",
                    seed,
                    current_mode: 0,
                    previous_mode: None,
                    debug: false,
                    flat: true,
                    last_death: None,
                    portal_cooldown: 0,
                    sea_level,
                },
                online_mode: true,
                secure_chat: false,
            },
        },
        JoinLimits {
            maximum_payload_bytes: 1024,
            maximum_dimensions: 4,
            maximum_identifier_bytes: 128,
        },
    )
}

/// Alpha plan roles, not packet IDs or authority. Selected and inventory are
/// distinct actual guarded heads; the optional menu head is not invented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Join,
    Difficulty,
    Abilities,
    Selected,
    Correction,
    Border,
    Clocks,
    Spawn,
    Loading,
    TickRate,
    TickSteps,
    Cache,
    Menu,
    Inventory,
    ChunkStart,
    Center,
    Neighbor(u8),
    Finish,
}

/// Evidence for the edge immediately preceding a role in the selected plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeEvidence {
    /// PlayerList.placeNewPlayer or sendLevelInfo, retained Java 26.3 source.
    JavaLocated,
    /// An explicit Ironleaf alpha policy, not a statement of vanilla ordering.
    AlphaDesign,
    /// No complete source proof; ROOT owns qualification before activation.
    Unresolved,
}

/// Exact complete shape with center followed by all eight neighbor columns.
/// `menu` reflects the actual guarded heads; it is never caller-supplied proof.
pub(crate) fn roles(menu: bool) -> impl Iterator<Item = (Role, EdgeEvidence)> {
    use EdgeEvidence::{AlphaDesign as A, JavaLocated as J, Unresolved as U};
    use Role::*;
    [
        Some((Join, U)),
        Some((Difficulty, J)),
        Some((Abilities, J)),
        Some((Selected, J)),
        Some((Correction, J)),
        Some((Border, J)),
        Some((Clocks, J)),
        Some((Spawn, J)),
        Some((Loading, U)),
        Some((TickRate, U)),
        Some((TickSteps, U)),
        Some((Cache, U)),
        menu.then_some((Menu, U)),
        Some((Inventory, U)),
        Some((ChunkStart, A)),
        Some((Center, A)),
        Some((Neighbor(0), A)),
        Some((Neighbor(1), A)),
        Some((Neighbor(2), A)),
        Some((Neighbor(3), A)),
        Some((Neighbor(4), A)),
        Some((Neighbor(5), A)),
        Some((Neighbor(6), A)),
        Some((Neighbor(7), A)),
        Some((Finish, A)),
    ]
    .into_iter()
    .flatten()
}

/// Total actual framed bytes and frames, checked before any external debit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Budget {
    maximum_frames: usize,
    maximum_bytes: usize,
    frames: usize,
    bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BudgetError {
    Frames,
    Bytes,
}
impl Budget {
    pub(crate) fn new(maximum_frames: usize, maximum_bytes: usize) -> Self {
        Self {
            maximum_frames,
            maximum_bytes,
            frames: 0,
            bytes: 0,
        }
    }
    pub(crate) fn account(&mut self, frame_bytes: usize) -> Result<(), BudgetError> {
        let frames = self.frames.checked_add(1).ok_or(BudgetError::Frames)?;
        let bytes = self
            .bytes
            .checked_add(frame_bytes)
            .ok_or(BudgetError::Bytes)?;
        if frames > self.maximum_frames {
            return Err(BudgetError::Frames);
        }
        if bytes > self.maximum_bytes {
            return Err(BudgetError::Bytes);
        }
        self.frames = frames;
        self.bytes = bytes;
        Ok(())
    }
    pub(crate) fn frames(&self) -> usize {
        self.frames
    }
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }
}

/// Resource limits for staging the complete plan; these are not acceptance.
#[derive(Debug, Clone, Copy)]
pub struct InitialPlanLimits {
    pub maximum_frames: usize,
    pub maximum_framed_bytes: usize,
    pub maximum_frame_body_bytes: usize,
    pub maximum_length_prefix_bytes: usize,
    pub center: crate::loading_chunk::FiniteCandidateChunkLimits,
    pub neighbor: crate::loading_chunk::CandidateChunkLimits,
}

#[derive(Debug)]
pub enum InitialPlanError {
    Owner(crate::shared_alpha_owner::SharedOperationError),
    Context,
    Heads,
    Profile(ironleaf_java::core_profile::CoreProfileError),
    Join(JoinError),
    Level(crate::loading_level::CandidateLevelError),
    State(ironleaf_java::bootstrap_state::BootstrapStateError),
    Teleport(ironleaf_java::teleport::TeleportError),
    Chunk(crate::loading_chunk::CandidateChunkError),
    Frame(ironleaf_wire::WireError),
    BudgetFrames,
    BudgetBytes,
    Allocation,
}

/// These are private assembly inputs, never a public source of authority.
/// ROOT derives every field from the same epoch-validated owner guard.
/// Structural access to a profile, not a registry qualification or send grant.
pub trait InitialPlanContext {
    fn candidate_profile(&self) -> &ironleaf_java::core_profile::CandidateCoreProfile;
}
impl InitialPlanContext for ironleaf_java::core_profile::CandidateCoreProfile {
    fn candidate_profile(&self) -> &Self {
        self
    }
}
pub(crate) struct InitialPlanInputs<'a, C: InitialPlanContext + ?Sized> {
    pub(crate) context: &'a C,
    pub(crate) maximum_players: i32,
    pub(crate) world: &'a ironleaf_world::ChunkSnapshot,
    pub(crate) policy: &'a ironleaf_storage::shared_alpha_v2::AlphaWorldPolicyV2,
    pub(crate) entity_id: i32,
    pub(crate) heads: &'a [crate::peer_inventory::EncodedPacket],
    pub(crate) correction: crate::teleport_pending::PendingTeleport,
    pub(crate) bindings: &'a crate::survival_projection::FiniteSurvivalBindings,
}

/// Internal only: ROOT must hold this together with the actual guard and its
/// uncommitted correction. No public constructor, detach, or send grant exists.
pub(crate) struct InitialPlan {
    frames: Vec<Vec<u8>>,
    remaining_credits: crate::section_projection::ProjectionCredits,
    framed_bytes: usize,
}
impl InitialPlan {
    pub(crate) fn into_frames(self) -> Vec<Vec<u8>> {
        self.frames
    }
    pub(crate) fn frames(&self) -> &[Vec<u8>] {
        &self.frames
    }
    pub(crate) fn remaining_credits(&self) -> crate::section_projection::ProjectionCredits {
        self.remaining_credits
    }
    pub(crate) fn framed_bytes(&self) -> usize {
        self.framed_bytes
    }
}

#[cfg(feature = "shared-snapshot-renderer")]
pub(crate) fn build_initial_plan<C: InitialPlanContext + ?Sized>(
    input: InitialPlanInputs<'_, C>,
    limits: InitialPlanLimits,
    credits: crate::section_projection::ProjectionCredits,
) -> Result<InitialPlan, InitialPlanError> {
    if !(1..=2).contains(&input.maximum_players) {
        return Err(InitialPlanError::Context);
    }
    // The existing neighbor renderer encodes one air section once and reuses
    // its bytes for all layers/columns. Its legacy API only enforces output
    // size, so this new compositor explicitly reserves its fixed work ceiling.
    // This is conservative work accounting, not nine generated-world claims.
    const NEIGHBOR_CELLS: usize = 4160;
    const NEIGHBOR_COMPARISONS: usize = 1_049_088;
    if limits.neighbor.maximum_cells < NEIGHBOR_CELLS
        || limits.neighbor.maximum_comparisons < NEIGHBOR_COMPARISONS
    {
        return Err(InitialPlanError::Chunk(
            crate::loading_chunk::CandidateChunkError::WorkLimit,
        ));
    }
    let credits = crate::section_projection::ProjectionCredits {
        cells: credits
            .cells
            .checked_sub(NEIGHBOR_CELLS)
            .ok_or(InitialPlanError::Chunk(
                crate::loading_chunk::CandidateChunkError::WorkLimit,
            ))?,
        comparisons: credits
            .comparisons
            .checked_sub(NEIGHBOR_COMPARISONS)
            .ok_or(InitialPlanError::Chunk(
                crate::loading_chunk::CandidateChunkError::WorkLimit,
            ))?,
    };
    use crate::loading_chunk::{
        CandidateChunkContext, render_loading_neighbors, render_shared_snapshot_chunk,
    };
    use ironleaf_java::{
        bootstrap_state::BootstrapStateLimits,
        level_setup::LevelLimits,
        packed_position,
        teleport::{TeleportCorrection, TeleportLimits, TeleportState, encode_correction},
    };
    use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};

    let (menu, inventory, selected) = match input.heads {
        [inventory, selected] if inventory.id() == 0x12 && selected.id() == 0x6b => {
            (None, inventory, selected)
        }
        [menu, inventory, selected]
            if menu.id() != 0x12
                && menu.id() != 0x6b
                && inventory.id() == 0x12
                && selected.id() == 0x6b =>
        {
            (Some(menu), inventory, selected)
        }
        _ => return Err(InitialPlanError::Heads),
    };
    let profile = input.context.candidate_profile();
    let dimension = profile
        .id("minecraft:dimension_type", "minecraft:overworld")
        .map_err(InitialPlanError::Profile)?;
    let biome = profile
        .id("minecraft:worldgen/biome", "minecraft:plains")
        .map_err(InitialPlanError::Profile)?;
    if input.policy.protocol_version != 777
        || input.policy.minimum_y != -64
        || input.policy.height != 384
        || input.policy.dimension_id != dimension.wire_id()
        || input.policy.biome_id != biome.wire_id()
        || !(-64..320).contains(&input.policy.sea_level)
    {
        return Err(InitialPlanError::Context);
    }
    let position = input.correction.position();
    let mut block = [0_i32; 3];
    for (out, axis) in block.iter_mut().zip(position) {
        let floor = axis.floor();
        if !floor.is_finite() || floor < f64::from(i32::MIN) || floor > f64::from(i32::MAX) {
            return Err(InitialPlanError::Context);
        }
        *out = floor as i32;
    }
    let center = input.world.position;
    if block[0].div_euclid(16) != center.x || block[2].div_euclid(16) != center.z {
        return Err(InitialPlanError::Context);
    }
    let packed = packed_position::pack(block[0], block[1], block[2])
        .map_err(|_| InitialPlanError::Context)?;
    let join = encode_shared_join(
        input.entity_id,
        input.maximum_players,
        input.policy.join_seed,
        input.policy.sea_level,
        dimension,
    )
    .map_err(InitialPlanError::Join)?;
    let level = crate::loading_level::encode_candidate_level(
        profile,
        center.x,
        center.z,
        packed,
        LevelLimits {
            maximum_payload_bytes: 256,
        },
    )
    .map_err(InitialPlanError::Level)?;
    let state = crate::loading_state::encode_candidate_state(
        center.x,
        center.z,
        BootstrapStateLimits {
            maximum_payload_bytes: 16,
        },
    )
    .map_err(InitialPlanError::State)?;
    let correction = encode_correction(
        TeleportCorrection {
            id: input.correction.id(),
            state: TeleportState {
                position,
                delta: input.correction.velocity(),
                yaw: input.correction.rotation()[0],
                pitch: input.correction.rotation()[1],
            },
            flags: 0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(InitialPlanError::Teleport)?;
    let mut remaining = credits;
    let center_payload = render_shared_snapshot_chunk(
        input.world,
        CandidateChunkContext {
            minimum_y: input.policy.minimum_y,
            height: input.policy.height,
            dimension,
            biome,
            fill_state: input.bindings.profile().states()[2],
        },
        input.bindings,
        limits.center,
        &mut remaining,
    )
    .map_err(InitialPlanError::Chunk)?;
    let neighbors =
        render_loading_neighbors(center, limits.neighbor).map_err(InitialPlanError::Chunk)?;
    if neighbors.len() != 8 {
        return Err(InitialPlanError::Context);
    }
    let mut frames = Vec::new();
    frames
        .try_reserve_exact(if menu.is_some() { 25 } else { 24 })
        .map_err(|_| InitialPlanError::Allocation)?;
    let mut budget = Budget::new(limits.maximum_frames, limits.maximum_framed_bytes);
    let frame_limits = FrameLimits {
        maximum_body_bytes: limits.maximum_frame_body_bytes,
        maximum_length_prefix_bytes: limits.maximum_length_prefix_bytes,
    };
    for (role, _) in roles(menu.is_some()) {
        let (id, payload): (i32, &[u8]) = match role {
            Role::Join => (0x32, &join),
            Role::Difficulty => (0x0a, level.difficulty.as_bytes()),
            Role::Abilities => (0x41, state.abilities.as_bytes()),
            Role::Selected => (selected.id(), selected.bytes()),
            Role::Correction => (0x49, correction.as_bytes()),
            Role::Border => (0x2c, level.border.as_bytes()),
            Role::Clocks => (0x73, level.clocks.as_bytes()),
            Role::Spawn => (0x63, level.default_spawn.as_bytes()),
            Role::Loading => (0x27, &[13, 0, 0, 0, 0]),
            Role::TickRate => (0x82, level.tick_rate.as_bytes()),
            Role::TickSteps => (0x83, level.tick_steps.as_bytes()),
            Role::Cache => (0x60, state.cache.as_bytes()),
            Role::Menu => {
                let head = menu.ok_or(InitialPlanError::Heads)?;
                (head.id(), head.bytes())
            }
            Role::Inventory => (inventory.id(), inventory.bytes()),
            Role::ChunkStart => (0x0c, &[]),
            Role::Center => (0x2e, &center_payload),
            Role::Neighbor(index) => (0x2e, &neighbors[usize::from(index)]),
            Role::Finish => (0x0b, &[9]),
        };
        let frame =
            encode_uncompressed(id, payload, frame_limits).map_err(InitialPlanError::Frame)?;
        budget.account(frame.len()).map_err(|error| match error {
            BudgetError::Frames => InitialPlanError::BudgetFrames,
            BudgetError::Bytes => InitialPlanError::BudgetBytes,
        })?;
        frames.push(frame);
    }
    if budget.frames() != frames.len() {
        return Err(InitialPlanError::BudgetFrames);
    }
    Ok(InitialPlan {
        frames,
        remaining_credits: remaining,
        framed_bytes: budget.bytes(),
    })
}

#[cfg(test)]
#[path = "shared_initial_plan_tests.rs"]
mod tests;
