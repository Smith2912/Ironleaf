use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoiKind {
    Home,
    Job(VillagerProfession),
    Meeting,
}

fn identify(state: VanillaBlockState) -> Option<PoiKind> {
    let name = blocks::block_meta(state_to_block(state)?)?.name;
    if name == "bell" {
        Some(PoiKind::Meeting)
    } else if name.ends_with("_bed") && blocks::get_property(state, "part") == Some("head") {
        Some(PoiKind::Home)
    } else {
        profession_for_workstation(state).map(PoiKind::Job)
    }
}

/// Rebuild from current residents before allocating new claims. This frees
/// tickets on removal, dimension changes, and destruction of the site.
#[derive(Default)]
pub struct PoiManager {
    tickets: HashMap<BlockPos, Vec<i32>>,
}
impl PoiManager {
    pub fn claim(&mut self, pos: BlockPos, kind: PoiKind, id: i32) -> bool {
        let capacity = if kind == PoiKind::Meeting { 32 } else { 1 };
        let owners = self.tickets.entry(pos).or_default();
        if owners.contains(&id) {
            return true;
        }
        if owners.len() >= capacity {
            return false;
        }
        owners.push(id);
        true
    }

    pub fn reconcile(shard: &mut EntityShardManager, world: &dyn WorldAccess) {
        let mut poi = Self::default();
        let tick = world.world_tick();
        let mut candidates = Vec::new();
        for e in shard.entities_mut() {
            if e.removed || e.dimension != world.dimension() || e.type_id != EntityTypeId::VILLAGER
            {
                continue;
            }
            let active = e.can_tick(world);
            let EntityKindState::Mob(b) = &mut e.kind else {
                continue;
            };
            let Some(v) = b.villager.as_mut() else {
                continue;
            };
            for (slot, kind) in [
                (&mut v.bed_pos, PoiKind::Home),
                (&mut v.workstation_pos, PoiKind::Job(v.profession)),
                (&mut v.meeting_pos, PoiKind::Meeting),
            ] {
                if let Some(pos) = *slot {
                    // Dormant residents retain their claims without scanning blocks.
                    let invalid = active
                        && world.is_position_loaded(pos)
                        && world
                            .get_block(pos)
                            .is_ok_and(|s| identify(s) != Some(kind));
                    if invalid || !poi.claim(pos, kind, e.id) {
                        *slot = None;
                    }
                }
            }
            if !active {
                continue;
            }
            if v.workstation_pos.is_none()
                && v.xp == 0
                && v.level <= 1
                && !matches!(
                    v.profession,
                    VillagerProfession::None | VillagerProfession::Nitwit
                )
                && v.offers.is_empty()
            {
                v.profession = VillagerProfession::None;
                e.data
                    .set_villager_data(v.biome_type, v.profession, v.level);
            }
            if (v.meeting_pos.is_none() || v.bed_pos.is_none() || v.workstation_pos.is_none())
                && (e.age_ticks == 0 || tick % 20 == e.id as u64 % 20)
            {
                candidates.push(e.id);
            }
        }
        for id in candidates {
            let Some(e) = shard.get_mut(id) else { continue };
            let EntityKindState::Mob(b) = &e.kind else {
                continue;
            };
            let Some(v) = b.villager.as_ref() else {
                continue;
            };
            let mut home = v.bed_pos;
            let mut meeting = v.meeting_pos;
            let mut needs_job = !b.is_baby
                && v.workstation_pos.is_none()
                && v.profession != VillagerProfession::Nitwit;
            let mut sites = Vec::new();
            let [x, y, z] = e.pos.map(|c| c.floor() as i32);
            for dy in -1..=2 {
                for dx in -4..=4 {
                    for dz in -4..=4 {
                        let pos = BlockPos {
                            x: x.saturating_add(dx),
                            y: y.saturating_add(dy),
                            z: z.saturating_add(dz),
                        };
                        if world.is_position_loaded(pos)
                            && let Ok(state) = world.get_block(pos)
                            && let Some(kind) = identify(state)
                        {
                            sites.push((dx * dx + dy * dy + dz * dz, pos, kind, state));
                        }
                    }
                }
            }
            sites.sort_by_key(|site| site.0);
            let mut job = None;
            for (_, pos, kind, state) in sites {
                match kind {
                    PoiKind::Home if home.is_none() && poi.claim(pos, kind, id) => home = Some(pos),
                    PoiKind::Meeting if meeting.is_none() && poi.claim(pos, kind, id) => {
                        meeting = Some(pos)
                    }
                    PoiKind::Job(p)
                        if needs_job
                            && (v.profession == VillagerProfession::None || p == v.profession)
                            && poi.claim(pos, kind, id) =>
                    {
                        job = Some((pos, state));
                        needs_job = false;
                    }
                    _ => {}
                }
            }
            if let EntityKindState::Mob(b) = &mut e.kind
                && let Some(v) = &mut b.villager
            {
                v.bed_pos = home;
                v.meeting_pos = meeting;
            }
            if let Some((pos, state)) = job {
                claim_workstation(e, pos, state, tick ^ id as u64);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Cure {
    pub remaining: u32,
    pub player: [u8; 16],
}

impl EntityShardManager {
    pub fn cure_progress(&self, id: i32) -> Option<(u32, [u8; 16])> {
        let c = self.mob_extra.get(&id)?.cure.as_ref()?;
        Some((c.remaining, c.player))
    }
    pub fn restore_cure(&mut self, id: i32, remaining: u32, player: [u8; 16]) {
        if !(1..=6000).contains(&remaining)
            || !self
                .get(id)
                .is_some_and(|e| e.type_id == EntityTypeId::ZOMBIE_VILLAGER)
        {
            return;
        }
        self.apply_effect(
            id,
            ActiveEffect::new(EffectId::STRENGTH, remaining as i32, 0),
        );
        self.mob_extra.entry(id).or_default().cure = Some(Cure { remaining, player });
        if let Some(e) = self.get_mut(id)
            && let EntityKindState::Mob(b) = &mut e.kind
        {
            b.persistent = true;
            e.data.set(
                data_idx::ZOMBIE_VILLAGER_CONVERTING,
                EntityDataValue::Boolean(true),
            );
        }
    }
}

pub fn start_cure(
    shard: &mut EntityShardManager,
    id: i32,
    player: [u8; 16],
    item: VanillaItemId,
    seed: u64,
) -> bool {
    if items::item_name(item) != Some("golden_apple")
        || !shard
            .get(id)
            .is_some_and(|e| e.type_id == EntityTypeId::ZOMBIE_VILLAGER && e.is_alive())
        || shard.mob_extra.get(&id).is_some_and(|x| x.cure.is_some())
        || !shard
            .entity_effects(id)
            .is_some_and(|set| set.has(EffectId::WEAKNESS))
    {
        return false;
    }
    let remaining = 3600 + (splitmix64(seed) % 2401) as u32;
    if let Some(set) = shard.entity_effects_mut(id) {
        set.remove(EffectId::WEAKNESS);
    }
    shard.restore_cure(id, remaining, player);
    true
}

pub(super) fn tick_cures(shard: &mut EntityShardManager, world: &dyn WorldAccess) {
    let mut done = Vec::new();
    for e in shard.entities() {
        if e.type_id != EntityTypeId::ZOMBIE_VILLAGER
            || !e.is_alive()
            || e.dimension != world.dimension()
            || !e.can_tick(world)
        {
            continue;
        }
        let Some(cure) = shard.mob_extra.get(&e.id).and_then(|x| x.cure.as_ref()) else {
            continue;
        };
        let mut progress = 1;
        let mut rng = splitmix64(world.world_tick() ^ e.id as u64);
        if rng.is_multiple_of(100) {
            let [x, y, z] = e.pos.map(|v| v.floor() as i32);
            let mut found = 0;
            'scan: for dx in -4..4 {
                for dy in -4..4 {
                    for dz in -4..4 {
                        let p = BlockPos {
                            x: x.saturating_add(dx),
                            y: y.saturating_add(dy),
                            z: z.saturating_add(dz),
                        };
                        if let Some(meta) = world
                            .get_block(p)
                            .ok()
                            .and_then(state_to_block)
                            .and_then(blocks::block_meta)
                            && (meta.name == "iron_bars" || meta.name.ends_with("_bed"))
                        {
                            rng = splitmix64(rng);
                            progress += u32::from(rng % 10 < 3);
                            found += 1;
                            if found == 14 {
                                break 'scan;
                            }
                        }
                    }
                }
            }
        }
        done.push((e.id, cure.remaining.saturating_sub(progress), cure.player));
    }
    for (id, remaining, player) in done {
        if remaining > 0 {
            if let Some(c) = shard.mob_extra.get_mut(&id).and_then(|x| x.cure.as_mut()) {
                c.remaining = remaining;
            }
            continue;
        }
        // A fresh network ID forces a remove/spawn pair for the changed type.
        let Some(old) = shard.remove_entity(id) else {
            continue;
        };
        let Ok(new_id) = shard.spawn_entity(EntityTypeId::VILLAGER, old.dimension, old.pos) else {
            continue;
        };
        if let Some(e) = shard.get_mut(new_id) {
            e.yaw = old.yaw;
            e.custom_name = old.custom_name;
            e.data.set_custom_name(e.custom_name.clone(), false);
            if let EntityKindState::Mob(old_brain) = old.kind {
                set_mob_baby(e, old_brain.is_baby);
                if let EntityKindState::Mob(b) = &mut e.kind {
                    b.persistent = true;
                    if old_brain.villager.is_some() {
                        b.villager = old_brain.villager;
                    }
                    if let Some(v) = &mut b.villager {
                        record_gossip(v, player, GossipKind::MajorPositive, 20);
                        record_gossip(v, player, GossipKind::MinorPositive, 25);
                        e.data
                            .set_villager_data(v.biome_type, v.profession, v.level);
                    }
                }
            }
        }
        shard.apply_effect(new_id, ActiveEffect::new(EffectId::NAUSEA, 200, 0));
    }
}

pub(super) fn tick_villager(
    ent: &mut EntityInstance,
    extra: &mut entities::MobExtraState,
    snaps: &[TargetSnap],
    world: &dyn WorldAccess,
    pending_gossip_pairs: &mut Vec<(i32, i32)>,
    pending_golem_checks: &mut Vec<i32>,
) -> Option<[f64; 3]> {
    let world_tick = world.world_tick();
    let day_time = world.day_time() % 24_000;
    let ent_id = ent.id;
    let ent_pos = ent.pos;
    let mut flee_from = None;
    extra.brain.sense(Sensor::Hostiles, world_tick, || {
        snaps
            .iter()
            .filter(|s| {
                s.alive
                    && matches!(
                        s.type_id,
                        EntityTypeId::ZOMBIE
                            | EntityTypeId::HUSK
                            | EntityTypeId::DROWNED
                            | EntityTypeId::ZOMBIE_VILLAGER
                            | EntityTypeId::VINDICATOR
                            | EntityTypeId::PILLAGER
                            | EntityTypeId::EVOKER
                            | EntityTypeId::RAVAGER
                            | EntityTypeId::VEX
                    )
                    && dist_sq_3d(s.pos, ent_pos) <= 64.0
            })
            .min_by(|a, b| dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos)))
            .map(|e| e.id)
    });
    let nearest_threat = extra
        .brain
        .recall(MemoryModuleType::NearestHostile, world_tick)
        .and_then(|id| {
            snaps
                .iter()
                .find(|p| p.alive && p.id == id && dist_sq_3d(p.pos, ent_pos) <= 64.0)
        })
        .copied();
    let nearest_peer = snaps
        .iter()
        .filter(|s| {
            s.alive
                && s.id != ent_id
                && s.type_id == EntityTypeId::VILLAGER
                && !s.is_baby
                && dist_sq_3d(s.pos, ent_pos) <= 25.0
        })
        .min_by(|a, b| dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos)))
        .copied();
    if let Some(threat) = nearest_threat {
        flee_from = Some(threat.pos);
    }
    if let EntityKindState::Mob(ref mut brain) = ent.kind {
        if nearest_threat.is_some() {
            brain.panic_ticks = brain.panic_ticks.max(60);
        }
        if let Some(ref mut v) = brain.villager {
            extra.brain.activity = if brain.panic_ticks > 0 {
                Activity::Panic
            } else {
                brain::Brain::schedule(day_time, brain.is_baby)
            };
            // Daily 24000t gossip decay (`GossipContainer.decay`).
            if world_tick > 0 && world_tick.is_multiple_of(24_000) {
                decay_villager_gossips(v);
            }

            // Twice-daily work schedule restock (morning >= 2000, afternoon >= 6000).
            let day_num = world.day_time() / 24_000;
            if !brain.is_baby
                && !v.is_wandering_trader
                && v.workstation_pos.is_some()
                && extra.brain.activity == Activity::Work
                && (extra.villager_last_restock_day_time == 0
                    || world
                        .day_time()
                        .saturating_sub(extra.villager_last_restock_day_time)
                        >= 4_000)
                && restock_villager(v, day_num)
            {
                extra.villager_last_restock_day_time = world.day_time().max(1);
            }

            // Sleep in claimed bed at night.
            let is_night = extra.brain.activity == Activity::Rest;
            if is_night
                && v.bed_pos
                    .is_some_and(|p| dist_sq_3d(ent_pos, site_center(p)) < 4.0)
                && nearest_threat.is_none()
            {
                if !v.is_sleeping {
                    v.is_sleeping = true;
                    ent.pose = EntityPose::Sleeping;
                    ent.data
                        .set(data_idx::POSE, EntityDataValue::Pose(EntityPose::Sleeping));
                }
            } else if v.is_sleeping {
                v.is_sleeping = false;
                ent.pose = EntityPose::Standing;
                ent.data
                    .set(data_idx::POSE, EntityDataValue::Pose(EntityPose::Standing));
            }

            if let Some(peer) = nearest_peer
                && !brain.is_baby
                && !v.is_wandering_trader
                && ((v.last_gossip_tick == 0 && world_tick >= 200)
                    || (v.last_gossip_tick > 0
                        && world_tick.saturating_sub(v.last_gossip_tick) >= 1200))
            {
                v.last_gossip_tick = world_tick.max(1);
                pending_gossip_pairs.push((ent_id, peer.id));
            }
            let ready_cooldown = v.last_golem_detect_tick == 0
                || world_tick.saturating_sub(v.last_golem_detect_tick)
                    >= IRON_GOLEM_SPAWN_COOLDOWN_TICKS;
            if !brain.is_baby
                && !v.is_wandering_trader
                && (v.bed_pos.is_some() || v.workstation_pos.is_some())
                && (brain.panic_ticks > 0 || !v.gossips.is_empty() || v.last_gossip_tick > 0)
                && ready_cooldown
            {
                pending_golem_checks.push(ent_id);
            }
        }
    }

    flee_from
}
