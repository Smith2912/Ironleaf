use ironleaf_wire::profile::{ProfileError, Target, release_identity, resolve};

#[test]
fn resolved_wire_profile_matches_release_identity() -> Result<(), ProfileError> {
    let identity = release_identity(Target::Java26_3);
    assert_eq!(identity.release_name, "26.3");
    assert_eq!(identity.protocol_number, 777);
    assert_eq!(identity.world_data_version, 5023);
    let profile = resolve(Target::Java26_3)?;
    assert_eq!(profile.identity(), identity);
    assert_eq!(profile.protocol_number(), 777);
    Ok(())
}
