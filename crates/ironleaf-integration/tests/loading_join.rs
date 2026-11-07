//! Regression for the extracted legacy helper, not a Minecraft reference capture.
//! These bytes preserve the pre-extraction candidate codec and do not establish
//! protocol compatibility, loading authority, or shared multiplayer readiness.
use ironleaf_integration::loading_join::encode_candidate_join;
use ironleaf_java::{core_profile::CandidateCoreProfile, join::JoinError};

fn dimension() -> Result<ironleaf_java::core_profile::ScopedId, String> {
    CandidateCoreProfile::new()
        .and_then(|profile| profile.id("minecraft:dimension_type", "minecraft:overworld"))
        .map_err(|error| format!("{error:?}"))
}

#[test]
fn legacy_join_preserves_candidate_payload_and_forwarded_inputs() -> Result<(), String> {
    // Candidate encoding: fixed-width player ID and seed are big-endian;
    // the strings have VarInt length 19, and sea level 64 is a one-byte VarInt.
    const EXPECTED: &[u8] = b"\x01\x02\x03\x04\x00\x01\x13minecraft:overworld\
        \x01\x01\x01\x00\x01\x00\x00\x13minecraft:overworld\
        \x01\x02\x03\x04\x05\x06\x07\x08\x00\x00\x00\x01\x00\x00\x40\x01\x00";
    let payload = encode_candidate_join(0x0102_0304, 0x0102_0304_0506_0708, 64, dimension()?)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(payload, EXPECTED);
    Ok(())
}

#[test]
fn legacy_join_propagates_invalid_player_id() -> Result<(), String> {
    assert_eq!(
        encode_candidate_join(-1, 0, 64, dimension()?),
        Err(JoinError::PlayerId)
    );
    Ok(())
}
