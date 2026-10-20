//! Finite parent-relayed CB12/CB14/CB6b layouts with original narrow admission policy.
//! Raw item IDs are opaque caller-bound inputs. Empty component patches preserve
//! defaults. The sole supported added component is pinned26.3 damage (ID3,
//! VarInt); no registry dataset, authentication or send permit is supplied.
use ironleaf_wire::{
    WireError,
    primitive::{decode_varint, encode_varint},
};

/// Finite plain-stack wire cap; item-specific authority stays with the owner.
/// The controlled cobblestone default is64; worn tool stacks remain singular.
pub const MAXIMUM_STACK_COUNT: u8 = 64;
pub const MENU_SLOTS: usize = 46;
pub const HOTBAR_START: usize = 36;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryStack {
    pub count: u8,
    pub item_id: i32,
    /// A single damage addition; None retains the item's default patch.
    pub damage: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerContent {
    pub state_id: i32,
    pub slots: [Option<InventoryStack>; MENU_SLOTS],
    pub carried: Option<InventoryStack>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerSlot {
    pub state_id: i32,
    pub slot: i16,
    pub stack: Option<InventoryStack>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
// Fixed 46-slot inline custody keeps decoding allocation-free. The selected
// variant intentionally shares this bounded representation rather than boxing.
#[allow(clippy::large_enum_variant)]
pub enum InventoryPayload {
    Content(ContainerContent),
    Slot(ContainerSlot),
    Selected(u8),
}
const _: () = assert!(core::mem::size_of::<InventoryPayload>() <= 1024);
impl InventoryPayload {
    pub fn id(&self) -> i32 {
        match self {
            Self::Content(_) => 0x12,
            Self::Slot(_) => 0x14,
            Self::Selected(_) => 0x6b,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryLimits {
    pub maximum_payload_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryCodecError {
    InvalidLimits,
    PayloadLimit,
    UnknownPacketId(i32),
    NonCanonical,
    Container,
    State,
    SlotCount,
    Slot,
    StackCount,
    ItemId,
    ComponentPatch,
    Carried,
    Selected,
    TrailingPayload,
    AllocationCapacity,
    Wire(WireError),
}
fn policy(limits: InventoryLimits) -> Result<(), InventoryCodecError> {
    if limits.maximum_payload_bytes > 512 {
        return Err(InventoryCodecError::InvalidLimits);
    }
    Ok(())
}
fn canonical(input: &mut &[u8]) -> Result<i32, InventoryCodecError> {
    let (value, count) = decode_varint(input).map_err(InventoryCodecError::Wire)?;
    let (encoded, size) = encode_varint(value);
    if size != count || input[..count] != encoded[..size] {
        return Err(InventoryCodecError::NonCanonical);
    }
    *input = &input[count..];
    Ok(value)
}
pub(crate) fn stack(input: &mut &[u8]) -> Result<Option<InventoryStack>, InventoryCodecError> {
    let count = canonical(input)?;
    if count == 0 {
        return Ok(None);
    }
    if !(1..=i32::from(MAXIMUM_STACK_COUNT)).contains(&count) {
        return Err(InventoryCodecError::StackCount);
    }
    let item_id = canonical(input)?;
    if item_id < 0 {
        return Err(InventoryCodecError::ItemId);
    }
    let additions = canonical(input)?;
    if !(0..=1).contains(&additions) || canonical(input)? != 0 {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let damage = if additions == 1 {
        if count != 1 || canonical(input)? != 3 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        let damage = canonical(input)?;
        if damage < 0 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        Some(damage as u32)
    } else {
        None
    };
    Ok(Some(InventoryStack {
        count: count as u8,
        item_id,
        damage,
    }))
}
/// Allocation-free full decoding: container0, exact46-slot content with its
/// carried cursor, or one signed BE menu slot0..45.
/// Canonical encoding and count1..64 are finite admission bounds. Item defaults
/// and any stricter inventory/profile limit remain caller-owned authority.
pub fn decode_inventory_payload(
    id: i32,
    payload: &[u8],
    limits: InventoryLimits,
) -> Result<InventoryPayload, InventoryCodecError> {
    policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut input = payload;
    let value = match id {
        0x12 => {
            if canonical(&mut input)? != 0 {
                return Err(InventoryCodecError::Container);
            }
            let state_id = canonical(&mut input)?;
            if state_id < 0 {
                return Err(InventoryCodecError::State);
            }
            if canonical(&mut input)? != MENU_SLOTS as i32 {
                return Err(InventoryCodecError::SlotCount);
            }
            let mut slots = [None; MENU_SLOTS];
            for slot in &mut slots {
                *slot = stack(&mut input)?;
            }
            let carried = stack(&mut input)?;
            InventoryPayload::Content(ContainerContent {
                state_id,
                slots,
                carried,
            })
        }
        0x6b => {
            let index = canonical(&mut input)?;
            if !(0..=8).contains(&index) {
                return Err(InventoryCodecError::Selected);
            }
            InventoryPayload::Selected(index as u8)
        }
        0x14 => {
            if canonical(&mut input)? != 0 {
                return Err(InventoryCodecError::Container);
            }
            let state_id = canonical(&mut input)?;
            if state_id < 0 {
                return Err(InventoryCodecError::State);
            }
            let bytes = input
                .get(..2)
                .ok_or(InventoryCodecError::Wire(WireError::Incomplete))?;
            let slot = i16::from_be_bytes([bytes[0], bytes[1]]);
            input = &input[2..];
            if !(0..MENU_SLOTS as i16).contains(&slot) {
                return Err(InventoryCodecError::Slot);
            }
            InventoryPayload::Slot(ContainerSlot {
                state_id,
                slot,
                stack: stack(&mut input)?,
            })
        }
        _ => return Err(InventoryCodecError::UnknownPacketId(id)),
    };
    if !input.is_empty() {
        return Err(InventoryCodecError::TrailingPayload);
    }
    Ok(value)
}
fn append(output: &mut Vec<u8>, value: i32) {
    let (bytes, size) = encode_varint(value);
    output.extend_from_slice(&bytes[..size]);
}
pub(crate) fn stack_size(value: Option<InventoryStack>) -> Result<usize, InventoryCodecError> {
    match value {
        None => Ok(1),
        Some(stack) => {
            if !(1..=MAXIMUM_STACK_COUNT).contains(&stack.count) {
                return Err(InventoryCodecError::StackCount);
            }
            if stack.item_id < 0 {
                return Err(InventoryCodecError::ItemId);
            }
            let damage_size = match stack.damage {
                Some(damage) if stack.count == 1 && damage <= i32::MAX as u32 => {
                    1 + encode_varint(damage as i32).1
                }
                Some(_) => return Err(InventoryCodecError::ComponentPatch),
                None => 0,
            };
            Ok(3 + encode_varint(stack.item_id).1 + damage_size)
        }
    }
}
pub(crate) fn append_stack(output: &mut Vec<u8>, value: Option<InventoryStack>) {
    match value {
        None => append(output, 0),
        Some(stack) => {
            append(output, i32::from(stack.count));
            append(output, stack.item_id);
            append(output, i32::from(stack.damage.is_some()));
            append(output, 0);
            if let Some(damage) = stack.damage {
                append(output, 3);
                append(output, damage as i32);
            }
        }
    }
}
/// Full scalar/size preflight before one fallible reservation. Packet/framing ID
/// is excluded. Plain/default stacks retain empty patches; an explicit damage
/// addition uses the sole supported schema. Item defaults are caller-qualified.
pub fn encode_inventory_payload(
    value: &InventoryPayload,
    limits: InventoryLimits,
) -> Result<Vec<u8>, InventoryCodecError> {
    policy(limits)?;
    let size = match value {
        InventoryPayload::Selected(index) => {
            if *index > 8 {
                return Err(InventoryCodecError::Selected);
            }
            1
        }
        InventoryPayload::Slot(value) => {
            if value.state_id < 0 {
                return Err(InventoryCodecError::State);
            }
            if !(0..MENU_SLOTS as i16).contains(&value.slot) {
                return Err(InventoryCodecError::Slot);
            }
            3 + encode_varint(value.state_id).1 + stack_size(value.stack)?
        }
        InventoryPayload::Content(content) => {
            if content.state_id < 0 {
                return Err(InventoryCodecError::State);
            }
            let mut size = 2 + encode_varint(content.state_id).1 + stack_size(content.carried)?;
            for slot in content.slots {
                size += stack_size(slot)?;
            }
            size
        }
    };
    if size > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| InventoryCodecError::AllocationCapacity)?;
    match value {
        InventoryPayload::Selected(index) => append(&mut output, i32::from(*index)),
        InventoryPayload::Slot(value) => {
            append(&mut output, 0);
            append(&mut output, value.state_id);
            output.extend_from_slice(&value.slot.to_be_bytes());
            append_stack(&mut output, value.stack);
        }
        InventoryPayload::Content(content) => {
            append(&mut output, 0);
            append(&mut output, content.state_id);
            append(&mut output, MENU_SLOTS as i32);
            for slot in content.slots {
                append_stack(&mut output, slot);
            }
            append_stack(&mut output, content.carried);
        }
    }
    Ok(output)
}

/// Separate bounded content body for a caller-bound container identity.
/// This is neither an OpenScreen/menu binding nor connection/send authority.
/// Exactly46 positions cover the finite player/table projections; the caller
/// retains menu-specific roles. Negative/special container sentinels are outside
/// this narrow admission policy, even though the underlying primitive is signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerContentEnvelope {
    pub container_id: i32,
    pub content: ContainerContent,
}

/// Canonical container-ID VarInt, state-ID VarInt, exact46 optional stacks and
/// separate optional cursor, excluding packet ID/framing. Stack/component and
/// payload policies are identical to the existing finite inventory codec.
pub fn decode_container_content(
    payload: &[u8],
    limits: InventoryLimits,
) -> Result<ContainerContentEnvelope, InventoryCodecError> {
    policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut input = payload;
    let container_id = canonical(&mut input)?;
    if container_id < 0 {
        return Err(InventoryCodecError::Container);
    }
    let state_id = canonical(&mut input)?;
    if state_id < 0 {
        return Err(InventoryCodecError::State);
    }
    if canonical(&mut input)? != MENU_SLOTS as i32 {
        return Err(InventoryCodecError::SlotCount);
    }
    let mut slots = [None; MENU_SLOTS];
    for slot in &mut slots {
        *slot = stack(&mut input)?;
    }
    let carried = stack(&mut input)?;
    if !input.is_empty() {
        return Err(InventoryCodecError::TrailingPayload);
    }
    Ok(ContainerContentEnvelope {
        container_id,
        content: ContainerContent {
            state_id,
            slots,
            carried,
        },
    })
}

/// Validate every scalar/stack and complete size before one bounded reservation.
/// Container0 is byte-identical to the unchanged legacy Content encoding.
/// The envelope supplies no native packet ID, active-menu or replay permission.
pub fn encode_container_content(
    value: &ContainerContentEnvelope,
    limits: InventoryLimits,
) -> Result<Vec<u8>, InventoryCodecError> {
    policy(limits)?;
    if value.container_id < 0 {
        return Err(InventoryCodecError::Container);
    }
    let content = &value.content;
    if content.state_id < 0 {
        return Err(InventoryCodecError::State);
    }
    let mut size = encode_varint(value.container_id).1
        + encode_varint(content.state_id).1
        + encode_varint(MENU_SLOTS as i32).1
        + stack_size(content.carried)?;
    // Fixed46 slots and finite stack/VarInt sizes bound this sum independently
    // of attacker-controlled lengths; no unbounded list allocation is involved.
    for slot in content.slots {
        size += stack_size(slot)?;
    }
    if size > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| InventoryCodecError::AllocationCapacity)?;
    append(&mut output, value.container_id);
    append(&mut output, content.state_id);
    append(&mut output, MENU_SLOTS as i32);
    for slot in content.slots {
        append_stack(&mut output, slot);
    }
    append_stack(&mut output, content.carried);
    Ok(output)
}
