//! Original wire-only fixtures; opaque bytes are deliberately not valid chat keys.
use ironleaf_java::play_chat_session::*;
use ironleaf_wire::{WireError, primitive::encode_varint};
fn array(out: &mut Vec<u8>, bytes: &[u8]) {
    let (prefix, len) = encode_varint(bytes.len() as i32);
    out.extend_from_slice(&prefix[..len]);
    out.extend_from_slice(bytes);
}
fn body(key: usize, signature: usize) -> Vec<u8> {
    let mut out = vec![0x31; 16];
    out.extend_from_slice(&0_i64.to_be_bytes()); // Not an expiry trust decision.
    array(&mut out, &vec![0x41; key]);
    array(&mut out, &vec![0x52; signature]);
    out
}
#[test]
fn exact_834_byte_notification_is_structurally_consumed_without_returning_keys() {
    assert_eq!(PACKET_ID, 10);
    let payload = body(294, 512);
    assert_eq!(payload.len(), 834);
    assert_eq!(&payload[24..26], &[0xa6, 2]);
    assert_eq!(&payload[320..322], &[0x80, 4]);
    assert_eq!(discard_notification(&payload), Ok(()));
}
#[test]
fn every_truncated_prefix_and_trailing_byte_is_refused() {
    let valid = body(294, 512);
    for end in 0..valid.len() {
        assert!(discard_notification(&valid[..end]).is_err(), "prefix {end}");
    }
    let mut extra = valid;
    extra.push(0);
    assert_eq!(
        discard_notification(&extra),
        Err(ChatSessionError::Trailing)
    );
}
#[test]
fn malformed_lengths_and_empty_fields_do_not_allocate_or_find_a_fallback() {
    for prefix in [
        &[0x80][..],
        &[0x81, 0][..],
        &[0xff, 0xff, 0xff, 0xff, 0x0f][..],
        &[0xff; 5][..],
    ] {
        let mut payload = vec![0; 24];
        payload.extend_from_slice(prefix);
        assert!(discard_notification(&payload).is_err());
    }
    let mut noncanonical = vec![0; 24];
    noncanonical.extend([0x81, 0, 1, 1, 1]);
    assert_eq!(
        discard_notification(&noncanonical),
        Err(ChatSessionError::NonCanonicalLength)
    );
    let mut negative = vec![0; 24];
    negative.extend([0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert_eq!(
        discard_notification(&negative),
        Err(ChatSessionError::Wire(WireError::NegativeLength))
    );
    for payload in [body(0, 1), body(1, 0)] {
        assert_eq!(
            discard_notification(&payload),
            Err(ChatSessionError::EmptyField)
        );
    }
    assert_eq!(
        discard_notification(&body(513, 1)),
        Err(ChatSessionError::FieldLimit)
    );
    let mut declared_huge = body(1, 1);
    declared_huge.truncate(26);
    let (len, n) = encode_varint(4097);
    declared_huge.extend_from_slice(&len[..n]);
    assert_eq!(
        discard_notification(&declared_huge),
        Err(ChatSessionError::FieldLimit)
    );
}
#[test]
fn existing_total_frame_cap_remains_stricter_than_signature_field_cap() {
    let payload = body(512, 3555);
    assert_eq!(payload.len(), MAXIMUM_PAYLOAD_BYTES);
    assert_eq!(discard_notification(&payload), Ok(()));
    assert_eq!(
        discard_notification(&body(512, 3556)),
        Err(ChatSessionError::PayloadLimit)
    );
    assert_eq!(
        discard_notification(&body(1, 4096)),
        Err(ChatSessionError::PayloadLimit)
    );
}
