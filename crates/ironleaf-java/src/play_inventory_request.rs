//! Original bounded structural decoder for the pinned26.3 ContainerClick layout.
//! Predictions and component hashes are untrusted claims, never item authority.
//! Summaries may verify a server-derived candidate; they never supply items.
use ironleaf_wire::{
    WireError,
    primitive::{Reader, encode_varint},
};

pub const PACKET_ID: i32 = 0x12;
pub const MAXIMUM_PAYLOAD_BYTES: usize = 4096;
pub const MENU_SLOTS: usize = 46;
const MAXIMUM_COMPONENTS: usize = 256;

/// Original scalar CRC32C for the pinned typed-integer prediction domain:
/// integer tag8 followed by the value's four little-endian bytes. This hash is
/// not item authority, cryptographic authentication or a resource identity.
pub fn damage_hash(damage: u32) -> u32 {
    let bytes = damage.to_le_bytes();
    let mut crc = u32::MAX;
    for byte in [8, bytes[0], bytes[1], bytes[2], bytes[3]] {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0x82f6_3b78 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryRequest {
    pub state_id: i32,
    pub slot: i16,
    pub button: i8,
    pub mode: u8,
    pub changed_slots: u8,
    pub changed_mask: u64,
    pub predicted_slots: [Option<PredictedStack>; MENU_SLOTS],
    pub carried: Option<PredictedStack>,
    /// Unsupported schemas remain opaque. A recognized damage hash is still
    /// only a claim until compared with a server-derived candidate.
    pub opaque_components: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PredictedStack {
    pub item_id: i32,
    pub count: u32,
    /// Untrusted typed-value hash for the sole admitted DAMAGE addition.
    /// Equality is useful only against a server-derived expected stack.
    pub damage_hash: Option<u32>,
}
const _: () = assert!(core::mem::size_of::<InventoryRequest>() <= 1536);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryRequestError {
    PayloadLimit,
    Wire(WireError),
    NonCanonical,
    Container,
    State,
    Slot,
    Button,
    Mode,
    ChangedSlots,
    DuplicateSlot,
    Presence,
    Item,
    Count,
    Components,
    DuplicateComponent,
    TrailingPayload,
}
impl From<WireError> for InventoryRequestError {
    fn from(v: WireError) -> Self {
        Self::Wire(v)
    }
}
fn fixed<const N: usize>(r: &mut Reader<'_>) -> Result<[u8; N], InventoryRequestError> {
    let mut b = [0; N];
    b.copy_from_slice(r.take(N, N)?);
    Ok(b)
}
fn varint(r: &mut Reader<'_>) -> Result<i32, InventoryRequestError> {
    let start = r.remaining();
    let value = r.varint()?;
    let used = start.len() - r.remaining().len();
    let (bytes, n) = encode_varint(value);
    if n != used || start[..used] != bytes[..n] {
        return Err(InventoryRequestError::NonCanonical);
    }
    Ok(value)
}
fn component(r: &mut Reader<'_>) -> Result<i32, InventoryRequestError> {
    let id = varint(r)?;
    if id < 0 {
        return Err(InventoryRequestError::Components);
    }
    Ok(id)
}
fn hashed_stack(
    r: &mut Reader<'_>,
) -> Result<(Option<PredictedStack>, bool), InventoryRequestError> {
    match fixed::<1>(r)?[0] {
        0 => return Ok((None, false)),
        1 => {}
        _ => return Err(InventoryRequestError::Presence),
    }
    // Registry IDs remain opaque: no lookup, item creation or hash acceptance.
    let item_id = varint(r)?;
    if item_id < 0 {
        return Err(InventoryRequestError::Item);
    }
    let count = varint(r)?;
    if count <= 0 {
        return Err(InventoryRequestError::Count);
    }
    let additions = varint(r)?;
    if !(0..=MAXIMUM_COMPONENTS as i32).contains(&additions) {
        return Err(InventoryRequestError::Components);
    }
    let mut added = [-1; MAXIMUM_COMPONENTS];
    let mut damage_hash = None;
    let mut opaque = false;
    for index in 0..additions as usize {
        let id = component(r)?;
        if added[..index].contains(&id) {
            return Err(InventoryRequestError::DuplicateComponent);
        }
        added[index] = id;
        // Component values are fixed big-endian hashes, not component schemas.
        let hash = u32::from_be_bytes(fixed::<4>(r)?);
        if id == 3 && additions == 1 && count == 1 {
            damage_hash = Some(hash);
        } else {
            opaque = true;
        }
    }
    let removals = varint(r)?;
    if !(0..=MAXIMUM_COMPONENTS as i32).contains(&removals) {
        return Err(InventoryRequestError::Components);
    }
    let mut removed = [-1; MAXIMUM_COMPONENTS];
    for index in 0..removals as usize {
        let id = component(r)?;
        if removed[..index].contains(&id) || added[..additions as usize].contains(&id) {
            return Err(InventoryRequestError::DuplicateComponent);
        }
        removed[index] = id;
    }
    Ok((
        Some(PredictedStack {
            item_id,
            count: count as u32,
            damage_hash,
        }),
        opaque || removals != 0,
    ))
}
/// Fully parses one menu0 request with at most46 unique slot predictions and
/// 256 added/removed hashes per stack. Only bounded scalar summaries survive;
/// opaque component hashes are discarded and flagged, never treated as state.
/// Payload and structural caps are local refusal policy, not protocol maxima.
pub fn decode(payload: &[u8]) -> Result<InventoryRequest, InventoryRequestError> {
    decode_for_container(payload, 0)
}
/// One parser; expected identity comes from the server's current publication.
/// Parsing grants no lifecycle, replay, item or semantic authority.
pub fn decode_for_container(
    payload: &[u8],
    expected_container_id: i32,
) -> Result<InventoryRequest, InventoryRequestError> {
    if payload.len() > MAXIMUM_PAYLOAD_BYTES {
        return Err(InventoryRequestError::PayloadLimit);
    }
    let mut r = Reader::new(payload);
    if expected_container_id < 0 || varint(&mut r)? != expected_container_id {
        return Err(InventoryRequestError::Container);
    }
    let state_id = varint(&mut r)?;
    if state_id < 0 {
        return Err(InventoryRequestError::State);
    }
    let slot = i16::from_be_bytes(fixed(&mut r)?);
    if slot != -999 && !(0..MENU_SLOTS as i16).contains(&slot) {
        return Err(InventoryRequestError::Slot);
    }
    let button = fixed::<1>(&mut r)?[0] as i8;
    if !(0..=10).contains(&button) && button != 40 {
        return Err(InventoryRequestError::Button);
    }
    let mode = varint(&mut r)?;
    if !(0..=6).contains(&mode) {
        return Err(InventoryRequestError::Mode);
    }
    let changed = varint(&mut r)?;
    if !(0..=MENU_SLOTS as i32).contains(&changed) {
        return Err(InventoryRequestError::ChangedSlots);
    }
    let mut seen = [false; MENU_SLOTS];
    let mut changed_mask = 0u64;
    let mut predicted_slots = [None; MENU_SLOTS];
    let mut opaque_components = false;
    for _ in 0..changed {
        let key = i16::from_be_bytes(fixed(&mut r)?);
        if !(0..MENU_SLOTS as i16).contains(&key) {
            return Err(InventoryRequestError::Slot);
        }
        if seen[key as usize] {
            return Err(InventoryRequestError::DuplicateSlot);
        }
        seen[key as usize] = true;
        changed_mask |= 1u64 << key;
        let (prediction, opaque) = hashed_stack(&mut r)?;
        predicted_slots[key as usize] = prediction;
        opaque_components |= opaque;
    }
    let (carried, opaque) = hashed_stack(&mut r)?;
    opaque_components |= opaque;
    if !r.remaining().is_empty() {
        return Err(InventoryRequestError::TrailingPayload);
    }
    Ok(InventoryRequest {
        state_id,
        slot,
        button,
        mode: mode as u8,
        changed_slots: changed as u8,
        changed_mask,
        predicted_slots,
        carried,
        opaque_components,
    })
}
