//! Original controlled resource-yard assembly from qualified finite26.3 facts.
//! An authored yard is not vanilla terrain or a production activation.
use super::*;
use crate::yard_policy::YardPolicy;
use ironleaf_integration::{
    fractional_survival::ResourceModeConfig,
    mining_harvest::HarvestPolicy,
    mining_progress::MiningTiming,
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_sim::{
    ground_items::GroundItems,
    inventory::{Inventory, Stack, ToolWear},
    player_motion::MotionProfile,
};

pub(super) fn tool() -> ToolProjection {
    ToolProjection {
        item: ItemId(24),
        item_id: ToolProjection::STONE_PICKAXE_26_3_ITEM_ID,
        durability: 131,
    }
}
pub(super) fn yard_mapping() -> GameplayMapping {
    GameplayMapping {
        fill_id: 14,
        item_id: 62,
        ..mapping()
    }
}
/// Qualified normal-air scalar subset with a separate original four-block
/// travel bound. Full-cube collision and horizontal policy remain original;
/// fluids, effects, steps and complete vanilla movement parity are unfinished.
pub fn resource_yard_motion_profile() -> Result<MotionProfile, String> {
    MotionProfile::new(0.41999998688697815, 0.08, 0.9800000190734863, 4.0).map_err(show)
}
/// Finite controlled policy: one material/tool, default64-unit material stacks,
/// stationary drops and bounded pickup. Timing qualification is documented
/// separately from vanilla server leniency and environmental modifiers.
fn cobblestone_timing(grounded: bool) -> Result<MiningTiming, String> {
    use ironleaf_integration::mining_rates::{CobblestoneTool, MiningInterval, cobblestone_rate};
    fn delta(interval: MiningInterval) -> Result<u32, String> {
        match interval {
            MiningInterval::Reached {
                start_tick_delta, ..
            } => Ok(start_tick_delta),
            _ => Err("controlled cobblestone timing is outside the finite policy".into()),
        }
    }
    let hand = cobblestone_rate(CobblestoneTool::Hand, grounded)
        .map_err(show)?
        .intervals(1000)
        .map_err(show)?;
    let tool = cobblestone_rate(CobblestoneTool::StonePickaxe, grounded)
        .map_err(show)?
        .intervals(1000)
        .map_err(show)?;
    MiningTiming::new(delta(hand.stop_acceptance)?, delta(tool.stop_acceptance)?)
        .and_then(|timing| {
            timing.with_delayed_completion(
                delta(hand.full).map_err(|_| {
                    ironleaf_integration::mining_progress::MiningRefusal::InvalidTiming
                })?,
                delta(tool.full).map_err(|_| {
                    ironleaf_integration::mining_progress::MiningRefusal::InvalidTiming
                })?,
            )
        })
        .map_err(show)
}
pub fn resource_yard_config() -> Result<ResourceModeConfig, String> {
    resource_yard_config_for(YardPolicy::Material64)
}
/// Explicit finite compatibility choice, never selected by a saved record.
pub fn resource_yard_config_for(policy: YardPolicy) -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        MiningResourceProfile::new(
            BlockState(9),
            ItemId(23),
            policy.capacity(),
            ItemId(24),
            131,
        )
        .map_err(show)?,
        // Resolve finite binary32 thresholds rather than separately maintained
        // scalars. Full-progress delayed completion remains original policy;
        // the retained delayed-counter discrepancy is not a parity claim.
        cobblestone_timing(true)?
            .with_airborne_timing(cobblestone_timing(false)?)
            .map_err(show)?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 10,
            maximum_staged_slots: 41,
            maximum_staged_entries: MAXIMUM_WORLD_ENTRIES,
        },
        16,
        128,
        2.0,
    )
    .map_err(show)
}
pub fn assemble_resource_yard(
    policy: ironleaf_session_policy::SessionPolicy,
    profile: MotionProfile,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    assemble_resource_yard_with_policy(policy, profile, YardPolicy::Material64)
}
/// Both exact source profiles share fresh construction. Resume never enters it.
pub fn assemble_resource_yard_with_policy(
    policy: ironleaf_session_policy::SessionPolicy,
    profile: MotionProfile,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let bootstrap = stage_resource_yard(host()?, policy, profile, yard_policy, 0)?;
    Ok((exchange()?, bootstrap))
}

pub(super) fn stage_resource_yard(
    host: SliceHost,
    policy: ironleaf_session_policy::SessionPolicy,
    profile: MotionProfile,
    yard_policy: YardPolicy,
    seed: i64,
) -> Result<CandidateBootstrap, String> {
    stage_resource_yard_with_mode(host, policy, profile, yard_policy, seed, true)
}

pub(super) fn stage_resource_yard_with_mode(
    host: SliceHost,
    policy: ironleaf_session_policy::SessionPolicy,
    profile: MotionProfile,
    yard_policy: YardPolicy,
    seed: i64,
    include_starter_kit: bool,
) -> Result<CandidateBootstrap, String> {
    let config = resource_yard_config_for(yard_policy)?.for_full_depth_region(host.editor());
    let mut parts = host.into_motion_session_parts().map_err(show)?;
    // Fresh construction only: retain the original eight starter units when requested
    // while choosing the qualified material capacity before deriving source budgets.
    // Disposable region preview starts empty-handed (`include_starter_kit = false`).
    let mut inventory = Inventory::new(
        PLAYER_CUSTODY_SLOTS,
        PLAYER_CUSTODY_SLOTS,
        config.profile().resource_stack_limit(),
    )
    .map_err(show)?;
    if include_starter_kit {
        for (slot, stack) in parts.actor.inventory.slots().iter().copied().enumerate() {
            inventory.set_slot(slot, stack).map_err(show)?;
        }
        inventory
            .set_slot(
                1,
                Some(Stack::tool(
                    ItemId(24),
                    ToolWear::new(0, 131).map_err(show)?,
                )),
            )
            .map_err(show)?;
    }
    parts.actor.inventory = inventory;
    let ground = GroundItems::new(config.maximum_ground_items(), config.maximum_ground_units())
        .map_err(show)?;
    let ledger = MiningResources::fresh(
        config.profile(),
        ResourceView {
            editor: &parts.editor,
            inventory: &parts.actor.inventory,
            cursor: parts.cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    parts.resources = Some(ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?);
    let host = SliceHost::restore_resource_mode(parts, hand_context(), config, Some((profile, 0)))
        .map_err(show)?
        .with_policy(policy)
        .map_err(show)?;
    CandidateBootstrap::new_resource_motion(
        host,
        yard_mapping(),
        tool(),
        BootstrapSpec {
            player_id: 1,
            seed,
            sea_level: 63,
        },
        limits(),
        &mut budget(),
    )
    .map_err(show)
}
pub(super) fn bootstrap_from_resource_yard_session(
    saved: &ironleaf_host::session_custody::SessionCustody,
    policy: ironleaf_session_policy::SessionPolicy,
    profile: MotionProfile,
    config: ResourceModeConfig,
) -> Result<CandidateBootstrap, String> {
    // Recognizing either known profile does not choose one from saved data:
    // the caller supplies the untouched trusted template's exact configuration.
    if !YardPolicy::ALL
        .into_iter()
        .any(|policy| resource_yard_config_for(policy).is_ok_and(|expected| config == expected))
    {
        return Err("resource yard policy mismatch".into());
    }
    let resources = saved
        .resource_snapshot()
        .ok_or("resource custody missing")?;
    if resources.ledger.profile != config.profile()
        || resources.ledger.tool_budget != 1
        || saved.motion_snapshot().is_none()
    {
        return Err("resource yard custody mismatch".into());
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
    CandidateBootstrap::new_resource_motion(
        host,
        yard_mapping(),
        tool(),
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
