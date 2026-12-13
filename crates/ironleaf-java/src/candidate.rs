//! Narrow Java 26.3 status candidate from pinned, generated factual references.
//! Provenance, confidence and original policy deviations: M11_HANDSHAKE_STATUS.md.
use crate::{
    Phase, Session, SessionError, SessionStep, StatusInfo,
    profile::{SchemaError, schema_for_target},
};
use ironleaf_wire::profile::Target;

/// Caller hardening caps may reduce the reference maxima and reject more input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateLimits {
    pub maximum_frame_body_bytes: usize,
    pub maximum_status_json_bytes: usize,
}

impl CandidateLimits {
    pub const fn reference_maximum() -> Self {
        Self {
            maximum_frame_body_bytes: 2_097_151,
            maximum_status_json_bytes: 98_301,
        }
    }
}

/// An opt-in candidate, distinct from a supported release/gameplay profile.
/// Only uncompressed status request/ping is implemented, including ping-first. Login and
/// transfer are recognized and explicitly rejected; no authentication is started.
#[derive(Debug, Clone)]
pub struct Java26_3StatusCandidate {
    session: Session,
}

impl Java26_3StatusCandidate {
    pub fn new(limits: CandidateLimits) -> Result<Self, SchemaError> {
        let maximum = CandidateLimits::reference_maximum();
        if limits.maximum_frame_body_bytes == 0
            || limits.maximum_frame_body_bytes > maximum.maximum_frame_body_bytes
            || limits.maximum_status_json_bytes == 0
            || limits.maximum_status_json_bytes > maximum.maximum_status_json_bytes
        {
            return Err(SchemaError::InvalidLimits);
        }
        let mut schema = schema_for_target(Target::Java26_3)?;
        schema.frame_limits.maximum_body_bytes = limits.maximum_frame_body_bytes;
        schema.status_json_limits.maximum_bytes = limits.maximum_status_json_bytes;
        Ok(Self {
            session: Session::new_with_transfer(schema, 3, true)?,
        })
    }

    pub fn phase(&self) -> Phase {
        self.session.phase()
    }

    /// Process one frame, borrowing hostname bytes and returning owned responses.
    /// Errors/incomplete input preserve phase. Caller bounds receive/retry work.
    /// Status accepts any bounded i32 protocol and permits an exact ping first.
    /// Responses advertise 777. This original policy follows finite observations;
    /// it establishes no universal version compatibility, login or gameplay support.
    pub fn receive<'a>(
        &mut self,
        input: &'a [u8],
        status: StatusInfo<'_>,
    ) -> Result<Option<SessionStep<'a>>, SessionError> {
        self.session.receive(input, status)
    }
}
