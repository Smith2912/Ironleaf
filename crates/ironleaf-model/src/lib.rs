//! Original domain contracts v0.1, independent of Minecraft registry numbers.
pub const CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

/// Original internal identity; never a Java or Bedrock registry number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockState(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldError {
    Unavailable,
    Capacity,
}

/// Reads never load chunks; writes fail atomically and return previous state.
pub trait BlockWorld {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError>;
    fn set_block(
        &mut self,
        position: BlockPos,
        state: BlockState,
    ) -> Result<BlockState, WorldError>;
}
