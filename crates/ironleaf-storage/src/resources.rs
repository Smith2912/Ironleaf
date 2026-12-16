//! Original bounded resource custody DTOs. No harvest, clock or login authority.
//! Resource v3 trailer: 96-byte header followed by 45 bytes per ground entry.
use crate::actors::{StoredStack, StoredToolWear};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_wire::{WireError, primitive::Reader};
use ironleaf_world::chunk_position;

pub const MAXIMUM_RESOURCE_GROUND_ITEMS: usize = 256;
pub(crate) const HEADER_BYTES: usize = 96;
pub(crate) const ITEM_BYTES: usize = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredResourceProfile {
    pub material: BlockState,
    pub resource: u32,
    pub resource_stack_limit: u32,
    pub tool: u32,
    pub tool_durability: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredResourceLedger {
    pub revision: u64,
    pub material_budget: u64,
    pub destroyed_material: u64,
    pub tool_budget: u64,
    pub spent_wear: u64,
    pub broken_tools: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredGroundItem {
    pub id: u64,
    pub position: BlockPos,
    pub stack: StoredStack,
    pub available_at: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredGroundState {
    pub revision: u64,
    pub tick: u64,
    pub next_id: u64,
    pub entries: Vec<StoredGroundItem>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredResources {
    pub profile: StoredResourceProfile,
    pub ledger: StoredResourceLedger,
    pub ground: StoredGroundState,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceRecordError {
    Profile,
    ActorShape,
    GroundLimit,
    GroundId,
    GroundOrder,
    GroundChunk,
    Stack,
    UnknownItem,
    NonCanonicalWear,
    MaterialBudget,
    ToolBudget,
    WearBudget,
    ArithmeticOverflow,
    Length,
    AllocationCapacity,
    Wire(WireError),
}
impl From<WireError> for ResourceRecordError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}
fn add(a: u64, b: u64) -> Result<u64, ResourceRecordError> {
    a.checked_add(b)
        .ok_or(ResourceRecordError::ArithmeticOverflow)
}
fn mul(a: u64, b: u64) -> Result<u64, ResourceRecordError> {
    a.checked_mul(b)
        .ok_or(ResourceRecordError::ArithmeticOverflow)
}
pub(crate) fn encoded_size(count: usize) -> Result<usize, ResourceRecordError> {
    if count > MAXIMUM_RESOURCE_GROUND_ITEMS {
        return Err(ResourceRecordError::GroundLimit);
    }
    count
        .checked_mul(ITEM_BYTES)
        .and_then(|n| n.checked_add(HEADER_BYTES))
        .ok_or(ResourceRecordError::ArithmeticOverflow)
}
/// Fixed-size shared typed/encoded validation state; never allocates.
pub(crate) struct Validation {
    profile: StoredResourceProfile,
    ledger: StoredResourceLedger,
    chunk: ChunkPos,
    next_id: u64,
    previous: Option<u64>,
    material: u64,
    tools: u64,
    remaining: u64,
    damage: u64,
}
impl Validation {
    pub(crate) fn new(
        profile: StoredResourceProfile,
        ledger: StoredResourceLedger,
        chunk: ChunkPos,
        default: BlockState,
        next_id: u64,
        count: usize,
    ) -> Result<Self, ResourceRecordError> {
        encoded_size(count)?;
        if profile.resource == profile.tool
            || profile.resource_stack_limit == 0
            || profile.tool_durability == 0
            || default == profile.material
        {
            return Err(ResourceRecordError::Profile);
        }
        if next_id == 0 {
            return Err(ResourceRecordError::GroundId);
        }
        Ok(Self {
            profile,
            ledger,
            chunk,
            next_id,
            previous: None,
            material: 0,
            tools: 0,
            remaining: 0,
            damage: 0,
        })
    }
    pub(crate) fn actor(
        &self,
        count: usize,
        identities: usize,
        maximum: u32,
        slots: usize,
    ) -> Result<(), ResourceRecordError> {
        if count != 1
            || identities != 1
            || !matches!(slots, 37 | 42)
            || maximum != self.profile.resource_stack_limit
        {
            return Err(ResourceRecordError::ActorShape);
        }
        Ok(())
    }
    pub(crate) fn material_cell(&mut self, state: BlockState) -> Result<(), ResourceRecordError> {
        if state == self.profile.material {
            self.material = add(self.material, 1)?;
        }
        Ok(())
    }
    pub(crate) fn stack(&mut self, stack: StoredStack) -> Result<(), ResourceRecordError> {
        if stack.count == 0 {
            return Err(ResourceRecordError::Stack);
        }
        if stack.item == self.profile.resource {
            if stack.count > self.profile.resource_stack_limit || stack.wear.is_some() {
                return Err(ResourceRecordError::Stack);
            }
            self.material = add(self.material, u64::from(stack.count))?;
        } else if stack.item == self.profile.tool {
            let wear = stack.wear.ok_or(ResourceRecordError::Stack)?;
            if stack.count != 1
                || wear.maximum != self.profile.tool_durability
                || wear.damage >= wear.maximum
            {
                return Err(ResourceRecordError::Stack);
            }
            self.tools = add(self.tools, 1)?;
            self.remaining = add(self.remaining, u64::from(wear.maximum - wear.damage))?;
            self.damage = add(self.damage, u64::from(wear.damage))?;
        } else {
            return Err(ResourceRecordError::UnknownItem);
        }
        Ok(())
    }
    pub(crate) fn ground(&mut self, item: StoredGroundItem) -> Result<(), ResourceRecordError> {
        if item.id == 0 || item.id >= self.next_id {
            return Err(ResourceRecordError::GroundId);
        }
        if self.previous.is_some_and(|id| item.id <= id) {
            return Err(ResourceRecordError::GroundOrder);
        }
        if chunk_position(item.position) != self.chunk {
            return Err(ResourceRecordError::GroundChunk);
        }
        self.previous = Some(item.id);
        self.stack(item.stack)
    }
    pub(crate) fn finish(self) -> Result<(), ResourceRecordError> {
        let l = self.ledger;
        if add(self.material, l.destroyed_material)? != l.material_budget {
            return Err(ResourceRecordError::MaterialBudget);
        }
        if add(self.tools, l.broken_tools)? != l.tool_budget {
            return Err(ResourceRecordError::ToolBudget);
        }
        if add(self.remaining, l.spent_wear)?
            != mul(l.tool_budget, u64::from(self.profile.tool_durability))?
            || add(
                self.damage,
                mul(l.broken_tools, u64::from(self.profile.tool_durability))?,
            )? != l.spent_wear
        {
            return Err(ResourceRecordError::WearBudget);
        }
        Ok(())
    }
}
pub(crate) fn encode(resources: &StoredResources, output: &mut Vec<u8>) {
    let p = resources.profile;
    for n in [
        p.material.0,
        p.resource,
        p.resource_stack_limit,
        p.tool,
        p.tool_durability,
    ] {
        output.extend_from_slice(&n.to_be_bytes());
    }
    let l = resources.ledger;
    let g = &resources.ground;
    for n in [
        l.revision,
        l.material_budget,
        l.destroyed_material,
        l.tool_budget,
        l.spent_wear,
        l.broken_tools,
        g.revision,
        g.tick,
        g.next_id,
    ] {
        output.extend_from_slice(&n.to_be_bytes());
    }
    output.extend_from_slice(&(g.entries.len() as u32).to_be_bytes());
    for e in &g.entries {
        output.extend_from_slice(&e.id.to_be_bytes());
        for n in [e.position.x, e.position.y, e.position.z] {
            output.extend_from_slice(&n.to_be_bytes());
        }
        output.extend_from_slice(&e.stack.item.to_be_bytes());
        output.extend_from_slice(&e.stack.count.to_be_bytes());
        let (tag, damage, maximum) = e.stack.wear.map_or((0, 0, 0), |w| (1, w.damage, w.maximum));
        output.push(tag);
        output.extend_from_slice(&damage.to_be_bytes());
        output.extend_from_slice(&maximum.to_be_bytes());
        output.extend_from_slice(&e.available_at.to_be_bytes());
    }
}
fn u32_field(r: &mut Reader<'_>) -> Result<u32, ResourceRecordError> {
    Ok(r.i32_be()? as u32)
}
fn u64_field(r: &mut Reader<'_>) -> Result<u64, ResourceRecordError> {
    Ok(r.i64_be()? as u64)
}
#[derive(Clone, Copy)]
pub(crate) struct Header {
    pub profile: StoredResourceProfile,
    pub ledger: StoredResourceLedger,
    pub revision: u64,
    pub tick: u64,
    pub next_id: u64,
    pub count: usize,
}
pub(crate) fn header(input: &[u8]) -> Result<Header, ResourceRecordError> {
    let mut r = Reader::new(input);
    let profile = StoredResourceProfile {
        material: BlockState(u32_field(&mut r)?),
        resource: u32_field(&mut r)?,
        resource_stack_limit: u32_field(&mut r)?,
        tool: u32_field(&mut r)?,
        tool_durability: u32_field(&mut r)?,
    };
    let ledger = StoredResourceLedger {
        revision: u64_field(&mut r)?,
        material_budget: u64_field(&mut r)?,
        destroyed_material: u64_field(&mut r)?,
        tool_budget: u64_field(&mut r)?,
        spent_wear: u64_field(&mut r)?,
        broken_tools: u64_field(&mut r)?,
    };
    let revision = u64_field(&mut r)?;
    let tick = u64_field(&mut r)?;
    let next_id = u64_field(&mut r)?;
    let count =
        usize::try_from(u32_field(&mut r)?).map_err(|_| ResourceRecordError::ArithmeticOverflow)?;
    if encoded_size(count)? != input.len() {
        return Err(ResourceRecordError::Length);
    }
    Ok(Header {
        profile,
        ledger,
        revision,
        tick,
        next_id,
        count,
    })
}
pub(crate) fn ground(input: &[u8]) -> Result<StoredGroundItem, ResourceRecordError> {
    let mut r = Reader::new(input);
    let id = u64_field(&mut r)?;
    let position = BlockPos {
        x: r.i32_be()?,
        y: r.i32_be()?,
        z: r.i32_be()?,
    };
    let item = u32_field(&mut r)?;
    let count = u32_field(&mut r)?;
    let tag = r.take(1, 1)?[0];
    let damage = u32_field(&mut r)?;
    let maximum = u32_field(&mut r)?;
    let wear = match tag {
        0 if damage == 0 && maximum == 0 => None,
        1 if maximum > 0 && damage < maximum && count == 1 => {
            Some(StoredToolWear { damage, maximum })
        }
        _ => return Err(ResourceRecordError::NonCanonicalWear),
    };
    Ok(StoredGroundItem {
        id,
        position,
        stack: StoredStack { item, count, wear },
        available_at: u64_field(&mut r)?,
    })
}
/// Called only after the complete containing record scan, including equations.
pub(crate) fn decode(input: &[u8]) -> Result<StoredResources, ResourceRecordError> {
    let h = header(input)?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(h.count)
        .map_err(|_| ResourceRecordError::AllocationCapacity)?;
    for bytes in input[HEADER_BYTES..].as_chunks::<ITEM_BYTES>().0 {
        entries.push(ground(bytes)?);
    }
    Ok(StoredResources {
        profile: h.profile,
        ledger: h.ledger,
        ground: StoredGroundState {
            revision: h.revision,
            tick: h.tick,
            next_id: h.next_id,
            entries,
        },
    })
}
