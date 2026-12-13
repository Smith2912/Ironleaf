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

/// Wire identity and framing for a supported target. Packet IDs and state
/// transitions live in ironleaf-java, independently of release metadata.
#[derive(Debug, Clone, Copy)]
pub struct VersionProfile {
    identity: ReleaseIdentity,
    frame_limits: crate::frame::FrameLimits,
}

impl VersionProfile {
    pub fn protocol_number(&self) -> i32 {
        self.identity.protocol_number
    }

    pub fn identity(&self) -> ReleaseIdentity {
        self.identity
    }

    pub fn frame_limits(&self) -> crate::frame::FrameLimits {
        self.frame_limits
    }
}

pub fn resolve(target: Target) -> Result<VersionProfile, ProfileError> {
    match target {
        Target::Java26_3 => Ok(VersionProfile {
            identity: release_identity(target),
            frame_limits: crate::frame::FrameLimits {
                maximum_body_bytes: 2_097_151,
                maximum_length_prefix_bytes: 3,
            },
        }),
    }
}
