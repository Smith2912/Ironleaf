//! Run the tree placer against a bounded overlay so failed attempts leave saplings intact.
use super::*;
use ironleaf_model::{BlockPos, WorldAccess, WorldError};

struct TreeRegion<'a> {
    world: &'a dyn WorldAccess,
    seed: i64,
    center: ChunkPos,
    writes: BTreeMap<BlockPos, VanillaBlockState>,
    entities: Vec<BlockEntityRecord>,
    overflow: bool,
}

impl WorldGenRegion for TreeRegion<'_> {
    fn world_seed(&self) -> i64 {
        self.seed
    }
    fn min_y(&self) -> i32 {
        self.world.geometry().min_y
    }
    fn height(&self) -> usize {
        usize::from(self.world.geometry().height)
    }
    fn sea_level(&self) -> i32 {
        63
    }
    fn center_chunk(&self) -> ChunkPos {
        self.center
    }
    fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState {
        let pos = BlockPos { x, y, z };
        self.writes
            .get(&pos)
            .copied()
            .or_else(|| self.world.get_block(pos).ok())
            .unwrap_or(VanillaBlockState::AIR)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState) -> bool {
        if !self.in_bounds(x, y, z) || self.writes.len() >= 8192 {
            self.overflow = true;
            return false;
        }
        self.writes.insert(BlockPos { x, y, z }, state);
        true
    }
    fn get_biome(&self, _: i32, _: i32, _: i32) -> BiomeId {
        BiomeId(0)
    }
    fn get_height(&self, _: HeightmapType, x: i32, z: i32) -> i32 {
        (self.min_y()..=self.max_y())
            .rev()
            .find(|&y| !blocks::is_air(self.get_block(x, y, z)))
            .map_or(self.min_y(), |y| y + 1)
    }
    fn schedule_tick(&mut self, _: i32, _: i32, _: i32, _: VanillaBlockState) {}
    fn set_spawner(&mut self, _: i32, _: i32, _: i32, _: SpawnerEntity) {}
    fn set_loot_chest(&mut self, _: i32, _: i32, _: i32, _: LootTableId, _: i64) {}
    fn set_block_entity(&mut self, record: BlockEntityRecord) {
        if self.entities.len() < 64 {
            self.entities.push(record);
        } else {
            self.overflow = true;
        }
    }
}

pub fn grow_sapling(
    world: &mut dyn WorldAccess,
    pos: BlockPos,
    sapling: BlockId,
    seed: i64,
) -> Result<bool, WorldError> {
    use ConfiguredFeatureId as F;
    let state = world.get_block(pos)?;
    if blocks::state_to_block(state) != Some(sapling) {
        return Ok(false);
    }
    let Some(name) = blocks::block_meta(sapling).map(|b| b.name) else {
        return Ok(false);
    };
    let square = if matches!(
        name,
        "dark_oak_sapling" | "pale_oak_sapling" | "jungle_sapling" | "spruce_sapling"
    ) {
        [(0, 0), (-1, 0), (0, -1), (-1, -1)]
            .into_iter()
            .find_map(|(x, z)| {
                let origin = BlockPos {
                    x: pos.x + x,
                    z: pos.z + z,
                    ..pos
                };
                [(0, 0), (0, 1), (1, 0), (1, 1)]
                    .iter()
                    .all(|(dx, dz)| {
                        world
                            .get_block(BlockPos {
                                x: origin.x + dx,
                                z: origin.z + dz,
                                ..pos
                            })
                            .ok()
                            .and_then(blocks::state_to_block)
                            == Some(sapling)
                    })
                    .then_some(origin)
            })
    } else {
        None
    };
    let mut rng = WorldgenRandom::new_xoroshiro(seed);
    let feature = match name {
        "oak_sapling" if rng.next_float() < 0.1 => F::FancyOak,
        "oak_sapling" => F::Oak,
        "birch_sapling" => F::Birch,
        "acacia_sapling" => F::Acacia,
        "cherry_sapling" => F::Cherry,
        "azalea" | "flowering_azalea" => F::AzaleaTree,
        "spruce_sapling" if square.is_some() => {
            if rng.next_float() < 0.5 {
                F::MegaPine
            } else {
                F::MegaSpruce
            }
        }
        "spruce_sapling" => F::Spruce,
        "jungle_sapling" if square.is_some() => F::MegaJungleTree,
        "jungle_sapling" => F::JungleTreeNoVine,
        "dark_oak_sapling" if square.is_some() => F::DarkOak,
        "pale_oak_sapling" if square.is_some() => F::PaleOakBonemeal,
        "mangrove_propagule" => {
            if rng.next_float() < 0.85 {
                F::TallMangrove
            } else {
                F::Mangrove
            }
        }
        "poplar_sapling" => {
            [F::RedPoplar, F::OrangePoplar, F::YellowPoplar][(seed as u64 % 3) as usize]
        }
        _ => return Ok(false),
    };
    let BlockPos { x, y, z } = square.unwrap_or(pos);
    let mut region = TreeRegion {
        world,
        seed,
        center: ChunkPos {
            x: x >> 4,
            z: z >> 4,
        },
        writes: BTreeMap::new(),
        entities: Vec::new(),
        overflow: false,
    };
    let size = if square.is_some() { 2 } else { 1 };
    for dx in 0..size {
        for dz in 0..size {
            let replacement = if blocks::is_waterlogged(state) {
                blocks::fluid_to_block_state(FluidId::WATER, 8, false)
            } else {
                VanillaBlockState::AIR
            };
            region.set_block(x + dx, y, z + dz, replacement);
        }
    }
    if !placers::place_configured_feature(
        feature,
        &mut region,
        &mut rng,
        &mut FeatureEvalContext::new(),
        [x, y, z],
    ) || region.overflow
    {
        return Ok(false);
    }
    let TreeRegion {
        writes, entities, ..
    } = region;
    let mut applied = Vec::new();
    for (p, s) in writes {
        match world.set_block(p, s) {
            Ok(old) => applied.push((p, old)),
            Err(err) => {
                for (p, old) in applied.into_iter().rev() {
                    world.set_block(p, old)?;
                }
                return Err(err);
            }
        }
    }
    for record in entities {
        world.set_block_entity(record)?;
    }
    Ok(true)
}
