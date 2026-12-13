use ironleaf_wire::{frame::FrameLimits, primitive::StringLimits, profile::Target};

/// Handshake and status schema for a resolved target or an experimental session.
#[derive(Debug, Clone, Copy)]
pub struct ExperimentalSchema {
    pub protocol_number: i32,
    pub handshake_id: i32,
    pub status_request_id: i32,
    pub status_ping_id: i32,
    pub status_response_id: i32,
    pub status_pong_id: i32,
    pub status_next_state: i32,
    pub login_next_state: i32,
    pub frame_limits: FrameLimits,
    pub address_limits: StringLimits,
    pub status_json_limits: StringLimits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaError {
    InvalidNumbers,
    AmbiguousPacketIds,
    AmbiguousNextState,
    InvalidLimits,
    EvidenceRequired(Target),
}

impl ExperimentalSchema {
    pub fn validate(&self) -> Result<(), SchemaError> {
        if [
            self.protocol_number,
            self.handshake_id,
            self.status_request_id,
            self.status_ping_id,
            self.status_response_id,
            self.status_pong_id,
            self.status_next_state,
            self.login_next_state,
        ]
        .iter()
        .any(|&number| number < 0)
        {
            return Err(SchemaError::InvalidNumbers);
        }
        if self.status_request_id == self.status_ping_id
            || self.status_response_id == self.status_pong_id
        {
            return Err(SchemaError::AmbiguousPacketIds);
        }
        if self.status_next_state == self.login_next_state {
            return Err(SchemaError::AmbiguousNextState);
        }
        if !(1..=5).contains(&self.frame_limits.maximum_length_prefix_bytes)
            || self.frame_limits.maximum_body_bytes == 0
            || self.frame_limits.maximum_body_bytes > i32::MAX as usize
            || self.address_limits.maximum_bytes > i32::MAX as usize
            || self.status_json_limits.maximum_bytes > i32::MAX as usize
        {
            return Err(SchemaError::InvalidLimits);
        }
        Ok(())
    }
}

pub fn schema_for_target(target: Target) -> Result<ExperimentalSchema, SchemaError> {
    let profile = ironleaf_wire::profile::resolve(target)
        .map_err(|_| SchemaError::EvidenceRequired(target))?;
    let schema = match target {
        Target::Java26_3 => ExperimentalSchema {
            protocol_number: profile.protocol_number(),
            handshake_id: 0,
            status_request_id: 0,
            status_ping_id: 1,
            status_response_id: 0,
            status_pong_id: 1,
            status_next_state: 1,
            login_next_state: 2,
            frame_limits: profile.frame_limits(),
            address_limits: StringLimits {
                maximum_bytes: 765,
                maximum_utf16_units: 255,
            },
            status_json_limits: StringLimits {
                maximum_bytes: 98_301,
                maximum_utf16_units: 32_767,
            },
        },
    };
    schema.validate()?;
    Ok(schema)
}
