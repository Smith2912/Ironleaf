//! Original bounded protocol777 advisory controls. Format facts and scope are in
//! docs/PLAYTEST_PACKET_COVERAGE.md. Successful validation grants no authority.
use ironleaf_wire::{
    WireError,
    primitive::{Reader, encode_varint},
};

pub const ATTACK_ID: i32 = 0x01;
pub const CHAT_ACK_ID: i32 = 0x06;
pub const CHAT_COMMAND_ID: i32 = 0x07;
pub const CHAT_COMMAND_SIGNED_ID: i32 = 0x08;
pub const CHAT_ID: i32 = 0x09;
pub const PICK_ITEM_FROM_BLOCK_ID: i32 = 0x24;
pub const PICK_ITEM_FROM_ENTITY_ID: i32 = 0x25;
pub const PLACE_RECIPE_ID: i32 = 0x27;
pub const PLAYER_COMMAND_ID: i32 = 42;
pub const CONTAINER_CLOSE_ID: i32 = 19;
pub const PLAYER_ABILITIES_ID: i32 = 40;
pub const PUNCH_ID: i32 = 46;
pub const RECIPE_BOOK_SETTINGS_ID: i32 = 47;
pub const RECIPE_BOOK_SEEN_RECIPE_ID: i32 = 0x30;
pub const MAXIMUM_PAYLOAD_BYTES: usize = 4095;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlError {
    Wire(WireError),
    NonCanonicalVarInt,
    TrailingPayload,
    InvalidEnum,
    InvalidBoolean,
    InvalidFlags,
    InvalidEntity,
    InvalidCommandData,
    OutsideScope,
    UnknownPacketId(i32),
}
impl From<WireError> for ControlError {
    fn from(value: WireError) -> Self {
        Self::Wire(value)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvisoryControl {
    Sprint {
        active: bool,
    },
    OtherPlayerCommand,
    CloseDefaultInventory,
    GroundAbilities,
    Punch,
    RecipeBookSettings {
        book: u8,
        open: bool,
        filtering: bool,
    },
}
fn varint(reader: &mut Reader<'_>) -> Result<i32, ControlError> {
    let start = reader.remaining();
    let value = reader.varint()?;
    let used = start.len() - reader.remaining().len();
    let (canonical, length) = encode_varint(value);
    if used != length || start[..used] != canonical[..length] {
        return Err(ControlError::NonCanonicalVarInt);
    }
    Ok(value)
}
fn byte(reader: &mut Reader<'_>) -> Result<u8, ControlError> {
    Ok(reader.take(1, 1)?[0])
}
fn boolean(reader: &mut Reader<'_>) -> Result<bool, ControlError> {
    match byte(reader)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(ControlError::InvalidBoolean),
    }
}
fn bounded_utf8(reader: &mut Reader<'_>, max_utf16_units: usize) -> Result<(), ControlError> {
    let length = usize::try_from(varint(reader)?).map_err(|_| WireError::NegativeLength)?;
    let bytes = reader.take(length, max_utf16_units.saturating_mul(3))?;
    let text = core::str::from_utf8(bytes).map_err(|_| WireError::InvalidUtf8)?;
    let mut available = max_utf16_units;
    for character in text.chars() {
        available = available
            .checked_sub(character.len_utf16())
            .ok_or(WireError::LimitExceeded)?;
    }
    Ok(())
}
fn discard_last_seen_update(reader: &mut Reader<'_>) -> Result<(), ControlError> {
    let _offset = varint(reader)?;
    let _acknowledged = reader.take(3, 3)?;
    let _checksum = byte(reader)?;
    Ok(())
}

/// Inspect a complete borrowed payload, with no allocation or state mutation.
/// The owner must supply its server-issued entity identity, not a client value.
/// Sprint flags are advisory: existing movement bounds remain authoritative.
/// Scope checks happen after complete syntax checks, so malformed scoped-out
/// operations cannot be mislabeled as well-formed advisory notifications.
pub fn decode(
    id: i32,
    payload: &[u8],
    expected_entity: i32,
) -> Result<AdvisoryControl, ControlError> {
    let mut reader = Reader::new(payload);
    let result = match id {
        PLAYER_COMMAND_ID => {
            let entity = varint(&mut reader)?;
            let action = varint(&mut reader)?;
            let data = varint(&mut reader)?;
            if !reader.remaining().is_empty() {
                return Err(ControlError::TrailingPayload);
            }
            if !(0..=6).contains(&action) {
                return Err(ControlError::InvalidEnum);
            }
            if entity < 0 || expected_entity < 0 || entity != expected_entity {
                return Err(ControlError::InvalidEntity);
            }
            let valid_data = if action == 3 {
                (0..=100).contains(&data)
            } else {
                data == 0
            };
            if !valid_data {
                return Err(ControlError::InvalidCommandData);
            }
            if matches!(action, 1 | 2) {
                AdvisoryControl::Sprint {
                    active: action == 1,
                }
            } else {
                AdvisoryControl::OtherPlayerCommand
            }
        }
        CONTAINER_CLOSE_ID => {
            let menu = varint(&mut reader)?;
            if !reader.remaining().is_empty() {
                return Err(ControlError::TrailingPayload);
            }
            if menu != 0 {
                return Err(ControlError::OutsideScope);
            }
            AdvisoryControl::CloseDefaultInventory
        }
        PLAYER_ABILITIES_ID => {
            let flags = byte(&mut reader)?;
            if !reader.remaining().is_empty() {
                return Err(ControlError::TrailingPayload);
            }
            if flags & !2 != 0 {
                return Err(ControlError::InvalidFlags);
            }
            if flags == 2 {
                return Err(ControlError::OutsideScope);
            }
            AdvisoryControl::GroundAbilities
        }
        PUNCH_ID => AdvisoryControl::Punch,
        RECIPE_BOOK_SETTINGS_ID => {
            let book = varint(&mut reader)?;
            if !(0..=3).contains(&book) {
                return Err(ControlError::InvalidEnum);
            }
            AdvisoryControl::RecipeBookSettings {
                book: book as u8,
                open: boolean(&mut reader)?,
                filtering: boolean(&mut reader)?,
            }
        }
        _ => return Err(ControlError::UnknownPacketId(id)),
    };
    if !reader.remaining().is_empty() {
        return Err(ControlError::TrailingPayload);
    }
    Ok(result)
}

/// Validate the exact bounded 26.3 wire layout of harmless client Play packets
/// and discard them without allocating or granting gameplay/chat authority.
pub fn discard_notification(id: i32, payload: &[u8]) -> Result<(), ControlError> {
    if payload.len() > MAXIMUM_PAYLOAD_BYTES {
        return Err(ControlError::Wire(WireError::LimitExceeded));
    }
    let mut reader = Reader::new(payload);
    match id {
        ATTACK_ID | RECIPE_BOOK_SEEN_RECIPE_ID => {
            let _ = varint(&mut reader)?;
        }
        CHAT_ACK_ID => {
            let _offset = varint(&mut reader)?;
        }
        CHAT_COMMAND_ID => {
            bounded_utf8(&mut reader, 32_767)?;
        }
        CHAT_COMMAND_SIGNED_ID => {
            bounded_utf8(&mut reader, 32_767)?;
            let _timestamp = reader.i64_be()?;
            let _salt = reader.i64_be()?;
            let count =
                usize::try_from(varint(&mut reader)?).map_err(|_| WireError::NegativeLength)?;
            if count > 8 {
                return Err(ControlError::Wire(WireError::LimitExceeded));
            }
            for _ in 0..count {
                bounded_utf8(&mut reader, 16)?;
                let _signature = reader.take(256, 256)?;
            }
            discard_last_seen_update(&mut reader)?;
        }
        CHAT_ID => {
            bounded_utf8(&mut reader, 256)?;
            let _timestamp = reader.i64_be()?;
            let _salt = reader.i64_be()?;
            if boolean(&mut reader)? {
                let _signature = reader.take(256, 256)?;
            }
            discard_last_seen_update(&mut reader)?;
        }
        PICK_ITEM_FROM_BLOCK_ID => {
            let _pos = reader.i64_be()?;
            let _include_data = boolean(&mut reader)?;
        }
        PICK_ITEM_FROM_ENTITY_ID => {
            let _id = varint(&mut reader)?;
            let _include_data = boolean(&mut reader)?;
        }
        PLACE_RECIPE_ID => {
            let _container_id = varint(&mut reader)?;
            let _recipe = varint(&mut reader)?;
            let _use_max_items = boolean(&mut reader)?;
        }
        _ => return Err(ControlError::UnknownPacketId(id)),
    }
    if !reader.remaining().is_empty() {
        return Err(ControlError::TrailingPayload);
    }
    Ok(())
}
