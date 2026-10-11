/// Desired release labels are distinct from supported wire profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Java26_3,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProfileError {
    EvidenceRequired(Target),
}

/// A future profile owns packet schemas, state transitions and wire limits.
/// No constructor or protocol number exists until release evidence is reviewed.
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
