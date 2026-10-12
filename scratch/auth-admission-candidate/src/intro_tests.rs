//! Original same-stream parser fixtures; no sockets, service or identity grants.
use super::*;
fn handshake(protocol: i32, next: i32) -> Result<Vec<u8>, IntroError> {
    let mut payload = Vec::new();
    let (bytes, n) = encode_varint(protocol);
    payload.extend_from_slice(&bytes[..n]);
    payload.extend_from_slice(&[9]);
    payload.extend_from_slice(b"localhost");
    payload.extend_from_slice(&25575_u16.to_be_bytes());
    let (bytes, n) = encode_varint(next);
    payload.extend_from_slice(&bytes[..n]);
    frame::encode_uncompressed(0, &payload, framing(1024)).map_err(|_| IntroError::Malformed)
}
fn hello(name: &str, uuid: [u8; 16]) -> Result<Vec<u8>, IntroError> {
    // Independently authored raw Hello permits negative name-policy fixtures.
    let mut payload = Vec::new();
    let (bytes, n) = encode_varint(i32::try_from(name.len()).map_err(|_| IntroError::Capacity)?);
    payload.extend_from_slice(&bytes[..n]);
    payload.extend_from_slice(name.as_bytes());
    payload.extend_from_slice(&uuid);
    frame::encode_uncompressed(0, &payload, framing(128)).map_err(|_| IntroError::Malformed)
}
fn introduction(name: &str, uuid: [u8; 16]) -> Result<Vec<u8>, IntroError> {
    let mut bytes = handshake(777, 2)?;
    bytes.extend(hello(name, uuid)?);
    Ok(bytes)
}

#[test]
fn every_introduction_split_and_byte_at_time_yields_only_copied_name() -> Result<(), IntroError> {
    let bytes = introduction("Fixture77", [0x31; 16])?;
    for split in 0..=bytes.len() {
        let mut p = Prelude::new();
        let first = p.receive(&bytes[..split])?;
        if split == bytes.len() {
            assert_eq!(first, HelloStep::Parsed)
        } else {
            assert_eq!(first, HelloStep::Pending);
            assert_eq!(p.receive(&bytes[split..])?, HelloStep::Parsed);
        }
        let ready = p.take_ready()?;
        assert_eq!(ready.name(), "Fixture77");
        assert!(ready.tail().is_empty());
        assert!(!p.ready());
        assert_eq!(p.length, 0);
        assert!(p.bytes.iter().all(|b| *b == 0));
        assert!(p.name.iter().all(|b| *b == 0));
        assert_eq!(p.take_ready().err(), Some(IntroError::NotReady));
    }
    let mut p = Prelude::new();
    for (i, b) in bytes.iter().enumerate() {
        assert_eq!(
            p.receive(&[*b])?,
            if i + 1 == bytes.len() {
                HelloStep::Parsed
            } else {
                HelloStep::Pending
            }
        );
    }
    assert_eq!(p.take_ready()?.name(), "Fixture77");
    Ok(())
}
#[test]
fn every_coalescing_boundary_retains_raw_key_and_encrypted_tail() -> Result<(), IntroError> {
    let prefix = introduction("Fixture77", [7; 16])?;
    // These bytes are deliberately opaque, including invalid plaintext framing.
    let raw = [0x85, 0x80, 0x00, 1, 0xff, 0x00, 0x83, 0xfe];
    let mut stream = prefix.clone();
    stream.extend_from_slice(&raw);
    for split in 0..=stream.len() {
        let mut p = Prelude::new();
        let first = p.receive(&stream[..split])?;
        let retained = if first == HelloStep::Parsed {
            let ready = p.take_ready()?;
            assert_eq!(ready.name(), "Fixture77");
            // Once parsed, subsequent transport bytes go directly to the raw
            // cutover custodian, never back through plaintext Hello parsing.
            let mut tail = ready.tail().to_vec();
            tail.extend_from_slice(&stream[split..]);
            tail
        } else {
            assert_eq!(p.receive(&stream[split..])?, HelloStep::Parsed);
            p.take_ready()?.tail().to_vec()
        };
        assert_eq!(retained, raw);
    }
    Ok(())
}
#[test]
fn protocol_and_selector_refusals_are_terminal_and_clear_storage() -> Result<(), IntroError> {
    for (protocol, next, error) in [
        (776, 2, IntroError::Protocol),
        (778, 2, IntroError::Protocol),
        (-1, 2, IntroError::Protocol),
        (777, 1, IntroError::State),
        (777, 3, IntroError::State),
        (777, 0, IntroError::State),
        (777, 4, IntroError::State),
    ] {
        let mut p = Prelude::new();
        let mut bytes = handshake(protocol, next)?;
        bytes.extend(hello("Fixture77", [0; 16])?);
        assert_eq!(p.receive(&bytes), Err(error));
        assert!(!p.ready());
        assert_eq!(p.length, 0);
        assert!(p.bytes.iter().all(|v| *v == 0));
        assert_eq!(p.receive(&[]), Err(IntroError::Closed));
    }
    Ok(())
}
#[test]
fn name_byte_and_utf16_boundaries_are_strict_original_policy() -> Result<(), IntroError> {
    for name in ["a".repeat(16), "界".repeat(16), "😀".repeat(8)] {
        let mut p = Prelude::new();
        assert_eq!(
            p.receive(&introduction(&name, [0; 16])?)?,
            HelloStep::Parsed
        );
        assert_eq!(p.take_ready()?.name(), name);
    }
    for name in [
        String::new(),
        "a".repeat(17),
        "界".repeat(17),
        "😀".repeat(9),
    ] {
        let mut p = Prelude::new();
        assert!(p.receive(&introduction(&name, [0; 16])?).is_err());
        assert_eq!(p.length, 0);
        assert!(p.name.iter().all(|v| *v == 0));
        assert_eq!(p.receive(&[]), Err(IntroError::Closed));
    }
    Ok(())
}
#[test]
fn truncated_inputs_remain_pending_and_malformed_frames_close() -> Result<(), IntroError> {
    let valid = introduction("Fixture77", [0xff; 16])?;
    for end in 0..valid.len() {
        let mut p = Prelude::new();
        assert_eq!(p.receive(&valid[..end])?, HelloStep::Pending);
        assert!(!p.ready());
        assert_eq!(p.take_ready().err(), Some(IntroError::NotReady));
    }
    let handshake = handshake(777, 2)?;
    let mut overlong = vec![handshake[0] | 0x80, 0];
    overlong.extend_from_slice(&handshake[1..]);
    let mut wrongid = handshake.clone();
    wrongid[1] = 1;
    let mut badutf = handshake.clone();
    badutf[5] = 0xff;
    for bytes in [overlong, wrongid, badutf, vec![0x80, 0x80, 0x80, 0x80]] {
        let mut p = Prelude::new();
        assert!(p.receive(&bytes).is_err());
        assert_eq!(p.receive(&[]), Err(IntroError::Closed));
        assert!(p.bytes.iter().all(|v| *v == 0));
    }
    Ok(())
}
#[test]
fn capacity_exact_tail_and_overflow_refusal_do_not_truncate() -> Result<(), IntroError> {
    let prefix = introduction("Fixture77", [1; 16])?;
    let mut exact = prefix.clone();
    exact.resize(INPUT, 0xa7);
    let mut p = Prelude::new();
    assert_eq!(p.receive(&exact)?, HelloStep::Parsed);
    let ready = p.take_ready()?;
    assert_eq!(ready.tail(), &exact[prefix.len()..]);
    assert_eq!(ready.tail().len(), INPUT - prefix.len());
    let mut too_long = exact;
    too_long.push(0xa7);
    let mut p = Prelude::new();
    assert_eq!(p.receive(&too_long), Err(IntroError::Capacity));
    assert_eq!(p.length, 0);
    assert_eq!(p.receive(&[]), Err(IntroError::Closed));
    Ok(())
}
#[test]
fn claimed_uuid_changes_and_repeated_hello_never_mint_identity_or_reparse_tail()
-> Result<(), IntroError> {
    let repeated = hello("OtherClaim", [0x55; 16])?;
    for uuid in [[0; 16], [0x31; 16], [0xff; 16]] {
        let mut stream = introduction("Fixture77", uuid)?;
        stream.extend_from_slice(&repeated);
        let mut p = Prelude::new();
        assert_eq!(p.receive(&stream)?, HelloStep::Parsed);
        // A subsequent Hello-shaped frame is opaque raw tail here. The later
        // KEY/cipher state must validate it; this parser cannot authorize it.
        assert_eq!(p.receive(&repeated), Err(IntroError::Closed));
        let ready = p.take_ready()?;
        assert_eq!(ready.name(), "Fixture77");
        assert_eq!(ready.tail(), repeated);
    }
    Ok(())
}

#[test]
fn noncanonical_inner_lengths_and_incomplete_uuid_refuse_complete_frames() -> Result<(), IntroError>
{
    let h = handshake(777, 2)?;
    let packet = frame::decode_uncompressed(&h, framing(1024))
        .map_err(|_| IntroError::Malformed)?
        .ok_or(IntroError::Malformed)?;
    let payload = packet.payload;
    let mut protocol = vec![0x89, 0x86, 0];
    protocol.extend_from_slice(&payload[2..]);
    let mut address = payload[..2].to_vec();
    address.extend_from_slice(&[0x89, 0]);
    address.extend_from_slice(&payload[3..]);
    let mut selector = payload[..payload.len() - 1].to_vec();
    selector.extend_from_slice(&[0x82, 0]);
    for malformed in [protocol, address, selector] {
        let bytes = frame::encode_uncompressed(0, &malformed, framing(1024))
            .map_err(|_| IntroError::Malformed)?;
        let mut p = Prelude::new();
        assert_eq!(p.receive(&bytes), Err(IntroError::Malformed));
        assert_eq!(p.receive(&[]), Err(IntroError::Closed));
    }
    let valid = hello("Fixture77", [8; 16])?;
    let packet = frame::decode_uncompressed(&valid, framing(128))
        .map_err(|_| IntroError::Malformed)?
        .ok_or(IntroError::Malformed)?;
    let mut missing = packet.payload.to_vec();
    let _ = missing.pop();
    let mut extra = packet.payload.to_vec();
    extra.push(0);
    for malformed in [missing, extra] {
        let mut p = Prelude::new();
        assert_eq!(p.receive(&h)?, HelloStep::Pending);
        let bytes = frame::encode_uncompressed(0, &malformed, framing(128))
            .map_err(|_| IntroError::Malformed)?;
        assert_eq!(p.receive(&bytes), Err(IntroError::Malformed));
        assert!(!p.ready());
        assert!(p.bytes.iter().all(|v| *v == 0));
    }
    Ok(())
}
