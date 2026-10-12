//! Original scripted-transport diagnostic only. Never authenticates or admits a peer.
//! Callbacks must be nonblocking. Deadline checks use the local monotonic clock;
//! expiry is cooperative, not a timer or process-containment guarantee.
use crate::candidate_bootstrap::{BootstrapError, CandidateBootstrap, MAXIMUM_BOOTSTRAP_BYTES};
use crate::slice::NetworkRefusal;
use ironleaf_java::{
    configuration_exchange::{ConfigurationExchange, ExchangeError, ExchangePhase},
    driver::{CandidateTransport, ReadResult, WriteResult},
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
    primitive::encode_varint,
};
use std::time::{Duration, Instant};

const INPUT: usize = 4101;
const OUTPUT: usize = MAXIMUM_BOOTSTRAP_BYTES + 10;
const POLLS: usize = 4096;
const FRAMES: usize = 320;
const BYTES: usize = 2_097_152;
#[derive(Debug)]
pub enum DiagnosticError {
    InvalidDeadline,
    InvalidInitialState,
    EarlyInput,
    AllocationCapacity,
    Closed,
    Expired,
    Budget,
    Transport,
    InvalidCount,
    Eof,
    Frame(WireError),
    Configuration(ExchangeError),
    Bootstrap(BootstrapError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticProgress {
    Pending,
    Output,
    Input,
    Closed,
}

/// Owning a caller transport establishes only diagnostic association. No socket,
/// HTTP receipt, identity, cipher, same-peer or network-admission proof is produced.
pub struct DiagnosticConnection<T: CandidateTransport> {
    transport: Option<T>,
    configuration: ConfigurationExchange,
    bootstrap: CandidateBootstrap,
    input: Vec<u8>,
    output: Vec<u8>,
    offset: usize,
    deadline: Instant,
    polls: usize,
    frames: usize,
    bytes: usize,
}
impl<T: CandidateTransport> DiagnosticConnection<T> {
    /// Absolute local monotonic deadline, at most ten seconds from construction.
    pub fn new_diagnostic(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap,
        deadline: Instant,
    ) -> Result<Self, DiagnosticError> {
        let now = Instant::now();
        if deadline <= now || deadline.duration_since(now) > Duration::from_secs(10) {
            return Err(DiagnosticError::InvalidDeadline);
        }
        if !configuration.is_initial_output_boundary()
            || bootstrap.queued_bootstrap() != crate::candidate_bootstrap::BOOTSTRAP_PACKETS
            || bootstrap.loaded()
            || bootstrap.batch_received()
        {
            return Err(DiagnosticError::InvalidInitialState);
        }
        let mut input = Vec::new();
        input
            .try_reserve_exact(INPUT)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(OUTPUT)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        Ok(Self {
            transport: Some(transport),
            configuration,
            bootstrap,
            input,
            output,
            offset: 0,
            deadline,
            polls: 0,
            frames: 0,
            bytes: 0,
        })
    }
    pub fn network_input(&self, _bytes: &[u8]) -> Result<(), NetworkRefusal> {
        Err(NetworkRefusal::AuthenticationUnavailable)
    }
    pub fn bootstrap(&self) -> &CandidateBootstrap {
        &self.bootstrap
    }
    pub fn configuration_phase(&self) -> ExchangePhase {
        self.configuration.phase()
    }
    pub fn is_closed(&self) -> bool {
        self.transport.is_none()
    }
    pub fn close(&mut self) {
        self.transport.take();
        self.input.clear();
        self.output.clear();
        self.offset = 0;
    }
    fn stage_output(&mut self) -> Result<(), DiagnosticError> {
        if self.configuration.phase() != ExchangePhase::CandidateComplete || !self.output.is_empty()
        {
            return Ok(());
        }
        if let Some(packet) = self.bootstrap.pop_output() {
            let (id, id_len) = encode_varint(packet.id());
            let body = packet
                .as_bytes()
                .len()
                .checked_add(id_len)
                .ok_or(DiagnosticError::Budget)?;
            let signed = i32::try_from(body).map_err(|_| DiagnosticError::Budget)?;
            let (prefix, prefix_len) = encode_varint(signed);
            if body + prefix_len > OUTPUT {
                return Err(DiagnosticError::Budget);
            }
            self.output.extend_from_slice(&prefix[..prefix_len]);
            self.output.extend_from_slice(&id[..id_len]);
            self.output.extend_from_slice(packet.as_bytes());
        }
        Ok(())
    }
    /// At most one write, one read and one frame per call; output always wins.
    /// Only the transport's validated returned count advances private output.
    pub fn poll(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        let result = self.poll_inner();
        if result.is_err() {
            self.close();
        }
        result
    }
    fn poll_inner(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        if self.is_closed() {
            return Err(DiagnosticError::Closed);
        }
        if Instant::now() >= self.deadline {
            return Err(DiagnosticError::Expired);
        }
        if self.polls >= POLLS || self.frames >= FRAMES || self.bytes >= BYTES {
            return Err(DiagnosticError::Budget);
        }
        self.polls += 1;
        self.stage_output()?;
        let source = if let Some(bytes) = self.configuration.peek_output() {
            Some(bytes)
        } else if !self.output.is_empty() {
            Some(&self.output[self.offset..])
        } else {
            None
        };
        if let Some(source) = source {
            let source = &source[..source.len().min(4096).min(BYTES - self.bytes)];
            let length = source.len();
            let written = self
                .transport
                .as_mut()
                .ok_or(DiagnosticError::Closed)?
                .write(source)
                .map_err(|_| DiagnosticError::Transport)?;
            if Instant::now() >= self.deadline {
                return Err(DiagnosticError::Expired);
            }
            match written {
                WriteResult::Pending => return Ok(DiagnosticProgress::Pending),
                WriteResult::Bytes(n) => {
                    if Instant::now() >= self.deadline {
                        return Err(DiagnosticError::Expired);
                    }
                    if n == 0 || n > length {
                        return Err(DiagnosticError::InvalidCount);
                    }
                    self.bytes += n;
                    if self.configuration.peek_output().is_some() {
                        self.configuration
                            .consume_written(n)
                            .map_err(DiagnosticError::Configuration)?;
                    } else {
                        self.offset += n;
                        if self.offset == self.output.len() {
                            self.output.clear();
                            self.offset = 0;
                        }
                    }
                    return Ok(DiagnosticProgress::Output);
                }
            }
        }
        if self.dispatch()? {
            return Ok(DiagnosticProgress::Input);
        }
        let mut read = [0_u8; 4096];
        let room = (INPUT - self.input.len())
            .min(read.len())
            .min(BYTES - self.bytes);
        if room == 0 {
            return Err(DiagnosticError::Budget);
        }
        let received = self
            .transport
            .as_mut()
            .ok_or(DiagnosticError::Closed)?
            .read(&mut read[..room])
            .map_err(|_| DiagnosticError::Transport)?;
        if Instant::now() >= self.deadline {
            return Err(DiagnosticError::Expired);
        }
        match received {
            ReadResult::Pending => Ok(DiagnosticProgress::Pending),
            ReadResult::Eof => Err(DiagnosticError::Eof),
            ReadResult::Bytes(n) => {
                if Instant::now() >= self.deadline {
                    return Err(DiagnosticError::Expired);
                }
                if n == 0 || n > room {
                    return Err(DiagnosticError::InvalidCount);
                }
                self.bytes += n;
                self.input.extend_from_slice(&read[..n]);
                if self.dispatch()? {
                    Ok(DiagnosticProgress::Input)
                } else {
                    Ok(DiagnosticProgress::Pending)
                }
            }
        }
    }
    fn dispatch(&mut self) -> Result<bool, DiagnosticError> {
        let consumed = if self.configuration.phase() != ExchangePhase::CandidateComplete {
            self.configuration
                .receive(&self.input)
                .map_err(DiagnosticError::Configuration)?
                .map(|step| step.consumed)
        } else {
            let Some(packet) = decode_uncompressed(
                &self.input,
                FrameLimits {
                    maximum_body_bytes: 4096,
                    maximum_length_prefix_bytes: 5,
                },
            )
            .map_err(DiagnosticError::Frame)?
            else {
                return Ok(false);
            };
            self.bootstrap
                .trusted_payload(packet.id, packet.payload)
                .map_err(DiagnosticError::Bootstrap)?;
            Some(packet.consumed)
        };
        if let Some(n) = consumed {
            // Original strict boundary policy: never hold an early response across
            // newly scheduled server output and reinterpret it in a later phase.
            if self.input.len() > n
                && (self.configuration.peek_output().is_some()
                    || (self.configuration.phase() == ExchangePhase::CandidateComplete
                        && self.bootstrap.queued_bootstrap() != 0))
            {
                return Err(DiagnosticError::EarlyInput);
            }
            self.input.drain(..n);
            self.frames += 1;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    /// Explicit original tick after all retained connection output has drained.
    pub fn tick(&mut self) -> Result<bool, DiagnosticError> {
        if self.is_closed() {
            return Err(DiagnosticError::Closed);
        }
        if Instant::now() >= self.deadline {
            self.close();
            return Err(DiagnosticError::Expired);
        }
        if self.configuration.phase() != ExchangePhase::CandidateComplete || !self.output.is_empty()
        {
            return Err(DiagnosticError::Bootstrap(BootstrapError::OutputPending));
        }
        if self.polls >= POLLS {
            self.close();
            return Err(DiagnosticError::Budget);
        }
        self.polls += 1;
        self.bootstrap.tick().map_err(DiagnosticError::Bootstrap)
    }
}
