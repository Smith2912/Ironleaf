/// Desired release labels are distinct from supported wire profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Java26_3,
}

/// Official version metadata, distinct from verified packet schemas or support.
/// Provenance and archive hashes are recorded in JAVA_26_3_DOSSIER.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseIdentity {
    pub release_name: &'static str,
    pub protocol_number: i32,
    pub world_data_version: i32,
}

pub fn release_identity(target: Target) -> ReleaseIdentity {
    match target {
        Target::Java26_3 => ReleaseIdentity {
            release_name: "26.3",
            protocol_number: 777,
            world_data_version: 5023,
        },
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProfileError {
    EvidenceRequired(Target),
}

/// A future profile owns packet schemas, state transitions and wire limits.
/// No resolved profile exists until packet schema evidence is reviewed.
#[derive(Debug)]
pub struct VersionProfile {
    protocol_number: i32,
}

impl VersionProfile {
    pub fn protocol_number(&self) -> i32 {
        self.protocol_number
    }
}

pub fn resolve(target: Target) -> Result<VersionProfile, ProfileError> {
    Err(ProfileError::EvidenceRequired(target))
}
