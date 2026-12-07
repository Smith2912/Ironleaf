//! Original bounded sparse storage for one dimension context.
//!
//! The 16-cell horizontal partition is an original policy, not a claim of
//! compatibility with a particular game release or persisted world format.

pub mod admitted_snapshot_export;
pub mod amplitude_plan;
pub mod blended_noise;
pub mod chunk_output;
pub mod chunk_output_envelope;
pub mod compensated_sum;
pub mod density_program;
pub mod flat;
pub mod generation;
pub mod java_numeric;
pub mod named_octave_seed;
pub mod noise_octaves;
pub mod normal_block_interpolation;
pub mod normal_corner_coordinates;
pub mod normal_corner_volume;
pub mod normal_deviation;
pub mod normal_factor;
pub mod normal_native_cavern_density;
pub mod normal_native_caves_context;
pub mod normal_native_sloped_cheese;
pub mod normal_noise;
pub mod normal_planar_terrain;
pub mod normal_spline_volume;
pub mod normal_surface_preview;
pub mod overworld_cave_entrances;
pub mod overworld_caves;
pub mod overworld_climate;
pub mod overworld_router;
pub mod overworld_shape;
pub mod overworld_sloped_cheese;
pub mod overworld_spaghetti2d;
pub mod overworld_terrain;
pub mod overworld_underground;
pub mod overworld_underground_inputs;
pub mod perlin_construction;
pub mod perlin_noise;
pub mod positional_random;
pub mod snapshot;
pub mod terrain_offset;
pub mod terrain_shape;
mod terrain_spline_core;
pub mod unadjusted_normal_construction;
pub mod unadjusted_normal_sampler;
pub mod unadjusted_normalization;
pub mod unadjusted_parameters;
pub mod world_random_state;
pub mod xoroshiro;

use std::{collections::BTreeMap, sync::Arc};

use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos, WorldError};

pub const CHUNK_WIDTH: i32 = 16;

/// Local horizontal coordinates, with the world's signed vertical coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalBlockPos {
    pub x: u8,
    pub y: i32,
    pub z: u8,
}

/// Euclidean partition ensures negative positions belong to the proper chunk.
pub fn chunk_position(position: BlockPos) -> ChunkPos {
    ChunkPos {
        x: position.x.div_euclid(CHUNK_WIDTH),
        z: position.z.div_euclid(CHUNK_WIDTH),
    }
}

pub fn local_position(position: BlockPos) -> LocalBlockPos {
    LocalBlockPos {
        x: position.x.rem_euclid(CHUNK_WIDTH) as u8,
        y: position.y,
        z: position.z.rem_euclid(CHUNK_WIDTH) as u8,
    }
}

/// An owned, ordered view of one loaded chunk at the time of capture.
/// Missing entries represent `default_state`; this is not a disk format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkSnapshot {
    pub position: ChunkPos,
    pub default_state: BlockState,
    pub entries: Vec<(LocalBlockPos, BlockState)>,
}

/// Bounded snapshot copying errors; existing snapshot_chunk remains unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotCaptureError {
    Unavailable,
    Capacity,
    AllocationCapacity,
}

/// Validation failures for the original in-memory snapshot policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotError {
    World(WorldError),
    InvalidLocalCoordinate {
        position: LocalBlockPos,
    },
    DuplicateEntry {
        position: LocalBlockPos,
    },
    DefaultStateMismatch {
        expected: BlockState,
        actual: BlockState,
    },
    RedundantDefaultEntry {
        position: LocalBlockPos,
    },
}

#[derive(Debug, Clone)]
pub struct ChunkStore {
    default_state: BlockState,
    max_chunks: usize,
    max_entries_per_chunk: usize,
    chunks: BTreeMap<ChunkPos, Arc<BTreeMap<LocalBlockPos, BlockState>>>,
}

impl ChunkStore {
    /// Limits include empty loaded chunks and non-default entries respectively.
    /// Zero limits are valid. Loading and writing never perform disk I/O.
    pub fn new(default_state: BlockState, max_chunks: usize, max_entries_per_chunk: usize) -> Self {
        Self {
            default_state,
            max_chunks,
            max_entries_per_chunk,
            chunks: BTreeMap::new(),
        }
    }

    pub fn default_state(&self) -> BlockState {
        self.default_state
    }

    pub fn loaded_chunks(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_loaded(&self, position: ChunkPos) -> bool {
        self.chunks.contains_key(&position)
    }

    /// Explicitly load an empty chunk. Returns false if already loaded.
    /// Existing contents survive repeated loads, even when capacity is full.
    pub fn load_chunk(&mut self, position: ChunkPos) -> Result<bool, WorldError> {
        if self.is_loaded(position) {
            return Ok(false);
        }
        if self.chunks.len() >= self.max_chunks {
            return Err(WorldError::Capacity);
        }
        self.chunks.insert(position, Arc::default());
        Ok(true)
    }

    /// Explicitly discard a loaded chunk and its contents; returns whether present.
    pub fn unload_chunk(&mut self, position: ChunkPos) -> bool {
        self.chunks.remove(&position).is_some()
    }

    pub fn snapshot_chunk(&self, position: ChunkPos) -> Option<ChunkSnapshot> {
        self.chunks.get(&position).map(|entries| ChunkSnapshot {
            position,
            default_state: self.default_state,
            entries: entries.iter().map(|(&key, &value)| (key, value)).collect(),
        })
    }

    pub fn entry_count(&self, position: ChunkPos) -> Option<usize> {
        self.chunks.get(&position).map(|entries| entries.len())
    }

    /// Count matching explicit entries without copying or enumerating implicit
    /// default cells. The complete loaded-entry shape is bounded before scanning.
    pub fn count_state_entries(
        &self,
        position: ChunkPos,
        state: BlockState,
        maximum_entries: usize,
    ) -> Result<usize, SnapshotCaptureError> {
        self.count_entries_matching(position, maximum_entries, |value| value == state)
    }

    /// Count explicit non-default entries in a single pass matching `predicate`
    /// without copying or enumerating implicit default cells.
    pub fn count_entries_matching(
        &self,
        position: ChunkPos,
        maximum_entries: usize,
        predicate: impl Fn(BlockState) -> bool,
    ) -> Result<usize, SnapshotCaptureError> {
        let entries = self
            .chunks
            .get(&position)
            .ok_or(SnapshotCaptureError::Unavailable)?;
        if entries.len() > maximum_entries {
            return Err(SnapshotCaptureError::Capacity);
        }
        Ok(entries.values().filter(|&&value| predicate(value)).count())
    }

    /// Count before fallible Vec reservation, then copy exact sorted entries.
    /// No mutation or I/O; BTree allocations are not involved in this capture.
    pub fn try_snapshot_chunk(
        &self,
        position: ChunkPos,
        maximum_entries: usize,
    ) -> Result<ChunkSnapshot, SnapshotCaptureError> {
        let entries = self
            .chunks
            .get(&position)
            .ok_or(SnapshotCaptureError::Unavailable)?;
        if entries.len() > maximum_entries {
            return Err(SnapshotCaptureError::Capacity);
        }
        let mut copied = Vec::new();
        copied
            .try_reserve_exact(entries.len())
            .map_err(|_| SnapshotCaptureError::AllocationCapacity)?;
        copied.extend(entries.iter().map(|(&position, &state)| (position, state)));
        Ok(ChunkSnapshot {
            position,
            default_state: self.default_state,
            entries: copied,
        })
    }

    /// Validate and atomically replace or load one chunk from an owned snapshot.
    /// Input entries may be unordered, but must be unique and non-default.
    /// All returned errors leave the store unchanged. This performs no disk I/O.
    pub fn restore_chunk(&mut self, snapshot: &ChunkSnapshot) -> Result<(), SnapshotError> {
        // Bound staging allocation independently of the caller-owned input size.
        if snapshot.entries.len() > self.max_entries_per_chunk {
            return Err(SnapshotError::World(WorldError::Capacity));
        }
        if snapshot.default_state != self.default_state {
            return Err(SnapshotError::DefaultStateMismatch {
                expected: self.default_state,
                actual: snapshot.default_state,
            });
        }
        if !self.is_loaded(snapshot.position) && self.chunks.len() >= self.max_chunks {
            return Err(SnapshotError::World(WorldError::Capacity));
        }
        let restored = if snapshot.entries.windows(2).all(|w| w[0].0 < w[1].0) {
            for &(position, state) in &snapshot.entries {
                if i32::from(position.x) >= CHUNK_WIDTH || i32::from(position.z) >= CHUNK_WIDTH {
                    return Err(SnapshotError::InvalidLocalCoordinate { position });
                }
                if state == self.default_state {
                    return Err(SnapshotError::RedundantDefaultEntry { position });
                }
            }
            snapshot.entries.iter().copied().collect()
        } else {
            let mut restored = BTreeMap::new();
            for &(position, state) in &snapshot.entries {
                if i32::from(position.x) >= CHUNK_WIDTH || i32::from(position.z) >= CHUNK_WIDTH {
                    return Err(SnapshotError::InvalidLocalCoordinate { position });
                }
                if state == self.default_state {
                    return Err(SnapshotError::RedundantDefaultEntry { position });
                }
                if restored.insert(position, state).is_some() {
                    return Err(SnapshotError::DuplicateEntry { position });
                }
            }
            restored
        };
        // The live store is touched only after validation of the entire snapshot.
        self.chunks.insert(snapshot.position, Arc::new(restored));
        Ok(())
    }
}

impl BlockWorld for ChunkStore {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        let chunk = self
            .chunks
            .get(&chunk_position(position))
            .ok_or(WorldError::Unavailable)?;
        Ok(chunk
            .get(&local_position(position))
            .copied()
            .unwrap_or(self.default_state))
    }

    fn set_block(
        &mut self,
        position: BlockPos,
        state: BlockState,
    ) -> Result<BlockState, WorldError> {
        let chunk = self
            .chunks
            .get_mut(&chunk_position(position))
            .ok_or(WorldError::Unavailable)?;
        let local = local_position(position);
        let previous = chunk.get(&local).copied().unwrap_or(self.default_state);
        if previous == state {
            return Ok(previous);
        }
        if state == self.default_state {
            Arc::make_mut(chunk).remove(&local);
        } else {
            // Updating a present entry consumes no additional capacity.
            // Check before mutation so policy failures preserve all contents.
            if !chunk.contains_key(&local) && chunk.len() >= self.max_entries_per_chunk {
                return Err(WorldError::Capacity);
            }
            Arc::make_mut(chunk).insert(local, state);
        }
        Ok(previous)
    }
}

#[cfg(test)]
mod restore_chunk_tests {
    use super::*;

    #[test]
    fn sorted_bulk_and_unsorted_restore_match_reads_and_error_precedence() {
        let air = BlockState(0);
        let stone = BlockState(1);
        let dirt = BlockState(2);
        let pos = ChunkPos { x: 0, z: 0 };
        let sorted_entries = vec![
            (LocalBlockPos { x: 0, y: 1, z: 0 }, stone),
            (LocalBlockPos { x: 1, y: 5, z: 2 }, dirt),
            (
                LocalBlockPos {
                    x: 15,
                    y: 64,
                    z: 15,
                },
                stone,
            ),
        ];
        let unsorted_entries = vec![
            (
                LocalBlockPos {
                    x: 15,
                    y: 64,
                    z: 15,
                },
                stone,
            ),
            (LocalBlockPos { x: 0, y: 1, z: 0 }, stone),
            (LocalBlockPos { x: 1, y: 5, z: 2 }, dirt),
        ];
        let mut s1 = ChunkStore::new(air, 1, 8);
        let mut s2 = ChunkStore::new(air, 1, 8);
        assert_eq!(
            s1.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: sorted_entries,
            }),
            Ok(())
        );
        assert_eq!(
            s2.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: unsorted_entries,
            }),
            Ok(())
        );
        assert_eq!(s1.snapshot_chunk(pos), s2.snapshot_chunk(pos));

        let bad_coord = LocalBlockPos { x: 16, y: 1, z: 0 };
        assert_eq!(
            s1.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: vec![(bad_coord, air)],
            }),
            Err(SnapshotError::InvalidLocalCoordinate {
                position: bad_coord
            })
        );
        assert_eq!(
            s1.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: vec![(LocalBlockPos { x: 2, y: 1, z: 0 }, air)],
            }),
            Err(SnapshotError::RedundantDefaultEntry {
                position: LocalBlockPos { x: 2, y: 1, z: 0 }
            })
        );
        let dup = LocalBlockPos { x: 3, y: 1, z: 0 };
        assert_eq!(
            s1.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: vec![(dup, stone), (dup, dirt)],
            }),
            Err(SnapshotError::DuplicateEntry { position: dup })
        );
        let mut small = ChunkStore::new(air, 1, 1);
        assert_eq!(
            small.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: vec![
                    (LocalBlockPos { x: 0, y: 1, z: 0 }, stone),
                    (LocalBlockPos { x: 0, y: 2, z: 0 }, stone),
                ],
            }),
            Err(SnapshotError::World(WorldError::Capacity))
        );
    }
}
