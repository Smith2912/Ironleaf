#![forbid(unsafe_code)]

use std::collections::HashMap;

use ironleaf_integration::world_runtime::{
    RuntimeEvent, RuntimeItemStack, WorldRuntime, WorldRuntimeConfig,
};
use ironleaf_java::multiplayer_packets::{
    CLIENTBOUND_RESPAWN_ID, ClientboundMultiplayer, ContainerClickMode, RespawnInfo,
};
use ironleaf_model::{
    BlockEntityRecord, BlockEntityTypeId, BlockPos, ChunkPos, DimensionId, EntityWorldAccess,
    FluidId, VanillaBlockState, VanillaItemId, WorldAccess, WorldError, blocks, items,
};
use ironleaf_sim::combat_effects::{
    ActiveEffect, AnvilError, AnvilItem, AttackerState, BedUseOutcome, DefenderState, EffectId,
    EnchantmentId, MAX_ANVIL_LEVEL_COST, SHIELD_AXE_DISABLE_TICKS, TargetKind, anvil_combine,
    is_critical_hit, melee_attack, try_use_bed,
};
use ironleaf_sim::ender_dragon::{
    CRYSTAL_BEAM_BREAK_DAMAGE, CRYSTAL_EXPLOSION_POWER, DRAGON_MAX_HEALTH, DragonRespawnStage,
    EndDragonFight, EnderDragonPartKind, destroy_end_crystal,
};
use ironleaf_sim::entities::villager_trades::{VillagerBiomeType, VillagerProfession};
use ironleaf_sim::entities::{
    EntityKindState, EntityManagerError, EntityShardManager, EntityTypeId, GossipKind,
    MAX_NON_PLAYER_ENTITIES_PER_SHARD, entity_from_name,
};
use ironleaf_sim::fluids::{
    CardinalDirection, FlowingFluidSimulator, FluidFamily, FluidRuleConfig, FluidState,
    FluidTickOutcome, FluidTickQueue, LEVEL_EVENT_WATER_EVAPORATING, use_bucket,
};
use ironleaf_sim::mob_behaviors::{
    IRON_GOLEM_SPAWN_COOLDOWN_TICKS, generate_level_trades, record_gossip, try_spawn_iron_golem,
};
use ironleaf_sim::portals::{
    MAX_PORTAL_HEIGHT, MAX_PORTAL_WIDTH, PortalAxis, PortalForcer, PortalShape,
    try_ignite_nether_portal,
};
use ironleaf_sim::redstone::{
    ContainerState, Direction as RedstoneDir, MAX_EXPLOSIONS_PER_TICK, MAX_REDSTONE_TICKS_PER_TICK,
    PISTON_PUSH_LIMIT, PistonStructureResolver, RedstoneEngine, RedstoneEvent,
    TORCH_BURNOUT_RESTART_DELAY,
};
use ironleaf_sim::world_ticks::{
    FallingBlockManager, LEVEL_EVENT_ANVIL_DESTROY, MAX_SCHEDULED_TICKS_PER_TICK,
    ScheduledTickQueue, TickKind, TickRng,
};
use ironleaf_storage::region_checkpoint::{
    MAX_REGION_CHECKPOINT_BYTES, REGION_CHECKPOINT_V3_MAGIC, RegionCheckpointV1,
    RegionCheckpointV2, RegionCheckpointV3, StoredRegionGround, StoredRegionLedger,
    decode_region_checkpoint_v3_or_upgrade, encode_region_checkpoint, encode_region_checkpoint_v2,
    encode_region_checkpoint_v3,
};

fn dbg_err<E: core::fmt::Debug>(err: E) -> String {
    format!("{err:?}")
}

fn opt<T>(val: Option<T>, label: &str) -> Result<T, String> {
    val.ok_or_else(|| format!("missing {label}"))
}

fn state_named(name: &str) -> Result<VanillaBlockState, String> {
    blocks::default_state_by_name(name).ok_or_else(|| format!("missing block {name}"))
}

fn state_prop(
    state: VanillaBlockState,
    prop: &str,
    val: &str,
) -> Result<VanillaBlockState, String> {
    blocks::with_property(state, prop, val)
        .ok_or_else(|| format!("failed to set {prop}={val} on state {}", state.0))
}

fn item_named(name: &str) -> Result<VanillaItemId, String> {
    items::item_from_name(name).ok_or_else(|| format!("missing item {name}"))
}

fn block_name_of(state: VanillaBlockState) -> Option<&'static str> {
    blocks::state_to_block(state)
        .and_then(blocks::block_meta)
        .map(|m| m.name)
}

struct ProbeWorld {
    dim: DimensionId,
    blocks: HashMap<BlockPos, VanillaBlockState>,
    block_entities: HashMap<BlockPos, BlockEntityRecord>,
    tick: u64,
}

impl ProbeWorld {
    fn new(dim: DimensionId) -> Self {
        Self {
            dim,
            blocks: HashMap::new(),
            block_entities: HashMap::new(),
            tick: 0,
        }
    }
}

impl WorldAccess for ProbeWorld {
    fn dimension(&self) -> DimensionId {
        self.dim
    }

    fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
        if !self.geometry().contains_y(pos.y) {
            return Err(WorldError::Unavailable);
        }
        Ok(self
            .blocks
            .get(&pos)
            .copied()
            .unwrap_or(VanillaBlockState::AIR))
    }

    fn set_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError> {
        if !self.geometry().contains_y(pos.y) {
            return Err(WorldError::Unavailable);
        }
        let prev = self.get_block(pos)?;
        if state == VanillaBlockState::AIR {
            self.blocks.remove(&pos);
        } else {
            self.blocks.insert(pos, state);
        }
        Ok(prev)
    }

    fn get_block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord> {
        self.block_entities.get(&pos)
    }

    fn set_block_entity(&mut self, record: BlockEntityRecord) -> Result<(), WorldError> {
        self.block_entities.insert(record.pos, record);
        Ok(())
    }

    fn remove_block_entity(&mut self, pos: BlockPos) -> Option<BlockEntityRecord> {
        self.block_entities.remove(&pos)
    }

    fn world_tick(&self) -> u64 {
        self.tick
    }
}

#[derive(Default)]
struct ProbeEvents {
    items: Vec<([f64; 3], VanillaItemId, u8)>,
    xp: Vec<([f64; 3], u32)>,
    explosions: Vec<([f64; 3], f32, bool, bool)>,
    level_events: Vec<(BlockPos, u32, i32)>,
    sounds: Vec<([f64; 3], u16)>,
}

impl EntityWorldAccess for ProbeEvents {
    fn spawn_item(
        &mut self,
        pos: [f64; 3],
        item: VanillaItemId,
        count: u8,
    ) -> Result<u64, WorldError> {
        self.items.push((pos, item, count));
        Ok(self.items.len() as u64)
    }

    fn spawn_xp_orb(&mut self, pos: [f64; 3], amount: u32) -> Result<u64, WorldError> {
        self.xp.push((pos, amount));
        Ok(self.xp.len() as u64)
    }

    fn spawn_falling_block(
        &mut self,
        _pos: BlockPos,
        _state: VanillaBlockState,
    ) -> Result<u64, WorldError> {
        Ok(1)
    }

    fn trigger_explosion(
        &mut self,
        pos: [f64; 3],
        power: f32,
        fire: bool,
        break_blocks: bool,
    ) -> Result<(), WorldError> {
        self.explosions.push((pos, power, fire, break_blocks));
        Ok(())
    }

    fn emit_block_event(&mut self, _pos: BlockPos, _event_id: u8, _param: u8) {}

    fn emit_sound(&mut self, pos: [f64; 3], sound_id: u16, _volume: f32, _pitch: f32) {
        self.sounds.push((pos, sound_id));
    }

    fn emit_level_event(&mut self, pos: BlockPos, event_id: u32, data: i32) {
        self.level_events.push((pos, event_id, data));
    }
}

fn test_runtime_config(seed: i64) -> WorldRuntimeConfig {
    WorldRuntimeConfig {
        seed,
        overworld_radius: 1,
        secondary_radius: 1,
        max_chunks_per_dimension: 64,
        random_tick_speed: 3,
        difficulty_normal_or_hard: true,
    }
}

#[test]
fn challenger_redstone_piston_and_slime_anchors() -> Result<(), String> {
    let stone = state_named("stone")?;
    let slime = state_named("slime_block")?;
    let honey = state_named("honey_block")?;
    let obsidian = state_named("obsidian")?;
    let piston_base = state_named("piston")?;
    let piston_east = state_prop(piston_base, "facing", "east")?;
    let lever_base = state_named("lever")?;
    let lever_floor = state_prop(lever_base, "face", "floor")?;

    // 1. 12-block push accepted vs 13-block push rejected (PistonStructureResolver + RedstoneEngine).
    let mut world = ProbeWorld::new(DimensionId::Overworld);
    let mut ev = ProbeEvents::default();
    let mut engine = RedstoneEngine::new();
    let p_pos = BlockPos { x: 0, y: 64, z: 0 };
    world.set_block(p_pos, piston_east).map_err(dbg_err)?;
    for dx in 1..=12 {
        world
            .set_block(BlockPos { x: dx, y: 64, z: 0 }, stone)
            .map_err(dbg_err)?;
    }

    let plan_12 = opt(
        PistonStructureResolver::resolve(&world, p_pos, RedstoneDir::East, true),
        "12-block piston plan",
    )?;
    assert_eq!(plan_12.to_push.len(), PISTON_PUSH_LIMIT);

    // Adding a 13th stone rejects resolution.
    world
        .set_block(BlockPos { x: 13, y: 64, z: 0 }, stone)
        .map_err(dbg_err)?;
    assert!(
        PistonStructureResolver::resolve(&world, p_pos, RedstoneDir::East, true).is_none(),
        "13-block line must exceed PISTON_PUSH_LIMIT (12)"
    );

    // Remove 13th stone and trigger actual RedstoneEngine extension for 12 blocks.
    world
        .set_block(BlockPos { x: 13, y: 64, z: 0 }, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    let lever_pos = BlockPos { x: -1, y: 64, z: 0 };
    world.set_block(lever_pos, lever_floor).map_err(dbg_err)?;
    engine
        .on_block_placed(&mut world, &mut ev, p_pos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    engine
        .on_block_placed(&mut world, &mut ev, lever_pos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    engine
        .toggle_lever(&mut world, &mut ev, lever_pos)
        .map_err(dbg_err)?;
    for _ in 0..5 {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(world.get_block(p_pos).map_err(dbg_err)?, "extended"),
        Some("true")
    );
    assert_eq!(
        world
            .get_block(BlockPos { x: 13, y: 64, z: 0 })
            .map_err(dbg_err)?,
        stone
    );

    // 2. Slime + Obsidian anchor cases:
    // Case A: slime adjacent directly to obsidian glides past obsidian (slime doesn't stick to immovable obsidian).
    let mut slime_world = ProbeWorld::new(DimensionId::Overworld);
    let sp_pos = BlockPos { x: 0, y: 64, z: 10 };
    slime_world
        .set_block(sp_pos, piston_east)
        .map_err(dbg_err)?;
    slime_world
        .set_block(BlockPos { x: 1, y: 64, z: 10 }, slime)
        .map_err(dbg_err)?;
    slime_world
        .set_block(BlockPos { x: 1, y: 65, z: 10 }, obsidian)
        .map_err(dbg_err)?;
    let glide_plan = opt(
        PistonStructureResolver::resolve(&slime_world, sp_pos, RedstoneDir::East, true),
        "slime gliding past side obsidian",
    )?;
    assert_eq!(glide_plan.to_push, vec![BlockPos { x: 1, y: 64, z: 10 }]);

    // Case B: slime stuck to side stone, which is blocked in push direction by obsidian anchor -> MUST reject!
    slime_world
        .set_block(BlockPos { x: 1, y: 65, z: 10 }, stone)
        .map_err(dbg_err)?;
    slime_world
        .set_block(BlockPos { x: 2, y: 65, z: 10 }, obsidian)
        .map_err(dbg_err)?;
    assert!(
        PistonStructureResolver::resolve(&slime_world, sp_pos, RedstoneDir::East, true).is_none(),
        "slime carrying side stone into obsidian anchor must reject piston extension"
    );

    // Case C: replacing side stone with honey_block succeeds (honey and slime do not stick to each other),
    // even with obsidian behind the honey block!
    slime_world
        .set_block(BlockPos { x: 1, y: 65, z: 10 }, honey)
        .map_err(dbg_err)?;
    let honey_slime_plan = opt(
        PistonStructureResolver::resolve(&slime_world, sp_pos, RedstoneDir::East, true),
        "slime adjacent to honey plan",
    )?;
    assert_eq!(
        honey_slime_plan.to_push,
        vec![BlockPos { x: 1, y: 64, z: 10 }]
    );

    // Case D: obsidian directly in front of slime in push direction -> rejected.
    slime_world
        .set_block(BlockPos { x: 1, y: 65, z: 10 }, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    slime_world
        .set_block(BlockPos { x: 2, y: 64, z: 10 }, obsidian)
        .map_err(dbg_err)?;
    assert!(
        PistonStructureResolver::resolve(&slime_world, sp_pos, RedstoneDir::East, true).is_none(),
        "obsidian directly in front of slime must reject push"
    );

    Ok(())
}

#[test]
fn challenger_redstone_torch_burnout_repeater_lock_comparator_and_tnt_cap() -> Result<(), String> {
    let stone = state_named("stone")?;
    let wire = state_named("redstone_wire")?;
    let wall_torch_e = state_prop(state_named("redstone_wall_torch")?, "facing", "east")?;
    let repeater_n = state_prop(state_named("repeater")?, "facing", "north")?;
    let repeater_w = state_prop(state_named("repeater")?, "facing", "west")?;
    let comparator_n = state_prop(state_named("comparator")?, "facing", "north")?;
    let lever_floor = state_prop(state_named("lever")?, "face", "floor")?;
    let redstone_block = state_named("redstone_block")?;
    let chest = state_named("chest")?;

    // 1. Redstone torch burnout (8 toggles in 60 ticks) + 160-tick recovery.
    let mut world = ProbeWorld::new(DimensionId::Overworld);
    let mut ev = ProbeEvents::default();
    let mut engine = RedstoneEngine::new();

    // Classic burnout clock: stone at (0,64,0), wall_torch east at (1,64,0), stone above torch at (1,65,0),
    // wire at (0,65,0) connecting back into stone (0,64,0) or directly power block (0,64,0) from torch at (1,64,0)
    // via dust on (1,65,0)? Even simpler: torch at (1,64,0) powers block (1,65,0) strongly, dust at (0,65,0)
    // powers block (0,64,0) weakly->wait dust powers block underneath strongly? Yes! Dust on (0,65,0) powers (0,64,0).
    world
        .set_block(BlockPos { x: 0, y: 64, z: 0 }, stone)
        .map_err(dbg_err)?;
    let torch_pos = BlockPos { x: 1, y: 64, z: 0 };
    world.set_block(torch_pos, wall_torch_e).map_err(dbg_err)?;
    world
        .set_block(BlockPos { x: 1, y: 65, z: 0 }, stone)
        .map_err(dbg_err)?;
    world
        .set_block(BlockPos { x: 0, y: 65, z: 0 }, wire)
        .map_err(dbg_err)?;
    engine
        .on_block_placed(&mut world, &mut ev, torch_pos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    engine
        .on_block_placed(
            &mut world,
            &mut ev,
            BlockPos { x: 0, y: 65, z: 0 },
            VanillaBlockState::AIR,
        )
        .map_err(dbg_err)?;

    let mut burned_out_tick = None;
    for t in 1..=80_u64 {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
        if engine
            .events()
            .iter()
            .any(|e| matches!(e, RedstoneEvent::TorchBurnout { pos } if *pos == torch_pos))
        {
            burned_out_tick = Some(t);
            break;
        }
    }
    let bo_tick = opt(burned_out_tick, "torch burnout event")?;
    assert!(
        ev.level_events
            .iter()
            .any(|&(p, id, _)| p == torch_pos && id == 1502),
        "torch burnout must emit level event 1502"
    );
    assert_eq!(
        blocks::get_property(world.get_block(torch_pos).map_err(dbg_err)?, "lit"),
        Some("false")
    );

    // Break feedback wire so torch would otherwise want to relight, then observe 160-tick recovery.
    world
        .set_block(BlockPos { x: 0, y: 65, z: 0 }, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    engine
        .on_block_removed(&mut world, &mut ev, BlockPos { x: 0, y: 65, z: 0 }, wire)
        .map_err(dbg_err)?;

    for _ in 0..(TORCH_BURNOUT_RESTART_DELAY - 5) {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
    }
    let lit_before_recovery =
        blocks::get_property(world.get_block(torch_pos).map_err(dbg_err)?, "lit");
    assert_eq!(
        lit_before_recovery,
        Some("false"),
        "torch must stay burned out before 160 ticks pass (burned out at {bo_tick})"
    );
    for _ in 0..10 {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(world.get_block(torch_pos).map_err(dbg_err)?, "lit"),
        Some("true"),
        "torch must recover and relight after 160-tick restart delay"
    );

    // 2. Repeater side-lock:
    // MC DiodeBlock `facing` points toward the INPUT (rear); output is `facing.opposite()`.
    // Repeater facing North at (10,64,10) has input=North (10,64,9) and output=South (10,64,11).
    // Lock repeater at (9,64,10) facing West has input=West (8,64,10) and output=East into (10,64,10).
    let rep_pos = BlockPos {
        x: 10,
        y: 64,
        z: 10,
    };
    let rear_lever = BlockPos { x: 10, y: 64, z: 9 };
    let side_rep = BlockPos { x: 9, y: 64, z: 10 };
    let side_lever = BlockPos { x: 8, y: 64, z: 10 };
    for p in [rep_pos, rear_lever, side_rep, side_lever] {
        world
            .set_block(
                BlockPos {
                    x: p.x,
                    y: p.y - 1,
                    z: p.z,
                },
                stone,
            )
            .map_err(dbg_err)?;
    }
    world.set_block(rep_pos, repeater_n).map_err(dbg_err)?;
    world.set_block(rear_lever, lever_floor).map_err(dbg_err)?;
    world.set_block(side_rep, repeater_w).map_err(dbg_err)?;
    world.set_block(side_lever, lever_floor).map_err(dbg_err)?;
    for p in [rep_pos, rear_lever, side_rep, side_lever] {
        engine
            .on_block_placed(&mut world, &mut ev, p, VanillaBlockState::AIR)
            .map_err(dbg_err)?;
    }
    // Power rear -> repeater outputs powered=true.
    engine
        .toggle_lever(&mut world, &mut ev, rear_lever)
        .map_err(dbg_err)?;
    for _ in 0..4 {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(world.get_block(rep_pos).map_err(dbg_err)?, "powered"),
        Some("true")
    );
    // Power side repeater -> locks main repeater (`locked=true`).
    engine
        .toggle_lever(&mut world, &mut ev, side_lever)
        .map_err(dbg_err)?;
    for _ in 0..4 {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
    }
    let locked_st = world.get_block(rep_pos).map_err(dbg_err)?;
    assert_eq!(blocks::get_property(locked_st, "locked"), Some("true"));
    assert_eq!(blocks::get_property(locked_st, "powered"), Some("true"));

    // Turn off rear lever while locked -> repeater MUST keep powered=true!
    engine
        .toggle_lever(&mut world, &mut ev, rear_lever)
        .map_err(dbg_err)?;
    for _ in 0..10 {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
    }
    let still_locked = world.get_block(rep_pos).map_err(dbg_err)?;
    assert_eq!(blocks::get_property(still_locked, "locked"), Some("true"));
    assert_eq!(blocks::get_property(still_locked, "powered"), Some("true"));

    // Unlock side repeater -> main repeater unlocks and turns off.
    engine
        .toggle_lever(&mut world, &mut ev, side_lever)
        .map_err(dbg_err)?;
    for _ in 0..10 {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
    }
    let unlocked = world.get_block(rep_pos).map_err(dbg_err)?;
    assert_eq!(blocks::get_property(unlocked, "locked"), Some("false"));
    assert_eq!(blocks::get_property(unlocked, "powered"), Some("false"));

    // 3. Comparator subtract underflow clamp to 0 (rear < side -> 0) and non-underflow (rear > side -> diff).
    // Facing north: rear input is north (z-1), sides are west (x-1) & east (x+1).
    let cmp_pos = BlockPos {
        x: 20,
        y: 64,
        z: 10,
    };
    let cmp_rear_chest = BlockPos { x: 20, y: 64, z: 9 };
    let cmp_side_lever = BlockPos {
        x: 19,
        y: 64,
        z: 10,
    };
    for p in [cmp_pos, cmp_side_lever] {
        world
            .set_block(
                BlockPos {
                    x: p.x,
                    y: p.y - 1,
                    z: p.z,
                },
                stone,
            )
            .map_err(dbg_err)?;
    }
    world.set_block(cmp_pos, comparator_n).map_err(dbg_err)?;
    world.set_block(cmp_rear_chest, chest).map_err(dbg_err)?;
    let mut rear_inv = ContainerState::with_size(27);
    let diamond = item_named("diamond")?;
    rear_inv.slots[0] = Some((diamond, 1));
    engine.set_container(cmp_rear_chest, rear_inv);
    world
        .set_block(cmp_side_lever, redstone_block)
        .map_err(dbg_err)?;
    engine
        .on_block_placed(&mut world, &mut ev, cmp_side_lever, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    engine
        .on_block_placed(&mut world, &mut ev, cmp_pos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    engine
        .toggle_comparator_mode(&mut world, &mut ev, cmp_pos)
        .map_err(dbg_err)?;
    for _ in 0..5 {
        engine.tick(&mut world, &mut ev).map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(world.get_block(cmp_pos).map_err(dbg_err)?, "mode"),
        Some("subtract")
    );
    assert_eq!(
        engine.get_comparator_signal(cmp_pos),
        0,
        "comparator subtract underflow (rear=1, side=15) must clamp to 0"
    );

    // 4. WorldRuntime TNT explosion per-tick cap (`MAX_EXPLOSIONS_PER_TICK = 16`).
    let mut tnt_cfg = test_runtime_config(456);
    tnt_cfg.random_tick_speed = 0;
    let mut cap_rt = WorldRuntime::new(tnt_cfg).map_err(dbg_err)?;
    let tnt_state = state_named("tnt")?;
    let rb_state = state_named("redstone_block")?;
    for i in 0..20_i32 {
        let p = BlockPos {
            x: i * 4,
            y: 70,
            z: 0,
        };
        cap_rt
            .set_block(DimensionId::Overworld, p, tnt_state)
            .map_err(dbg_err)?;
        cap_rt
            .set_block(
                DimensionId::Overworld,
                BlockPos {
                    x: i * 4,
                    y: 71,
                    z: 0,
                },
                rb_state,
            )
            .map_err(dbg_err)?;
    }
    let _ = cap_rt.drain_events();
    let mut max_explosions_single_tick = 0_usize;
    let mut total_explosions = 0_usize;
    for _ in 0..90 {
        cap_rt.step_tick().map_err(dbg_err)?;
        let step_evs = cap_rt.drain_events();
        let exps = step_evs
            .iter()
            .filter(|e| matches!(e, RuntimeEvent::Explosion { .. }))
            .count();
        max_explosions_single_tick = max_explosions_single_tick.max(exps);
        total_explosions += exps;
    }
    assert_eq!(
        max_explosions_single_tick, 16,
        "explosions in a single tick must cap at MAX_EXPLOSIONS_PER_TICK (16)"
    );
    assert_eq!(
        total_explosions, 20,
        "all 20 spaced TNT blocks must explode across ticks with excess deferred (got {total_explosions})"
    );

    Ok(())
}

#[test]
fn challenger_fluids_nether_bucket_anvil_and_tick_caps() -> Result<(), String> {
    let obsidian = state_named("obsidian")?;
    let cobblestone = state_named("cobblestone")?;
    let stone = state_named("stone")?;
    let torch = state_named("torch")?;
    let anvil = state_named("anvil")?;
    let water_src = FluidState::source(FluidFamily::Water, false).to_block_state();
    let lava_src = FluidState::source(FluidFamily::Lava, false).to_block_state();
    let lava_flow = FluidState::flowing(FluidFamily::Lava, 4, false).to_block_state();
    let water_bucket = item_named("water_bucket")?;
    let empty_bucket = item_named("bucket")?;

    // 1. Fluid interactions:
    // A) Water adjacent to lava source -> obsidian
    let mut w1 = ProbeWorld::new(DimensionId::Overworld);
    let mut ev1 = ProbeEvents::default();
    let mut f_out1 = FluidTickOutcome::default();
    let lava_pos = BlockPos { x: 0, y: 64, z: 0 };
    w1.set_block(lava_pos, lava_src).map_err(dbg_err)?;
    w1.set_block(BlockPos { x: 1, y: 64, z: 0 }, water_src)
        .map_err(dbg_err)?;
    let _ =
        FlowingFluidSimulator::check_fluid_interactions(&mut w1, &mut ev1, lava_pos, &mut f_out1);
    assert_eq!(w1.get_block(lava_pos).map_err(dbg_err)?, obsidian);

    // B) Water adjacent to flowing lava -> cobblestone
    let mut w2 = ProbeWorld::new(DimensionId::Overworld);
    let mut ev2 = ProbeEvents::default();
    let mut f_out2 = FluidTickOutcome::default();
    w2.set_block(lava_pos, lava_flow).map_err(dbg_err)?;
    w2.set_block(BlockPos { x: 1, y: 64, z: 0 }, water_src)
        .map_err(dbg_err)?;
    let _ =
        FlowingFluidSimulator::check_fluid_interactions(&mut w2, &mut ev2, lava_pos, &mut f_out2);
    assert_eq!(w2.get_block(lava_pos).map_err(dbg_err)?, cobblestone);

    // C) Lava source flowing down onto water source -> stone at water position
    let mut w3 = ProbeWorld::new(DimensionId::Overworld);
    let mut ev3 = ProbeEvents::default();
    let mut fq3 = FluidTickQueue::new();
    let top = BlockPos { x: 0, y: 65, z: 0 };
    let bot = BlockPos { x: 0, y: 64, z: 0 };
    w3.set_block(top, lava_src).map_err(dbg_err)?;
    w3.set_block(bot, water_src).map_err(dbg_err)?;
    fq3.schedule(top, FluidId::LAVA, 0, 0, 0);
    let _ = FlowingFluidSimulator::step_fluid_ticks(
        &mut w3,
        &mut ev3,
        &mut fq3,
        0,
        FluidRuleConfig::default(),
    );
    assert_eq!(w3.get_block(bot).map_err(dbg_err)?, stone);

    // 2. Nether water bucket evaporation (`use_bucket` + `WorldRuntime::interact_block`).
    let mut nw = ProbeWorld::new(DimensionId::Nether);
    let mut nev = ProbeEvents::default();
    let mut nfq = FluidTickQueue::new();
    let floor = BlockPos { x: 0, y: 64, z: 0 };
    nw.set_block(floor, state_named("netherrack")?)
        .map_err(dbg_err)?;
    let bo = use_bucket(
        &mut nw,
        &mut nev,
        &mut nfq,
        water_bucket,
        floor,
        CardinalDirection::Up,
        false,
        1,
    )
    .map_err(dbg_err)?;
    assert!(bo.success);
    assert!(bo.evaporated);
    assert_eq!(bo.result_item, empty_bucket);
    assert_eq!(
        nw.get_block(BlockPos { x: 0, y: 65, z: 0 })
            .map_err(dbg_err)?,
        VanillaBlockState::AIR
    );
    assert!(
        nev.level_events
            .iter()
            .any(|&(_, id, _)| id == LEVEL_EVENT_WATER_EVAPORATING)
    );

    let mut rt = WorldRuntime::new(test_runtime_config(789)).map_err(dbg_err)?;
    let uuid = [0x11_u8; 16];
    let _ = rt.admit_or_get_player(uuid, "NetherBucketer".to_owned());
    rt.travel_player_dimension(uuid, DimensionId::Nether, [0.5, 65.0, 0.5])
        .map_err(dbg_err)?;
    rt.set_block(
        DimensionId::Nether,
        BlockPos { x: 2, y: 64, z: 2 },
        state_named("netherrack")?,
    )
    .map_err(dbg_err)?;
    rt.set_block(
        DimensionId::Nether,
        BlockPos { x: 2, y: 65, z: 2 },
        VanillaBlockState::AIR,
    )
    .map_err(dbg_err)?;
    let floor = BlockPos { x: 2, y: 64, z: 2 };
    // A caller-supplied item hint is not ownership of a bucket.
    assert!(
        !rt.interact_block(uuid, floor, Some(water_bucket))
            .map_err(dbg_err)?
    );
    let player = rt.players.get_mut(&uuid).ok_or("missing player")?;
    player.slots[0] = Some(RuntimeItemStack::new(water_bucket, 1));
    let interacted = rt
        .interact_block(uuid, floor, Some(water_bucket))
        .map_err(dbg_err)?;
    assert!(interacted);
    assert_eq!(
        rt.players[&uuid].slots[0],
        Some(RuntimeItemStack::new(empty_bucket, 1))
    );
    assert_eq!(
        rt.get_block(DimensionId::Nether, BlockPos { x: 2, y: 65, z: 2 })
            .map_err(dbg_err)?,
        VanillaBlockState::AIR,
        "water bucket used in Nether via WorldRuntime must evaporate"
    );

    // 3. Anvil falling onto torch: drops anvil item & does not overwrite solid floor with anvil block.
    let mut fw = ProbeWorld::new(DimensionId::Overworld);
    let mut fev = ProbeEvents::default();
    let mut fbm = FallingBlockManager::new();
    fw.set_block(BlockPos { x: 0, y: 63, z: 0 }, stone)
        .map_err(dbg_err)?;
    fw.set_block(BlockPos { x: 0, y: 64, z: 0 }, torch)
        .map_err(dbg_err)?;
    let anvil_spawn_pos = BlockPos { x: 0, y: 66, z: 0 };
    fw.set_block(anvil_spawn_pos, anvil).map_err(dbg_err)?;
    let spawned = fbm
        .spawn_if_unsupported(&mut fw, anvil_spawn_pos)
        .map_err(dbg_err)?;
    assert!(spawned.is_some());
    let mut rng = TickRng::new(42);
    for _ in 0..30 {
        let _ = fbm.tick_all(&mut fw, &mut fev, &mut rng);
        if fbm.is_empty() {
            break;
        }
    }
    assert!(fbm.is_empty());
    let anvil_item = item_named("anvil")?;
    assert!(
        fev.items
            .iter()
            .any(|&(_, it, cnt)| it == anvil_item && cnt == 1),
        "anvil landing on non-supporting torch must drop anvil item"
    );
    assert!(
        fev.level_events
            .iter()
            .any(|&(pos, id, _)| pos == BlockPos { x: 0, y: 64, z: 0 }
                && id == LEVEL_EVENT_ANVIL_DESTROY),
        "anvil breaking on torch must emit LEVEL_EVENT_ANVIL_DESTROY (1029) at y=64"
    );
    assert_eq!(
        fw.get_block(BlockPos { x: 0, y: 64, z: 0 })
            .map_err(dbg_err)?,
        torch
    );

    // 4. `65_536` scheduled tick caps (`ScheduledTickQueue`, `FluidTickQueue`, `RedstoneEngine`).
    let mut stq = ScheduledTickQueue::new();
    for i in 0..(MAX_SCHEDULED_TICKS_PER_TICK + 10) {
        let p = BlockPos {
            x: (i % 1024) as i32,
            y: 64,
            z: (i / 1024) as i32,
        };
        let accepted = stq.schedule(p, TickKind::Block, 0, 1, 0);
        if i < MAX_SCHEDULED_TICKS_PER_TICK {
            assert!(accepted);
        } else {
            assert!(!accepted, "ScheduledTickQueue must cap at 65_536");
        }
    }
    let drained = stq.drain_due_ticks(1, MAX_SCHEDULED_TICKS_PER_TICK + 100);
    assert_eq!(drained.len(), MAX_SCHEDULED_TICKS_PER_TICK);

    let mut ftq = FluidTickQueue::new();
    for i in 0..(MAX_SCHEDULED_TICKS_PER_TICK + 10) {
        let p = BlockPos {
            x: (i % 1024) as i32,
            y: 64,
            z: (i / 1024) as i32,
        };
        let accepted = ftq.schedule(p, FluidId::WATER, 0, 1, 0);
        if i < MAX_SCHEDULED_TICKS_PER_TICK {
            assert!(accepted);
        } else {
            assert!(!accepted, "FluidTickQueue must cap at 65_536");
        }
    }
    let f_drained = ftq.drain_due(1, MAX_SCHEDULED_TICKS_PER_TICK + 100);
    assert_eq!(f_drained.len(), MAX_SCHEDULED_TICKS_PER_TICK);

    // `RedstoneEngine` schedules ticks up to >65_536 across placement batches (repeater delay = 2 ticks),
    // then truncates execution at 65_536 per tick when all become due on tick 2.
    // `RedstoneEngine` schedules ticks up to >65_536 across placement batches (repeater delay = 2 ticks),
    // then truncates execution at 65_536 per tick when all become due on tick 1.
    let mut rw = ProbeWorld::new(DimensionId::Overworld);
    let mut rev = ProbeEvents::default();
    let mut reng = RedstoneEngine::new();
    let rep_n = state_prop(state_named("repeater")?, "facing", "north")?;
    let rb = state_named("redstone_block")?;
    for i in 0..(MAX_REDSTONE_TICKS_PER_TICK + 5) {
        let x = (i % 256) as i32;
        let y = 64 + ((i / 256) % 200) as i32;
        let z = ((i / (256 * 200)) as i32) * 2 + 1;
        let rp = BlockPos { x, y, z };
        rw.set_block(BlockPos { x, y, z: z - 1 }, rb)
            .map_err(dbg_err)?;
        rw.set_block(rp, rep_n).map_err(dbg_err)?;
        reng.on_block_placed(&mut rw, &mut rev, rp, VanillaBlockState::AIR)
            .map_err(dbg_err)?;
    }
    let stats1 = reng.tick(&mut rw, &mut rev).map_err(dbg_err)?;
    assert_eq!(stats1.scheduled_ticks_run, MAX_REDSTONE_TICKS_PER_TICK);
    assert!(stats1.ticks_truncated);
    let stats2 = reng.tick(&mut rw, &mut rev).map_err(dbg_err)?;
    assert_eq!(stats2.scheduled_ticks_run, 5);
    assert!(!stats2.ticks_truncated);

    Ok(())
}

#[test]
fn challenger_combat_anvil_beds_and_runtime_contracts() -> Result<(), String> {
    let diamond_sword = item_named("diamond_sword")?;
    let diamond_axe = item_named("diamond_axe")?;
    let red_bed = state_named("red_bed")?;

    // 1. Nether & End bed explosions (`try_use_bed` + `WorldRuntime::interact_block`).
    for dim in [DimensionId::Nether, DimensionId::End] {
        let outcome = try_use_bed(
            dim,
            15_000,
            false,
            BlockPos { x: 0, y: 65, z: 0 },
            false,
            false,
        );
        assert_eq!(
            outcome,
            BedUseOutcome::Explode {
                pos: BlockPos { x: 0, y: 65, z: 0 },
                power: 5.0,
                fire: true,
            }
        );
    }
    // Overworld daytime does NOT explode; returns NotNightOrThunder.
    assert_eq!(
        try_use_bed(
            DimensionId::Overworld,
            1_000,
            false,
            BlockPos { x: 0, y: 65, z: 0 },
            false,
            false,
        ),
        BedUseOutcome::NotNightOrThunder {
            respawn_set: BlockPos { x: 0, y: 65, z: 0 },
        }
    );

    let mut rt = WorldRuntime::new(test_runtime_config(321)).map_err(dbg_err)?;
    let uuid = [0x22_u8; 16];
    let _ = rt.admit_or_get_player(uuid, "BedTester".to_owned());
    let bed_foot = state_prop(state_prop(red_bed, "facing", "north")?, "part", "foot")?;
    let bed_head = state_prop(state_prop(red_bed, "facing", "north")?, "part", "head")?;
    for dim in [DimensionId::Nether, DimensionId::End] {
        rt.travel_player_dimension(uuid, dim, [4.5, 70.0, 4.5])
            .map_err(dbg_err)?;
        let bp = BlockPos { x: 4, y: 70, z: 4 };
        let bp_head = BlockPos { x: 4, y: 70, z: 3 };
        let chunk = ChunkPos { x: 0, z: 0 };
        rt.ensure_chunk(dim, chunk).map_err(dbg_err)?;
        rt.set_block(dim, bp, VanillaBlockState::AIR)
            .map_err(dbg_err)?;
        rt.set_block(dim, bp_head, VanillaBlockState::AIR)
            .map_err(dbg_err)?;
        rt.set_block(dim, bp, bed_foot).map_err(dbg_err)?;
        assert_eq!(
            rt.get_block(dim, bp_head).map_err(dbg_err)?,
            bed_head,
            "set_block bed_foot in {dim:?} must atomically place partner bed head"
        );
        let _ = rt.drain_events();
        let used = rt.interact_block(uuid, bp, None).map_err(dbg_err)?;
        assert!(used);
        let after_bed = block_name_of(rt.get_block(dim, bp).map_err(dbg_err)?);
        assert!(
            matches!(after_bed, Some("air") | Some("fire")),
            "exploded bed cell in {dim:?} must be air or fire, got {after_bed:?}"
        );
        let evs = rt.drain_events();
        assert!(
            evs.iter().any(|e| matches!(
                e,
                RuntimeEvent::Explosion { dimension, power, .. }
                    if *dimension == dim && (*power - 5.0).abs() < 1e-4
            )),
            "bed interaction in {dim:?} must trigger 5.0-power explosion"
        );
    }

    // 2. Anvil `prior_work_cost >= 40` "Too Expensive" rejection + rename-only cap at 39.
    let expensive_sword = AnvilItem {
        item: diamond_sword,
        count: 1,
        damage: 100,
        enchantments: Vec::new(),
        repair_cost: 39,
        custom_name: None,
    };
    let book = AnvilItem {
        item: item_named("enchanted_book")?,
        count: 1,
        damage: 0,
        enchantments: vec![(EnchantmentId::SHARPNESS, 1)],
        repair_cost: 0,
        custom_name: None,
    };
    let err = anvil_combine(&expensive_sword, Some(&book), None, false);
    assert_eq!(
        err,
        Err(AnvilError::TooExpensive {
            cost: MAX_ANVIL_LEVEL_COST
        })
    );
    assert!(
        rt.combine_anvil(&expensive_sword, Some(&book), None, false)
            .is_err()
    );

    // Creative bypasses TooExpensive:
    let creative_ok = anvil_combine(&expensive_sword, Some(&book), None, true).map_err(dbg_err)?;
    assert_eq!(creative_ok.level_cost, MAX_ANVIL_LEVEL_COST);

    // Pure rename with prior cost >= 40 clamps cost to 39 (vanilla anvil rename exemption):
    let renamed =
        anvil_combine(&expensive_sword, None, Some("Excalibur"), false).map_err(dbg_err)?;
    assert_eq!(renamed.level_cost, MAX_ANVIL_LEVEL_COST - 1);
    assert_eq!(renamed.result.custom_name.as_deref(), Some("Excalibur"));

    // 3. Shield disabled 100 ticks by axe (`SHIELD_AXE_DISABLE_TICKS = 100`), NOT disabled by sword.
    let attacker = AttackerState {
        on_ground: true,
        fall_distance: 0.0,
        look_dir: [0.0, 0.0, 1.0],
        pos: [0.0, 64.0, 0.0],
        ..AttackerState::default()
    };
    let defender_blocking = DefenderState {
        kind: TargetKind::Normal,
        shield_blocking: true,
        shield_disable_ticks: 0,
        look_dir: [0.0, 0.0, -1.0],
        pos: [0.0, 64.0, 2.0],
        ..DefenderState::default()
    };
    let axe_block = melee_attack(
        &attacker,
        &defender_blocking,
        &[],
        Some(diamond_axe),
        &[],
        25,
    );
    assert!(axe_block.blocked_by_shield);
    assert_eq!(axe_block.shield_disabled_ticks, SHIELD_AXE_DISABLE_TICKS);
    assert_eq!(axe_block.shield_disabled_ticks, 100);

    let sword_block = melee_attack(
        &attacker,
        &defender_blocking,
        &[],
        Some(diamond_sword),
        &[],
        25,
    );
    assert!(sword_block.blocked_by_shield);
    assert_eq!(sword_block.shield_disabled_ticks, 0);

    // 4. Critical hit conditions: `on_ground == true` does NOT crit even with `fall_distance > 0`.
    let mut crit_candidate = AttackerState {
        on_ground: true,
        fall_distance: 1.5,
        is_climbing: false,
        in_water: false,
        is_sprinting: false,
        has_vehicle: false,
        ..AttackerState::default()
    };
    assert!(
        !is_critical_hit(&crit_candidate, 1.0),
        "on_ground == true must NOT crit"
    );

    crit_candidate.on_ground = false;
    assert!(
        is_critical_hit(&crit_candidate, 1.0),
        "airborne falling non-sprinting full-charge attack must crit"
    );
    assert!(
        !is_critical_hit(&crit_candidate, 0.9),
        "scale <= 0.9 must NOT crit"
    );

    let mut sprint_air = crit_candidate.clone();
    sprint_air.is_sprinting = true;
    assert!(
        !is_critical_hit(&sprint_air, 1.0),
        "sprinting must NOT crit"
    );

    let mut water_air = crit_candidate.clone();
    water_air.in_water = true;
    assert!(!is_critical_hit(&water_air, 1.0), "in_water must NOT crit");

    let mut climb_air = crit_candidate.clone();
    climb_air.is_climbing = true;
    assert!(
        !is_critical_hit(&climb_air, 1.0),
        "is_climbing must NOT crit"
    );

    let mut vehicle_air = crit_candidate.clone();
    vehicle_air.has_vehicle = true;
    assert!(
        !is_critical_hit(&vehicle_air, 1.0),
        "has_vehicle must NOT crit"
    );

    let mut blind_air = crit_candidate.clone();
    blind_air
        .effects
        .apply(ActiveEffect::new(EffectId::BLINDNESS, 100, 0));
    assert!(!is_critical_hit(&blind_air, 1.0), "blindness must NOT crit");

    let defender_unblocked = DefenderState {
        kind: TargetKind::Normal,
        ..DefenderState::default()
    };
    let crit_outcome = melee_attack(
        &crit_candidate,
        &defender_unblocked,
        &[],
        Some(diamond_sword),
        &[],
        20,
    );
    let non_crit_outcome = melee_attack(
        &attacker,
        &defender_unblocked,
        &[],
        Some(diamond_sword),
        &[],
        20,
    );
    assert!(crit_outcome.critical);
    assert!(!non_crit_outcome.critical);
    assert!((crit_outcome.final_damage - non_crit_outcome.final_damage * 1.5).abs() < 1e-4);

    Ok(())
}

#[test]
fn challenger_entities_gossip_portals_dragon_and_ilrg_v3_fail_closed() -> Result<(), String> {
    // 1. `512` non-player entity cap per shard (players exempt).
    let mut shard = EntityShardManager::new();
    let mut zombie_ids = Vec::with_capacity(MAX_NON_PLAYER_ENTITIES_PER_SHARD);
    for i in 0..MAX_NON_PLAYER_ENTITIES_PER_SHARD {
        let id = shard
            .spawn_entity(
                EntityTypeId::ZOMBIE,
                DimensionId::Overworld,
                [f64::from((i % 32) as i32), 64.0, f64::from((i / 32) as i32)],
            )
            .map_err(dbg_err)?;
        zombie_ids.push(id);
    }
    assert_eq!(shard.non_player_count(), MAX_NON_PLAYER_ENTITIES_PER_SHARD);
    let cap_err = shard.spawn_entity(
        EntityTypeId::ZOMBIE,
        DimensionId::Overworld,
        [0.0, 64.0, 0.0],
    );
    assert_eq!(cap_err, Err(EntityManagerError::ShardEntityCap));
    // Player entity is exempt from the 512 non-player shard cap:
    let _player_id = shard
        .spawn_entity(
            EntityTypeId::PLAYER,
            DimensionId::Overworld,
            [0.0, 64.0, 0.0],
        )
        .map_err(dbg_err)?;
    // Removing one zombie restores capacity for one more:
    assert!(shard.remove_entity(zombie_ids[0]).is_some());
    assert!(
        shard
            .spawn_entity(
                EntityTypeId::ZOMBIE,
                DimensionId::Overworld,
                [0.0, 64.0, 0.0]
            )
            .is_ok()
    );

    // 2. Villager gossip & Iron Golem spawning.
    let mut v_shard = EntityShardManager::new();
    let player_uuid = [0x77_u8; 16];
    let mut v_ids = Vec::new();
    for i in 0..3_i32 {
        let vid = v_shard
            .spawn_entity(
                EntityTypeId::VILLAGER,
                DimensionId::Overworld,
                [f64::from(i) * 2.0, 64.0, 0.0],
            )
            .map_err(dbg_err)?;
        if let Some(ent) = v_shard.get_mut(vid)
            && let EntityKindState::Mob(ref mut brain) = ent.kind
            && let Some(ref mut v) = brain.villager
        {
            v.bed_pos = Some(BlockPos { x: i, y: 64, z: 2 });
            record_gossip(v, player_uuid, GossipKind::MajorPositive, 20);
            record_gossip(v, player_uuid, GossipKind::Trading, 10);
            assert!(v.player_reputation(player_uuid) > 0);
        }
        v_ids.push(vid);
    }
    let golem_id = opt(
        try_spawn_iron_golem(&mut v_shard, v_ids[0], 1000).map_err(dbg_err)?,
        "iron golem spawn with 3 claimed villagers",
    )?;
    assert_eq!(
        v_shard.get(golem_id).map(|e| e.type_id),
        Some(EntityTypeId::IRON_GOLEM)
    );
    // Second spawn blocked while Iron Golem is within 16 blocks:
    assert_eq!(
        try_spawn_iron_golem(&mut v_shard, v_ids[0], 2000).map_err(dbg_err)?,
        None
    );

    // 3. Nether portal `23x23` frame (`21x21` interior) accepted vs `24x24` (`22x22` interior) rejected.
    let obsidian = state_named("obsidian")?;
    let mut p_world = ProbeWorld::new(DimensionId::Overworld);
    let mut p_ev = ProbeEvents::default();
    let build_frame =
        |w: &mut ProbeWorld, x0: i32, y0: i32, iw: i32, ih: i32| -> Result<(), String> {
            for dx in 0..iw {
                w.set_block(
                    BlockPos {
                        x: x0 + dx,
                        y: y0 - 1,
                        z: 0,
                    },
                    obsidian,
                )
                .map_err(dbg_err)?;
                w.set_block(
                    BlockPos {
                        x: x0 + dx,
                        y: y0 + ih,
                        z: 0,
                    },
                    obsidian,
                )
                .map_err(dbg_err)?;
            }
            for dy in 0..ih {
                w.set_block(
                    BlockPos {
                        x: x0 - 1,
                        y: y0 + dy,
                        z: 0,
                    },
                    obsidian,
                )
                .map_err(dbg_err)?;
                w.set_block(
                    BlockPos {
                        x: x0 + iw,
                        y: y0 + dy,
                        z: 0,
                    },
                    obsidian,
                )
                .map_err(dbg_err)?;
            }
            Ok(())
        };
    build_frame(&mut p_world, 0, 64, MAX_PORTAL_WIDTH, MAX_PORTAL_HEIGHT)?;
    let flint = item_named("flint_and_steel")?;
    let ignited_23 = opt(
        try_ignite_nether_portal(
            &mut p_world,
            &mut p_ev,
            BlockPos { x: 0, y: 64, z: 0 },
            Some(flint),
        )
        .map_err(dbg_err)?,
        "23x23 (21x21 interior) nether portal ignition",
    )?;
    assert_eq!(ignited_23.axis, PortalAxis::X);
    assert_eq!(ignited_23.width, 21);
    assert_eq!(ignited_23.height, 21);

    // 24x24 frame (22x22 interior) must be rejected:
    let mut p_world_24 = ProbeWorld::new(DimensionId::Overworld);
    let mut p_ev_24 = ProbeEvents::default();
    build_frame(
        &mut p_world_24,
        0,
        64,
        MAX_PORTAL_WIDTH + 1,
        MAX_PORTAL_HEIGHT,
    )?;
    assert!(
        PortalShape::find_empty_portal_shape(
            &p_world_24,
            BlockPos { x: 0, y: 64, z: 0 },
            PortalAxis::X,
        )
        .is_none(),
        "22-wide interior (24-wide frame) must be rejected"
    );
    assert!(
        try_ignite_nether_portal(
            &mut p_world_24,
            &mut p_ev_24,
            BlockPos { x: 0, y: 64, z: 0 },
            Some(flint),
        )
        .map_err(dbg_err)?
        .is_none()
    );

    let mut p_world_tall = ProbeWorld::new(DimensionId::Overworld);
    build_frame(&mut p_world_tall, 0, 64, 2, MAX_PORTAL_HEIGHT + 1)?;
    assert!(
        PortalShape::find_empty_portal_shape(
            &p_world_tall,
            BlockPos { x: 0, y: 64, z: 0 },
            PortalAxis::X,
        )
        .is_none(),
        "22-tall interior (24-tall frame) must be rejected"
    );

    // 4. EndDragonFight: crystal explosion (6.0 power) + beam break damage (10.0) + 4-crystal respawn ritual.
    let mut end_world = ProbeWorld::new(DimensionId::End);
    let mut end_shard = EntityShardManager::new();
    let mut d_ev = ProbeEvents::default();
    let mut fight = EndDragonFight::new(909);
    fight
        .initialize_arena(&mut end_world, &mut end_shard)
        .map_err(dbg_err)?;
    let dragon_id = fight.spawn_dragon(&mut end_shard).map_err(dbg_err)?;
    let beam_crystal = end_shard
        .entities()
        .iter()
        .find(|e| e.type_id == EntityTypeId::END_CRYSTAL)
        .map(|e| e.id)
        .ok_or_else(|| "missing initialized end crystal".to_owned())?;
    if let Some(ref mut dragon) = fight.dragon {
        dragon.nearest_crystal_id = Some(beam_crystal);
    }
    let hp_before = end_shard.get(dragon_id).map(|d| d.health);
    let mut d_opt = fight.dragon.take();
    assert!(
        destroy_end_crystal(&mut end_shard, beam_crystal, d_opt.as_mut(), &mut d_ev)
            .map_err(dbg_err)?
    );
    fight.dragon = d_opt;
    let hp_after = end_shard.get(dragon_id).map(|d| d.health);
    assert_eq!(hp_before, Some(DRAGON_MAX_HEALTH));
    assert_eq!(
        hp_after,
        Some(DRAGON_MAX_HEALTH - CRYSTAL_BEAM_BREAK_DAMAGE)
    );
    assert!(
        d_ev.explosions
            .iter()
            .any(|&(_, power, _, _)| (power - CRYSTAL_EXPLOSION_POWER).abs() < 1e-4),
        "destroying end crystal must trigger 6.0-power explosion"
    );

    // Kill dragon, then test 3-crystal failure vs 4-crystal 400-tick respawn ritual.
    let _ = fight.damage_dragon_part(
        &mut end_shard,
        EnderDragonPartKind::Head,
        5_000.0,
        false,
        &mut d_ev,
    );
    for _ in 0..205 {
        fight
            .tick(&mut end_world, &mut end_shard, &mut d_ev)
            .map_err(dbg_err)?;
    }
    assert!(fight.dragon_killed);

    let podium = fight.exit_portal_location;
    let respawn_positions = [
        [
            f64::from(podium.x) + 3.5,
            f64::from(podium.y) + 1.0,
            f64::from(podium.z) + 0.5,
        ],
        [
            f64::from(podium.x) - 2.5,
            f64::from(podium.y) + 1.0,
            f64::from(podium.z) + 0.5,
        ],
        [
            f64::from(podium.x) + 0.5,
            f64::from(podium.y) + 1.0,
            f64::from(podium.z) + 3.5,
        ],
        [
            f64::from(podium.x) + 0.5,
            f64::from(podium.y) + 1.0,
            f64::from(podium.z) - 2.5,
        ],
    ];
    for &pos in &respawn_positions[..3] {
        end_shard
            .spawn_entity(EntityTypeId::END_CRYSTAL, DimensionId::End, pos)
            .map_err(dbg_err)?;
    }
    assert!(
        !fight
            .try_respawn_dragon(&mut end_world, &end_shard)
            .map_err(dbg_err)?,
        "3 crystals must NOT start dragon respawn ritual"
    );
    end_shard
        .spawn_entity(
            EntityTypeId::END_CRYSTAL,
            DimensionId::End,
            respawn_positions[3],
        )
        .map_err(dbg_err)?;
    assert!(
        fight
            .try_respawn_dragon(&mut end_world, &end_shard)
            .map_err(dbg_err)?
    );
    assert_eq!(
        fight.respawn.as_ref().map(|r| r.stage),
        Some(DragonRespawnStage::Start)
    );
    // Vanilla respawn stages: Start (1t) + Preparing (101t) + SummoningPillars (401t) + SummoningDragon (101t) = 604t.
    for _ in 0..604 {
        fight
            .tick(&mut end_world, &mut end_shard, &mut d_ev)
            .map_err(dbg_err)?;
    }
    assert!(fight.respawn.is_none());
    let respawned_eid = fight
        .dragon
        .as_ref()
        .map(|d| d.entity_id)
        .ok_or_else(|| "missing respawned dragon".to_owned())?;
    assert_eq!(
        end_shard.get(respawned_eid).map(|d| d.health),
        Some(DRAGON_MAX_HEALTH)
    );

    // 5. `ILRG v3` adversarial / malformed fail-closed checks on decode_region_checkpoint_v3_or_upgrade
    // AND WorldRuntime::upgrade_and_restore (must NEVER panic).
    let cfg = test_runtime_config(999);
    let rt = WorldRuntime::new(cfg.clone()).map_err(dbg_err)?;
    let cp3 = rt.to_checkpoint_v3(12).map_err(dbg_err)?;
    let valid_v3 = encode_region_checkpoint_v3(&cp3).map_err(dbg_err)?;
    assert!(valid_v3.starts_with(REGION_CHECKPOINT_V3_MAGIC));
    assert!(WorldRuntime::upgrade_and_restore(cfg.clone(), &valid_v3).is_ok());

    // Helper for adversarial byte rejection across both entrypoints:
    let assert_fail_closed = |label: &str, bytes: &[u8]| -> Result<(), String> {
        let dec = decode_region_checkpoint_v3_or_upgrade(bytes, |x| x.0, |x| x);
        if dec.is_ok() {
            return Err(format!("expected decode refusal for {label}, got Ok"));
        }
        let res = WorldRuntime::upgrade_and_restore(cfg.clone(), bytes);
        if res.is_ok() {
            return Err(format!(
                "expected WorldRuntime::upgrade_and_restore refusal for {label}, got Ok"
            ));
        }
        Ok(())
    };

    assert_fail_closed("empty buffer", &[])?;
    assert_fail_closed("4-byte partial magic", b"ILRG")?;
    assert_fail_closed(
        "unknown version magic ILRG\\x04",
        b"ILRG\x04\x00\x00\x00\x00",
    )?;

    // Corrupted payload CRC32 (flip last bit and payload middle byte)
    let mut bad_crc_end = valid_v3.clone();
    if let Some(last) = bad_crc_end.last_mut() {
        *last ^= 0x01;
    }
    assert_fail_closed("corrupted trailer/payload last byte CRC", &bad_crc_end)?;

    let mut bad_mid = valid_v3.clone();
    let mid = bad_mid.len() / 2;
    bad_mid[mid] ^= 0x80;
    assert_fail_closed("corrupted mid-payload byte", &bad_mid)?;

    // Truncated payload at multiple boundaries
    for cut in [
        1_usize,
        4,
        8,
        valid_v3.len() / 2,
        valid_v3.len().saturating_sub(13),
    ] {
        let end = valid_v3.len().saturating_sub(cut);
        assert_fail_closed(&format!("truncated -{cut} bytes"), &valid_v3[..end])?;
    }

    // Trailing garbage byte
    let mut trailing = valid_v3.clone();
    trailing.push(0xAA);
    assert_fail_closed("trailing garbage byte", &trailing)?;

    // Oversized length / buffer > MAX_REGION_CHECKPOINT_BYTES (8 MiB + 1)
    let mut oversized_buf = vec![0_u8; MAX_REGION_CHECKPOINT_BYTES + 1];
    oversized_buf[..5].copy_from_slice(REGION_CHECKPOINT_V3_MAGIC);
    assert_fail_closed(
        "buffer exceeding MAX_REGION_CHECKPOINT_BYTES",
        &oversized_buf,
    )?;

    // Oversized header payload length (`u32::MAX` at v3 header bytes 5..9 or 9..13)
    let mut fake_huge_len = Vec::from(&valid_v3[..valid_v3.len().min(64)]);
    if fake_huge_len.len() >= 13 {
        fake_huge_len[5..9].copy_from_slice(&u32::MAX.to_le_bytes());
        fake_huge_len[9..13].copy_from_slice(&u32::MAX.to_le_bytes());
    }
    assert_fail_closed("oversized v3 header length u32::MAX", &fake_huge_len)?;

    // Corrupted ILRG v1 and v2 checkpoints must also fail closed cleanly without panicking:
    let ledger = StoredRegionLedger {
        material_state: 1,
        resource_item: 1,
        resource_stack_limit: 64,
        tool_item: 0,
        tool_durability: 0,
        revision: 1,
        material_budget: 64,
        destroyed_material: 0,
        tool_budget: 0,
        spent_wear: 0,
        broken_tools: 0,
        issued_wear: 0,
        broken_wear: 0,
    };
    let ground = StoredRegionGround {
        revision: 1,
        tick: 0,
        next_id: 1,
        entries: Vec::new(),
    };
    let v1 = RegionCheckpointV1 {
        generation: 1,
        seed: 7,
        center: ChunkPos { x: 0, z: 0 },
        world_revision: 1,
        player_uuid: [0x55_u8; 16],
        actor_position: BlockPos { x: 0, y: 65, z: 0 },
        rotation: [0.0, 0.0],
        motion: None,
        selected_slot: 0,
        inventory_max_count: 64,
        slots: [None; 41],
        cursor: None,
        ledger,
        ground,
        block_deltas: Vec::new(),
    };
    let mut bad_v1 = encode_region_checkpoint(&v1).map_err(dbg_err)?;
    if let Some(b) = bad_v1.last_mut() {
        *b ^= 0xFF;
    }
    assert_fail_closed("corrupted ILRG v1 CRC", &bad_v1)?;

    let v2 = RegionCheckpointV2::from_v1(&v1);
    let mut bad_v2 = encode_region_checkpoint_v2(&v2).map_err(dbg_err)?;
    if let Some(b) = bad_v2.last_mut() {
        *b ^= 0xFF;
    }
    assert_fail_closed("corrupted ILRG v2 CRC", &bad_v2)?;

    // Verify minimal V2 -> V3 upgrade roundtrips cleanly too:
    let upg_v3 = RegionCheckpointV3::from_v2(&v2, |b| b.0, |i| i);
    let enc_def = encode_region_checkpoint_v3(&upg_v3).map_err(dbg_err)?;
    let _ = WorldRuntime::upgrade_and_restore(cfg, &enc_def).map_err(dbg_err)?;

    Ok(())
}

#[test]
fn challenger_repaired_probes_1_to_4() -> Result<(), String> {
    let stone = state_named("stone")?;
    let torch = state_named("torch")?;
    let anvil = state_named("anvil")?;
    let tnt = state_named("tnt")?;
    let rb = state_named("redstone_block")?;
    let water_src = FluidState::source(FluidFamily::Water, false).to_block_state();
    let water_bucket = item_named("water_bucket")?;
    let empty_bucket = item_named("bucket")?;
    let diamond_sword = item_named("diamond_sword")?;

    // [PROBE 1a] WorldRuntime::attack_entity: flat ground sprinting does NOT deal 1.5x crit;
    // only falling airborne non-sprinting full-charge attack deals 1.5x crit.
    let mut cfg1 = test_runtime_config(202);
    cfg1.random_tick_speed = 0;
    let mut rt1 = WorldRuntime::new(cfg1).map_err(dbg_err)?;
    let p_uuid = [0x33_u8; 16];
    let _ = rt1.admit_or_get_player(p_uuid, "CombatTester".to_owned());
    if let Some(p) = rt1.players.get_mut(&p_uuid) {
        p.slots[0] = Some(RuntimeItemStack::new(diamond_sword, 1));
        p.selected_slot = 0;
        p.on_ground = true;
        p.sprinting = true;
        p.fall_distance = 0.0;
        p.last_attack_tick = None;
    }
    let target1_id = rt1
        .spawn_mob(
            DimensionId::Overworld,
            EntityTypeId::VILLAGER,
            [1.0, 64.0, 1.0],
        )
        .map_err(dbg_err)?;
    let hp_initial = rt1
        .dim_runtime(DimensionId::Overworld)
        .entities
        .get(target1_id)
        .map(|e| e.health)
        .ok_or_else(|| "missing target1".to_owned())?;
    assert!(
        rt1.attack_entity(p_uuid, target1_id, None)
            .map_err(dbg_err)?
    );
    let hp_after_sprint = rt1
        .dim_runtime(DimensionId::Overworld)
        .entities
        .get(target1_id)
        .map(|e| e.health)
        .ok_or_else(|| "missing target1 after sprint hit".to_owned())?;
    let sprint_dmg = hp_initial - hp_after_sprint;
    // Diamond sword base attack = 1.0 + 6.0 = 7.0 (NOT 10.5 crit!)
    assert!(
        (sprint_dmg - 7.0).abs() < 1e-4,
        "flat-ground sprinting attack must deal 7.0 (non-crit), got {sprint_dmg}"
    );

    // Advance 20 ticks for full attack cooldown, spawn fresh 20 HP target, and attack while falling & not sprinting -> 10.5 crit!
    for _ in 0..20 {
        rt1.step_tick().map_err(dbg_err)?;
    }
    let target2_id = rt1
        .spawn_mob(
            DimensionId::Overworld,
            EntityTypeId::VILLAGER,
            [1.0, 64.0, 1.0],
        )
        .map_err(dbg_err)?;
    let hp2_initial = rt1
        .dim_runtime(DimensionId::Overworld)
        .entities
        .get(target2_id)
        .map(|e| e.health)
        .ok_or_else(|| "missing target2".to_owned())?;
    if let Some(p) = rt1.players.get_mut(&p_uuid) {
        p.on_ground = false;
        p.sprinting = false;
        p.fall_distance = 1.5;
    }
    assert!(
        rt1.attack_entity(p_uuid, target2_id, None)
            .map_err(dbg_err)?
    );
    let hp2_after_crit = rt1
        .dim_runtime(DimensionId::Overworld)
        .entities
        .get(target2_id)
        .map(|e| e.health)
        .unwrap_or(0.0);
    let crit_dmg = hp2_initial - hp2_after_crit;
    assert!(
        (crit_dmg - 10.5).abs() < 1e-4,
        "falling airborne non-sprinting full-charge attack must crit for 10.5, got {crit_dmg}"
    );

    // [PROBE 1b] WorldRuntime 2-block red_bed placement + thunderstorm/monster/occupied sleep checks.
    let bed_pos = BlockPos { x: 4, y: 70, z: 4 };
    let bed_head_pos = BlockPos { x: 4, y: 70, z: 3 };
    for bp in [bed_pos, bed_head_pos] {
        rt1.set_block(
            DimensionId::Overworld,
            BlockPos {
                x: bp.x,
                y: bp.y - 1,
                z: bp.z,
            },
            stone,
        )
        .map_err(dbg_err)?;
    }
    let bed_foot = state_prop(
        state_prop(state_named("red_bed")?, "facing", "north")?,
        "part",
        "foot",
    )?;
    rt1.set_block(DimensionId::Overworld, bed_pos, bed_foot)
        .map_err(dbg_err)?;
    assert_eq!(
        block_name_of(
            rt1.get_block(DimensionId::Overworld, bed_pos)
                .map_err(dbg_err)?
        ),
        Some("red_bed")
    );
    assert_eq!(
        block_name_of(
            rt1.get_block(DimensionId::Overworld, bed_head_pos)
                .map_err(dbg_err)?
        ),
        Some("red_bed"),
        "placing bed foot via set_block must atomically place partner bed head"
    );

    // Daytime without thunder: sets respawn, does NOT skip day_time.
    rt1.day_time = 1_000;
    rt1.weather.set_clear(500);
    rt1.weather.thunder_level = 0.0;
    assert!(rt1.interact_block(p_uuid, bed_pos, None).map_err(dbg_err)?);
    assert_eq!(rt1.day_time, 1_000);
    assert_eq!(
        rt1.players.get(&p_uuid).and_then(|p| p.respawn),
        Some((DimensionId::Overworld, bed_pos, false))
    );

    // Nearby zombie at night blocks sleep (sets respawn, day_time stays 14_000).
    rt1.day_time = 14_000;
    let nearby_zombie = rt1
        .spawn_mob(
            DimensionId::Overworld,
            EntityTypeId::ZOMBIE,
            [6.5, 70.0, 4.5],
        )
        .map_err(dbg_err)?;
    assert!(rt1.interact_block(p_uuid, bed_pos, None).map_err(dbg_err)?);
    assert_eq!(
        rt1.day_time, 14_000,
        "nearby monster must block sleeping through night"
    );
    rt1.overworld.entities.remove_entity(nearby_zombie);

    // Thunderstorm during daytime allows sleeping to next morning (24_000).
    rt1.day_time = 1_000;
    rt1.weather.set_thunder(500);
    rt1.weather.thunder_level = 1.0;
    assert!(rt1.interact_block(p_uuid, bed_pos, None).map_err(dbg_err)?);
    assert_eq!(
        rt1.day_time, 24_000,
        "thunderstorm must allow sleeping to next morning"
    );

    // Occupied bed rejects use (`Ok(false)`).
    let occupied_foot = state_prop(bed_foot, "occupied", "true")?;
    rt1.set_block(DimensionId::Overworld, bed_pos, occupied_foot)
        .map_err(dbg_err)?;
    assert!(!rt1.interact_block(p_uuid, bed_pos, None).map_err(dbg_err)?);

    // [PROBE 2a] RedstoneEngine::tick_primed_tnt enforces MAX_EXPLOSIONS_PER_TICK (16) and defers excess.
    let mut rw = ProbeWorld::new(DimensionId::Overworld);
    let mut rev = ProbeEvents::default();
    let mut reng = RedstoneEngine::new();
    for i in 0..20_i32 {
        let p = BlockPos {
            x: i * 10,
            y: 64,
            z: 0,
        };
        rw.set_block(p, tnt).map_err(dbg_err)?;
        reng.ignite_tnt(&mut rw, &mut rev, p, false)
            .map_err(dbg_err)?;
    }
    for _ in 0..80 {
        reng.tick(&mut rw, &mut rev).map_err(dbg_err)?;
    }
    assert_eq!(rev.explosions.len(), MAX_EXPLOSIONS_PER_TICK);
    assert_eq!(reng.primed_tnt().len(), 4);
    assert!(reng.primed_tnt().iter().all(|t| t.fuse == 1));
    reng.tick(&mut rw, &mut rev).map_err(dbg_err)?;
    assert_eq!(rev.explosions.len(), 20);
    assert!(reng.primed_tnt().is_empty());

    // [PROBE 2b] WorldRuntime 20 simultaneous TNTs + apply_explosion adjacent TNT chain ignition.
    let mut tnt_cfg = test_runtime_config(102);
    tnt_cfg.random_tick_speed = 0;
    let mut rt_tnt = WorldRuntime::new(tnt_cfg.clone()).map_err(dbg_err)?;
    for i in 0..20_i32 {
        let tp = BlockPos {
            x: i * 10,
            y: 70,
            z: 0,
        };
        rt_tnt
            .set_block(DimensionId::Overworld, tp, tnt)
            .map_err(dbg_err)?;
        rt_tnt
            .set_block(
                DimensionId::Overworld,
                BlockPos {
                    x: i * 10,
                    y: 71,
                    z: 0,
                },
                rb,
            )
            .map_err(dbg_err)?;
    }
    let _ = rt_tnt.drain_events();
    let mut max_per_tick = 0_usize;
    let mut total_exploded = 0_usize;
    for _ in 0..90 {
        rt_tnt.step_tick().map_err(dbg_err)?;
        let c = rt_tnt
            .drain_events()
            .into_iter()
            .filter(|e| matches!(e, RuntimeEvent::Explosion { .. }))
            .count();
        max_per_tick = max_per_tick.max(c);
        total_exploded += c;
    }
    assert_eq!(max_per_tick, MAX_EXPLOSIONS_PER_TICK);
    assert_eq!(total_exploded, 20);
    assert!(rt_tnt.overworld.redstone.primed_tnt().is_empty());

    let mut rt_chain = WorldRuntime::new(tnt_cfg).map_err(dbg_err)?;
    let adj_tnt = BlockPos { x: 5, y: 65, z: 4 };
    rt_chain
        .set_block(DimensionId::Overworld, adj_tnt, tnt)
        .map_err(dbg_err)?;
    let _ = rt_chain.drain_events();
    let broken = rt_chain
        .apply_explosion(DimensionId::Overworld, [4.5, 65.5, 4.5], 4.0, false, true)
        .map_err(dbg_err)?;
    assert!(!broken.contains(&adj_tnt));
    assert!(
        !rt_chain.overworld.redstone.primed_tnt().is_empty(),
        "explosion near TNT must prime adjacent TNT rather than deleting it"
    );
    let _ = rt_chain.drain_events();
    let mut chain_explosions = 0_usize;
    for _ in 0..40 {
        rt_chain.step_tick().map_err(dbg_err)?;
        chain_explosions += rt_chain
            .drain_events()
            .into_iter()
            .filter(|e| matches!(e, RuntimeEvent::Explosion { .. }))
            .count();
    }
    assert_eq!(chain_explosions, 1);

    // [PROBE 2c] Burned-out redstone torch broken + immediately replaced responds cleanly to anchor power.
    let mut tw = ProbeWorld::new(DimensionId::Overworld);
    let mut tev = ProbeEvents::default();
    let mut teng = RedstoneEngine::new();
    let wall_torch_e = state_prop(state_named("redstone_wall_torch")?, "facing", "east")?;
    let wire = state_named("redstone_wire")?;
    tw.set_block(BlockPos { x: 0, y: 64, z: 0 }, stone)
        .map_err(dbg_err)?;
    let tpos = BlockPos { x: 1, y: 64, z: 0 };
    tw.set_block(tpos, wall_torch_e).map_err(dbg_err)?;
    tw.set_block(BlockPos { x: 1, y: 65, z: 0 }, stone)
        .map_err(dbg_err)?;
    tw.set_block(BlockPos { x: 0, y: 65, z: 0 }, wire)
        .map_err(dbg_err)?;
    teng.on_block_placed(&mut tw, &mut tev, tpos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    teng.on_block_placed(
        &mut tw,
        &mut tev,
        BlockPos { x: 0, y: 65, z: 0 },
        VanillaBlockState::AIR,
    )
    .map_err(dbg_err)?;
    for _ in 0..80 {
        teng.tick(&mut tw, &mut tev).map_err(dbg_err)?;
        if teng
            .events()
            .iter()
            .any(|e| matches!(e, RedstoneEvent::TorchBurnout { pos } if *pos == tpos))
        {
            break;
        }
    }
    tw.set_block(BlockPos { x: 0, y: 65, z: 0 }, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    teng.on_block_removed(&mut tw, &mut tev, BlockPos { x: 0, y: 65, z: 0 }, wire)
        .map_err(dbg_err)?;
    let burned_st = tw.get_block(tpos).map_err(dbg_err)?;
    tw.set_block(tpos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    teng.on_block_removed(&mut tw, &mut tev, tpos, burned_st)
        .map_err(dbg_err)?;
    tw.set_block(tpos, wall_torch_e).map_err(dbg_err)?;
    teng.on_block_placed(&mut tw, &mut tev, tpos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    let l_on = state_prop(
        state_prop(state_named("lever")?, "face", "floor")?,
        "powered",
        "true",
    )?;
    tw.set_block(BlockPos { x: 0, y: 65, z: 0 }, l_on)
        .map_err(dbg_err)?;
    teng.on_block_placed(
        &mut tw,
        &mut tev,
        BlockPos { x: 0, y: 65, z: 0 },
        VanillaBlockState::AIR,
    )
    .map_err(dbg_err)?;
    for _ in 0..5 {
        teng.tick(&mut tw, &mut tev).map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(tw.get_block(tpos).map_err(dbg_err)?, "lit"),
        Some("false"),
        "fresh torch placed over broken burned-out torch must turn off when anchor powered"
    );

    // [PROBE 2d] Nether dispenser with water_bucket emits 2009 and leaves empty bucket without placing water.
    let mut nw = ProbeWorld::new(DimensionId::Nether);
    let mut nev = ProbeEvents::default();
    let mut neng = RedstoneEngine::new();
    let disp = state_prop(state_named("dispenser")?, "facing", "east")?;
    let dpos = BlockPos { x: 0, y: 64, z: 0 };
    nw.set_block(dpos, disp).map_err(dbg_err)?;
    let mut dinv = ContainerState::with_size(9);
    dinv.slots[0] = Some((water_bucket, 1));
    neng.set_container(dpos, dinv);
    let lpos = BlockPos { x: -1, y: 64, z: 0 };
    nw.set_block(lpos, state_prop(state_named("lever")?, "face", "floor")?)
        .map_err(dbg_err)?;
    neng.on_block_placed(&mut nw, &mut nev, dpos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    neng.on_block_placed(&mut nw, &mut nev, lpos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    neng.toggle_lever(&mut nw, &mut nev, lpos)
        .map_err(dbg_err)?;
    for _ in 0..6 {
        neng.tick(&mut nw, &mut nev).map_err(dbg_err)?;
    }
    assert_eq!(
        nw.get_block(BlockPos { x: 1, y: 64, z: 0 })
            .map_err(dbg_err)?,
        VanillaBlockState::AIR
    );
    assert!(nev.level_events.iter().any(|&(p, id, _)| {
        p == BlockPos { x: 1, y: 64, z: 0 } && id == LEVEL_EVENT_WATER_EVAPORATING
    }));
    assert_eq!(
        neng.get_container(dpos).and_then(|c| c.slots[0]),
        Some((empty_bucket, 1))
    );

    // [PROBE 3] Anvil falls through torch at y=64 over stone at y=63, breaking at y=64 with 1029.
    let mut fw = ProbeWorld::new(DimensionId::Overworld);
    let mut fev = ProbeEvents::default();
    let mut fbm = FallingBlockManager::new();
    let mut frng = TickRng::new(7);
    fw.set_block(BlockPos { x: 0, y: 63, z: 0 }, stone)
        .map_err(dbg_err)?;
    fw.set_block(BlockPos { x: 0, y: 64, z: 0 }, torch)
        .map_err(dbg_err)?;
    fw.set_block(BlockPos { x: 0, y: 66, z: 0 }, anvil)
        .map_err(dbg_err)?;
    let _ = fbm
        .spawn_if_unsupported(&mut fw, BlockPos { x: 0, y: 66, z: 0 })
        .map_err(dbg_err)?;
    for _ in 0..30 {
        let _ = fbm.tick_all(&mut fw, &mut fev, &mut frng);
        if fbm.is_empty() {
            break;
        }
    }
    assert_eq!(
        fw.get_block(BlockPos { x: 0, y: 64, z: 0 })
            .map_err(dbg_err)?,
        torch
    );
    assert_eq!(fev.items.len(), 1);
    assert!(
        fev.level_events
            .iter()
            .any(|&(p, id, _)| p == BlockPos { x: 0, y: 64, z: 0 }
                && id == LEVEL_EVENT_ANVIL_DESTROY),
        "anvil landing on torch must break at y=64 (not y=65) and emit 1029"
    );

    // [PROBE 4] Removing/picking up water source drains entire downstream stream in FlowingFluidSimulator and WorldRuntime.
    let mut flw = ProbeWorld::new(DimensionId::Overworld);
    let mut flev = ProbeEvents::default();
    let mut flq = FluidTickQueue::new();
    for x in -1..=9_i32 {
        flw.set_block(BlockPos { x, y: 63, z: 0 }, stone)
            .map_err(dbg_err)?;
        flw.set_block(BlockPos { x, y: 64, z: -1 }, stone)
            .map_err(dbg_err)?;
        flw.set_block(BlockPos { x, y: 64, z: 1 }, stone)
            .map_err(dbg_err)?;
    }
    flw.set_block(BlockPos { x: -1, y: 64, z: 0 }, stone)
        .map_err(dbg_err)?;
    let src_pos = BlockPos { x: 0, y: 64, z: 0 };
    flw.set_block(src_pos, water_src).map_err(dbg_err)?;
    flq.schedule(src_pos, FluidId::WATER, 0, 0, 0);
    for tick in 0..30_u64 {
        let _ = FlowingFluidSimulator::step_fluid_ticks(
            &mut flw,
            &mut flev,
            &mut flq,
            tick,
            FluidRuleConfig::default(),
        );
    }
    assert!(
        !FluidState::from_block_state(
            flw.get_block(BlockPos { x: 3, y: 64, z: 0 })
                .map_err(dbg_err)?
        )
        .is_empty(),
        "water stream should flow down trench before pickup"
    );
    let picked = use_bucket(
        &mut flw,
        &mut flev,
        &mut flq,
        empty_bucket,
        src_pos,
        CardinalDirection::Up,
        false,
        30,
    )
    .map_err(dbg_err)?;
    assert!(picked.success);
    assert_eq!(picked.result_item, water_bucket);
    for tick in 30..100_u64 {
        let _ = FlowingFluidSimulator::step_fluid_ticks(
            &mut flw,
            &mut flev,
            &mut flq,
            tick,
            FluidRuleConfig::default(),
        );
    }
    for x in 0..=8_i32 {
        assert_eq!(
            flw.get_block(BlockPos { x, y: 64, z: 0 })
                .map_err(dbg_err)?,
            VanillaBlockState::AIR,
            "downstream water at x={x} must drain completely after source pickup"
        );
    }

    let mut fl_cfg = test_runtime_config(303);
    fl_cfg.random_tick_speed = 0;
    let mut rt_fl = WorldRuntime::new(fl_cfg).map_err(dbg_err)?;
    for x in 1..=10_i32 {
        rt_fl
            .set_block(DimensionId::Overworld, BlockPos { x, y: 69, z: 2 }, stone)
            .map_err(dbg_err)?;
        rt_fl
            .set_block(DimensionId::Overworld, BlockPos { x, y: 70, z: 1 }, stone)
            .map_err(dbg_err)?;
        rt_fl
            .set_block(DimensionId::Overworld, BlockPos { x, y: 70, z: 3 }, stone)
            .map_err(dbg_err)?;
        rt_fl
            .set_block(
                DimensionId::Overworld,
                BlockPos { x, y: 70, z: 2 },
                VanillaBlockState::AIR,
            )
            .map_err(dbg_err)?;
    }
    rt_fl
        .set_block(
            DimensionId::Overworld,
            BlockPos { x: 1, y: 70, z: 2 },
            stone,
        )
        .map_err(dbg_err)?;
    let rt_src = BlockPos { x: 2, y: 70, z: 2 };
    rt_fl
        .set_block(DimensionId::Overworld, rt_src, water_src)
        .map_err(dbg_err)?;
    for _ in 0..30 {
        rt_fl.step_tick().map_err(dbg_err)?;
    }
    assert!(
        !FluidState::from_block_state(
            rt_fl
                .get_block(DimensionId::Overworld, BlockPos { x: 5, y: 70, z: 2 })
                .map_err(dbg_err)?
        )
        .is_empty()
    );
    rt_fl
        .set_block(DimensionId::Overworld, rt_src, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    for _ in 0..70 {
        rt_fl.step_tick().map_err(dbg_err)?;
    }
    for x in 2..=9_i32 {
        assert_eq!(
            rt_fl
                .get_block(DimensionId::Overworld, BlockPos { x, y: 70, z: 2 })
                .map_err(dbg_err)?,
            VanillaBlockState::AIR,
            "WorldRuntime downstream water at x={x} must drain after source removal"
        );
    }

    Ok(())
}

fn push_nbt_str(out: &mut Vec<u8>, s: &str) {
    let len = s.len() as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn build_nbt_chest_payload(items_spec: &[(&str, u8, u8)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(10); // TAG_Compound root (unnamed)
    out.push(9); // TAG_List "Items"
    push_nbt_str(&mut out, "Items");
    out.push(10); // TAG_Compound entries
    out.extend_from_slice(&(items_spec.len() as i32).to_be_bytes());
    for &(id, count, slot) in items_spec {
        out.push(1); // TAG_Byte "Slot"
        push_nbt_str(&mut out, "Slot");
        out.push(slot);
        out.push(8); // TAG_String "id"
        push_nbt_str(&mut out, "id");
        push_nbt_str(&mut out, id);
        out.push(3); // TAG_Int "count"
        push_nbt_str(&mut out, "count");
        out.extend_from_slice(&i32::from(count).to_be_bytes());
        out.push(0); // TAG_End item compound
    }
    out.push(0); // TAG_End root compound
    out
}

#[inline(never)]
fn probe_5_nbt_and_runtime_chest_comparator() -> Result<(), String> {
    let stone = state_named("stone")?;
    let chest = state_named("chest")?;
    let comparator_n = state_prop(state_named("comparator")?, "facing", "north")?;
    let diamond = item_named("diamond")?;

    // [PROBE 5] NBT container comparator signal (> 0) and WorldRuntime live container comparator updates.
    let mut nw = ProbeWorld::new(DimensionId::Overworld);
    let mut nev = ProbeEvents::default();
    let mut neng = RedstoneEngine::new();
    let nbt_chest_pos = BlockPos { x: 2, y: 64, z: 2 };
    let nbt_cmp_pos = BlockPos { x: 2, y: 64, z: 3 };
    nw.set_block(BlockPos { x: 2, y: 63, z: 2 }, stone)
        .map_err(dbg_err)?;
    nw.set_block(BlockPos { x: 2, y: 63, z: 3 }, stone)
        .map_err(dbg_err)?;
    nw.set_block_entity(BlockEntityRecord {
        pos: nbt_chest_pos,
        be_type: BlockEntityTypeId(0),
        nbt_payload: build_nbt_chest_payload(&[
            ("minecraft:diamond_sword", 1, 0),
            ("minecraft:diamond_sword", 1, 1),
        ]),
    })
    .map_err(dbg_err)?;
    nw.set_block(nbt_chest_pos, chest).map_err(dbg_err)?;
    neng.on_block_placed(&mut nw, &mut nev, nbt_chest_pos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    nw.set_block(nbt_cmp_pos, comparator_n).map_err(dbg_err)?;
    neng.on_block_placed(&mut nw, &mut nev, nbt_cmp_pos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    for _ in 0..3 {
        neng.tick(&mut nw, &mut nev).map_err(dbg_err)?;
    }
    assert!(
        neng.get_comparator_signal(nbt_cmp_pos) > 0,
        "NBT container payload must decode non-zero comparator signal"
    );

    let mut cmp_cfg = test_runtime_config(505);
    cmp_cfg.random_tick_speed = 0;
    let mut rt_cmp = WorldRuntime::new(cmp_cfg).map_err(dbg_err)?;
    let rt_chest_pos = BlockPos { x: 4, y: 70, z: 4 };
    let rt_cmp_pos = BlockPos { x: 4, y: 70, z: 5 };
    rt_cmp
        .set_block(
            DimensionId::Overworld,
            BlockPos { x: 4, y: 69, z: 4 },
            stone,
        )
        .map_err(dbg_err)?;
    rt_cmp
        .set_block(
            DimensionId::Overworld,
            BlockPos { x: 4, y: 69, z: 5 },
            stone,
        )
        .map_err(dbg_err)?;
    rt_cmp
        .set_block(DimensionId::Overworld, rt_chest_pos, chest)
        .map_err(dbg_err)?;
    rt_cmp
        .set_block(DimensionId::Overworld, rt_cmp_pos, comparator_n)
        .map_err(dbg_err)?;
    let cmp_player = [0x91_u8; 16];
    let _ = rt_cmp.admit_or_get_player(cmp_player, "ChestComparator".to_owned());
    if let Some(p) = rt_cmp.players.get_mut(&cmp_player) {
        assert_eq!(p.give_item(diamond, 64), 0);
    }
    let opened = rt_cmp
        .open_block_container(cmp_player, rt_chest_pos)
        .map_err(dbg_err)?;
    assert!(opened.is_some(), "chest block must open a container");
    let chest_cid = rt_cmp
        .players
        .get(&cmp_player)
        .and_then(|p| p.open_container.as_ref().map(|c| c.0))
        .ok_or_else(|| "missing open chest container".to_owned())?;
    let click_res = rt_cmp
        .click_container(
            cmp_player,
            chest_cid,
            54,
            0,
            ContainerClickMode::QuickMove,
            false,
        )
        .map_err(dbg_err)?;
    assert!(click_res.accepted);
    for _ in 0..4 {
        rt_cmp.step_tick().map_err(dbg_err)?;
    }
    assert!(
        rt_cmp.overworld.redstone.get_comparator_signal(rt_cmp_pos) > 0,
        "WorldRuntime real chest container interaction must update comparator output on step_tick"
    );
    Ok(())
}

#[inline(never)]
fn probe_6_ritual_crystal_abort() -> Result<(), String> {
    // [PROBE 6] Destroying 1 of 4 ritual EndCrystals aborts EndDragonFight::tick_respawn cleanly.
    let mut ew = ProbeWorld::new(DimensionId::End);
    let mut es = EntityShardManager::new();
    let mut eev = ProbeEvents::default();
    let mut efight = EndDragonFight::new(505);
    efight.initialize_arena(&mut ew, &mut es).map_err(dbg_err)?;
    let _ = efight.spawn_dragon(&mut es).map_err(dbg_err)?;
    let _ = efight.damage_dragon_part(&mut es, EnderDragonPartKind::Head, 5_000.0, false, &mut eev);
    for _ in 0..205 {
        efight.tick(&mut ew, &mut es, &mut eev).map_err(dbg_err)?;
    }
    let pod = efight.exit_portal_location;
    let mut r_crystals = Vec::new();
    for [x, y, z] in [
        [
            f64::from(pod.x) + 3.5,
            f64::from(pod.y) + 1.0,
            f64::from(pod.z) + 0.5,
        ],
        [
            f64::from(pod.x) - 2.5,
            f64::from(pod.y) + 1.0,
            f64::from(pod.z) + 0.5,
        ],
        [
            f64::from(pod.x) + 0.5,
            f64::from(pod.y) + 1.0,
            f64::from(pod.z) + 3.5,
        ],
        [
            f64::from(pod.x) + 0.5,
            f64::from(pod.y) + 1.0,
            f64::from(pod.z) - 2.5,
        ],
    ] {
        r_crystals.push(
            es.spawn_entity(EntityTypeId::END_CRYSTAL, DimensionId::End, [x, y, z])
                .map_err(dbg_err)?,
        );
    }
    assert!(efight.try_respawn_dragon(&mut ew, &es).map_err(dbg_err)?);
    for _ in 0..50 {
        efight.tick(&mut ew, &mut es, &mut eev).map_err(dbg_err)?;
    }
    assert!(destroy_end_crystal(&mut es, r_crystals[0], None, &mut eev).map_err(dbg_err)?);
    for _ in 0..400 {
        efight.tick(&mut ew, &mut es, &mut eev).map_err(dbg_err)?;
    }
    assert!(
        efight.respawn.is_none(),
        "breaking a ritual crystal must abort EndDragonFight respawn ritual"
    );
    assert!(
        efight.dragon.is_none(),
        "aborted respawn ritual must NOT spawn an EnderDragon"
    );
    Ok(())
}

#[inline(never)]
fn probe_7_iron_golem_gossip_and_cooldown() -> Result<(), String> {
    // [PROBE 7] Village gossip/panic triggers automatic IronGolem spawn in WorldRuntime with 600-tick cooldown.
    let mut g_cfg = test_runtime_config(606);
    g_cfg.random_tick_speed = 0;
    let mut rt_golem = WorldRuntime::new(g_cfg).map_err(dbg_err)?;
    let mut vid_list = Vec::new();
    // Claims are validated against real points of interest on the first AI tick.
    let bed = state_prop(state_named("white_bed")?, "facing", "north")?;
    let head = state_prop(bed, "part", "head")?;
    let foot = state_prop(bed, "part", "foot")?;
    for i in 0..4_i32 {
        let bed_pos = BlockPos { x: i, y: 64, z: 2 };
        for (z, state) in [(2, head), (3, foot)] {
            rt_golem
                .set_block(DimensionId::Overworld, BlockPos { z, ..bed_pos }, state)
                .map_err(dbg_err)?;
        }
        let vid = rt_golem
            .spawn_mob(
                DimensionId::Overworld,
                EntityTypeId::VILLAGER,
                [f64::from(i) * 2.0, 64.0, 0.0],
            )
            .map_err(dbg_err)?;
        if let Some(ent) = rt_golem.overworld.entities.get_mut(vid)
            && let EntityKindState::Mob(ref mut brain) = ent.kind
            && let Some(ref mut v) = brain.villager
        {
            v.bed_pos = Some(bed_pos);
            record_gossip(v, [0x99_u8; 16], GossipKind::MajorPositive, 20);
        }
        vid_list.push(vid);
    }
    for _ in 0..5 {
        rt_golem.step_tick().map_err(dbg_err)?;
    }
    let golem_ids: Vec<i32> = rt_golem
        .overworld
        .entities
        .entities()
        .iter()
        .filter(|e| !e.removed && e.type_id == EntityTypeId::IRON_GOLEM)
        .map(|e| e.id)
        .collect();
    assert_eq!(
        golem_ids.len(),
        1,
        "WorldRuntime::step_tick must automatically spawn 1 Iron Golem from claimed gossiping villagers"
    );
    // Remove golem and verify 600-tick cooldown blocks immediate respawn then allows after 600 ticks:
    rt_golem.overworld.entities.remove_entity(golem_ids[0]);
    let cur_tick = rt_golem.world_tick;
    assert_eq!(
        try_spawn_iron_golem(
            &mut rt_golem.overworld.entities,
            vid_list[0],
            cur_tick + 100
        )
        .map_err(dbg_err)?,
        None,
        "Iron Golem spawn must respect 600-tick cooldown"
    );
    assert!(
        try_spawn_iron_golem(
            &mut rt_golem.overworld.entities,
            vid_list[0],
            cur_tick + IRON_GOLEM_SPAWN_COOLDOWN_TICKS + 1
        )
        .map_err(dbg_err)?
        .is_some(),
        "Iron Golem spawn must succeed once 600-tick cooldown elapses"
    );
    Ok(())
}

#[inline(never)]
fn probe_8_persistence_and_dark_cave() -> Result<(), String> {
    let stone = state_named("stone")?;

    // [PROBE 8a] Persistence (`inventory_max_count == 64`, villager offers + Boat) and
    // WorldRuntime real light (dark enclosed cave).
    let rt8_cfg = test_runtime_config(808);
    let mut rt8 = WorldRuntime::new(rt8_cfg.clone()).map_err(dbg_err)?;
    let p8_uuid = [0x88_u8; 16];
    let stored_p8 = rt8
        .admit_or_get_player(p8_uuid, "PersistProbe".to_owned())
        .to_stored_v3();
    assert_eq!(stored_p8.inventory_max_count, 64);

    // Villager offers + Boat paddle state preserved through ILRG v3 encode/restore:
    let trader_vid = rt8
        .spawn_mob(
            DimensionId::Overworld,
            EntityTypeId::VILLAGER,
            [2.0, 70.0, 2.0],
        )
        .map_err(dbg_err)?;
    let mut expected_offer_count = 0_usize;
    if let Some(ent) = rt8.overworld.entities.get_mut(trader_vid)
        && let EntityKindState::Mob(ref mut brain) = ent.kind
        && let Some(ref mut v) = brain.villager
    {
        v.biome_type = VillagerBiomeType::Plains;
        v.profession = VillagerProfession::Farmer;
        v.level = 2;
        v.xp = 42;
        generate_level_trades(v, 1, 777);
        generate_level_trades(v, 2, 777);
        expected_offer_count = v.offers.len();
    }
    assert!(expected_offer_count > 0);
    let boat_type = opt(entity_from_name("oak_boat"), "oak_boat EntityTypeId")?;
    let boat_id = rt8
        .spawn_mob(DimensionId::Overworld, boat_type, [6.0, 70.0, 6.0])
        .map_err(dbg_err)?;
    if let Some(bent) = rt8.overworld.entities.get_mut(boat_id)
        && let EntityKindState::Boat(ref mut b) = bent.kind
    {
        b.paddle_left = true;
        b.paddle_right = false;
    }
    let cp3 = rt8.to_checkpoint_v3(1).map_err(dbg_err)?;
    let cp3_bytes = encode_region_checkpoint_v3(&cp3).map_err(dbg_err)?;
    drop(rt8);
    let restored8 = WorldRuntime::upgrade_and_restore(rt8_cfg, &cp3_bytes).map_err(dbg_err)?;
    let restored_v = restored8
        .overworld
        .entities
        .entities()
        .iter()
        .find(|e| e.type_id == EntityTypeId::VILLAGER)
        .ok_or_else(|| "missing restored villager".to_owned())?;
    if let EntityKindState::Mob(ref brain) = restored_v.kind
        && let Some(ref v) = brain.villager
    {
        assert_eq!(v.offers.len(), expected_offer_count);
        assert_eq!(v.level, 2);
        assert_eq!(v.xp, 42);
    } else {
        return Err("restored villager missing VillagerState".to_owned());
    }
    let restored_boat = restored8
        .overworld
        .entities
        .entities()
        .iter()
        .find(|e| e.type_id == boat_type)
        .ok_or_else(|| "missing restored boat".to_owned())?;
    if let EntityKindState::Boat(ref b) = restored_boat.kind {
        assert!(b.paddle_left);
        assert!(!b.paddle_right);
    } else {
        return Err("restored boat missing Boat state".to_owned());
    }
    drop(restored8);

    // Enclosed dark stone cave stays dark (sky_light == 0, block_light == 0) in WorldRuntime ChunkLightData
    // and keeps ice frozen across step_tick:
    let mut light_cfg = test_runtime_config(809);
    light_cfg.random_tick_speed = 3;
    let mut rt_light = WorldRuntime::new(light_cfg).map_err(dbg_err)?;
    let cave_center = BlockPos { x: 6, y: 70, z: 6 };
    for dy in -1..=1_i32 {
        for dz in -1..=1_i32 {
            for dx in -1..=1_i32 {
                let bp = BlockPos {
                    x: cave_center.x + dx,
                    y: cave_center.y + dy,
                    z: cave_center.z + dz,
                };
                let st = if dx == 0 && dy == 0 && dz == 0 {
                    state_named("ice")?
                } else {
                    stone
                };
                rt_light
                    .set_block(DimensionId::Overworld, bp, st)
                    .map_err(dbg_err)?;
            }
        }
    }
    let light_chunk = opt(
        rt_light
            .dimensions
            .dimension(DimensionId::Overworld)
            .light_data(ChunkPos { x: 0, z: 0 }),
        "Overworld chunk light data",
    )?;
    assert_eq!(light_chunk.sky_light(6, 70, 6), 0);
    assert_eq!(light_chunk.block_light(6, 70, 6), 0);
    for _ in 0..40 {
        rt_light.step_tick().map_err(dbg_err)?;
    }
    assert_eq!(
        block_name_of(
            rt_light
                .get_block(DimensionId::Overworld, cave_center)
                .map_err(dbg_err)?
        ),
        Some("ice"),
        "ice inside enclosed dark cave must not melt"
    );
    Ok(())
}

#[inline(never)]
fn probe_8_nether_portal_and_respawn() -> Result<(), String> {
    // [PROBE 8b] Nether -> Overworld coordinate scaling (* 8) + portal travel emits PlayerDimensionChanged;
    // verify Java Respawn packet ID 0x54 (`CLIENTBOUND_RESPAWN_ID`).
    assert_eq!(
        PortalForcer::scale_coordinates(
            BlockPos {
                x: 10,
                y: 64,
                z: -5
            },
            DimensionId::Nether,
            DimensionId::Overworld
        ),
        BlockPos {
            x: 80,
            y: 64,
            z: -40
        }
    );
    let mut portal_cfg = test_runtime_config(810);
    portal_cfg.random_tick_speed = 0;
    let mut rt_portal = WorldRuntime::new(portal_cfg).map_err(dbg_err)?;
    let p_portal = [0x90_u8; 16];
    let _ = rt_portal.admit_or_get_player(p_portal, "PortalRunner".to_owned());
    rt_portal
        .travel_player_dimension(p_portal, DimensionId::Nether, [10.5, 64.0, -4.5])
        .map_err(dbg_err)?;
    let obsidian = state_named("obsidian")?;
    for dy in -1..=3_i32 {
        for dx in -1..=2_i32 {
            let bp = BlockPos {
                x: 10 + dx,
                y: 64 + dy,
                z: -5,
            };
            let is_border = dy == -1 || dy == 3 || dx == -1 || dx == 2;
            rt_portal
                .set_block(
                    DimensionId::Nether,
                    bp,
                    if is_border {
                        obsidian
                    } else {
                        VanillaBlockState::AIR
                    },
                )
                .map_err(dbg_err)?;
        }
    }
    let flint = item_named("flint_and_steel")?;
    assert!(
        rt_portal
            .interact_block(
                p_portal,
                BlockPos {
                    x: 10,
                    y: 63,
                    z: -5
                },
                Some(flint),
            )
            .map_err(dbg_err)?
    );
    assert_eq!(
        block_name_of(
            rt_portal
                .get_block(
                    DimensionId::Nether,
                    BlockPos {
                        x: 10,
                        y: 64,
                        z: -5
                    }
                )
                .map_err(dbg_err)?
        ),
        Some("nether_portal")
    );
    let _ = rt_portal.drain_events();
    let mut moved_to_overworld = false;
    for _ in 0..85 {
        rt_portal.step_tick().map_err(dbg_err)?;
        if rt_portal.drain_events().iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::PlayerDimensionChanged {
                    player_uuid,
                    from: DimensionId::Nether,
                    to: DimensionId::Overworld,
                    ..
                } if *player_uuid == p_portal
            )
        }) {
            moved_to_overworld = true;
            break;
        }
    }
    assert!(
        moved_to_overworld,
        "standing in Nether portal must transfer player to Overworld and emit PlayerDimensionChanged"
    );
    let after_p = rt_portal
        .players
        .get(&p_portal)
        .ok_or_else(|| "missing portal player".to_owned())?;
    assert_eq!(after_p.dimension, DimensionId::Overworld);
    assert!(
        (after_p.position[0] - 80.0).abs() <= 16.0 && (after_p.position[2] + 40.0).abs() <= 16.0,
        "Nether (10, -5) must scale *8 to Overworld near (80, -40), got {:?}",
        after_p.position
    );

    assert_eq!(CLIENTBOUND_RESPAWN_ID, 0x54);
    let respawn_pkt = ClientboundMultiplayer::Respawn(RespawnInfo {
        dimension_type: 0,
        dimension_key: "minecraft:overworld".to_owned(),
        seed: 810,
        game_type: 0,
        previous_game_type: None,
        is_debug: false,
        is_flat: false,
        last_death_location: None,
        portal_cooldown: 300,
        sea_level: 63,
        data_to_keep: 0x03,
    });
    assert_eq!(respawn_pkt.id(), 0x54);

    Ok(())
}

#[test]
fn challenger_repaired_probes_5_to_8() -> Result<(), String> {
    probe_5_nbt_and_runtime_chest_comparator()?;
    probe_6_ritual_crystal_abort()?;
    probe_7_iron_golem_gossip_and_cooldown()?;
    probe_8_persistence_and_dark_cave()?;
    probe_8_nether_portal_and_respawn()?;
    Ok(())
}
