//! Original protocol777 Play disconnect literal subset, parent finite facts at
//! reference70d6596173e53d4191e0b815ccc6f1af45bda098. No copied implementation.
//! Printable ASCII only: network NBT TAG_String, unsigned16 BE byte length,
//! no root name/optional flag/TAG_End. General modified UTF/components unsupported.
pub const PACKET_ID: i32 = 0x20;
pub const MAXIMUM_REASON_BYTES: usize = 128;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisconnectError {
    ReasonLimit,
    UnsupportedText,
    RootTag,
    Truncated,
    Trailing,
    Allocation,
}
fn text(value: &str) -> Result<(), DisconnectError> {
    if value.len() > MAXIMUM_REASON_BYTES {
        return Err(DisconnectError::ReasonLimit);
    }
    if !value.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
        return Err(DisconnectError::UnsupportedText);
    }
    Ok(())
}
pub fn encode_literal(reason: &str) -> Result<Vec<u8>, DisconnectError> {
    text(reason)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(reason.len() + 3)
        .map_err(|_| DisconnectError::Allocation)?;
    bytes.push(8);
    bytes.extend_from_slice(&(reason.len() as u16).to_be_bytes());
    bytes.extend_from_slice(reason.as_bytes());
    Ok(bytes)
}
pub fn decode_literal(bytes: &[u8]) -> Result<&str, DisconnectError> {
    if bytes.first() != Some(&8) {
        return Err(DisconnectError::RootTag);
    }
    if bytes.len() < 3 {
        return Err(DisconnectError::Truncated);
    }
    let len = usize::from(u16::from_be_bytes([bytes[1], bytes[2]]));
    if len > MAXIMUM_REASON_BYTES {
        return Err(DisconnectError::ReasonLimit);
    }
    if bytes.len() < 3 + len {
        return Err(DisconnectError::Truncated);
    }
    if bytes.len() != 3 + len {
        return Err(DisconnectError::Trailing);
    }
    let reason = core::str::from_utf8(&bytes[3..]).map_err(|_| DisconnectError::UnsupportedText)?;
    text(reason)?;
    Ok(reason)
}
#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};
    #[test]
    fn original_bye_fixture_has_exact_network_nbt_and_uncompressed_frame()
    -> Result<(), DisconnectError> {
        let body = encode_literal("Bye")?;
        assert_eq!(body, [8, 0, 3, 0x42, 0x79, 0x65]);
        assert_eq!(decode_literal(&body)?, "Bye");
        let frame = encode_uncompressed(
            PACKET_ID,
            &body,
            FrameLimits {
                maximum_body_bytes: 511,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(|_| DisconnectError::Allocation)?;
        assert_eq!(frame, [7, 0x20, 8, 0, 3, 0x42, 0x79, 0x65]);
        assert_eq!(encode_literal("")?, [8, 0, 0]);
        Ok(())
    }
    #[test]
    fn subset_refuses_end_null_names_json_nul_unicode_extra_and_excess() {
        for reason in ["\0", "\n", "é", "😀"] {
            assert_eq!(
                encode_literal(reason).err(),
                Some(DisconnectError::UnsupportedText)
            );
        }
        assert_eq!(
            encode_literal(&"x".repeat(129)).err(),
            Some(DisconnectError::ReasonLimit)
        );
        for bytes in [
            &[0][..],
            &[8, 0][..],
            &[8, 0, 3, b'B'][..],
            &[8, 0, 0, 0][..],
            &[8, 0, 2, 0xc0, 0x80][..],
            &[8, 0, 1, 0][..],
        ] {
            assert!(decode_literal(bytes).is_err());
        }
        assert!(decode_literal(b"{\"text\":\"Bye\"}").is_err());
    }
}
