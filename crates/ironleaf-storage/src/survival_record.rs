//! Original, unactivated survival custody record. No filesystem, native menu,
//! authentication, profile selection, migration or fresh-source authority.
//! ILSR v1 wraps an unchanged resource-free ILPR record plus exact table/ground
//! custody and per-tool accounting. Existing ILPR/ILPF formats are untouched.
use crate::{
    actors::{StoredStack, StoredToolWear},
    playable::{
        MAXIMUM_PLAYABLE_BYTES, PlayableError, PlayableLimits, PlayableRecord,
        decode_playable_record, encode_playable_record, validate_playable_record,
    },
    resources::{self, ResourceRecordError, StoredGroundItem, StoredGroundState},
};
use ironleaf_model::BlockState;
use ironleaf_wire::{WireError, primitive::Reader};
use ironleaf_world::chunk_position;

const MAGIC: &[u8; 4] = b"ILSR";
const VERSION: u8 = 1;
// 9 prefix + 113 profile + 104 ledger + 28 ground header + 162 table.
const HEADER: usize = 416;
const GROUND_BYTES: usize = 45;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurvivalProfile {
    /// Caller-assigned rule binding, compared to trusted policy before adoption.
    /// This opaque value is not a native version or authentication assertion.
    pub binding: [u8; 16],
    /// log, planks, stick, table, cobble, wooden pick, stone pick.
    pub items: [u32; 7],
    /// air, log, natural stone, cobble, planks, table.
    pub states: [BlockState; 6],
    pub tool_durability: [u32; 2],
    pub stack_limit: u32,
    /// Explicit immutable/support states outside the transform budget; at most 8.
    pub protected: Vec<BlockState>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaterialUnits {
    pub wood: u64,
    pub stone: u64,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ToolBudget {
    pub issued: u64,
    pub broken: u64,
    pub issued_wear: u64,
    pub spent_wear: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalLedger {
    pub revision: u64,
    pub source: MaterialUnits,
    pub destroyed: MaterialUnits,
    /// Wooden then stone; types cannot offset one another's wear or issuance.
    pub tools: [ToolBudget; 2],
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurvivalRecord {
    /// One actor's 41 player roles followed by its cursor; no legacy resources.
    pub playable: PlayableRecord,
    pub profile: SurvivalProfile,
    pub ledger: SurvivalLedger,
    /// Nonempty inputs are retained withdrawal custody, never active permission.
    pub table: [Option<StoredStack>; 9],
    pub ground: StoredGroundState,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalLimits {
    pub playable: PlayableLimits,
    pub maximum_bytes: usize,
    pub maximum_ground_items: usize,
    pub maximum_tool_durability: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurvivalError {
    Playable(PlayableError),
    Resource(ResourceRecordError),
    Wire(WireError),
    InvalidLimits,
    InvalidMagic,
    UnsupportedVersion(u8),
    ByteLimit,
    Length,
    NonCanonicalTable,
    UnknownWorldState,
    ExpectedBinding,
    AllocationCapacity,
}
impl From<PlayableError> for SurvivalError {
    fn from(value: PlayableError) -> Self {
        Self::Playable(value)
    }
}
impl From<ResourceRecordError> for SurvivalError {
    fn from(value: ResourceRecordError) -> Self {
        Self::Resource(value)
    }
}
impl From<WireError> for SurvivalError {
    fn from(value: WireError) -> Self {
        Self::Wire(value)
    }
}
fn add(a: u64, b: u64) -> Result<u64, SurvivalError> {
    a.checked_add(b)
        .ok_or(ResourceRecordError::ArithmeticOverflow.into())
}
fn mul(a: u64, b: u64) -> Result<u64, SurvivalError> {
    a.checked_mul(b)
        .ok_or(ResourceRecordError::ArithmeticOverflow.into())
}
fn policy(limits: SurvivalLimits) -> Result<(), SurvivalError> {
    if limits.maximum_bytes > MAXIMUM_PLAYABLE_BYTES
        || limits.playable.maximum_bytes > limits.maximum_bytes
        || limits.maximum_ground_items > resources::MAXIMUM_RESOURCE_GROUND_ITEMS
        || limits.maximum_tool_durability == 0
    {
        return Err(SurvivalError::InvalidLimits);
    }
    Ok(())
}
fn size(base: usize, ground: usize, limits: SurvivalLimits) -> Result<usize, SurvivalError> {
    policy(limits)?;
    if ground > limits.maximum_ground_items {
        return Err(ResourceRecordError::GroundLimit.into());
    }
    let total = ground
        .checked_mul(GROUND_BYTES)
        .and_then(|n| n.checked_add(HEADER))
        .and_then(|n| n.checked_add(base))
        .ok_or(ResourceRecordError::ArithmeticOverflow)?;
    if total > limits.maximum_bytes {
        return Err(SurvivalError::ByteLimit);
    }
    Ok(total)
}
fn profile(p: &SurvivalProfile, limits: SurvivalLimits) -> Result<(), SurvivalError> {
    if p.binding == [0; 16]
        || !(4..=64).contains(&p.stack_limit)
        || p.items
            .iter()
            .enumerate()
            .any(|(i, id)| p.items[..i].contains(id))
        || p.states
            .iter()
            .enumerate()
            .any(|(i, id)| p.states[..i].contains(id))
        || p.tool_durability
            .iter()
            .any(|&n| n == 0 || n > limits.maximum_tool_durability)
        || p.protected.len() > 8
        || p.protected
            .iter()
            .enumerate()
            .any(|(i, state)| p.states.contains(state) || p.protected[..i].contains(state))
    {
        return Err(ResourceRecordError::Profile.into());
    }
    Ok(())
}
#[derive(Default)]
struct Totals {
    wood: u64,
    stone: u64,
    live: [u64; 2],
    remaining: [u64; 2],
}
impl Totals {
    fn units(&mut self, wood: u64, stone: u64, count: u64) -> Result<(), SurvivalError> {
        self.wood = add(self.wood, mul(wood, count)?)?;
        self.stone = add(self.stone, mul(stone, count)?)?;
        Ok(())
    }
    fn stack(&mut self, p: &SurvivalProfile, stack: StoredStack) -> Result<(), SurvivalError> {
        let index = p
            .items
            .iter()
            .position(|&id| id == stack.item)
            .ok_or(ResourceRecordError::UnknownItem)?;
        if stack.count == 0 || stack.count > p.stack_limit {
            return Err(ResourceRecordError::Stack.into());
        }
        let (wood, stone) = [(8, 0), (2, 0), (1, 0), (8, 0), (0, 1), (8, 0), (2, 3)][index];
        if index >= 5 {
            let tool = index - 5;
            let wear = stack.wear.ok_or(ResourceRecordError::NonCanonicalWear)?;
            if stack.count != 1
                || wear.maximum != p.tool_durability[tool]
                || wear.damage >= wear.maximum
            {
                return Err(ResourceRecordError::NonCanonicalWear.into());
            }
            self.live[tool] = add(self.live[tool], 1)?;
            self.remaining[tool] =
                add(self.remaining[tool], u64::from(wear.maximum - wear.damage))?;
        } else if stack.wear.is_some() {
            return Err(ResourceRecordError::NonCanonicalWear.into());
        }
        self.units(wood, stone, u64::from(stack.count))
    }
    fn block(&mut self, p: &SurvivalProfile, state: BlockState) -> Result<(), SurvivalError> {
        if let Some(i) = p.states.iter().position(|&s| s == state) {
            let (wood, stone) = [(0, 0), (8, 0), (0, 1), (0, 1), (2, 0), (8, 0)][i];
            self.units(wood, stone, 1)
        } else if p.protected.contains(&state) {
            Ok(())
        } else {
            Err(SurvivalError::UnknownWorldState)
        }
    }
    fn finish(self, p: &SurvivalProfile, ledger: SurvivalLedger) -> Result<(), SurvivalError> {
        if add(self.wood, ledger.destroyed.wood)? != ledger.source.wood
            || add(self.stone, ledger.destroyed.stone)? != ledger.source.stone
        {
            return Err(ResourceRecordError::MaterialBudget.into());
        }
        for (i, t) in ledger.tools.into_iter().enumerate() {
            if add(self.live[i], t.broken)? != t.issued {
                return Err(ResourceRecordError::ToolBudget.into());
            }
            if mul(t.issued, u64::from(p.tool_durability[i]))? != t.issued_wear
                || add(self.remaining[i], t.spent_wear)? != t.issued_wear
            {
                return Err(ResourceRecordError::WearBudget.into());
            }
        }
        Ok(())
    }
}
fn validate_parts(
    base: &PlayableRecord,
    p: &SurvivalProfile,
    ledger: SurvivalLedger,
    table: &[Option<StoredStack>; 9],
    next_id: u64,
    entries: impl Iterator<Item = Result<StoredGroundItem, SurvivalError>>,
    limits: SurvivalLimits,
) -> Result<(), SurvivalError> {
    profile(p, limits)?;
    if base.resources.is_some()
        || base.actors.entries.len() != 1
        || base.identities.len() != 1
        || base.actors.entries[0].inventory.len() != 42
        || base.actors.entries[0].maximum_stack_count != p.stack_limit
        || base.world.default_state != p.states[0]
    {
        return Err(ResourceRecordError::ActorShape.into());
    }
    if next_id == 0 {
        return Err(ResourceRecordError::GroundId.into());
    }
    let mut totals = Totals::default();
    for &(_, state) in &base.world.entries {
        totals.block(p, state)?;
    }
    for stack in base.actors.entries[0]
        .inventory
        .iter()
        .chain(table)
        .flatten()
        .copied()
    {
        totals.stack(p, stack)?;
    }
    let mut previous = 0;
    let mut count = 0usize;
    for entry in entries {
        let entry = entry?;
        count = count
            .checked_add(1)
            .ok_or(ResourceRecordError::ArithmeticOverflow)?;
        if count > limits.maximum_ground_items {
            return Err(ResourceRecordError::GroundLimit.into());
        }
        if entry.id <= previous || entry.id >= next_id {
            return Err(ResourceRecordError::GroundOrder.into());
        }
        if chunk_position(entry.position) != base.world.position {
            return Err(ResourceRecordError::GroundChunk.into());
        }
        totals.stack(p, entry.stack)?;
        previous = entry.id;
    }
    totals.finish(p, ledger)
}
pub fn validate_survival_record(
    record: &SurvivalRecord,
    limits: SurvivalLimits,
) -> Result<usize, SurvivalError> {
    let base = validate_playable_record(&record.playable, limits.playable)?;
    let length = size(base, record.ground.entries.len(), limits)?;
    validate_parts(
        &record.playable,
        &record.profile,
        record.ledger,
        &record.table,
        record.ground.next_id,
        record.ground.entries.iter().copied().map(Ok),
        limits,
    )?;
    Ok(length)
}
fn u32_field(r: &mut Reader<'_>) -> Result<u32, SurvivalError> {
    Ok(r.i32_be()? as u32)
}
fn u64_field(r: &mut Reader<'_>) -> Result<u64, SurvivalError> {
    Ok(r.i64_be()? as u64)
}
fn write_stack(out: &mut Vec<u8>, stack: StoredStack) {
    out.extend_from_slice(&stack.item.to_be_bytes());
    out.extend_from_slice(&stack.count.to_be_bytes());
    let (tag, damage, maximum) = stack.wear.map_or((0, 0, 0), |w| (1, w.damage, w.maximum));
    out.push(tag);
    out.extend_from_slice(&damage.to_be_bytes());
    out.extend_from_slice(&maximum.to_be_bytes());
}
fn read_stack(r: &mut Reader<'_>) -> Result<StoredStack, SurvivalError> {
    let item = u32_field(r)?;
    let count = u32_field(r)?;
    let tag = r.take(1, 1)?[0];
    let damage = u32_field(r)?;
    let maximum = u32_field(r)?;
    let wear = match tag {
        0 if damage == 0 && maximum == 0 => None,
        1 if maximum > 0 && damage < maximum && count == 1 => {
            Some(StoredToolWear { damage, maximum })
        }
        _ => return Err(ResourceRecordError::NonCanonicalWear.into()),
    };
    Ok(StoredStack { item, count, wear })
}
pub fn encode_survival_record(
    record: &SurvivalRecord,
    limits: SurvivalLimits,
) -> Result<Vec<u8>, SurvivalError> {
    let length = validate_survival_record(record, limits)?;
    let base = encode_playable_record(&record.playable, limits.playable)?;
    let mut out = Vec::new();
    out.try_reserve_exact(length)
        .map_err(|_| SurvivalError::AllocationCapacity)?;
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&(base.len() as u32).to_be_bytes());
    let p = &record.profile;
    out.extend_from_slice(&p.binding);
    for n in p.items {
        out.extend_from_slice(&n.to_be_bytes());
    }
    for n in p.states {
        out.extend_from_slice(&n.0.to_be_bytes());
    }
    for n in p.tool_durability {
        out.extend_from_slice(&n.to_be_bytes());
    }
    out.extend_from_slice(&p.stack_limit.to_be_bytes());
    out.push(p.protected.len() as u8);
    for i in 0..8 {
        out.extend_from_slice(&p.protected.get(i).map_or(0, |s| s.0).to_be_bytes());
    }
    let l = record.ledger;
    for n in [
        l.revision,
        l.source.wood,
        l.source.stone,
        l.destroyed.wood,
        l.destroyed.stone,
    ] {
        out.extend_from_slice(&n.to_be_bytes());
    }
    for t in l.tools {
        for n in [t.issued, t.broken, t.issued_wear, t.spent_wear] {
            out.extend_from_slice(&n.to_be_bytes());
        }
    }
    let g = &record.ground;
    for n in [g.revision, g.tick, g.next_id] {
        out.extend_from_slice(&n.to_be_bytes());
    }
    out.extend_from_slice(&(g.entries.len() as u32).to_be_bytes());
    for cell in record.table {
        if let Some(stack) = cell {
            out.push(1);
            write_stack(&mut out, stack);
        } else {
            out.extend_from_slice(&[0; 18]);
        }
    }
    out.extend_from_slice(&base);
    for e in &g.entries {
        out.extend_from_slice(&e.id.to_be_bytes());
        for n in [e.position.x, e.position.y, e.position.z] {
            out.extend_from_slice(&n.to_be_bytes());
        }
        write_stack(&mut out, e.stack);
        out.extend_from_slice(&e.available_at.to_be_bytes());
    }
    Ok(out)
}
struct Scanned<'a> {
    profile: SurvivalProfile,
    ledger: SurvivalLedger,
    table: [Option<StoredStack>; 9],
    revision: u64,
    tick: u64,
    next_id: u64,
    base: &'a [u8],
    ground: &'a [u8],
}
fn scan(input: &[u8], limits: SurvivalLimits) -> Result<Scanned<'_>, SurvivalError> {
    policy(limits)?;
    if input.len() > limits.maximum_bytes {
        return Err(SurvivalError::ByteLimit);
    }
    let mut r = Reader::new(input);
    if r.take(4, 4)? != MAGIC {
        return Err(SurvivalError::InvalidMagic);
    }
    let version = r.take(1, 1)?[0];
    if version != VERSION {
        return Err(SurvivalError::UnsupportedVersion(version));
    }
    let base_len = u32_field(&mut r)? as usize;
    let mut binding = [0; 16];
    binding.copy_from_slice(r.take(16, 16)?);
    let mut items = [0; 7];
    for n in &mut items {
        *n = u32_field(&mut r)?;
    }
    let mut states = [BlockState(0); 6];
    for n in &mut states {
        *n = BlockState(u32_field(&mut r)?);
    }
    let mut tool_durability = [0; 2];
    for n in &mut tool_durability {
        *n = u32_field(&mut r)?;
    }
    let stack_limit = u32_field(&mut r)?;
    let protected_count = usize::from(r.take(1, 1)?[0]);
    if protected_count > 8 {
        return Err(ResourceRecordError::Profile.into());
    }
    let mut protected = Vec::new();
    protected
        .try_reserve_exact(protected_count)
        .map_err(|_| SurvivalError::AllocationCapacity)?;
    for i in 0..8 {
        let state = u32_field(&mut r)?;
        if i < protected_count {
            protected.push(BlockState(state));
        } else if state != 0 {
            return Err(ResourceRecordError::Profile.into());
        }
    }
    let profile_value = SurvivalProfile {
        binding,
        items,
        states,
        tool_durability,
        stack_limit,
        protected,
    };
    profile(&profile_value, limits)?;
    let revision = u64_field(&mut r)?;
    let source = MaterialUnits {
        wood: u64_field(&mut r)?,
        stone: u64_field(&mut r)?,
    };
    let destroyed = MaterialUnits {
        wood: u64_field(&mut r)?,
        stone: u64_field(&mut r)?,
    };
    let mut tools = [ToolBudget::default(); 2];
    for t in &mut tools {
        *t = ToolBudget {
            issued: u64_field(&mut r)?,
            broken: u64_field(&mut r)?,
            issued_wear: u64_field(&mut r)?,
            spent_wear: u64_field(&mut r)?,
        };
    }
    let ledger = SurvivalLedger {
        revision,
        source,
        destroyed,
        tools,
    };
    let ground_revision = u64_field(&mut r)?;
    let tick = u64_field(&mut r)?;
    let next_id = u64_field(&mut r)?;
    let count = u32_field(&mut r)? as usize;
    if size(base_len, count, limits)? != input.len() {
        return Err(SurvivalError::Length);
    }
    let mut table = [None; 9];
    for cell in &mut table {
        match r.take(1, 1)?[0] {
            0 => {
                if r.take(17, 17)?.iter().any(|&v| v != 0) {
                    return Err(SurvivalError::NonCanonicalTable);
                }
            }
            1 => *cell = Some(read_stack(&mut r)?),
            _ => return Err(SurvivalError::NonCanonicalTable),
        }
    }
    let base = r.take(base_len, limits.playable.maximum_bytes)?;
    let ground = r.take(count * GROUND_BYTES, limits.maximum_bytes)?;
    if !r.remaining().is_empty() {
        return Err(SurvivalError::Length);
    }
    Ok(Scanned {
        profile: profile_value,
        ledger,
        table,
        revision: ground_revision,
        tick,
        next_id,
        base,
        ground,
    })
}
/// All outer counts/extents are bounded before nested base decoding. Full
/// equations and ground entries are checked before allocating the ground vector.
/// The bounded legacy decoder still allocates the validated base world/actors.
pub fn decode_survival_record(
    input: &[u8],
    limits: SurvivalLimits,
) -> Result<SurvivalRecord, SurvivalError> {
    let s = scan(input, limits)?;
    let base = decode_playable_record(s.base, limits.playable)?;
    validate_parts(
        &base,
        &s.profile,
        s.ledger,
        &s.table,
        s.next_id,
        s.ground
            .as_chunks::<GROUND_BYTES>()
            .0
            .iter()
            .map(|v| resources::ground(v).map_err(Into::into)),
        limits,
    )?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(s.ground.len() / GROUND_BYTES)
        .map_err(|_| SurvivalError::AllocationCapacity)?;
    for bytes in s.ground.as_chunks::<GROUND_BYTES>().0 {
        entries.push(resources::ground(bytes)?);
    }
    Ok(SurvivalRecord {
        playable: base,
        profile: s.profile,
        ledger: s.ledger,
        table: s.table,
        ground: StoredGroundState {
            revision: s.revision,
            tick: s.tick,
            next_id: s.next_id,
            entries,
        },
    })
}
/// Explicit trusted-policy admission. A saved profile never selects a mode or
/// native rule set. Mismatch returns an error and leaves the input unchanged.
pub fn decode_survival_record_for(
    input: &[u8],
    limits: SurvivalLimits,
    expected_world: [u8; 16],
    expected_profile: &SurvivalProfile,
) -> Result<SurvivalRecord, SurvivalError> {
    let result = decode_survival_record(input, limits)?;
    if result.playable.world_id != expected_world || &result.profile != expected_profile {
        return Err(SurvivalError::ExpectedBinding);
    }
    Ok(result)
}
