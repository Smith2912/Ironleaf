//! Original borrowed, multi-domain output admission for the fixed Overworld draft.
//!
//! Admission checks shape and equality with explicitly supplied requirements.
//! External receipts, semantic registries and generation stages remain claims;
//! this module neither verifies their origin nor grants native publication.
//! Immutable borrows keep admitted payloads from being changed through safe Rust.

use ironleaf_model::ChunkPos;

use crate::CHUNK_WIDTH;
use crate::chunk_output::{ChunkOutputDraft, DraftError, MAXIMUM_Y, MINIMUM_Y, TOTAL_CELLS};

pub const HEIGHTMAP_COLUMNS: usize = 256;
pub const MAX_HEIGHTMAPS: usize = 8;
pub const MAX_HEIGHTMAP_NAME_BYTES: usize = 64;
pub const MAX_GENERATION_FLAGS_BYTES: usize = 4_096;
pub const DEPENDENCY_COUNT: usize = 8;

const OFFSETS: [(i32, i32); DEPENDENCY_COUNT] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

/// A declared digest word. No hash or provenance check is implied by this type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Digest256(pub [u8; 32]);

/// Exact declared identity and layout, including explicit opaque flag bytes.
/// Flags are compared byte-for-byte, not parsed or canonicalized here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationIdentity<'a> {
    pub version: &'a str,
    pub protocol: u32,
    pub data_version: u32,
    pub seed: i64,
    pub dimension: &'a str,
    pub generator: &'a str,
    pub minimum_y: i32,
    pub maximum_y: i32,
    pub settings_sha256: Digest256,
    pub registry_sha256: Digest256,
    pub data_packs_sha256: Digest256,
    pub generation_flags: &'a [u8],
}

/// Declaration only; even the full-stage variant is not a native witness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclaredGenerationStage {
    Unspecified,
    FullFrozenBeforeTicks,
    AfterTicks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DependencyDeclaration<'a> {
    pub position: ChunkPos,
    pub identity: &'a GenerationIdentity<'a>,
    pub stage: DeclaredGenerationStage,
    pub revision: u64,
    pub receipt_sha256: Digest256,
}

/// An externally supplied claim to be bound to requirements, not authenticated.
/// The eight neighbors describe the comparison boundary, not every dependency
/// that a genuine generation implementation might need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalStageDependencyWitness<'a> {
    pub position: ChunkPos,
    pub identity: &'a GenerationIdentity<'a>,
    pub stage: DeclaredGenerationStage,
    pub revision: u64,
    pub receipt_sha256: Digest256,
    pub dependencies: &'a [DependencyDeclaration<'a>],
}

/// Absolute column values in the existing fixture's inclusive vertical bounds.
/// X varies fastest. Native packed encoding and height derivation are outside
/// this carrier; names and values receive structural checks only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heightmap<'a> {
    pub name: &'a str,
    pub columns: &'a [i32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataDomain {
    StructureStarts,
    StructureReferences,
    FeatureResults,
    BlockEntities,
    BlockTicks,
    FluidTicks,
    Lighting,
}

/// Opaque serialized domain content. Its format and semantic correctness are
/// not checked here. An empty byte slice is not an implicit known-empty domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomainPayload<'a> {
    Missing,
    Unknown,
    KnownEmpty,
    Bytes(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetadataDomains<'a> {
    pub structure_starts: DomainPayload<'a>,
    pub structure_references: DomainPayload<'a>,
    pub feature_results: DomainPayload<'a>,
    pub block_entities: DomainPayload<'a>,
    pub block_ticks: DomainPayload<'a>,
    pub fluid_ticks: DomainPayload<'a>,
    pub lighting: DomainPayload<'a>,
}

impl<'a> MetadataDomains<'a> {
    fn entries(self) -> [(MetadataDomain, DomainPayload<'a>); 7] {
        [
            (MetadataDomain::StructureStarts, self.structure_starts),
            (
                MetadataDomain::StructureReferences,
                self.structure_references,
            ),
            (MetadataDomain::FeatureResults, self.feature_results),
            (MetadataDomain::BlockEntities, self.block_entities),
            (MetadataDomain::BlockTicks, self.block_ticks),
            (MetadataDomain::FluidTicks, self.fluid_ticks),
            (MetadataDomain::Lighting, self.lighting),
        ]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EnvelopeInput<'a> {
    pub identity: &'a GenerationIdentity<'a>,
    pub draft: &'a ChunkOutputDraft,
    pub heightmaps: &'a [Heightmap<'a>],
    pub metadata: MetadataDomains<'a>,
    pub witness: &'a ExternalStageDependencyWitness<'a>,
}

/// Expected external declarations. Equality with these inputs does not turn
/// them into verified facts. The integration owner retains that qualification.
#[derive(Debug, Clone, Copy)]
pub struct EnvelopeRequirements<'a> {
    pub identity: &'a GenerationIdentity<'a>,
    pub heightmap_names: &'a [&'a str],
    pub revision: u64,
    pub receipt_sha256: Digest256,
    pub dependencies: &'a [DependencyDeclaration<'a>],
}

/// Explicit caller policy, not a claim about the largest possible native chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvelopeLimits {
    pub maximum_domain_payload_bytes: usize,
    pub maximum_total_metadata_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityField {
    Version,
    Protocol,
    DataVersion,
    Dimension,
    Generator,
    VerticalRange,
    GenerationFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeError {
    UnsupportedIdentity(IdentityField),
    IdentityMismatch,
    HeightmapNames,
    HeightmapCount,
    HeightmapName { index: usize },
    HeightmapColumns { index: usize },
    HeightmapValue { map: usize, column: usize },
    MissingMetadata(MetadataDomain),
    UnknownMetadata(MetadataDomain),
    EmptyPayload(MetadataDomain),
    EmptyLighting,
    DomainPayloadLimit(MetadataDomain),
    TotalMetadataLimit,
    WitnessPosition,
    WitnessIdentity,
    WitnessStage,
    WitnessRevision,
    WitnessReceipt,
    DependencyCount,
    DependencyPosition { index: usize },
    DependencyIdentity { index: usize },
    DependencyStage { index: usize },
    DependencyMismatch { index: usize },
    CoordinateOverflow,
    Draft(DraftError),
    WorkOverflow,
    WorkLimit,
}

/// Immutable structurally admitted view. No native-provenance or publication
/// token can be obtained from this value. All external claims remain unverified.
#[derive(Debug, Clone, Copy)]
pub struct AdmittedChunkOutput<'a> {
    input: EnvelopeInput<'a>,
    work_units: usize,
}

impl<'a> AdmittedChunkOutput<'a> {
    pub fn input(&self) -> &EnvelopeInput<'a> {
        &self.input
    }

    pub fn work_units(&self) -> usize {
        self.work_units
    }
}

fn validate_identity(identity: &GenerationIdentity<'_>) -> Result<(), EnvelopeError> {
    for (valid, field) in [
        (identity.version == "26.3", IdentityField::Version),
        (identity.protocol == 777, IdentityField::Protocol),
        (identity.data_version == 5023, IdentityField::DataVersion),
        (
            identity.dimension == "minecraft:overworld",
            IdentityField::Dimension,
        ),
        (
            identity.generator == "minecraft:noise",
            IdentityField::Generator,
        ),
        (
            identity.minimum_y == MINIMUM_Y && identity.maximum_y == MAXIMUM_Y,
            IdentityField::VerticalRange,
        ),
        (
            !identity.generation_flags.is_empty()
                && identity.generation_flags.len() <= MAX_GENERATION_FLAGS_BYTES,
            IdentityField::GenerationFlags,
        ),
    ] {
        if !valid {
            return Err(EnvelopeError::UnsupportedIdentity(field));
        }
    }
    Ok(())
}

fn validate_heightmaps(
    names: &[&str],
    heightmaps: &[Heightmap<'_>],
) -> Result<usize, EnvelopeError> {
    if names.is_empty() || names.len() > MAX_HEIGHTMAPS {
        return Err(EnvelopeError::HeightmapNames);
    }
    let mut previous: Option<&str> = None;
    for name in names {
        if name.is_empty()
            || name.len() > MAX_HEIGHTMAP_NAME_BYTES
            || name.chars().any(char::is_control)
            || previous.is_some_and(|prior| prior >= *name)
        {
            return Err(EnvelopeError::HeightmapNames);
        }
        previous = Some(name);
    }
    if heightmaps.len() != names.len() {
        return Err(EnvelopeError::HeightmapCount);
    }
    for (map, (heightmap, name)) in heightmaps.iter().zip(names).enumerate() {
        if heightmap.name != *name {
            return Err(EnvelopeError::HeightmapName { index: map });
        }
        if heightmap.columns.len() != HEIGHTMAP_COLUMNS {
            return Err(EnvelopeError::HeightmapColumns { index: map });
        }
        for (column, value) in heightmap.columns.iter().enumerate() {
            if !(MINIMUM_Y..=MAXIMUM_Y).contains(value) {
                return Err(EnvelopeError::HeightmapValue { map, column });
            }
        }
    }
    names
        .len()
        .checked_mul(HEIGHTMAP_COLUMNS)
        .ok_or(EnvelopeError::WorkOverflow)
}

fn validate_metadata(
    domains: MetadataDomains<'_>,
    limits: EnvelopeLimits,
) -> Result<usize, EnvelopeError> {
    let mut total = 0_usize;
    for (domain, payload) in domains.entries() {
        let bytes = match payload {
            DomainPayload::Missing => return Err(EnvelopeError::MissingMetadata(domain)),
            DomainPayload::Unknown => return Err(EnvelopeError::UnknownMetadata(domain)),
            DomainPayload::KnownEmpty if domain == MetadataDomain::Lighting => {
                return Err(EnvelopeError::EmptyLighting);
            }
            DomainPayload::KnownEmpty => 0,
            DomainPayload::Bytes([]) => {
                return Err(EnvelopeError::EmptyPayload(domain));
            }
            DomainPayload::Bytes(bytes) => bytes.len(),
        };
        if bytes > limits.maximum_domain_payload_bytes {
            return Err(EnvelopeError::DomainPayloadLimit(domain));
        }
        total = total
            .checked_add(bytes)
            .ok_or(EnvelopeError::WorkOverflow)?;
        if total > limits.maximum_total_metadata_bytes {
            return Err(EnvelopeError::TotalMetadataLimit);
        }
    }
    Ok(total)
}

fn validate_witness(
    input: EnvelopeInput<'_>,
    requirements: EnvelopeRequirements<'_>,
) -> Result<(), EnvelopeError> {
    let witness = input.witness;
    let position = input.draft.position();
    if witness.position != position {
        return Err(EnvelopeError::WitnessPosition);
    }
    if witness.identity != input.identity {
        return Err(EnvelopeError::WitnessIdentity);
    }
    if witness.stage != DeclaredGenerationStage::FullFrozenBeforeTicks {
        return Err(EnvelopeError::WitnessStage);
    }
    if witness.revision != requirements.revision {
        return Err(EnvelopeError::WitnessRevision);
    }
    if witness.receipt_sha256 != requirements.receipt_sha256 {
        return Err(EnvelopeError::WitnessReceipt);
    }
    if requirements.dependencies.len() != DEPENDENCY_COUNT
        || witness.dependencies.len() != DEPENDENCY_COUNT
    {
        return Err(EnvelopeError::DependencyCount);
    }
    for (index, ((expected, actual), (dx, dz))) in requirements
        .dependencies
        .iter()
        .zip(witness.dependencies)
        .zip(OFFSETS)
        .enumerate()
    {
        let required_position = ChunkPos {
            x: position
                .x
                .checked_add(dx)
                .ok_or(EnvelopeError::CoordinateOverflow)?,
            z: position
                .z
                .checked_add(dz)
                .ok_or(EnvelopeError::CoordinateOverflow)?,
        };
        for component in [required_position.x, required_position.z] {
            component
                .checked_mul(CHUNK_WIDTH)
                .and_then(|base| base.checked_add(CHUNK_WIDTH - 1))
                .ok_or(EnvelopeError::CoordinateOverflow)?;
        }
        if expected.position != required_position {
            return Err(EnvelopeError::DependencyPosition { index });
        }
        if expected.identity != requirements.identity {
            return Err(EnvelopeError::DependencyIdentity { index });
        }
        if expected.stage != DeclaredGenerationStage::FullFrozenBeforeTicks {
            return Err(EnvelopeError::DependencyStage { index });
        }
        if actual != expected {
            return Err(EnvelopeError::DependencyMismatch { index });
        }
    }
    Ok(())
}

/// Validate every domain before charging any caller work. This is an original
/// accounting policy: one unit per cell, height value, metadata byte, flag byte
/// and declared dependency. It is not a native operation-count claim.
pub fn admit_chunk_output<'a>(
    input: EnvelopeInput<'a>,
    requirements: EnvelopeRequirements<'_>,
    limits: EnvelopeLimits,
    remaining_work: &mut usize,
) -> Result<AdmittedChunkOutput<'a>, EnvelopeError> {
    validate_identity(requirements.identity)?;
    validate_identity(input.identity)?;
    if input.identity != requirements.identity {
        return Err(EnvelopeError::IdentityMismatch);
    }
    input
        .draft
        .require_complete()
        .map_err(EnvelopeError::Draft)?;
    let columns = validate_heightmaps(requirements.heightmap_names, input.heightmaps)?;
    let metadata_bytes = validate_metadata(input.metadata, limits)?;
    validate_witness(input, requirements)?;
    let work_units = TOTAL_CELLS
        .checked_add(columns)
        .and_then(|count| count.checked_add(metadata_bytes))
        .and_then(|count| count.checked_add(input.identity.generation_flags.len()))
        .and_then(|count| count.checked_add(DEPENDENCY_COUNT))
        .ok_or(EnvelopeError::WorkOverflow)?;
    let remaining = remaining_work
        .checked_sub(work_units)
        .ok_or(EnvelopeError::WorkLimit)?;
    let admitted = AdmittedChunkOutput { input, work_units };
    *remaining_work = remaining;
    Ok(admitted)
}

/// Atomic replacement of a caller's structural output slot. This does not write
/// a world, export a fixture, publish native state or mutate a generation store.
/// Any refusal leaves the destination and caller credit unchanged.
pub fn replace_admitted_chunk_output<'a>(
    destination: &mut Option<AdmittedChunkOutput<'a>>,
    input: EnvelopeInput<'a>,
    requirements: EnvelopeRequirements<'_>,
    limits: EnvelopeLimits,
    remaining_work: &mut usize,
) -> Result<(), EnvelopeError> {
    let admitted = admit_chunk_output(input, requirements, limits, remaining_work)?;
    *destination = Some(admitted);
    Ok(())
}
