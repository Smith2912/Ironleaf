//! Original bounded protocol777 advisory controls. Format facts and scope are in
//! docs/PLAYTEST_PACKET_COVERAGE.md. Successful validation grants no authority.
use ironleaf_wire::{
    WireError,
    primitive::{Reader, encode_varint},
};

pub const PLAYER_COMMAND_ID: i32 = 42;
pub const CONTAINER_CLOSE_ID: i32 = 19;
pub const PLAYER_ABILITIES_ID: i32 = 40;
pub const PUNCH_ID: i32 = 46;
pub const RECIPE_BOOK_SETTINGS_ID: i32 = 47;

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
            if !matches!(action, 1 | 2) {
                return Err(ControlError::OutsideScope);
            }
            if data != 0 {
                return Err(ControlError::InvalidCommandData);
            }
            AdvisoryControl::Sprint {
                active: action == 1,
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
