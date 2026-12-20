//! An immutable lower bound for a newly generated Overworld column.
//! All paths crossing a face are still resolved on the owning thread.
use super::*;
use crate::ChunkVersion;

const SIDES: [LightDirection; 4] = [
    LightDirection::North,
    LightDirection::South,
    LightDirection::West,
    LightDirection::East,
];

pub(crate) struct PreparedLight {
    // Even if the allocator reuses addresses, a weak reference keeps the
    // original allocation distinct. Arc::make_mut detaches it on an edit.
    source: ChunkVersion,
    sources: Box<ChunkSkyLightSources>,
    light: ChunkLightData,
}

impl PreparedLight {
    pub(crate) fn compute(store: &ChunkStore, chunk: ChunkPos) -> Option<Self> {
        if store.geometry() != DimensionGeometry::OVERWORLD {
            return None;
        }
        let sections = store.chunk_section_views(chunk)?;
        let empty =
            |s: &ChunkSectionView<'_>| matches!(s, ChunkSectionView::SingleValue(b) if b.0 == 0);
        let last = sections.iter().rposition(|s| !empty(s))?;
        let data = &sections[..=last];
        // A region with holes in its light storage needs the sparse sky
        // algorithm. Require an unbroken run of data sections from bedrock.
        if data.iter().any(empty) {
            return None;
        }
        let mut sources = Box::new(ChunkSkyLightSources::new(store.geometry().min_y));
        let light = ChunkLightData::compute_sections(
            store.geometry().min_y,
            data,
            true,
            &vanilla_light_shape_props,
            Some(&mut sources),
        );
        Some(Self {
            source: store.chunk_version(chunk)?,
            sources,
            light,
        })
    }

    pub(crate) fn install(
        self,
        engine: &mut ChunkLightEngine,
        store: &ChunkStore,
        chunk: ChunkPos,
    ) -> bool {
        let Some(sky) = engine.sky.as_ref() else {
            return false;
        };
        if engine.has_chunk(chunk)
            || engine.has_light_work()
            || engine.geometry != DimensionGeometry::OVERWORLD
            || engine.geometry != store.geometry()
            || !self.source.matches(store, chunk)
        {
            return false;
        }

        // In sparse columns an edge can propagate across a missing sky
        // section. Leave those (and disabled or unloaded neighbors) to
        // the ordinary solver. No state has changed on any fallback.
        let storage = &sky.storage;
        let bottom = storage.min_light_section_y;
        let top = bottom + self.light.layer_count() as i32;
        let gap = |p: ChunkPos, from| {
            let Some(&limit) = storage.top_sections.get(&p) else {
                return false;
            };
            (from..limit).any(|sy| !storage.layers.contains_key(&(p.x, sy, p.z)))
        };
        if gap(chunk, top) {
            return false;
        }
        for dir in SIDES {
            let (dx, _, dz) = dir.delta();
            let other = ChunkPos {
                x: chunk.x + dx,
                z: chunk.z + dz,
            };
            if engine.has_chunk(other) != store.is_loaded(other)
                || (engine.has_chunk(other)
                    && (!storage.light_on_in_column(other)
                        || !engine.block.storage.light_on_in_column(other)
                        || gap(other, bottom)))
            {
                return false;
            }
        }

        // Empty light-only layers above the highest data band still come
        // from the live neighborhood. The extra top layer is all sky.
        engine.initialize_with_sources(
            store,
            chunk,
            &vanilla_light_shape_props,
            Some(*self.sources),
        );
        engine.set_light_enabled(chunk, true);
        for i in 0..self.light.layer_count() {
            let key = (chunk.x, bottom + i as i32, chunk.z);
            if let Some(bytes) = self.light.block_layer(i)
                && let Some(dst) = engine.block.storage.layers.get_mut(&key)
            {
                *dst = DataLayer::from_bytes(*bytes);
            }
            if let Some(bytes) = self.light.sky_layer(i)
                && let Some(dst) = engine
                    .sky
                    .as_mut()
                    .and_then(|s| s.storage.layers.get_mut(&key))
            {
                *dst = DataLayer::from_bytes(*bytes);
            }
        }
        engine.block.storage.affected_columns.mark(chunk.x, chunk.z);

        // With no pending decreases, adding neighbors can only raise
        // these levels. Queue both directions of each face. Subsequent
        // crossings use the normal budget, attenuation and shape checks.
        engine.seed_neighbor_borders_into(chunk);
        for dir in SIDES {
            let (dx, _, dz) = dir.delta();
            let other = ChunkPos {
                x: chunk.x + dx,
                z: chunk.z + dz,
            };
            if engine.has_chunk(other) {
                seed_face(&mut engine.block, chunk, other, dir);
                if let Some(sky) = &mut engine.sky {
                    seed_face(sky, chunk, other, dir);
                }
            }
        }
        true
    }
}

fn seed_face(channel: &mut LightChannelState, from: ChunkPos, to: ChunkPos, dir: LightDirection) {
    let (dx, _, dz) = dir.delta();
    let storage = &channel.storage;
    for sy in storage.min_light_section_y..storage.max_light_section_y_excl {
        let Some(src) = storage.layers.get(&(from.x, sy, from.z)) else {
            continue;
        };
        if src.is_empty() {
            continue;
        }
        let Some(dst) = storage.layers.get(&(to.x, sy, to.z)) else {
            continue;
        };
        if storage.is_sky && dst.as_bytes() == &[0xff; LIGHT_LAYER_BYTES] {
            continue;
        }
        for ly in 0..16 {
            for offset in 0..16 {
                let x = if dx == 0 { offset } else { 15 * dx.max(0) };
                let z = if dz == 0 { offset } else { 15 * dz.max(0) };
                let level = src.get(x as usize, ly, z as usize);
                if level <= 1
                    || dst.get(((x + dx) & 15) as usize, ly, ((z + dz) & 15) as usize) >= level - 1
                {
                    continue;
                }
                let pos = BlockPos {
                    x: (from.x << 4) + x,
                    y: (sy << 4) + ly as i32,
                    z: (from.z << 4) + z,
                };
                channel
                    .increase_queue
                    .push_back(IncreaseQueueEntry::stored(pos, level, dir.bit()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::WorldError;

    fn block(name: &str) -> Result<BlockState, WorldError> {
        blocks::default_state_by_name(name)
            .map(|state| BlockState(state.0))
            .ok_or(WorldError::Unavailable)
    }

    #[test]
    fn prepared_light_rejects_stale_and_sparse_columns() -> Result<(), WorldError> {
        let mut store = ChunkStore::new(BlockState(0), 2, CHUNK_TOTAL_CELLS);
        let mut engine = ChunkLightEngine::new(DimensionGeometry::OVERWORLD, true);
        let pos = ChunkPos { x: -1, z: 0 };
        let mut p = BlockPos {
            x: -2,
            y: -64,
            z: 5,
        };
        store.load_chunk(pos)?;
        store.set_block(p, block("stone")?)?;
        let stale = PreparedLight::compute(&store, pos).ok_or(WorldError::Unavailable)?;
        store.set_block(p, block("glowstone")?)?;
        assert!(!stale.install(&mut engine, &store, pos));
        let before = PreparedLight::compute(&store, pos).ok_or(WorldError::Unavailable)?;
        assert!(store.unload_chunk(pos));
        store.load_chunk(pos)?;
        store.set_block(p, block("glowstone")?)?;
        assert!(!before.install(&mut engine, &store, pos));
        p.y = 90;
        store.set_block(p, block("stone")?)?;
        assert!(PreparedLight::compute(&store, pos).is_none());
        assert!(!engine.has_chunk(pos));
        assert!(!engine.has_light_work());
        Ok(())
    }

    #[test]
    fn prepared_light_matches_open_columns_and_lower_faces() -> Result<(), WorldError> {
        let mut store = ChunkStore::new(BlockState(0), 1, CHUNK_TOTAL_CELLS);
        let pos = ChunkPos { x: 0, z: 0 };
        store.load_chunk(pos)?;
        let slab = block("oak_slab")?;
        let stone = block("stone")?;
        for x in 0..16 {
            for z in 0..16 {
                let p = BlockPos { x, y: -64, z };
                match (x + z) % 4 {
                    0 => continue,
                    1 => store.set_block(p, slab)?,
                    2 => store.set_block(p, stone)?,
                    _ => store.set_block(BlockPos { y: -49, ..p }, stone)?,
                };
            }
        }
        let prepared = PreparedLight::compute(&store, pos).ok_or(WorldError::Unavailable)?;
        let mut live = ChunkLightEngine::new(DimensionGeometry::OVERWORLD, true);
        live.initialize_chunk(&store, pos, &vanilla_light_shape_props);
        assert_eq!(Some(prepared.sources.as_ref()), live.sky_sources(pos));
        assert_eq!(
            prepared.sources.get_lowest_source_y(0, 0),
            ChunkSkyLightSources::NEGATIVE_INFINITY
        );
        assert_eq!(prepared.sources.get_lowest_source_y(2, 0), -63);
        assert_eq!(prepared.sources.get_lowest_source_y(3, 0), -48);
        Ok(())
    }

    #[test]
    fn prepared_light_matches_live_borders_and_edits() -> Result<(), WorldError> {
        let air = BlockState(0);
        let stone = block("stone")?;
        let slab = block("oak_slab")?;
        let lamp = block("glowstone")?;
        let water = block("water")?;
        let leaves = block("oak_leaves")?;
        let mut store = ChunkStore::new(air, 9, CHUNK_TOTAL_CELLS);
        let mut live = ChunkLightEngine::new(DimensionGeometry::OVERWORLD, true);
        let mut staged = live.clone();
        // Install the middle last. Give all four faces different heights,
        // emission, attenuation and directional occlusion.
        let order = [
            (-1, 0),
            (0, -1),
            (1, 0),
            (0, 1),
            (-1, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (0, 0),
        ];
        let check = |live: &ChunkLightEngine, staged: &ChunkLightEngine| {
            for &pos in live.loaded_chunks() {
                assert!(
                    live.export_chunk_light(pos) == staged.export_chunk_light(pos),
                    "{pos:?}"
                );
                assert_eq!(live.sky_sources(pos), staged.sky_sources(pos));
            }
        };
        for (i, (cx, cz)) in order.into_iter().enumerate() {
            let pos = ChunkPos { x: cx, z: cz };
            store.load_chunk(pos)?;
            for z in cz * 16..cz * 16 + 16 {
                for x in cx * 16..cx * 16 + 16 {
                    let y = -55 + (x + 3 * z).rem_euclid(5);
                    store.set_block(BlockPos { x, y: -64, z }, stone)?;
                    store.set_block(BlockPos { x, y, z }, stone)?;
                    let state = match (x + z).rem_euclid(7) {
                        0 => slab,
                        1 => leaves,
                        2 => lamp,
                        _ => water,
                    };
                    let y = -45 + 2 * (i as i32);
                    store.set_block(BlockPos { x, y, z }, state)?;
                    store.set_block(BlockPos { x, y: -48, z }, water)?;
                }
            }
            live.load_chunk(&store, pos, vanilla_light_shape_props);
            let light = PreparedLight::compute(&store, pos).ok_or(WorldError::Unavailable)?;
            assert!(light.install(&mut staged, &store, pos), "{pos:?}");
            assert!((0..8192).any(|_| staged.advance_stream_light(&store, 63).is_some()));
            check(&live, &staged);
        }
        let p = BlockPos {
            x: 0,
            y: -38,
            z: 15,
        };
        for state in [lamp, stone, slab, air] {
            store.set_block(p, state)?;
            for engine in [&mut staged, &mut live] {
                engine.on_block_changed(&store, p, vanilla_light_shape_props);
                engine.run_light_updates(&store, vanilla_light_shape_props);
            }
            check(&live, &staged);
        }
        Ok(())
    }
}
