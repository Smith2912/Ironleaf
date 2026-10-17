//! Pure fail-closed login boundary, separate from the status transport candidate.
use crate::login::{LoginError, LoginLimits, ServerboundLogin, decode_serverbound};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginPhase {
    AwaitHello,
    AuthenticationBlocked,
    Closed,
}

/// Claimed identity only. Neither a name nor UUID authenticates the caller.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct LoginHello<'a> {
    pub name: &'a str,
    pub profile_id: [u8; 16],
}

impl core::fmt::Debug for LoginHello<'_> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("LoginHello { claimed_identity: [redacted] }")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginGateError {
    Codec(LoginError),
    UnexpectedPacket,
    AuthenticationUnavailable,
    Closed,
}

#[derive(Debug)]
pub struct LoginGate {
    limits: LoginLimits,
    phase: LoginPhase,
}

impl LoginGate {
    pub fn new(limits: LoginLimits) -> Result<Self, LoginError> {
        limits.validate()?;
        Ok(Self {
            limits,
            phase: LoginPhase::AwaitHello,
        })
    }

    pub fn phase(&self) -> LoginPhase {
        self.phase
    }

    /// Decode exactly one pure payload. Successful hello advances only to an
    /// unsupported authentication gate; there is no method to bypass that gate.
    pub fn receive<'a>(
        &mut self,
        id: i32,
        payload: &'a [u8],
    ) -> Result<LoginHello<'a>, LoginGateError> {
        match self.phase {
            LoginPhase::AuthenticationBlocked => {
                return Err(LoginGateError::AuthenticationUnavailable);
            }
            LoginPhase::Closed => return Err(LoginGateError::Closed),
            LoginPhase::AwaitHello => {}
        }
        let decoded =
            decode_serverbound(id, payload, self.limits).map_err(LoginGateError::Codec)?;
        let ServerboundLogin::Hello { name, profile_id } = decoded else {
            return Err(LoginGateError::UnexpectedPacket);
        };
        self.phase = LoginPhase::AuthenticationBlocked;
        Ok(LoginHello { name, profile_id })
    }

    /// Logical close only: no network acknowledgement, shutdown or secret cleanup.
    pub fn close(&mut self) {
        self.phase = LoginPhase::Closed;
    }
}
