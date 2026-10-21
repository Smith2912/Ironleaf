//! Bounded original projection of a structurally admitted chunk into ILCS.
//!
//! The separate evidence preserves opaque domains and external declarations;
//! it is neither a vanilla fixture nor a native provenance/publication token.
use core::fmt::{self, Write as _};
use core::mem::size_of;

use ironleaf_model::{BlockState, ChunkPos};

use crate::chunk_output::{BIOME_CELLS, BLOCK_CELLS, Cell, DraftError, MAXIMUM_Y, MINIMUM_Y};
use crate::chunk_output_envelope::{
    AdmittedChunkOutput, DeclaredGenerationStage, DomainPayload, EnvelopeInput, GenerationIdentity,
    MetadataDomains,
};
use crate::snapshot::{CodecError, SnapshotLimits, encode_snapshot, validate_snapshot};
use crate::{ChunkSnapshot, LocalBlockPos};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportLimits {
    pub snapshot: SnapshotLimits,
    pub maximum_view_bytes: usize,
    pub maximum_evidence_bytes: usize,
    pub maximum_returned_bytes: usize,
    /// Logical simultaneous entries and returned bytes; excludes allocator overhead
    /// and the caller's already-owned admitted input.
    pub maximum_staging_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportError {
    Snapshot(CodecError),
    Draft(DraftError),
    SizeOverflow,
    ViewByteLimit,
    EvidenceByteLimit,
    ReturnedByteLimit,
    StagingByteLimit,
    WorkLimit,
    AllocationCapacity,
    Invariant,
}

/// Associated immutable output. All bytes remain original structural evidence,
/// not an authenticated execution receipt. No I/O or generator is invoked.
#[derive(Debug)]
pub struct AdmittedSnapshotExport<'a> {
    input: EnvelopeInput<'a>,
    snapshot: Vec<u8>,
    view: String,
    evidence: String,
    work_units: usize,
}

impl<'a> AdmittedSnapshotExport<'a> {
    pub fn input(&self) -> &EnvelopeInput<'a> {
        &self.input
    }
    pub fn snapshot_bytes(&self) -> &[u8] {
        &self.snapshot
    }
    pub fn view_bytes(&self) -> &[u8] {
        self.view.as_bytes()
    }
    pub fn evidence_bytes(&self) -> &[u8] {
        self.evidence.as_bytes()
    }
    pub fn work_units(&self) -> usize {
        self.work_units
    }
}

struct Writer {
    output: Option<String>,
    count: usize,
    maximum: usize,
    limit_error: ExportError,
    error: Option<ExportError>,
}

impl Writer {
    fn counter(maximum: usize, limit_error: ExportError) -> Self {
        Self {
            output: None,
            count: 0,
            maximum,
            limit_error,
            error: None,
        }
    }

    fn allocated(size: usize, limit_error: ExportError) -> Result<Self, ExportError> {
        let mut output = String::new();
        output
            .try_reserve_exact(size)
            .map_err(|_| ExportError::AllocationCapacity)?;
        Ok(Self {
            output: Some(output),
            ..Self::counter(size, limit_error)
        })
    }

    fn advance(&mut self, count: usize) -> Result<(), ExportError> {
        let total = self
            .count
            .checked_add(count)
            .ok_or(ExportError::SizeOverflow)?;
        if total > self.maximum {
            return Err(self.limit_error);
        }
        self.count = total;
        Ok(())
    }

    fn text(&mut self, value: &str) -> Result<(), ExportError> {
        self.advance(value.len())?;
        if let Some(output) = &mut self.output {
            output.push_str(value);
        }
        Ok(())
    }

    fn format(&mut self, value: fmt::Arguments<'_>) -> Result<(), ExportError> {
        self.write_fmt(value)
            .map_err(|_| self.error.unwrap_or(ExportError::Invariant))
    }

    fn string(&mut self, value: &str) -> Result<(), ExportError> {
        self.text("\"")?;
        for character in value.chars() {
            match character {
                '"' => self.text("\\\"")?,
                '\\' => self.text("\\\\")?,
                value if value <= '\u{1f}' => {
                    self.format(format_args!("\\u{:04x}", value as u32))?
                }
                value => self.format(format_args!("{value}"))?,
            }
        }
        self.text("\"")
    }

    fn hex(&mut self, bytes: &[u8]) -> Result<(), ExportError> {
        self.hex_sized(Some(bytes), bytes.len())
    }

    // A count-only pass needs just the exact future ILCS length. It never
    // manufactures placeholder bytes or emits an incomplete evidence artifact.
    fn hex_sized(&mut self, bytes: Option<&[u8]>, size: usize) -> Result<(), ExportError> {
        if bytes.is_some_and(|value| value.len() != size) {
            return Err(ExportError::Invariant);
        }
        let encoded = size
            .checked_mul(2)
            .and_then(|value| value.checked_add(2))
            .ok_or(ExportError::SizeOverflow)?;
        self.advance(encoded)?;
        if let Some(output) = &mut self.output {
            let bytes = bytes.ok_or(ExportError::Invariant)?;
            const HEX: &[u8; 16] = b"0123456789abcdef";
            output.push('"');
            for byte in bytes {
                output.push(HEX[usize::from(byte >> 4)] as char);
                output.push(HEX[usize::from(byte & 15)] as char);
            }
            output.push('"');
        }
        Ok(())
    }

    fn finish(self, expected: usize) -> Result<String, ExportError> {
        if self.count != expected {
            return Err(ExportError::Invariant);
        }
        self.output.ok_or(ExportError::Invariant)
    }
}

impl fmt::Write for Writer {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        self.text(value).map_err(|error| {
            self.error = Some(error);
            fmt::Error
        })
    }
}

type Entry = (LocalBlockPos, BlockState);

fn entries<'a>(
    input: &'a EnvelopeInput<'_>,
    default: BlockState,
) -> impl Iterator<Item = Result<Entry, ExportError>> + 'a {
    // ILCS orders x/y/z, while the draft stores x/z/y. Never copy dense order.
    (0_u8..16)
        .flat_map(move |x| {
            (MINIMUM_Y..MAXIMUM_Y).flat_map(move |y| {
                (0_u8..16).map(move |z| {
                    let index =
                        usize::from(x) + 16 * usize::from(z) + 256 * (y - MINIMUM_Y) as usize;
                    let cell = input
                        .draft
                        .block_cells()
                        .get(index)
                        .ok_or(ExportError::Invariant)?;
                    let Cell::Id(id) = cell else {
                        return Err(ExportError::Invariant);
                    };
                    Ok((LocalBlockPos { x, y, z }, BlockState(id.0)))
                })
            })
        })
        .filter(move |entry| match entry {
            Ok((_, state)) => *state != default,
            Err(_) => true,
        })
}

fn view(
    writer: &mut Writer,
    position: ChunkPos,
    default: BlockState,
    entries: impl Iterator<Item = Result<Entry, ExportError>>,
) -> Result<(), ExportError> {
    writer.format(format_args!("{{\"schema\":\"ironleaf-candidate-snapshot-view-v1\",\"position\":[{},{}],\"default_state\":{},\"entries\":[",
        position.x, position.z, default.0))?;
    let mut first = true;
    for entry in entries {
        let (position, state) = entry?;
        if !first {
            writer.text(",")?;
        }
        first = false;
        writer.format(format_args!(
            "[{},{},{},{}]",
            position.x, position.y, position.z, state.0
        ))?;
    }
    writer.text("]}\n")
}

/// The actual numeric view used by the existing offline snapshot example.
/// It adds no identity, stage, biome or semantic qualification to bare ILCS.
pub fn render_snapshot_view(
    snapshot: &ChunkSnapshot,
    limits: SnapshotLimits,
    maximum_output_bytes: usize,
) -> Result<String, ExportError> {
    validate_snapshot(snapshot, limits).map_err(ExportError::Snapshot)?;
    let mut counter = Writer::counter(maximum_output_bytes, ExportError::ViewByteLimit);
    view(
        &mut counter,
        snapshot.position,
        snapshot.default_state,
        snapshot.entries.iter().copied().map(Ok),
    )?;
    let mut output = Writer::allocated(counter.count, ExportError::ViewByteLimit)?;
    view(
        &mut output,
        snapshot.position,
        snapshot.default_state,
        snapshot.entries.iter().copied().map(Ok),
    )?;
    output.finish(counter.count)
}

fn identity(writer: &mut Writer, identity: &GenerationIdentity<'_>) -> Result<(), ExportError> {
    writer.text("{\"version\":")?;
    writer.string(identity.version)?;
    writer.format(format_args!(
        ",\"protocol\":{},\"data_version\":{},\"seed\":{},\"dimension\":",
        identity.protocol, identity.data_version, identity.seed
    ))?;
    writer.string(identity.dimension)?;
    writer.text(",\"generator\":")?;
    writer.string(identity.generator)?;
    writer.format(format_args!(
        ",\"minimum_y\":{},\"maximum_y\":{},\"settings_sha256\":",
        identity.minimum_y, identity.maximum_y
    ))?;
    writer.hex(&identity.settings_sha256.0)?;
    writer.text(",\"registry_sha256\":")?;
    writer.hex(&identity.registry_sha256.0)?;
    writer.text(",\"data_packs_sha256\":")?;
    writer.hex(&identity.data_packs_sha256.0)?;
    writer.text(",\"generation_flags_hex\":")?;
    writer.hex(identity.generation_flags)?;
    writer.text("}")
}

fn stage(writer: &mut Writer, stage: DeclaredGenerationStage) -> Result<(), ExportError> {
    writer.string(match stage {
        DeclaredGenerationStage::Unspecified => "unspecified",
        DeclaredGenerationStage::FullFrozenBeforeTicks => "full-frozen-before-ticks",
        DeclaredGenerationStage::AfterTicks => "after-ticks",
    })
}

fn payload(writer: &mut Writer, payload: DomainPayload<'_>) -> Result<(), ExportError> {
    match payload {
        DomainPayload::KnownEmpty => writer.text("{\"status\":\"known-empty\"}"),
        DomainPayload::Bytes(bytes) => {
            writer.text("{\"status\":\"opaque-bytes\",\"payload_hex\":")?;
            writer.hex(bytes)?;
            writer.text("}")
        }
        DomainPayload::Missing | DomainPayload::Unknown => Err(ExportError::Invariant),
    }
}

fn metadata(writer: &mut Writer, domains: MetadataDomains<'_>) -> Result<(), ExportError> {
    writer.text("{")?;
    for (index, (name, value)) in [
        ("structure_starts", domains.structure_starts),
        ("structure_references", domains.structure_references),
        ("feature_results", domains.feature_results),
        ("block_entities", domains.block_entities),
        ("block_ticks", domains.block_ticks),
        ("fluid_ticks", domains.fluid_ticks),
        ("lighting", domains.lighting),
    ]
    .into_iter()
    .enumerate()
    {
        if index != 0 {
            writer.text(",")?;
        }
        writer.string(name)?;
        writer.text(":")?;
        payload(writer, value)?;
    }
    writer.text("}")
}

fn evidence(
    writer: &mut Writer,
    input: &EnvelopeInput<'_>,
    snapshot: Option<&[u8]>,
    snapshot_size: usize,
) -> Result<(), ExportError> {
    let position = input.draft.position();
    writer.text("{\"schema\":\"ironleaf-admitted-snapshot-evidence-v1\",\"projection\":\"original-ilcs-block-projection-v1\",\"identity\":")?;
    identity(writer, input.identity)?;
    writer.format(format_args!(
        ",\"position\":[{},{}],\"vertical\":[{},{}],\"snapshot_hex\":",
        position.x, position.z, input.identity.minimum_y, input.identity.maximum_y
    ))?;
    writer.hex_sized(snapshot, snapshot_size)?;
    writer.text(",\"biomes\":{\"layout\":\"x-z-y-global-quart\",\"ids\":[")?;
    for (index, cell) in input.draft.biome_cells().iter().enumerate() {
        let Cell::Id(id) = cell else {
            return Err(ExportError::Invariant);
        };
        if index != 0 {
            writer.text(",")?;
        }
        writer.format(format_args!("{}", id.0))?;
    }
    writer.text("]},\"heightmaps\":[")?;
    for (index, heightmap) in input.heightmaps.iter().enumerate() {
        if index != 0 {
            writer.text(",")?;
        }
        writer.text("{\"name\":")?;
        writer.string(heightmap.name)?;
        writer.text(",\"columns\":[")?;
        for (column, value) in heightmap.columns.iter().enumerate() {
            if column != 0 {
                writer.text(",")?;
            }
            writer.format(format_args!("{value}"))?;
        }
        writer.text("]}")?;
    }
    writer.text("],\"metadata\":")?;
    metadata(writer, input.metadata)?;
    let witness = input.witness;
    writer.format(format_args!(
        ",\"witness\":{{\"position\":[{},{}],\"identity\":",
        witness.position.x, witness.position.z
    ))?;
    identity(writer, witness.identity)?;
    writer.text(",\"stage\":")?;
    stage(writer, witness.stage)?;
    writer.format(format_args!(
        ",\"revision\":{},\"receipt_sha256\":",
        witness.revision
    ))?;
    writer.hex(&witness.receipt_sha256.0)?;
    writer.text(",\"dependencies\":[")?;
    for (index, dependency) in witness.dependencies.iter().enumerate() {
        if index != 0 {
            writer.text(",")?;
        }
        writer.format(format_args!(
            "{{\"position\":[{},{}],\"identity\":",
            dependency.position.x, dependency.position.z
        ))?;
        identity(writer, dependency.identity)?;
        writer.text(",\"stage\":")?;
        stage(writer, dependency.stage)?;
        writer.format(format_args!(
            ",\"revision\":{},\"receipt_sha256\":",
            dependency.revision
        ))?;
        writer.hex(&dependency.receipt_sha256.0)?;
        writer.text("}")?;
    }
    writer.text("]},\"qualifications\":{\"source_receipts_authenticated\":false,\"semantics_qualified\":false,\"full_neighbor_closure_qualified\":false,\"native_phase_qualified\":false,\"genuine_vanilla_comparison\":false,\"worldgen_parity\":false,\"downstream_python_identity_validation\":\"not-attempted\"}}\n")
}

/// Export only from a complete admitted owner, preserving every original domain.
/// Validate exact logical byte/storage budgets before output allocations. The
/// caller's work credit changes only after every serialization succeeds.
/// Work is an original bounded accounting policy, not native operation counts.
pub fn encode_admitted_snapshot_export<'a>(
    admitted: &AdmittedChunkOutput<'a>,
    limits: ExportLimits,
    remaining_work: &mut usize,
) -> Result<AdmittedSnapshotExport<'a>, ExportError> {
    let input = *admitted.input();
    let Some(Cell::Id(first)) = input.draft.block_cells().first() else {
        return Err(ExportError::Invariant);
    };
    let default = BlockState(first.0);
    let mut count = 0_usize;
    for entry in entries(&input, default) {
        entry?;
        count += 1;
    }
    if count > limits.snapshot.maximum_entries {
        return Err(ExportError::Snapshot(CodecError::EntryLimit));
    }
    // Codec size planning only; encoding and validation use the existing codec.
    let snapshot_size = count
        .checked_mul(10)
        .and_then(|size| size.checked_add(24))
        .ok_or(ExportError::SizeOverflow)?;
    if snapshot_size > limits.snapshot.maximum_bytes {
        return Err(ExportError::Snapshot(CodecError::ByteLimit));
    }
    let mut view_count = Writer::counter(limits.maximum_view_bytes, ExportError::ViewByteLimit);
    view(
        &mut view_count,
        input.draft.position(),
        default,
        entries(&input, default),
    )?;
    let mut evidence_count = Writer::counter(
        limits.maximum_evidence_bytes,
        ExportError::EvidenceByteLimit,
    );
    evidence(&mut evidence_count, &input, None, snapshot_size)?;
    let returned = snapshot_size
        .checked_add(view_count.count)
        .and_then(|size| size.checked_add(evidence_count.count))
        .ok_or(ExportError::SizeOverflow)?;
    if returned > limits.maximum_returned_bytes {
        return Err(ExportError::ReturnedByteLimit);
    }
    let staging = count
        .checked_mul(size_of::<Entry>())
        .and_then(|size| size.checked_add(returned))
        .ok_or(ExportError::SizeOverflow)?;
    if staging > limits.maximum_staging_bytes {
        return Err(ExportError::StagingByteLimit);
    }
    let work_units = BLOCK_CELLS
        .checked_mul(4)
        .and_then(|work| work.checked_add(BIOME_CELLS * 2))
        .and_then(|work| work.checked_add(input.heightmaps.len() * 256 * 2))
        .and_then(|work| {
            returned
                .checked_mul(2)
                .and_then(|bytes| work.checked_add(bytes))
        })
        .ok_or(ExportError::SizeOverflow)?;
    let remaining = remaining_work
        .checked_sub(work_units)
        .ok_or(ExportError::WorkLimit)?;
    let mut staged_entries = Vec::new();
    staged_entries
        .try_reserve_exact(count)
        .map_err(|_| ExportError::AllocationCapacity)?;
    for entry in entries(&input, default) {
        staged_entries.push(entry?);
    }
    let snapshot = ChunkSnapshot {
        position: input.draft.position(),
        default_state: default,
        entries: staged_entries,
    };
    let encoded = encode_snapshot(&snapshot, limits.snapshot).map_err(ExportError::Snapshot)?;
    if encoded.len() != snapshot_size {
        return Err(ExportError::Invariant);
    }
    let mut rendered = Writer::allocated(view_count.count, ExportError::ViewByteLimit)?;
    view(
        &mut rendered,
        snapshot.position,
        default,
        snapshot.entries.iter().copied().map(Ok),
    )?;
    let rendered = rendered.finish(view_count.count)?;
    let mut retained = Writer::allocated(evidence_count.count, ExportError::EvidenceByteLimit)?;
    evidence(&mut retained, &input, Some(&encoded), encoded.len())?;
    let retained = retained.finish(evidence_count.count)?;
    let output = AdmittedSnapshotExport {
        input,
        snapshot: encoded,
        view: rendered,
        evidence: retained,
        work_units,
    };
    *remaining_work = remaining;
    Ok(output)
}
