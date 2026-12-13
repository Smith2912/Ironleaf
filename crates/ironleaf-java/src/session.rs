use crate::{
    profile::{ExperimentalSchema, SchemaError, schema_for_target},
    status::{StatusError, StatusInfo, encode_status_payload_for_frame},
};
use ironleaf_wire::{
    WireError,
    frame::{decode_uncompressed, encode_uncompressed},
    primitive::Reader,
    profile::Target,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Handshake,
    AwaitRequest,
    AwaitPing,
    Closed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SessionError {
    Wire(WireError),
    Status(StatusError),
    UnexpectedPacket,
    TrailingPayload,
    UnsupportedProtocol { received: i32, expected: i32 },
    UnsupportedLogin,
    UnsupportedTransfer,
    InvalidNextState,
    Closed,
}

impl From<WireError> for SessionError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum SessionEvent<'a> {
    Handshake { address: &'a str, port: u16 },
    StatusResponse(Vec<u8>),
    Pong(Vec<u8>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct SessionStep<'a> {
    pub consumed: usize,
    pub event: SessionEvent<'a>,
}

#[derive(Debug, Clone)]
pub struct Session {
    schema: ExperimentalSchema,
    phase: Phase,
    transfer_next_state: Option<i32>,
    candidate_status_policy: bool,
}

impl Session {
    pub fn new_experimental(schema: ExperimentalSchema) -> Result<Self, SchemaError> {
        schema.validate()?;
        Ok(Self {
            schema,
            phase: Phase::Handshake,
            transfer_next_state: None,
            candidate_status_policy: false,
        })
    }

    /// Candidate-only status policies; transfer/login remain unimplemented.
    pub(crate) fn new_with_transfer(
        schema: ExperimentalSchema,
        transfer_next_state: i32,
        candidate_status_policy: bool,
    ) -> Result<Self, SchemaError> {
        if transfer_next_state < 0 {
            return Err(SchemaError::InvalidNumbers);
        }
        if transfer_next_state == schema.status_next_state
            || transfer_next_state == schema.login_next_state
        {
            return Err(SchemaError::AmbiguousNextState);
        }
        let mut session = Self::new_experimental(schema)?;
        session.transfer_next_state = Some(transfer_next_state);
        session.candidate_status_policy = candidate_status_policy;
        Ok(session)
    }

    pub fn new_for_target(target: Target) -> Result<Self, SchemaError> {
        Self::new_with_transfer(schema_for_target(target)?, 3, true)
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    fn encode_pong(&self, payload: &[u8]) -> Result<Vec<u8>, SessionError> {
        let mut reader = Reader::new(payload);
        let value = reader.i64_be()?;
        if !reader.remaining().is_empty() {
            return Err(SessionError::TrailingPayload);
        }
        Ok(encode_uncompressed(
            self.schema.status_pong_id,
            &value.to_be_bytes(),
            self.schema.frame_limits,
        )?)
    }

    /// Handles at most one frame. Every error/incomplete result preserves phase.
    /// Callers must bound receive buffers; no transport or deadlines are provided.
    pub fn receive<'a>(
        &mut self,
        input: &'a [u8],
        status: StatusInfo<'_>,
    ) -> Result<Option<SessionStep<'a>>, SessionError> {
        if self.phase == Phase::Closed {
            return Err(SessionError::Closed);
        }
        let Some(packet) = decode_uncompressed(input, self.schema.frame_limits)? else {
            return Ok(None);
        };
        let (event, phase) = match self.phase {
            Phase::Handshake => {
                if packet.id != self.schema.handshake_id {
                    return Err(SessionError::UnexpectedPacket);
                }
                let mut reader = Reader::new(packet.payload);
                let protocol = reader.varint()?;
                let address = reader.string_utf8(self.schema.address_limits)?;
                let port = reader.u16_be()?;
                let next = reader.varint()?;
                if !reader.remaining().is_empty() {
                    return Err(SessionError::TrailingPayload);
                }
                let candidate_status =
                    self.candidate_status_policy && next == self.schema.status_next_state;
                if protocol != self.schema.protocol_number && !candidate_status {
                    return Err(SessionError::UnsupportedProtocol {
                        received: protocol,
                        expected: self.schema.protocol_number,
                    });
                }
                if next == self.schema.login_next_state {
                    return Err(SessionError::UnsupportedLogin);
                }
                if Some(next) == self.transfer_next_state {
                    return Err(SessionError::UnsupportedTransfer);
                }
                if next != self.schema.status_next_state {
                    return Err(SessionError::InvalidNextState);
                }
                (
                    SessionEvent::Handshake { address, port },
                    Phase::AwaitRequest,
                )
            }
            Phase::AwaitRequest => {
                if self.candidate_status_policy && packet.id == self.schema.status_ping_id {
                    (
                        SessionEvent::Pong(self.encode_pong(packet.payload)?),
                        Phase::Closed,
                    )
                } else {
                    if packet.id != self.schema.status_request_id {
                        return Err(SessionError::UnexpectedPacket);
                    }
                    if !packet.payload.is_empty() {
                        return Err(SessionError::TrailingPayload);
                    }
                    let payload = encode_status_payload_for_frame(
                        status,
                        self.schema.protocol_number,
                        self.schema.status_json_limits,
                        self.schema.status_response_id,
                        self.schema.frame_limits,
                    )
                    .map_err(SessionError::Status)?;
                    let response = encode_uncompressed(
                        self.schema.status_response_id,
                        &payload,
                        self.schema.frame_limits,
                    )?;
                    (SessionEvent::StatusResponse(response), Phase::AwaitPing)
                }
            }
            Phase::AwaitPing => {
                if packet.id != self.schema.status_ping_id {
                    return Err(SessionError::UnexpectedPacket);
                }
                (
                    SessionEvent::Pong(self.encode_pong(packet.payload)?),
                    Phase::Closed,
                )
            }
            Phase::Closed => return Err(SessionError::Closed),
        };
        self.phase = phase;
        Ok(Some(SessionStep {
            consumed: packet.consumed,
            event,
        }))
    }
}
