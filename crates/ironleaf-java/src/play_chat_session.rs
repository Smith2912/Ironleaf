//! Protocol777 Chat Session Update framing, not a secure-chat implementation.
//! Validates and discards an untrusted notification. No key/session data is
//! returned, retained, imported into a crypto provider, verified or made identity.
//! Format evidence and intentional unsupported semantics are in
//! docs/EARLY_PLAY_CHAT_SESSION.md.
use ironleaf_wire::{
    WireError,
    primitive::{Reader, encode_varint},
};

pub const PACKET_ID: i32 = 0x0a;
// Existing driver frame body4096 includes the one-byte packet ID.
pub const MAXIMUM_PAYLOAD_BYTES: usize = 4095;
pub const MAXIMUM_KEY_BYTES: usize = 512;
pub const MAXIMUM_SIGNATURE_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatSessionError {
    PayloadLimit,
    FieldLimit,
    EmptyField,
    NonCanonicalLength,
    Trailing,
    Wire(WireError),
}

fn discard_array(reader: &mut Reader<'_>, maximum: usize) -> Result<(), ChatSessionError> {
    let before = reader.remaining().len();
    let signed = reader.varint().map_err(ChatSessionError::Wire)?;
    if encode_varint(signed).1 != before - reader.remaining().len() {
        return Err(ChatSessionError::NonCanonicalLength);
    }
    let length =
        usize::try_from(signed).map_err(|_| ChatSessionError::Wire(WireError::NegativeLength))?;
    // Nonempty fields are the original notification subset's policy. No claim
    // that arbitrary bytes here form a valid RSA key or certificate signature.
    if length == 0 {
        return Err(ChatSessionError::EmptyField);
    }
    if length > maximum {
        return Err(ChatSessionError::FieldLimit);
    }
    reader
        .take(length, maximum)
        .map_err(ChatSessionError::Wire)?;
    Ok(())
}

/// Check UUID16, expiry8, bounded key/signature arrays and exact end of payload.
/// Expiry, RSA/DER validity and signature authenticity are deliberately not
/// evaluated: no secure chat or other authority consumes these opaque fields.
pub fn discard_notification(payload: &[u8]) -> Result<(), ChatSessionError> {
    if payload.len() > MAXIMUM_PAYLOAD_BYTES {
        return Err(ChatSessionError::PayloadLimit);
    }
    let mut reader = Reader::new(payload);
    reader.take(16, 16).map_err(ChatSessionError::Wire)?;
    reader.take(8, 8).map_err(ChatSessionError::Wire)?;
    discard_array(&mut reader, MAXIMUM_KEY_BYTES)?;
    discard_array(&mut reader, MAXIMUM_SIGNATURE_BYTES)?;
    if !reader.remaining().is_empty() {
        return Err(ChatSessionError::Trailing);
    }
    Ok(())
}
