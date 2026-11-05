//! Inactive authored layout only: no actors, starter items, ledger, or fresh-store authority.
//! The caller must bind all seven item/state roles and derive custody from the actual world.
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

pub const SPAWNS: [BlockPos; 2] = [BlockPos { x: 7, y: 1, z: 7 }, BlockPos { x: 9, y: 1, z: 7 }];
pub const TABLE: BlockPos = BlockPos { x: 8, y: 1, z: 9 };
pub const LOGS: [BlockPos; 4] = [
    BlockPos { x: 6, y: 1, z: 10 },
    BlockPos { x: 7, y: 1, z: 10 },
    BlockPos { x: 8, y: 1, z: 10 },
    BlockPos { x: 9, y: 1, z: 10 },
];
pub const STONE: [BlockPos; 6] = [
    BlockPos { x: 5, y: 1, z: 12 },
    BlockPos { x: 6, y: 1, z: 12 },
    BlockPos { x: 7, y: 1, z: 12 },
    BlockPos { x: 8, y: 1, z: 12 },
    BlockPos { x: 9, y: 1, z: 12 },
    BlockPos { x: 10, y: 1, z: 12 },
];

#[derive(Clone, Copy)]
pub struct YardStates {
    pub air: BlockState,
    pub protected: BlockState,
    pub log: BlockState,
    pub stone: BlockState,
    pub table: BlockState,
}

/// Constructs only a bounded snapshot. Its fixed-size Vec allocation may panic
/// on allocation failure. It does not establish native IDs or durable custody.
pub fn fresh_layout(states: YardStates) -> Option<ChunkSnapshot> {
    let all = [
        states.air,
        states.protected,
        states.log,
        states.stone,
        states.table,
    ];
    if all
        .iter()
        .enumerate()
        .any(|(i, state)| all[..i].contains(state))
    {
        return None;
    }
    let mut entries = Vec::with_capacity(266);
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, states.protected));
        }
    }
    for (position, state) in LOGS
        .into_iter()
        .map(|p| (p, states.log))
        .chain(STONE.into_iter().map(|p| (p, states.stone)))
    {
        entries.push((
            LocalBlockPos {
                x: position.x as u8,
                y: position.y,
                z: position.z as u8,
            },
            state,
        ));
    }
    entries.sort_unstable_by_key(|(position, _)| *position);
    Some(ChunkSnapshot {
        position: ChunkPos { x: 0, z: 0 },
        default_state: states.air,
        entries,
    })
}
