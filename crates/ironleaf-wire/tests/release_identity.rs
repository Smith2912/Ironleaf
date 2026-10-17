use ironleaf_wire::profile::{ProfileError, Target, release_identity, resolve};

#[test]
fn official_identity_does_not_enable_a_wire_profile() {
    let identity = release_identity(Target::Java26_3);
    assert_eq!(identity.release_name, "26.3");
    assert_eq!(identity.protocol_number, 777);
    assert_eq!(identity.world_data_version, 5023);
    assert!(matches!(
        resolve(Target::Java26_3),
        Err(ProfileError::EvidenceRequired(Target::Java26_3))
    ));
}
