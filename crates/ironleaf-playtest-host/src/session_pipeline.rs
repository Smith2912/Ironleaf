//! Original bounded same-socket encrypted playtest orchestration.
//! Construction performs no listener enablement or host/runtime qualification.
//! This module uses actual sealed service custody; no identity or cleanup factory.
#![cfg(feature = "native-http")]
use ironleaf_auth_admission_candidate::{
    AdmissionError, BoundedSessionOwner, ConnectionAdmissionOwner,
};
use ironleaf_host::candidate_bootstrap::CandidateBootstrap;
use ironleaf_java::{
    configuration_exchange::ConfigurationExchange,
    driver::{CandidateTransport, ReadResult, TransportFault, WriteResult},
    login::{self, ClientboundLogin, LoginLimits, Properties, Property, ServerboundLogin},
};
use ironleaf_wire::frame::{FrameLimits, decode_uncompressed, encode_uncompressed};
use std::{cell::Cell, rc::Rc, time::Duration};

const SEGMENT: usize = 4096;
// Explicit first-slice NoCompression framing; no SetCompression transition.
fn canonical_ack(bytes: &[u8]) -> bool {
    bytes == [1, 3]
}
fn acknowledged_prefix(bytes: &[u8]) -> Result<Option<usize>, AdmissionError> {
    let Some(packet) = decode_uncompressed(bytes, framing()).map_err(|_| AdmissionError::Input)?
    else {
        return Ok(None);
    };
    if !canonical_ack(&bytes[..packet.consumed])
        || !matches!(
            login::decode_serverbound(packet.id, packet.payload, login_limits())
                .map_err(|_| AdmissionError::Input)?,
            ServerboundLogin::Acknowledged
        )
    {
        return Err(AdmissionError::Mismatch);
    }
    Ok(Some(packet.consumed))
}
struct PendingWrite {
    bytes: [u8; SEGMENT],
    length: usize,
    offset: usize,
}
impl PendingWrite {
    fn new() -> Self {
        Self {
            bytes: [0; SEGMENT],
            length: 0,
            offset: 0,
        }
    }
    fn remaining(&self) -> usize {
        self.length - self.offset
    }
    fn stage(&mut self, source: &[u8]) -> Result<(), AdmissionError> {
        if self.remaining() != 0 || source.is_empty() || source.len() > SEGMENT {
            return Err(AdmissionError::Input);
        }
        self.bytes[..source.len()].copy_from_slice(source);
        self.length = source.len();
        self.offset = 0;
        Ok(())
    }
    fn matches(&self, source: &[u8]) -> Result<usize, AdmissionError> {
        let n = source.len().min(self.remaining());
        if n == 0 || self.bytes[self.offset..self.offset + n] != source[..n] {
            return Err(AdmissionError::Mismatch);
        }
        Ok(n)
    }
    fn advance(&mut self, actual: usize, offered: usize) -> Result<(), AdmissionError> {
        if actual == 0 || actual > offered || actual > self.remaining() {
            return Err(AdmissionError::Socket);
        }
        self.offset += actual;
        if self.offset == self.length {
            self.bytes[..self.length].fill(0);
            self.length = 0;
            self.offset = 0;
        }
        Ok(())
    }
}

pub struct BoundedEncryptedTransport<'a> {
    session: BoundedSessionOwner<'a>,
    pending: PendingWrite,
    pending_writes: usize,
    usage_witness: CipherUsageWitness,
}
#[derive(Clone)]
pub struct CipherUsageWitness(Rc<Cell<ironleaf_native_offline_candidate::NativeDuplexUsage>>);
impl CipherUsageWitness {
    pub fn get(&self) -> ironleaf_native_offline_candidate::NativeDuplexUsage {
        self.0.get()
    }
}
impl BoundedEncryptedTransport<'_> {
    pub fn session_nonce(&self) -> Result<[u8; 16], AdmissionError> {
        self.session.session_nonce()
    }
    pub fn cipher_usage(
        &self,
    ) -> Result<ironleaf_native_offline_candidate::NativeDuplexUsage, AdmissionError> {
        self.session.cipher_usage()
    }
    pub fn pending_writes(&self) -> usize {
        self.pending_writes
    }
    pub fn usage_witness(&self) -> CipherUsageWitness {
        self.usage_witness.clone()
    }
    fn refresh_usage_witness(&self) -> Result<(), AdmissionError> {
        self.usage_witness.0.set(self.session.cipher_usage()?);
        Ok(())
    }
}
impl CandidateTransport for BoundedEncryptedTransport<'_> {
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        self.session.check().map_err(|_| TransportFault)?;
        if self.pending.remaining() == 0 {
            let source = &source[..source.len().min(SEGMENT)];
            self.pending.stage(source).map_err(|_| TransportFault)?;
            self.session
                .stage_output(source)
                .map_err(|_| TransportFault)?;
            self.refresh_usage_witness().map_err(|_| TransportFault)?;
            if self
                .session
                .cipher_output()
                .map_err(|_| TransportFault)?
                .len()
                != source.len()
            {
                return Err(TransportFault);
            }
        }
        let offered = self.pending.matches(source).map_err(|_| TransportFault)?;
        let Some(actual) = self
            .session
            .write_cipher(offered)
            .map_err(|_| TransportFault)?
        else {
            self.pending_writes = self.pending_writes.saturating_add(1);
            return Ok(WriteResult::Pending);
        };
        // Same CFB8 segment: logical plaintext receipt equals actual OS count.
        if actual == 0 || actual > offered {
            return Err(TransportFault);
        }
        self.pending
            .advance(actual, offered)
            .map_err(|_| TransportFault)?;
        self.session.check().map_err(|_| TransportFault)?;
        Ok(WriteResult::Bytes(actual))
    }
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.session.check().map_err(|_| TransportFault)?;
        if self.pending.remaining() != 0 {
            return Ok(ReadResult::Pending);
        }
        let cap = destination.len().min(SEGMENT);
        if cap == 0 {
            return Err(TransportFault);
        }
        match self.session.read_plaintext(&mut destination[..cap]) {
            Ok(Some(n)) if n > 0 && n <= cap => {
                self.refresh_usage_witness().map_err(|_| TransportFault)?;
                Ok(ReadResult::Bytes(n))
            }
            Ok(None) => Ok(ReadResult::Pending),
            Err(AdmissionError::SocketEof) => Ok(ReadResult::Eof),
            _ => Err(TransportFault),
        }
    }
}
impl ironleaf_java::driver::BoundedTransport for BoundedEncryptedTransport<'_> {
    fn stage_shutdown(&mut self, frame: &[u8]) -> Result<(), TransportFault> {
        if self.pending.remaining() != 0 || frame.is_empty() || frame.len() > 512 {
            return Err(TransportFault);
        }
        self.pending.stage(frame).map_err(|_| TransportFault)?;
        self.session
            .stage_shutdown_output(frame)
            .map_err(|_| TransportFault)?;
        self.refresh_usage_witness().map_err(|_| TransportFault)?;
        if self
            .session
            .cipher_output()
            .map_err(|_| TransportFault)?
            .len()
            != frame.len()
        {
            return Err(TransportFault);
        }
        Ok(())
    }
    fn write_shutdown(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        let offered = self.pending.matches(source).map_err(|_| TransportFault)?;
        let Some(actual) = self
            .session
            .write_cipher(offered)
            .map_err(|_| TransportFault)?
        else {
            return Ok(WriteResult::Pending);
        };
        self.pending
            .advance(actual, offered)
            .map_err(|_| TransportFault)?;
        // Native write_cipher already checks clock and returns its final actual
        // count after intentional close. Never convert that success via recheck.
        Ok(WriteResult::Bytes(actual))
    }
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        self.session.enter_play().map_err(|_| TransportFault)
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        self.session.action().map_err(|_| TransportFault)
    }
}
fn framing() -> FrameLimits {
    FrameLimits {
        maximum_body_bytes: 4096,
        maximum_length_prefix_bytes: 5,
    }
}
fn login_limits() -> LoginLimits {
    LoginLimits {
        maximum_payload_bytes: 4000,
        maximum_array_bytes: 4000,
        maximum_rest_bytes: 4000,
    }
}

/// Obtain actual sealed authentication on the owner's retained socket and ciphers,
/// write Finished once across partial writes, and require its actual uncompressed
/// ACK before handing the core configuration/bootstrap to the bounded driver.
/// The caller supplies the original assembly and preinstalled session plan;
/// worker supervision, route policy and listener enablement remain host gates.
pub async fn run_bounded<'a>(
    owner: &'a mut ConnectionAdmissionOwner,
    configuration: ConfigurationExchange,
    bootstrap: CandidateBootstrap,
    membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
) -> Result<
    ironleaf_host::diagnostic_connection::BoundedConnection<BoundedEncryptedTransport<'a>>,
    AdmissionError,
> {
    if !configuration.is_initial_output_boundary()
        || bootstrap.queued_bootstrap() != ironleaf_host::candidate_bootstrap::BOOTSTRAP_PACKETS
        || bootstrap.loaded()
        || bootstrap.batch_received()
    {
        return Err(AdmissionError::Input);
    }
    let evidence = owner.obtain_bounded_session().await.inspect_err(|&error| {
        eprintln!(
            "Original login diagnostic stage=service-admission category={}",
            admission_category(error)
        );
    })?;
    evidence.check()?;
    let uuid = evidence.uuid()?;
    // Only this retained sealed service UUID is eligible for membership. The
    // claimed Hello UUID/name and arbitrary policy bytes are not authentication.
    if !membership.contains(&uuid) {
        eprintln!("Original login diagnostic stage=membership category=ineligible-service-uuid");
        // BoundedSessionOwner::drop cancels and closes its retained socket and
        // cutover directly; no second borrow or replacement owner is needed.
        drop(evidence);
        return Err(AdmissionError::Refused);
    }
    let name = evidence.name()?;
    let properties = evidence.properties()?;
    let mut borrowed = [Property {
        name: "",
        value: "",
        signature: None,
    }; 16];
    if properties.len() > borrowed.len() {
        return Err(AdmissionError::Input);
    }
    for (slot, property) in borrowed.iter_mut().zip(properties) {
        *slot = Property {
            name: property.name(),
            value: property.value(),
            signature: property.signature(),
        };
    }
    let packet = ClientboundLogin::Finished {
        profile_id: uuid,
        name,
        properties: Properties::from_slice(&borrowed[..properties.len()])
            .map_err(|_| AdmissionError::Input)?,
        session_id: evidence.session_nonce()?,
    };
    let payload =
        login::encode_clientbound(&packet, login_limits()).map_err(|_| AdmissionError::Input)?;
    let frame =
        encode_uncompressed(packet.id(), &payload, framing()).map_err(|_| AdmissionError::Input)?;
    let deadline = evidence.deadline()?;
    let usage = evidence.cipher_usage()?;
    let mut transport = BoundedEncryptedTransport {
        session: evidence,
        pending: PendingWrite::new(),
        pending_writes: 0,
        usage_witness: CipherUsageWitness(Rc::new(Cell::new(usage))),
    };
    let mut written = 0usize;
    // One native segment holds the exact ACK plus an optional bounded first
    // Configuration fragment. The tail transfers into host input custody.
    let mut ack = [0u8; SEGMENT];
    let mut ack_len = 0usize;
    for _ in 0..4096 {
        transport.session.check()?;
        if written < frame.len() {
            match transport
                .write(&frame[written..])
                .map_err(|_| AdmissionError::Socket)?
            {
                WriteResult::Bytes(n) => written += n,
                WriteResult::Pending => {}
            }
        } else {
            // Login ACK must arrive only after actual Finished output drain.
            match transport
                .read(&mut ack[ack_len..])
                .map_err(|_| AdmissionError::Socket)?
            {
                ReadResult::Bytes(n) => ack_len += n,
                ReadResult::Pending => {}
                ReadResult::Eof => return Err(AdmissionError::Socket),
            }
            if let Some(consumed) = acknowledged_prefix(&ack[..ack_len])? {
                transport.refresh_usage_witness()?;
                return ironleaf_host::diagnostic_connection::BoundedConnection::new_bounded_with_retained_input(
                    transport,
                    configuration,
                    bootstrap,
                    deadline,
                    &ack[consumed..ack_len],
                )
                .map_err(|_| AdmissionError::Input);
            }
            if ack_len == ack.len() {
                return Err(AdmissionError::Input);
            }
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    Err(AdmissionError::Exhausted)
}

/// Only fixed category labels; never format an owner, identity, HTTP error or body.
pub(crate) fn admission_category(error: AdmissionError) -> &'static str {
    match error {
        AdmissionError::Input => "input",
        AdmissionError::Expired => "expired",
        AdmissionError::Cancelled => "cancelled",
        AdmissionError::Exhausted => "budget-exhausted",
        AdmissionError::Refused => "refused",
        AdmissionError::Cutover => "crypto-cutover",
        AdmissionError::Service => "service",
        AdmissionError::Mismatch => "profile-mismatch",
        AdmissionError::Socket => "socket",
        AdmissionError::SocketEof => "socket-eof",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acknowledged_prefix_retains_only_bounded_coalesced_tail() -> Result<(), AdmissionError> {
        assert_eq!(acknowledged_prefix(&[])?, None);
        assert_eq!(acknowledged_prefix(&[1])?, None);
        assert_eq!(acknowledged_prefix(&[1, 3])?, Some(2));
        assert_eq!(acknowledged_prefix(&[1, 3, 2, 0, 0])?, Some(2));
        assert!(acknowledged_prefix(&[2, 3, 0]).is_err());
        Ok(())
    }
}
