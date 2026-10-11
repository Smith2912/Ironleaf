//! Original in-memory palette/index packing. No Minecraft serialization contract.
use crate::{
    editor_section_projection::EditorSectionProjection,
    section_projection::{ProjectedStateId, SECTION_CELLS, SectionProjection},
};

pub const MAXIMUM_PALETTE_ENTRIES: usize = 4096;
pub const MAXIMUM_PALETTE_WORDS: usize = 820;
pub const MAXIMUM_PALETTE_COMPARISONS: usize = 16_777_216;
// Freeze the source-count and capacity proof used below; constant overflow is a
// compile error, never an unchecked runtime reservation calculation.
const _: () = assert!(SECTION_CELLS == 4096);
const _: () = assert!(MAXIMUM_PALETTE_COMPARISONS == SECTION_CELLS * MAXIMUM_PALETTE_ENTRIES);
const _: () = assert!(MAXIMUM_PALETTE_WORDS == SECTION_CELLS.div_ceil(64 / 12));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteLimits {
    pub maximum_cells: usize,
    pub maximum_palette_entries: usize,
    pub maximum_words: usize,
    pub maximum_comparisons: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteCredits {
    pub cells: usize,
    pub comparisons: usize,
    pub words: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteError {
    InvalidLimits,
    CellCount,
    CellLimit,
    PaletteLimit,
    WordLimit,
    ComparisonLimit,
    WorkLimit,
    AllocationCapacity,
}

#[derive(Debug)]
enum ProjectionSource<'p, 'a> {
    Resident(&'p SectionProjection<'a>),
    Editor(&'p EditorSectionProjection<'a>),
}
impl ProjectionSource<'_, '_> {
    fn cells(&self) -> &[ProjectedStateId] {
        match self {
            Self::Resident(projection) => projection.cells(),
            Self::Editor(projection) => projection.cells(),
        }
    }
}

/// Private packed indices retain either projection's immutable owner/map custody.
#[derive(Debug)]
pub struct SectionPalette<'p, 'a> {
    _projection: ProjectionSource<'p, 'a>,
    palette: Vec<ProjectedStateId>,
    words: Vec<u64>,
    bits: u8,
}
impl SectionPalette<'_, '_> {
    /// Distinct opaque IDs in first occurrence order of the projection's cells.
    pub fn palette(&self) -> &[ProjectedStateId] {
        &self.palette
    }
    /// Packed palette indices, not external IDs. All unused bits/entries are zero.
    pub fn words(&self) -> &[u64] {
        &self.words
    }
    pub fn bits(&self) -> u8 {
        self.bits
    }
    pub fn entries_per_word(&self) -> usize {
        64 / usize::from(self.bits)
    }
    pub fn cell_count(&self) -> usize {
        SECTION_CELLS
    }
    pub fn cell(&self, index: usize) -> Option<ProjectedStateId> {
        if index >= SECTION_CELLS {
            return None;
        }
        let lanes = self.entries_per_word();
        let word = *self.words.get(index / lanes)?;
        let shift = (index % lanes) * usize::from(self.bits);
        let mask = (1_u64 << self.bits) - 1;
        let palette_index = ((word >> shift) & mask) as usize;
        self.palette.get(palette_index).copied()
    }
}

/// Full worst-case allowances and all staging allocations precede any traversal
/// or credit charge. This deliberately does not optimize admission for uniform cells.
pub fn build_section_palette<'p, 'a>(
    projection: &'p SectionProjection<'a>,
    limits: PaletteLimits,
    credits: &mut PaletteCredits,
) -> Result<SectionPalette<'p, 'a>, PaletteError> {
    build(ProjectionSource::Resident(projection), limits, credits)
}

/// Same original minimum-one-bit packing and conservative credits as the
/// resident path. Retains the validated editor projection borrow; no wire format
/// or persisted mapping semantics follow from these logical packed indices.
pub fn build_editor_section_palette<'p, 'a>(
    projection: &'p EditorSectionProjection<'a>,
    limits: PaletteLimits,
    credits: &mut PaletteCredits,
) -> Result<SectionPalette<'p, 'a>, PaletteError> {
    build(ProjectionSource::Editor(projection), limits, credits)
}

fn build<'p, 'a>(
    projection: ProjectionSource<'p, 'a>,
    limits: PaletteLimits,
    credits: &mut PaletteCredits,
) -> Result<SectionPalette<'p, 'a>, PaletteError> {
    if limits.maximum_cells > SECTION_CELLS
        || limits.maximum_palette_entries > MAXIMUM_PALETTE_ENTRIES
        || limits.maximum_words > MAXIMUM_PALETTE_WORDS
        || limits.maximum_comparisons > MAXIMUM_PALETTE_COMPARISONS
    {
        return Err(PaletteError::InvalidLimits);
    }
    if projection.cells().len() != SECTION_CELLS {
        return Err(PaletteError::CellCount);
    }
    if limits.maximum_cells < SECTION_CELLS {
        return Err(PaletteError::CellLimit);
    }
    if limits.maximum_palette_entries < MAXIMUM_PALETTE_ENTRIES {
        return Err(PaletteError::PaletteLimit);
    }
    if limits.maximum_words < MAXIMUM_PALETTE_WORDS {
        return Err(PaletteError::WordLimit);
    }
    if limits.maximum_comparisons < MAXIMUM_PALETTE_COMPARISONS {
        return Err(PaletteError::ComparisonLimit);
    }
    if credits.cells < SECTION_CELLS
        || credits.words < MAXIMUM_PALETTE_WORDS
        || credits.comparisons < MAXIMUM_PALETTE_COMPARISONS
    {
        return Err(PaletteError::WorkLimit);
    }
    let mut palette = Vec::new();
    palette
        .try_reserve_exact(MAXIMUM_PALETTE_ENTRIES)
        .map_err(|_| PaletteError::AllocationCapacity)?;
    let mut indices = Vec::<u16>::new();
    indices
        .try_reserve_exact(SECTION_CELLS)
        .map_err(|_| PaletteError::AllocationCapacity)?;
    let mut words = Vec::<u64>::new();
    words
        .try_reserve_exact(MAXIMUM_PALETTE_WORDS)
        .map_err(|_| PaletteError::AllocationCapacity)?;
    credits.cells -= SECTION_CELLS;
    credits.words -= MAXIMUM_PALETTE_WORDS;
    credits.comparisons -= MAXIMUM_PALETTE_COMPARISONS;

    for &id in projection.cells() {
        let index = match palette.iter().position(|&previous| previous == id) {
            Some(index) => index,
            None => {
                let index = palette.len();
                palette.push(id);
                index
            }
        };
        // Each cell adds at most one entry: index <=4095, fitting u16.
        indices.push(index as u16);
    }
    let mut bits = 1_u8;
    let mut representable = 2_usize;
    while representable < palette.len() {
        representable *= 2;
        bits += 1;
    }
    // Private exact4096 input implies palette1..4096, width1..12 and lanes>=5.
    let lanes = 64 / usize::from(bits);
    let count = SECTION_CELLS.div_ceil(lanes);
    words.resize(count, 0);
    for (cell, &index) in indices.iter().enumerate() {
        let shift = (cell % lanes) * usize::from(bits);
        words[cell / lanes] |= u64::from(index) << shift;
    }
    Ok(SectionPalette {
        _projection: projection,
        palette,
        words,
        bits,
    })
}

const _: () = assert!(core::mem::size_of::<SectionPalette<'static, 'static>>() <= 128);
