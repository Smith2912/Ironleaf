//! Original finite protocol777 menu lifecycle BODY codecs.
//! Registry and packet IDs, active connections, lifecycle permissions and sends
//! remain caller-owned. Open titles support only the existing printable-ASCII
//! literal component subset; arbitrary styled/translatable components refuse.
use crate::play_disconnect::{self, DisconnectError};
use ironleaf_wire::{
    WireError,
    primitive::{decode_varint, encode_varint},
};

pub const MAXIMUM_PAYLOAD_BYTES: usize = 512;
pub const MAXIMUM_LITERAL_TITLE_BYTES: usize = play_disconnect::MAXIMUM_REASON_BYTES;

/// Explicit bounded caller policy, not a native protocol maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuLifecycleLimits {
    pub maximum_payload_bytes: usize,
}

/// Borrowed literal title and explicit registry value. This carries no menu,
/// connection, authentication, crafting or output-admission capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenScreen<'a> {
    pub container_id: i32,
    pub menu_type_id: i32,
    pub literal_title: &'a str,
}

/// Both serverbound and clientbound close declarations have this same body.
/// The caller must select the correct independently verified packet direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseContainer {
    pub container_id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuLifecycleError {
    InvalidLimits,
    PayloadLimit,
    ContainerId,
    MenuTypeId,
    NonCanonical,
    TrailingPayload,
    Allocation,
    Wire(WireError),
    LiteralTitle(DisconnectError),
}

fn policy(limits: MenuLifecycleLimits) -> Result<(), MenuLifecycleError> {
    if limits.maximum_payload_bytes > MAXIMUM_PAYLOAD_BYTES {
        return Err(MenuLifecycleError::InvalidLimits);
    }
    Ok(())
}

fn payload(bytes: &[u8], limits: MenuLifecycleLimits) -> Result<(), MenuLifecycleError> {
    policy(limits)?;
    if bytes.len() > limits.maximum_payload_bytes {
        return Err(MenuLifecycleError::PayloadLimit);
    }
    Ok(())
}

fn canonical(input: &mut &[u8]) -> Result<i32, MenuLifecycleError> {
    let (value, consumed) = decode_varint(input).map_err(MenuLifecycleError::Wire)?;
    let (encoded, length) = encode_varint(value);
    if consumed != length || input[..consumed] != encoded[..length] {
        return Err(MenuLifecycleError::NonCanonical);
    }
    *input = &input[consumed..];
    Ok(value)
}

fn container(value: i32) -> Result<(), MenuLifecycleError> {
    if value < 0 {
        return Err(MenuLifecycleError::ContainerId);
    }
    Ok(())
}

fn menu_type(value: i32) -> Result<(), MenuLifecycleError> {
    if value < 0 {
        return Err(MenuLifecycleError::MenuTypeId);
    }
    Ok(())
}

/// Body only: container VarInt, menu-registry VarInt, literal network component.
/// Nonnegative IDs and canonical VarInts are this finite adapter's policy;
/// table access, positive table IDs and registry membership require its owner.
pub fn encode_open_screen(
    screen: OpenScreen<'_>,
    limits: MenuLifecycleLimits,
) -> Result<Vec<u8>, MenuLifecycleError> {
    policy(limits)?;
    container(screen.container_id)?;
    menu_type(screen.menu_type_id)?;
    let (container_bytes, container_length) = encode_varint(screen.container_id);
    let (menu_bytes, menu_length) = encode_varint(screen.menu_type_id);
    let title = play_disconnect::encode_literal(screen.literal_title)
        .map_err(MenuLifecycleError::LiteralTitle)?;
    // Both IDs are at most5 bytes and this existing title subset at most131.
    let length = container_length + menu_length + title.len();
    if length > limits.maximum_payload_bytes {
        return Err(MenuLifecycleError::PayloadLimit);
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| MenuLifecycleError::Allocation)?;
    bytes.extend_from_slice(&container_bytes[..container_length]);
    bytes.extend_from_slice(&menu_bytes[..menu_length]);
    bytes.extend_from_slice(&title);
    Ok(bytes)
}

/// Exact borrowed decoding, with no allocation, input-position mutation or
/// acceptance of partial/trailing component data. Unsupported titles refuse.
pub fn decode_open_screen(
    bytes: &[u8],
    limits: MenuLifecycleLimits,
) -> Result<OpenScreen<'_>, MenuLifecycleError> {
    payload(bytes, limits)?;
    let mut input = bytes;
    let container_id = canonical(&mut input)?;
    container(container_id)?;
    let menu_type_id = canonical(&mut input)?;
    menu_type(menu_type_id)?;
    let literal_title =
        play_disconnect::decode_literal(input).map_err(MenuLifecycleError::LiteralTitle)?;
    Ok(OpenScreen {
        container_id,
        menu_type_id,
        literal_title,
    })
}

/// Shared body for both close directions. No publication/model close occurs.
pub fn encode_close_container(
    close: CloseContainer,
    limits: MenuLifecycleLimits,
) -> Result<Vec<u8>, MenuLifecycleError> {
    policy(limits)?;
    container(close.container_id)?;
    let (encoded, length) = encode_varint(close.container_id);
    if length > limits.maximum_payload_bytes {
        return Err(MenuLifecycleError::PayloadLimit);
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| MenuLifecycleError::Allocation)?;
    bytes.extend_from_slice(&encoded[..length]);
    Ok(bytes)
}

pub fn decode_close_container(
    bytes: &[u8],
    limits: MenuLifecycleLimits,
) -> Result<CloseContainer, MenuLifecycleError> {
    payload(bytes, limits)?;
    let mut input = bytes;
    let container_id = canonical(&mut input)?;
    container(container_id)?;
    if !input.is_empty() {
        return Err(MenuLifecycleError::TrailingPayload);
    }
    Ok(CloseContainer { container_id })
}
