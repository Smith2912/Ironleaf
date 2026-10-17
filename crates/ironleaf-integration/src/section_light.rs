//! Original resident block-light fixed point; no wire or skylight semantics.
use crate::session::WorldSession;
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};

pub const LIGHT_CELLS: usize = 4096;
pub const MAXIMUM_LIGHT_MAPPINGS: usize = 4096;
pub const LIGHT_COMPARISONS: usize = 16_777_216;
pub const LIGHT_RELAXATIONS: usize = 393_216;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightMapping {
    pub state: BlockState,
    pub emission: u8,
    pub attenuation: u8,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightCatalogLimits {
    pub maximum_entries: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightLimits {
    pub maximum_cells: usize,
    pub maximum_comparisons: usize,
    pub maximum_relaxations: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightCredits {
    pub cells: usize,
    pub comparisons: usize,
    pub relaxations: usize,
}
/// Face order -X,+X,-Y,+Y,-Z,+Z. These are caller-supplied historical inputs.
#[derive(Debug, Clone, Copy)]
pub struct BoundaryLight<'a> {
    pub faces: [&'a [u8; 256]; 6],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightError {
    InvalidLimits,
    MappingLimit,
    DuplicateState(BlockState),
    InvalidEmission,
    InvalidAttenuation,
    BoundaryValue,
    CoordinateOverflow,
    NotLoaded,
    CellLimit,
    ComparisonLimit,
    RelaxationLimit,
    WorkLimit,
    UnmappedState(BlockState),
    World(WorldError),
    AllocationCapacity,
    SizeOverflow,
}
#[derive(Debug)]
pub struct LightCatalog {
    entries: Vec<LightMapping>,
}
impl LightCatalog {
    pub fn new(entries: &[LightMapping], limits: LightCatalogLimits) -> Result<Self, LightError> {
        if limits.maximum_entries > MAXIMUM_LIGHT_MAPPINGS {
            return Err(LightError::InvalidLimits);
        }
        if entries.len() > limits.maximum_entries {
            return Err(LightError::MappingLimit);
        }
        for (index, entry) in entries.iter().enumerate() {
            if entry.emission > 15 {
                return Err(LightError::InvalidEmission);
            }
            if !(1..=15).contains(&entry.attenuation) {
                return Err(LightError::InvalidAttenuation);
            }
            if entries[..index].iter().any(|old| old.state == entry.state) {
                return Err(LightError::DuplicateState(entry.state));
            }
        }
        let mut copied = Vec::new();
        copied
            .try_reserve_exact(entries.len())
            .map_err(|_| LightError::AllocationCapacity)?;
        copied.extend_from_slice(entries);
        Ok(Self { entries: copied })
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    fn get(&self, state: BlockState) -> Option<Properties> {
        self.entries
            .iter()
            .find(|entry| entry.state == state)
            .map(|entry| Properties {
                emission: entry.emission,
                attenuation: entry.attenuation,
            })
    }
}
#[derive(Clone, Copy)]
struct Properties {
    emission: u8,
    attenuation: u8,
}
/// Session/catalog are immutable for this result's lifetime. Boundary values
/// were supplied separately and do not prove current external-neighbor state.
#[derive(Debug)]
pub struct SectionLight<'a> {
    _session: &'a WorldSession,
    _catalog: &'a LightCatalog,
    cells: Vec<u8>,
    chunk: ChunkPos,
    base_y: i32,
    world_step: u64,
    chunk_revision: u64,
    processed_cells: usize,
    relaxations: usize,
}
impl SectionLight<'_> {
    pub fn cells(&self) -> &[u8] {
        &self.cells
    }
    pub fn get(&self, index: usize) -> Option<u8> {
        self.cells.get(index).copied()
    }
    pub fn chunk(&self) -> ChunkPos {
        self.chunk
    }
    pub fn base_y(&self) -> i32 {
        self.base_y
    }
    pub fn world_step(&self) -> u64 {
        self.world_step
    }
    pub fn chunk_revision(&self) -> u64 {
        self.chunk_revision
    }
    pub fn processed_cells(&self) -> usize {
        self.processed_cells
    }
    pub fn relaxations(&self) -> usize {
        self.relaxations
    }
}
fn reserve<T>(count: usize) -> Result<Vec<T>, LightError> {
    let mut value = Vec::new();
    value
        .try_reserve_exact(count)
        .map_err(|_| LightError::AllocationCapacity)?;
    Ok(value)
}
// Private ring: each queued index has pending=true, so at most 4096 distinct
// entries exist. A pop clears pending before propagation. Every push is caused
// by a strict 0..15 increase, including initial seeds: at most 61440 total.
fn enqueue(
    index: usize,
    pending: &mut [bool],
    ring: &mut [usize],
    tail: &mut usize,
    queued: &mut usize,
) {
    if !pending[index] {
        pending[index] = true;
        ring[*tail] = index;
        *tail = (*tail + 1) % LIGHT_CELLS;
        *queued += 1;
    }
}
pub fn solve_section_light<'a>(
    session: &'a WorldSession,
    catalog: &'a LightCatalog,
    chunk: ChunkPos,
    base_y: i32,
    boundary: BoundaryLight<'_>,
    limits: LightLimits,
    credits: &mut LightCredits,
) -> Result<SectionLight<'a>, LightError> {
    if limits.maximum_cells > LIGHT_CELLS
        || limits.maximum_comparisons > LIGHT_COMPARISONS
        || limits.maximum_relaxations > LIGHT_RELAXATIONS
    {
        return Err(LightError::InvalidLimits);
    }
    if limits.maximum_cells < LIGHT_CELLS {
        return Err(LightError::CellLimit);
    }
    if limits.maximum_comparisons < LIGHT_COMPARISONS {
        return Err(LightError::ComparisonLimit);
    }
    if limits.maximum_relaxations < LIGHT_RELAXATIONS {
        return Err(LightError::RelaxationLimit);
    }
    if boundary
        .faces
        .iter()
        .any(|face| face.iter().any(|value| *value > 15))
    {
        return Err(LightError::BoundaryValue);
    }
    let x0 = chunk
        .x
        .checked_mul(16)
        .ok_or(LightError::CoordinateOverflow)?;
    let z0 = chunk
        .z
        .checked_mul(16)
        .ok_or(LightError::CoordinateOverflow)?;
    x0.checked_add(15).ok_or(LightError::CoordinateOverflow)?;
    z0.checked_add(15).ok_or(LightError::CoordinateOverflow)?;
    base_y
        .checked_add(15)
        .ok_or(LightError::CoordinateOverflow)?;
    let chunk_revision = session
        .resident(chunk)
        .ok_or(LightError::NotLoaded)?
        .revision();
    if credits.cells < LIGHT_CELLS
        || credits.comparisons < LIGHT_COMPARISONS
        || credits.relaxations < LIGHT_RELAXATIONS
    {
        return Err(LightError::WorkLimit);
    }
    let mut properties = reserve::<Properties>(LIGHT_CELLS)?;
    let mut cells = reserve::<u8>(LIGHT_CELLS)?;
    let mut pending = reserve::<bool>(LIGHT_CELLS)?;
    let mut ring = reserve::<usize>(LIGHT_CELLS)?;
    cells.resize(LIGHT_CELLS, 0);
    pending.resize(LIGHT_CELLS, false);
    ring.resize(LIGHT_CELLS, 0);
    credits.cells -= LIGHT_CELLS;
    credits.comparisons -= LIGHT_COMPARISONS;
    credits.relaxations -= LIGHT_RELAXATIONS;
    for y in 0..16_i32 {
        for z in 0..16_i32 {
            for x in 0..16_i32 {
                let state = session
                    .block(BlockPos {
                        x: x0 + x,
                        y: base_y + y,
                        z: z0 + z,
                    })
                    .map_err(LightError::World)?;
                properties.push(catalog.get(state).ok_or(LightError::UnmappedState(state))?);
            }
        }
    }
    let mut head = 0;
    let mut tail = 0;
    let mut queued = 0;
    // Own emission and all applicable boundary contributions merge into one
    // initial increase per cell. Incoming light loses DESTINATION attenuation.
    for index in 0..LIGHT_CELLS {
        let x = index % 16;
        let z = (index / 16) % 16;
        let y = index / 256;
        let p = properties[index];
        let mut level = p.emission;
        let faces = [x == 0, x == 15, y == 0, y == 15, z == 0, z == 15];
        let offsets = [
            z + 16 * y,
            z + 16 * y,
            x + 16 * z,
            x + 16 * z,
            x + 16 * y,
            x + 16 * y,
        ];
        for face in 0..6 {
            if faces[face] {
                level =
                    level.max(boundary.faces[face][offsets[face]].saturating_sub(p.attenuation));
            }
        }
        if level > 0 {
            cells[index] = level;
            enqueue(index, &mut pending, &mut ring, &mut tail, &mut queued);
        }
    }
    let mut processed_cells = 0;
    let mut relaxations = LIGHT_CELLS * 6;
    while queued != 0 {
        let index = ring[head];
        head = (head + 1) % LIGHT_CELLS;
        queued -= 1;
        pending[index] = false;
        processed_cells += 1;
        relaxations += 6;
        let x = index % 16;
        let z = (index / 16) % 16;
        let y = index / 256;
        let neighbors = [
            if x > 0 { Some(index - 1) } else { None },
            if x < 15 { Some(index + 1) } else { None },
            if y > 0 { Some(index - 256) } else { None },
            if y < 15 { Some(index + 256) } else { None },
            if z > 0 { Some(index - 16) } else { None },
            if z < 15 { Some(index + 16) } else { None },
        ];
        let level = cells[index];
        for target in neighbors.into_iter().flatten() {
            let candidate = level.saturating_sub(properties[target].attenuation);
            if candidate > cells[target] {
                cells[target] = candidate;
                enqueue(target, &mut pending, &mut ring, &mut tail, &mut queued);
            }
        }
    }
    Ok(SectionLight {
        _session: session,
        _catalog: catalog,
        cells,
        chunk,
        base_y,
        world_step: session.step(),
        chunk_revision,
        processed_cells,
        relaxations,
    })
}
const _: () = assert!(LIGHT_COMPARISONS == LIGHT_CELLS * MAXIMUM_LIGHT_MAPPINGS);
const _: () = assert!(LIGHT_RELAXATIONS == LIGHT_CELLS * 15 * 6 + LIGHT_CELLS * 6);
