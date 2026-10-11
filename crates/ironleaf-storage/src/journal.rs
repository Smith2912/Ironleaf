//! Original pure journal representation; no publication, recovery or durability proof.
use crate::{
    RecordError, RecordLimits,
    actors::{ActorRecordError, ActorRecordLimits},
    host::{
        CommitReport, Durability, HostActorError, HostError, decode_actor_envelope, decode_envelope,
    },
};
use ironleaf_model::ChunkPos;
use ironleaf_wire::{WireError, primitive::Reader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalRecordKind {
    Chunk(ChunkPos),
    Actors,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalRecord<'a> {
    pub kind: JournalRecordKind,
    pub before: Option<&'a [u8]>,
    pub after: &'a [u8],
}
#[derive(Debug, PartialEq, Eq)]
pub struct JournalPlan<'a> {
    pub transaction: u64,
    pub records: Vec<JournalRecord<'a>>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct JournalMark<'a> {
    pub plan_bytes: &'a [u8],
    pub receipts: Vec<CommitReport>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalLimits {
    pub maximum_plan_bytes: usize,
    pub maximum_mark_bytes: usize,
    pub maximum_retained_record_bytes: usize,
    pub maximum_records: usize,
    pub chunk: RecordLimits,
    pub actors: ActorRecordLimits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalError {
    Wire(WireError),
    ByteLimit,
    RetainedByteLimit,
    RecordLimit,
    InvalidMagic,
    UnsupportedVersion(u8),
    InvalidTransaction,
    InvalidKind(u8),
    InvalidPresence(u8),
    DuplicateRecord,
    NonCanonicalOrder,
    MissingActors,
    InvalidEnvelope,
    CoordinateMismatch,
    GenerationOverflow,
    GenerationMismatch,
    ReceiptMismatch,
    InvalidDurability(u8),
    TrailingData,
    AllocationCapacity,
    SizeOverflow,
}
impl From<WireError> for JournalError {
    fn from(value: WireError) -> Self {
        Self::Wire(value)
    }
}
fn add(a: usize, b: usize) -> Result<usize, JournalError> {
    a.checked_add(b).ok_or(JournalError::SizeOverflow)
}
fn length(value: usize) -> Result<u32, JournalError> {
    u32::try_from(value).map_err(|_| JournalError::SizeOverflow)
}
fn byte(reader: &mut Reader<'_>) -> Result<u8, JournalError> {
    Ok(reader.take(1, 1)?[0])
}
fn unsigned(reader: &mut Reader<'_>) -> Result<u64, JournalError> {
    Ok(reader.i64_be()? as u64)
}
fn raw<'a>(reader: &mut Reader<'a>) -> Result<&'a [u8], JournalError> {
    let n = usize::try_from(reader.i32_be()? as u32).map_err(|_| JournalError::SizeOverflow)?;
    Ok(reader.take(n, n)?)
}
fn header(reader: &mut Reader<'_>, magic: &[u8]) -> Result<(), JournalError> {
    if reader.take(4, 4)? != magic {
        return Err(JournalError::InvalidMagic);
    }
    let version = byte(reader)?;
    if version != 1 {
        return Err(JournalError::UnsupportedVersion(version));
    }
    Ok(())
}
fn host_error(error: HostError) -> JournalError {
    match error {
        HostError::AllocationCapacity | HostError::Record(RecordError::AllocationCapacity) => {
            JournalError::AllocationCapacity
        }
        HostError::LimitsOverflow | HostError::Record(RecordError::SizeOverflow) => {
            JournalError::SizeOverflow
        }
        HostError::FileLimit | HostError::Record(RecordError::ByteLimit) => JournalError::ByteLimit,
        _ => JournalError::InvalidEnvelope,
    }
}
/// Validates the entire original envelope and its body, not merely its generation.
/// Existing body decoders may allocate bounded temporary owned records.
pub fn envelope_generation(
    kind: JournalRecordKind,
    bytes: &[u8],
    limits: JournalLimits,
) -> Result<u64, JournalError> {
    match kind {
        JournalRecordKind::Chunk(position) => {
            let stored = decode_envelope(bytes, limits.chunk).map_err(host_error)?;
            if stored.snapshot.position != position {
                return Err(JournalError::CoordinateMismatch);
            }
            Ok(stored.generation)
        }
        JournalRecordKind::Actors => {
            let stored =
                decode_actor_envelope(bytes, limits.actors).map_err(|error| match error {
                    HostActorError::Host(error) => host_error(error),
                    HostActorError::Codec(ActorRecordError::AllocationCapacity) => {
                        JournalError::AllocationCapacity
                    }
                    HostActorError::Codec(ActorRecordError::SizeOverflow) => {
                        JournalError::SizeOverflow
                    }
                    HostActorError::Codec(ActorRecordError::ByteLimit) => JournalError::ByteLimit,
                    _ => JournalError::InvalidEnvelope,
                })?;
            Ok(stored.generation)
        }
    }
}
fn count(value: usize, limits: JournalLimits) -> Result<(), JournalError> {
    if value > limits.maximum_records.min(3) {
        return Err(JournalError::RecordLimit);
    }
    if value == 0 {
        return Err(JournalError::MissingActors);
    }
    Ok(())
}
fn order(
    previous: Option<JournalRecordKind>,
    current: JournalRecordKind,
) -> Result<(), JournalError> {
    match (previous, current) {
        (Some(JournalRecordKind::Actors), JournalRecordKind::Actors) => {
            Err(JournalError::DuplicateRecord)
        }
        (Some(JournalRecordKind::Actors), _) => Err(JournalError::NonCanonicalOrder),
        (Some(JournalRecordKind::Chunk(a)), JournalRecordKind::Chunk(b)) if a == b => {
            Err(JournalError::DuplicateRecord)
        }
        (Some(JournalRecordKind::Chunk(a)), JournalRecordKind::Chunk(b)) if a > b => {
            Err(JournalError::NonCanonicalOrder)
        }
        _ => Ok(()),
    }
}
fn validate_record(
    record: JournalRecord<'_>,
    retained: &mut usize,
    limits: JournalLimits,
) -> Result<u64, JournalError> {
    *retained = add(*retained, record.after.len())?;
    if let Some(before) = record.before {
        *retained = add(*retained, before.len())?;
    }
    if *retained > limits.maximum_retained_record_bytes {
        return Err(JournalError::RetainedByteLimit);
    }
    let previous = match record.before {
        Some(before) => envelope_generation(record.kind, before, limits)?,
        None => 0,
    };
    let expected = previous
        .checked_add(1)
        .ok_or(JournalError::GenerationOverflow)?;
    let generation = envelope_generation(record.kind, record.after, limits)?;
    if expected != generation {
        return Err(JournalError::GenerationMismatch);
    }
    Ok(generation)
}
fn read_record<'a>(reader: &mut Reader<'a>) -> Result<JournalRecord<'a>, JournalError> {
    let kind = match byte(reader)? {
        0 => JournalRecordKind::Chunk(ChunkPos {
            x: reader.i32_be()?,
            z: reader.i32_be()?,
        }),
        1 => JournalRecordKind::Actors,
        other => return Err(JournalError::InvalidKind(other)),
    };
    let before = match byte(reader)? {
        0 => None,
        1 => Some(raw(reader)?),
        other => return Err(JournalError::InvalidPresence(other)),
    };
    Ok(JournalRecord {
        kind,
        before,
        after: raw(reader)?,
    })
}
struct PlanScan {
    transaction: u64,
    count: usize,
    generations: [u64; 3],
}
fn scan_plan(input: &[u8], limits: JournalLimits) -> Result<PlanScan, JournalError> {
    if input.len() > limits.maximum_plan_bytes {
        return Err(JournalError::ByteLimit);
    }
    let mut reader = Reader::new(input);
    header(&mut reader, b"ILJP")?;
    let transaction = unsigned(&mut reader)?;
    if transaction == 0 {
        return Err(JournalError::InvalidTransaction);
    }
    let n = usize::from(byte(&mut reader)?);
    count(n, limits)?;
    // First pass validates all framing/order/retention/trailing before body allocations.
    let mut previous = None;
    let mut retained = 0;
    let records_start = reader.clone();
    for _ in 0..n {
        let record = read_record(&mut reader)?;
        order(previous, record.kind)?;
        retained = add(retained, record.after.len())?;
        if let Some(before) = record.before {
            retained = add(retained, before.len())?;
        }
        if retained > limits.maximum_retained_record_bytes {
            return Err(JournalError::RetainedByteLimit);
        }
        previous = Some(record.kind);
    }
    if previous != Some(JournalRecordKind::Actors) {
        return Err(JournalError::MissingActors);
    }
    if !reader.remaining().is_empty() {
        return Err(JournalError::TrailingData);
    }
    let mut reader = records_start;
    let mut retained = 0;
    let mut generations = [0; 3];
    for generation in generations.iter_mut().take(n) {
        *generation = validate_record(read_record(&mut reader)?, &mut retained, limits)?;
    }
    Ok(PlanScan {
        transaction,
        count: n,
        generations,
    })
}
pub fn validate_plan(plan: &JournalPlan<'_>, limits: JournalLimits) -> Result<usize, JournalError> {
    if plan.transaction == 0 {
        return Err(JournalError::InvalidTransaction);
    }
    count(plan.records.len(), limits)?;
    let mut size = 14;
    let mut retained = 0;
    let mut previous = None;
    for record in &plan.records {
        order(previous, record.kind)?;
        previous = Some(record.kind);
        length(record.after.len())?;
        size = add(
            size,
            if matches!(record.kind, JournalRecordKind::Chunk(_)) {
                14
            } else {
                6
            },
        )?;
        size = add(size, record.after.len())?;
        retained = add(retained, record.after.len())?;
        if let Some(before) = record.before {
            length(before.len())?;
            size = add(add(size, 4)?, before.len())?;
            retained = add(retained, before.len())?;
        }
    }
    if previous != Some(JournalRecordKind::Actors) {
        return Err(JournalError::MissingActors);
    }
    if size > limits.maximum_plan_bytes {
        return Err(JournalError::ByteLimit);
    }
    if retained > limits.maximum_retained_record_bytes {
        return Err(JournalError::RetainedByteLimit);
    }
    let mut retained = 0;
    for record in &plan.records {
        validate_record(*record, &mut retained, limits)?;
    }
    Ok(size)
}
fn reserve(size: usize) -> Result<Vec<u8>, JournalError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| JournalError::AllocationCapacity)?;
    Ok(output)
}
fn write_raw(output: &mut Vec<u8>, bytes: &[u8]) -> Result<(), JournalError> {
    output.extend_from_slice(&length(bytes.len())?.to_be_bytes());
    output.extend_from_slice(bytes);
    Ok(())
}
pub fn encode_plan(plan: &JournalPlan<'_>, limits: JournalLimits) -> Result<Vec<u8>, JournalError> {
    let mut output = reserve(validate_plan(plan, limits)?)?;
    output.extend_from_slice(b"ILJP\x01");
    output.extend_from_slice(&plan.transaction.to_be_bytes());
    output.push(plan.records.len() as u8);
    for record in &plan.records {
        match record.kind {
            JournalRecordKind::Chunk(position) => {
                output.push(0);
                output.extend_from_slice(&position.x.to_be_bytes());
                output.extend_from_slice(&position.z.to_be_bytes());
            }
            JournalRecordKind::Actors => output.push(1),
        }
        match record.before {
            None => output.push(0),
            Some(before) => {
                output.push(1);
                write_raw(&mut output, before)?;
            }
        }
        write_raw(&mut output, record.after)?;
    }
    Ok(output)
}
pub fn decode_plan(input: &[u8], limits: JournalLimits) -> Result<JournalPlan<'_>, JournalError> {
    let scan = scan_plan(input, limits)?;
    let mut records = Vec::new();
    records
        .try_reserve_exact(scan.count)
        .map_err(|_| JournalError::AllocationCapacity)?;
    let mut reader = Reader::new(input);
    reader.take(14, 14)?;
    for _ in 0..scan.count {
        records.push(read_record(&mut reader)?);
    }
    Ok(JournalPlan {
        transaction: scan.transaction,
        records,
    })
}
fn receipt(reader: &mut Reader<'_>) -> Result<CommitReport, JournalError> {
    let generation = unsigned(reader)?;
    let durability = match byte(reader)? {
        0 => Durability::DirectoryUnconfirmed,
        1 => Durability::FileAndDirectorySynced,
        other => return Err(JournalError::InvalidDurability(other)),
    };
    Ok(CommitReport {
        generation,
        durability,
    })
}
fn scan_mark(input: &[u8], limits: JournalLimits) -> Result<(&[u8], usize), JournalError> {
    if input.len() > limits.maximum_mark_bytes {
        return Err(JournalError::ByteLimit);
    }
    let mut reader = Reader::new(input);
    header(&mut reader, b"ILJM")?;
    let plan_bytes = raw(&mut reader)?;
    let n = usize::from(byte(&mut reader)?);
    count(n, limits)?;
    // Validate all outer structure and flags before nested body allocations.
    let receipt_start = reader.clone();
    for _ in 0..n {
        receipt(&mut reader)?;
    }
    if !reader.remaining().is_empty() {
        return Err(JournalError::TrailingData);
    }
    let scan = scan_plan(plan_bytes, limits)?;
    if n != scan.count {
        return Err(JournalError::ReceiptMismatch);
    }
    let mut reader = receipt_start;
    for expected in scan.generations.iter().take(n) {
        if receipt(&mut reader)?.generation != *expected {
            return Err(JournalError::ReceiptMismatch);
        }
    }
    Ok((plan_bytes, n))
}
pub fn validate_mark(mark: &JournalMark<'_>, limits: JournalLimits) -> Result<usize, JournalError> {
    length(mark.plan_bytes.len())?;
    count(mark.receipts.len(), limits)?;
    let receipts = mark
        .receipts
        .len()
        .checked_mul(9)
        .ok_or(JournalError::SizeOverflow)?;
    let size = add(add(10, mark.plan_bytes.len())?, receipts)?;
    if size > limits.maximum_mark_bytes {
        return Err(JournalError::ByteLimit);
    }
    let scan = scan_plan(mark.plan_bytes, limits)?;
    if mark.receipts.len() != scan.count {
        return Err(JournalError::ReceiptMismatch);
    }
    for (receipt, expected) in mark.receipts.iter().zip(scan.generations.iter()) {
        if receipt.generation != *expected {
            return Err(JournalError::ReceiptMismatch);
        }
    }
    Ok(size)
}
pub fn encode_mark(mark: &JournalMark<'_>, limits: JournalLimits) -> Result<Vec<u8>, JournalError> {
    let mut output = reserve(validate_mark(mark, limits)?)?;
    output.extend_from_slice(b"ILJM\x01");
    write_raw(&mut output, mark.plan_bytes)?;
    output.push(mark.receipts.len() as u8);
    for receipt in &mark.receipts {
        output.extend_from_slice(&receipt.generation.to_be_bytes());
        output.push(match receipt.durability {
            Durability::DirectoryUnconfirmed => 0,
            Durability::FileAndDirectorySynced => 1,
        });
    }
    Ok(output)
}
pub fn decode_mark(input: &[u8], limits: JournalLimits) -> Result<JournalMark<'_>, JournalError> {
    let (plan_bytes, n) = scan_mark(input, limits)?;
    let mut receipts = Vec::new();
    receipts
        .try_reserve_exact(n)
        .map_err(|_| JournalError::AllocationCapacity)?;
    let mut reader = Reader::new(input);
    reader.take(add(10, plan_bytes.len())?, usize::MAX)?;
    for _ in 0..n {
        receipts.push(receipt(&mut reader)?);
    }
    Ok(JournalMark {
        plan_bytes,
        receipts,
    })
}
