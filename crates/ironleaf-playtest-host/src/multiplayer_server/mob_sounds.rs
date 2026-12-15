//! Send positional sound events using the client's own sound definitions.
//! There is one transient motion history per simulated mob, independent of
//! the number of listeners. Audio never competes with a busy terrain queue.
use super::{
    BTreeMap, ClientboundMultiplayer, EntityKindState, EntityTypeId, MAX_OUTBOUND_QUEUE_FRAMES,
    PlayerSessionState, SoundHolder, SoundSource, VanillaDimensionId as Dim,
    encode_multiplayer_frame,
};
use ironleaf_integration::world_runtime::WorldRuntime;
use ironleaf_sim::{
    entities::{EntityCategory, EntityInstance},
    mob_behaviors::splitmix64,
};

#[derive(Debug, Default, Clone)]
pub(super) struct Limits {
    next_step: u64,
    next_call: u64,
    next_hurt: u64,
    next_action: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cue {
    Ambient { wet: bool },
    Step,
    Swim,
    Hurt,
    Death,
    Action(&'static str),
}

impl Limits {
    fn channel(&mut self, cue: Cue) -> (&mut u64, u64) {
        match cue {
            Cue::Ambient { .. } => (&mut self.next_call, 14),
            Cue::Step | Cue::Swim => (&mut self.next_step, 4),
            Cue::Hurt | Cue::Death => (&mut self.next_hurt, 2),
            Cue::Action(_) => (&mut self.next_action, 1),
        }
    }
}

#[derive(Default)]
pub(super) struct Tracker {
    tracks: BTreeMap<(Dim, i32), Track>,
}

struct Track {
    tick: u64,
    position: [f64; 3],
    health: f32,
    distance: f64,
    next_call: u64,
    primed: bool,
    ranged: u16,
    melee: u8,
}

impl Track {
    fn observe(&mut self, mob: &EntityInstance, tick: u64, seed: u64) -> Option<Cue> {
        self.tick = tick;
        let [x, y, z] = std::mem::replace(&mut self.position, mob.pos);
        let hurt = std::mem::replace(&mut self.health, mob.health) > mob.health;
        if let EntityKindState::Mob(brain) = &mob.kind {
            let swelling = mob.type_id == EntityTypeId::CREEPER && brain.creeper_swell > 0;
            let start = !std::mem::replace(&mut self.primed, swelling) && swelling;
            let ranged = std::mem::replace(&mut self.ranged, brain.ranged_cooldown);
            let melee = std::mem::replace(&mut self.melee, brain.attack_cooldown);
            if start {
                return Some(Cue::Action("entity.creeper.primed"));
            }
            if brain.ranged_cooldown > ranged
                && let Some(key) = shot(mob.type_id)
            {
                return Some(Cue::Action(key));
            }
            if brain.attack_cooldown > melee
                && let Some(key) = strike(mob.type_id)
            {
                return Some(Cue::Action(key));
            }
        }
        if hurt {
            self.next_call = tick.saturating_add(80);
            return Some(Cue::Hurt);
        }
        if tick >= self.next_call {
            self.next_call = tick.saturating_add(140 + seed % 161);
            return Some(Cue::Ambient { wet: mob.in_water });
        }
        let dx = x - mob.pos[0];
        let dz = z - mob.pos[2];
        let d2 = dx * dx + dz * dz;
        if mob.riding_entity_id.is_some()
            || (!mob.on_ground && !mob.in_water)
            || (y - mob.pos[1]).abs() > 1.0
            || d2 > 1.0
        {
            self.distance = 0.0;
            return None;
        }
        if d2 > 0.0001 {
            self.distance += d2.sqrt();
            let stride = if mob.in_water { 1.6 } else { 1.0 };
            if self.distance >= stride {
                self.distance -= stride;
                return Some(if mob.in_water { Cue::Swim } else { Cue::Step });
            }
        }
        None
    }
}

// A cooldown also covers self-healing for witches. Do not treat a change
// to that timer as evidence that a potion was thrown.
fn shot(ty: EntityTypeId) -> Option<&'static str> {
    Some(match ty {
        EntityTypeId::SKELETON
        | EntityTypeId::STRAY
        | EntityTypeId::BOGGED
        | EntityTypeId::PARCHED => "entity.skeleton.shoot",
        EntityTypeId::PILLAGER => "item.crossbow.shoot",
        EntityTypeId::BLAZE => "entity.blaze.shoot",
        EntityTypeId::BREEZE => "entity.breeze.shoot",
        EntityTypeId::DROWNED => "entity.drowned.shoot",
        EntityTypeId::GHAST => "entity.ghast.shoot",
        EntityTypeId::SHULKER => "entity.shulker.shoot",
        EntityTypeId::SNOW_GOLEM => "entity.snow_golem.shoot",
        EntityTypeId::WITHER => "entity.wither.shoot",
        _ => return None,
    })
}

fn strike(ty: EntityTypeId) -> Option<&'static str> {
    Some(match ty {
        EntityTypeId::AXOLOTL => "entity.axolotl.attack",
        EntityTypeId::CREAKING => "entity.creaking.attack",
        EntityTypeId::DOLPHIN => "entity.dolphin.attack",
        EntityTypeId::FOX => "entity.fox.bite",
        EntityTypeId::HOGLIN => "entity.hoglin.attack",
        EntityTypeId::IRON_GOLEM => "entity.iron_golem.attack",
        EntityTypeId::PANDA => "entity.panda.bite",
        EntityTypeId::RAVAGER => "entity.ravager.attack",
        EntityTypeId::SLIME => "entity.slime.attack",
        EntityTypeId::WARDEN => "entity.warden.attack_impact",
        EntityTypeId::ZOGLIN => "entity.zoglin.attack",
        _ => return None,
    })
}

// Resolve identifiers only for an audible event. A few registry names
// differ from the corresponding entity type or are shared between mobs.
fn location(ty: EntityTypeId, cue: Cue) -> Option<String> {
    let meta = ty.meta().filter(|m| m.mob)?;
    let voice = match meta.name {
        "mooshroom" => "cow",
        "cave_spider" => "spider",
        "trader_llama" => "llama",
        "giant" => "zombie",
        "pufferfish" => "puffer_fish",
        name => name,
    };
    let event = match cue {
        Cue::Action(key) => key,
        Cue::Swim => match voice {
            "cod" | "salmon" | "tadpole" | "tropical_fish" | "puffer_fish" => "entity.fish.swim",
            "axolotl" | "dolphin" | "drowned" | "nautilus" | "zombie_nautilus"
            | "skeleton_horse" | "turtle" => return Some(format!("minecraft:entity.{voice}.swim")),
            _ => "entity.generic.swim",
        },
        Cue::Step => match voice {
            "horse" | "donkey" | "mule" | "skeleton_horse" | "zombie_horse" => "entity.horse.step",
            "armadillo" | "bogged" | "camel_husk" | "copper_golem" | "creaking" | "endermite"
            | "frog" | "panda" | "parched" | "parrot" | "piglin_brute" | "polar_bear"
            | "silverfish" | "sniffer" | "strider" | "zoglin" | "cow" | "sheep" | "pig"
            | "chicken" | "llama" | "wolf" | "goat" | "camel" | "zombie" | "husk" | "drowned"
            | "zombie_villager" | "spider" | "skeleton" | "stray" | "wither_skeleton"
            | "iron_golem" | "piglin" | "hoglin" | "ravager" | "warden" => {
                return Some(format!("minecraft:entity.{voice}.step"));
            }
            "turtle" => "entity.turtle.shamble",
            "creeper" | "villager" | "wandering_trader" | "witch" | "pillager" | "vindicator"
            | "evoker" | "enderman" | "cat" | "fox" | "zombified_piglin" | "illusioner"
            | "ocelot" => "block.grass.step",
            _ => return None,
        },
        Cue::Ambient { wet } => match voice {
            "allay" => "entity.allay.ambient_without_item",
            "axolotl" if wet => "entity.axolotl.idle_water",
            "axolotl" => "entity.axolotl.idle_air",
            "breeze" => "entity.breeze.idle_ground",
            "sniffer" => "entity.sniffer.idle",
            "turtle" if !wet => "entity.turtle.ambient_land",
            "guardian" | "elder_guardian" | "nautilus" | "zombie_nautilus" if !wet => {
                return Some(format!("minecraft:entity.{voice}.ambient_land"));
            }
            "dolphin" | "drowned" | "skeleton_horse" if wet => {
                return Some(format!("minecraft:entity.{voice}.ambient_water"));
            }
            // These mobs have no periodic call. In particular, a creeper
            // should be quiet until it moves, takes damage or starts to swell.
            "bee" | "copper_golem" | "creeper" | "iron_golem" | "magma_cube" | "puffer_fish"
            | "slime" | "sulfur_cube" | "tadpole" | "turtle" => return None,
            _ => return Some(format!("minecraft:entity.{voice}.ambient")),
        },
        Cue::Hurt if voice == "creaking" => "entity.generic.hurt",
        Cue::Hurt => return Some(format!("minecraft:entity.{voice}.hurt")),
        Cue::Death => return Some(format!("minecraft:entity.{voice}.death")),
    };
    Some(format!("minecraft:{event}"))
}

struct Event {
    entity_id: i32,
    dimension: Dim,
    position: [f64; 3],
    ty: EntityTypeId,
    cue: Cue,
    seed: u64,
}

impl Event {
    fn frame(&self) -> Option<Vec<u8>> {
        let [x, y, z] = self.position.map(|v| (v * 8.0).round() as i32);
        let hostile = self.ty.meta()?.category == EntityCategory::Monster;
        let volume = match self.cue {
            Cue::Step => 0.18,
            Cue::Swim => 0.28,
            Cue::Ambient { .. } if !hostile => 0.45,
            _ => 0.9,
        };
        encode_multiplayer_frame(&ClientboundMultiplayer::Sound {
            sound: SoundHolder::Direct {
                location: location(self.ty, self.cue)?,
                fixed_range: None,
            },
            source: if hostile {
                SoundSource::Hostile
            } else {
                SoundSource::Neutral
            },
            x_scaled_8: x,
            y_scaled_8: y,
            z_scaled_8: z,
            volume,
            pitch: 0.94 + (self.seed % 13) as f32 * 0.01,
            seed: self.seed as i64,
        })
        .ok()
    }

    fn send(self, players: &mut BTreeMap<i32, PlayerSessionState>, tick: u64) -> usize {
        let mut sent = 0;
        let mut frame = None;
        for p in players.values_mut() {
            if p.dimension != self.dimension
                || p.pending_disconnect
                || p.outbound.len() >= MAX_OUTBOUND_QUEUE_FRAMES / 2
            {
                continue;
            }
            let [dx, dy, dz] = std::array::from_fn(|i| self.position[i] - p.position[i]);
            if dx * dx + dy * dy + dz * dz > 16.0 * 16.0 {
                continue;
            }
            if !p.received_terrain(self.position)
                || !(p.view.knows(self.entity_id)
                    || (self.cue == Cue::Death && p.view.just_removed(self.entity_id)))
            {
                continue;
            }
            let (next, interval) = p.sound_limits.channel(self.cue);
            if tick < *next {
                continue;
            }
            if frame.is_none() {
                let Some(encoded) = self.frame() else { break };
                frame = Some(encoded);
            }
            if let Some(encoded) = &frame
                && p.push_entity_frame(encoded)
            {
                *p.sound_limits.channel(self.cue).0 = tick.saturating_add(interval);
                sent += 1;
            }
        }
        sent
    }
}

impl Tracker {
    pub(super) fn tick(
        &mut self,
        rt: &WorldRuntime,
        players: &mut BTreeMap<i32, PlayerSessionState>,
        tick: u64,
    ) -> usize {
        let mut sent = 0;
        for dim in [Dim::Overworld, Dim::Nether, Dim::End] {
            if !players
                .values()
                .any(|p| p.dimension == dim && !p.pending_disconnect)
            {
                continue;
            }
            let shard = &rt.dim_runtime(dim).entities;
            for &(entity_id, ty, position) in shard.mob_deaths() {
                sent += Event {
                    entity_id,
                    dimension: dim,
                    ty,
                    position,
                    cue: Cue::Death,
                    seed: splitmix64(tick ^ position[0].to_bits()),
                }
                .send(players, tick);
            }
            let store = rt.dimensions.store(dim);
            for mob in shard.entities() {
                if !mob.is_alive()
                    || mob.silent
                    || !mob.meta().mob
                    || !store.is_loaded(super::visibility::chunk(mob.pos))
                {
                    continue;
                }
                let seed = splitmix64(tick ^ (mob.id as u64).rotate_left(32));
                let track = self.tracks.entry((dim, mob.id)).or_insert_with(|| Track {
                    tick,
                    position: mob.pos,
                    health: mob.health,
                    distance: 0.0,
                    next_call: tick.saturating_add(24 + seed % 100),
                    primed: false,
                    ranged: 0,
                    melee: 0,
                });
                if let Some(cue) = track.observe(mob, tick, seed) {
                    sent += Event {
                        entity_id: mob.id,
                        dimension: dim,
                        ty: mob.type_id,
                        position: mob.pos,
                        cue,
                        seed,
                    }
                    .send(players, tick);
                }
            }
        }
        self.tracks.retain(|_, track| track.tick == tick);
        for p in players.values_mut() {
            p.view.finish_audio();
        }
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mob_sound_ids_cover_the_roster_and_respect_quiet_species() {
        for m in &ironleaf_sim::entities::ENTITIES {
            for cue in [Cue::Hurt, Cue::Death] {
                assert_eq!(location(m.id, cue).is_some(), m.mob, "{}", m.name);
            }
        }
        let dry = Cue::Ambient { wet: false };
        let wet = Cue::Ambient { wet: true };
        for (ty, cue, key) in [
            (EntityTypeId::PARCHED, dry, "entity.parched.ambient"),
            (EntityTypeId::CAVE_SPIDER, Cue::Step, "entity.spider.step"),
            (
                EntityTypeId::PUFFERFISH,
                Cue::Hurt,
                "entity.puffer_fish.hurt",
            ),
            (EntityTypeId::MOOSHROOM, Cue::Death, "entity.cow.death"),
            (EntityTypeId::SNIFFER, dry, "entity.sniffer.idle"),
            (EntityTypeId::AXOLOTL, wet, "entity.axolotl.idle_water"),
            (EntityTypeId::DROWNED, wet, "entity.drowned.ambient_water"),
            (EntityTypeId::TURTLE, dry, "entity.turtle.ambient_land"),
            (EntityTypeId::SALMON, Cue::Swim, "entity.fish.swim"),
        ] {
            assert_eq!(location(ty, cue), Some(format!("minecraft:{key}")));
        }
        assert_eq!(location(EntityTypeId::TURTLE, wet), None);
        assert_eq!(location(EntityTypeId::CREEPER, dry), None);
        assert_eq!(location(EntityTypeId::IRON_GOLEM, dry), None);
        assert_eq!(shot(EntityTypeId::WITCH), None);
    }

    #[test]
    fn mob_attacks_sound_once_at_the_start_of_a_cooldown() -> Result<(), String> {
        for (ty, ranged, key) in [
            (EntityTypeId::SKELETON, true, "entity.skeleton.shoot"),
            (EntityTypeId::BLAZE, true, "entity.blaze.shoot"),
            (EntityTypeId::PILLAGER, true, "item.crossbow.shoot"),
            (EntityTypeId::IRON_GOLEM, false, "entity.iron_golem.attack"),
        ] {
            let mut mob = EntityInstance::new(
                1,
                [1; 16],
                ty,
                ironleaf_model::DimensionId::Overworld,
                [0.; 3],
            );
            let mut track = Track {
                tick: 0,
                position: mob.pos,
                health: mob.health,
                distance: 0.,
                next_call: 80,
                primed: false,
                ranged: 0,
                melee: 0,
            };
            for (tick, timer) in [0, 20, 19, 1, 0, 20].into_iter().enumerate() {
                let EntityKindState::Mob(brain) = &mut mob.kind else {
                    return Err("missing mob brain".to_owned());
                };
                if ranged {
                    brain.ranged_cooldown = u16::from(timer);
                } else {
                    brain.attack_cooldown = timer;
                }
                assert_eq!(
                    track.observe(&mob, tick as u64, 1),
                    (timer == 20).then_some(Cue::Action(key))
                );
            }
        }
        Ok(())
    }
}
