//! Private supported closed-fixture orchestration, never production admission.
//! Checked listener session nonce is distinct from the sealed service UUID.
use crate::AdmissionError;

const SEGMENT: usize = 4096;
const COMPRESSION: crate::policy::CompressionPolicy =
    crate::policy::CompressionPolicy::NoCompression;
// Original exact uncompressed LoginAcknowledged fixture boundary.
fn canonical_ack(bytes: &[u8]) -> bool {
    match COMPRESSION {
        crate::policy::CompressionPolicy::NoCompression => bytes == [1, 3],
    }
}
// Conservative ORIGINAL fixture output plan, not a general session budget.
// Inbound segmentation/call quotas remain independently enforced by NativeDuplex.
fn fixture_cipher_budget(
    staged_bootstrap: usize,
    configuration: ironleaf_java::configuration_exchange::ExchangeOutputPlan,
) -> Result<(usize, usize), AdmissionError> {
    let config_sum = configuration
        .offer_bytes
        .checked_add(configuration.data_bytes)
        .and_then(|n| n.checked_add(configuration.finish_bytes))
        .ok_or(AdmissionError::Input)?;
    if configuration.total_bytes != config_sum {
        return Err(AdmissionError::Input);
    }
    let framed_bootstrap = staged_bootstrap
        .checked_add(10 * 17)
        .ok_or(AdmissionError::Input)?;
    let bytes = framed_bootstrap
        .checked_add(configuration.total_bytes)
        .and_then(|n| n.checked_add(4096 + 16 * SEGMENT))
        .ok_or(AdmissionError::Input)?;
    let chunks = framed_bootstrap
        .checked_add(SEGMENT - 1)
        .ok_or(AdmissionError::Input)?
        / SEGMENT;
    // Fragmentation per output packet: ceil(total/4096)+N bounds sum of ceils;
    // add fixed config, Finished, health and sixteen reserved model messages.
    let calls = chunks
        .checked_add(16 + 1 + 1 + 16)
        .and_then(|n| {
            configuration
                .maximum_cipher_updates(SEGMENT)
                .ok()
                .and_then(|calls| n.checked_add(calls))
        })
        .ok_or(AdmissionError::Input)?;
    if bytes > 256 * 1024 || calls > 64 {
        return Err(AdmissionError::Input);
    }
    Ok((bytes, calls))
}
// Necessary fixed-host preparation only. No route, namespace, trust-chain,
// private-key isolation or container qualification follows from this parser.
fn fixed_fixture_hosts(bytes: &[u8]) -> Result<(), AdmissionError> {
    if bytes.is_empty() || bytes.len() > 4096 {
        return Err(AdmissionError::Input);
    }
    let text = core::str::from_utf8(bytes).map_err(|_| AdmissionError::Input)?;
    let hosts = [
        "discovery.minecraftservices.com",
        "sessionserver.mojang.com",
    ];
    let mut seen = [false; 2];
    for line in text.lines() {
        let content = line.split('#').next().ok_or(AdmissionError::Input)?;
        let mut fields = content.split_whitespace();
        let Some(address) = fields.next() else {
            continue;
        };
        if hosts.iter().any(|host| address.eq_ignore_ascii_case(host)) {
            return Err(AdmissionError::Input);
        }
        for name in fields {
            for (i, host) in hosts.iter().enumerate() {
                if name.eq_ignore_ascii_case(host) {
                    if address != "127.0.0.1" || seen[i] {
                        return Err(AdmissionError::Input);
                    }
                    seen[i] = true;
                }
            }
        }
    }
    if seen != [true, true] {
        return Err(AdmissionError::Input);
    }
    Ok(())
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

#[cfg(feature = "native-http")]
mod actual {
    use super::*;
    use crate::{ConnectionAdmissionOwner, actual::Evidence};
    use ironleaf_host::{
        candidate_bootstrap::CandidateBootstrap, diagnostic_connection::DiagnosticConnection,
    };
    use ironleaf_java::{
        configuration_exchange::ConfigurationExchange,
        driver::{CandidateTransport, ReadResult, TransportFault, WriteResult},
        login::{self, ClientboundLogin, LoginLimits, Properties, Property, ServerboundLogin},
    };
    use ironleaf_wire::frame::{FrameLimits, decode_uncompressed, encode_uncompressed};
    use std::time::Duration;

    pub(crate) struct EncryptedTransport<'a> {
        evidence: Evidence<'a>,
        pending: PendingWrite,
    }
    impl CandidateTransport for EncryptedTransport<'_> {
        fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
            self.evidence.check().map_err(|_| TransportFault)?;
            if self.pending.remaining() == 0 {
                let source = &source[..source.len().min(SEGMENT)];
                self.pending.stage(source).map_err(|_| TransportFault)?;
                self.evidence
                    .stage_diagnostic_output(source)
                    .map_err(|_| TransportFault)?;
                if self
                    .evidence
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
                .evidence
                .write_cipher(offered)
                .map_err(|_| TransportFault)?
            else {
                return Ok(WriteResult::Pending);
            };
            // Same CFB8 segment: logical plaintext receipt equals actual OS count.
            if actual == 0 || actual > offered {
                return Err(TransportFault);
            }
            self.pending
                .advance(actual, offered)
                .map_err(|_| TransportFault)?;
            self.evidence.check().map_err(|_| TransportFault)?;
            Ok(WriteResult::Bytes(actual))
        }
        fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
            self.evidence.check().map_err(|_| TransportFault)?;
            if self.pending.remaining() != 0 {
                return Ok(ReadResult::Pending);
            }
            let cap = destination.len().min(SEGMENT);
            if cap == 0 {
                return Err(TransportFault);
            }
            match self.evidence.read_plaintext(&mut destination[..cap]) {
                Ok(Some(n)) if n > 0 && n <= cap => Ok(ReadResult::Bytes(n)),
                Ok(None) => Ok(ReadResult::Pending),
                Err(AdmissionError::SocketEof) => Ok(ReadResult::Eof),
                _ => Err(TransportFault),
            }
        }
    }
    pub(crate) struct BoundedEncryptedTransport<'a> {
        session: crate::BoundedSessionOwner<'a>,
        pending: PendingWrite,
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
                Ok(Some(n)) if n > 0 && n <= cap => Ok(ReadResult::Bytes(n)),
                Ok(None) => Ok(ReadResult::Pending),
                Err(AdmissionError::SocketEof) => Ok(ReadResult::Eof),
                _ => Err(TransportFault),
            }
        }
    }
    impl ironleaf_java::driver::BoundedTransport for BoundedEncryptedTransport<'_> {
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

    /// Only an actual owner can enter: obtain its sealed result internally, keep
    /// its physical socket/cipher/service borrows through the returned diagnostic.
    /// No fixture account identity, hash, URL, evidence or success factory input.
    pub(crate) async fn run_closed<'a>(
        owner: &'a mut ConnectionAdmissionOwner,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap,
    ) -> Result<DiagnosticConnection<EncryptedTransport<'a>>, AdmissionError> {
        if !configuration.is_initial_output_boundary()
            || bootstrap.queued_bootstrap() != ironleaf_host::candidate_bootstrap::BOOTSTRAP_PACKETS
            || bootstrap.loaded()
            || bootstrap.batch_received()
        {
            return Err(AdmissionError::Input);
        }
        if !owner.is_loopback()? {
            return Err(AdmissionError::Refused);
        }
        let candidate = owner.obtain_candidate().await?;
        let evidence = candidate.evidence;
        evidence.check()?;
        if !evidence.is_loopback()? {
            return Err(AdmissionError::Refused);
        }
        let uuid = evidence.uuid()?;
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
        let payload = login::encode_clientbound(&packet, login_limits())
            .map_err(|_| AdmissionError::Input)?;
        let frame = encode_uncompressed(packet.id(), &payload, framing())
            .map_err(|_| AdmissionError::Input)?;
        let deadline = evidence.deadline()?;
        let mut transport = EncryptedTransport {
            evidence,
            pending: PendingWrite::new(),
        };
        let mut written = 0usize;
        let mut ack = [0u8; 6];
        let mut ack_len = 0usize;
        for _ in 0..4096 {
            transport.evidence.check()?;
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
                if transport.evidence.pending_plaintext()? {
                    return Err(AdmissionError::Mismatch);
                }
                match transport
                    .read(&mut ack[ack_len..])
                    .map_err(|_| AdmissionError::Socket)?
                {
                    ReadResult::Bytes(n) => ack_len += n,
                    ReadResult::Pending => {}
                    ReadResult::Eof => return Err(AdmissionError::Socket),
                }
                if let Some(packet) = decode_uncompressed(&ack[..ack_len], framing())
                    .map_err(|_| AdmissionError::Input)?
                {
                    if !canonical_ack(&ack[..ack_len])
                        || packet.consumed != ack_len
                        || transport.evidence.pending_plaintext()?
                        || !matches!(
                            login::decode_serverbound(packet.id, packet.payload, login_limits())
                                .map_err(|_| AdmissionError::Input)?,
                            ServerboundLogin::Acknowledged
                        )
                    {
                        return Err(AdmissionError::Mismatch);
                    }
                    return DiagnosticConnection::new_diagnostic(
                        transport,
                        configuration,
                        bootstrap,
                        deadline,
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
    pub(crate) async fn run_bounded<'a>(
        owner: &'a mut ConnectionAdmissionOwner,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap,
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
        if !owner.is_loopback()? {
            return Err(AdmissionError::Refused);
        }
        let evidence = owner.obtain_bounded_session().await?;
        evidence.check()?;
        if !evidence.is_loopback()? {
            return Err(AdmissionError::Refused);
        }
        let uuid = evidence.uuid()?;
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
        let payload = login::encode_clientbound(&packet, login_limits())
            .map_err(|_| AdmissionError::Input)?;
        let frame = encode_uncompressed(packet.id(), &payload, framing())
            .map_err(|_| AdmissionError::Input)?;
        let deadline = evidence.deadline()?;
        let mut transport = BoundedEncryptedTransport {
            session: evidence,
            pending: PendingWrite::new(),
        };
        let mut written = 0usize;
        let mut ack = [0u8; 6];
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
                if transport.session.pending_plaintext()? {
                    return Err(AdmissionError::Mismatch);
                }
                match transport
                    .read(&mut ack[ack_len..])
                    .map_err(|_| AdmissionError::Socket)?
                {
                    ReadResult::Bytes(n) => ack_len += n,
                    ReadResult::Pending => {}
                    ReadResult::Eof => return Err(AdmissionError::Socket),
                }
                if let Some(packet) = decode_uncompressed(&ack[..ack_len], framing())
                    .map_err(|_| AdmissionError::Input)?
                {
                    if !canonical_ack(&ack[..ack_len])
                        || packet.consumed != ack_len
                        || transport.session.pending_plaintext()?
                        || !matches!(
                            login::decode_serverbound(packet.id, packet.payload, login_limits())
                                .map_err(|_| AdmissionError::Input)?,
                            ServerboundLogin::Acknowledged
                        )
                    {
                        return Err(AdmissionError::Mismatch);
                    }
                    return ironleaf_host::diagnostic_connection::BoundedConnection::new_bounded(
                        transport,
                        configuration,
                        bootstrap,
                        deadline,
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
}
#[cfg(feature = "native-http")]
pub(crate) use actual::{run_bounded, run_closed};

#[test]
fn actual_partial_count_preserves_correspondence_and_pending_capacity() -> Result<(), AdmissionError>
{
    let mut pending = PendingWrite::new();
    pending.stage(&[1, 2, 3, 4])?;
    assert_eq!(pending.matches(&[1, 2, 3, 4])?, 4);
    pending.advance(1, 4)?;
    assert_eq!(pending.remaining(), 3);
    assert_eq!(pending.matches(&[2, 3])?, 2);
    assert!(matches!(pending.stage(&[9]), Err(AdmissionError::Input)));
    pending.advance(2, 2)?;
    assert_eq!(pending.matches(&[4, 5, 6])?, 1);
    pending.advance(1, 1)?;
    assert_eq!(pending.remaining(), 0);
    assert!(pending.bytes.iter().all(|b| *b == 0));
    pending.stage(&[9])?;
    Ok(())
}
#[test]
fn changed_source_zero_overcount_and_independent_buffers_preserve_custody()
-> Result<(), AdmissionError> {
    fixed_fixture_hosts(b"127.0.0.1 localhost discovery.minecraftservices.com #comment\n127.0.0.1 sessionserver.mojang.com\n")?;
    for hosts in [
        &b"127.0.0.1 discovery.minecraftservices.com\n"[..],
        &b"127.0.0.1 discovery.minecraftservices.com sessionserver.mojang.com\n127.0.0.1 discovery.minecraftservices.com\n"[..],
        &b"127.0.0.1 discovery.minecraftservices.com\n::1 sessionserver.mojang.com\n"[..],
        &b"discovery.minecraftservices.com sessionserver.mojang.com\n"[..],
        &[0xff][..],
    ] { assert!(matches!(fixed_fixture_hosts(hosts),Err(AdmissionError::Input))); }
    let config = ironleaf_java::configuration_exchange::ExchangeOutputPlan {
        offer_bytes: 23,
        data_bytes: 2048,
        finish_bytes: 2,
        total_bytes: 2073,
    };
    let exact_bootstrap = 27 * SEGMENT - 10 * 17;
    assert_eq!(fixture_cipher_budget(exact_bootstrap, config)?.1, 64);
    assert!(matches!(
        fixture_cipher_budget(exact_bootstrap + 1, config),
        Err(AdmissionError::Input)
    ));
    assert!(matches!(
        fixture_cipher_budget(usize::MAX, config),
        Err(AdmissionError::Input)
    ));
    assert!(canonical_ack(&[1, 3]));
    for bytes in [
        &[0x81, 0, 3][..],
        &[2, 0x83, 0],
        &[1, 3, 1, 0],
        &[1],
        &[1, 2],
    ] {
        assert!(!canonical_ack(bytes));
    }
    let mut first = PendingWrite::new();
    let mut second = PendingWrite::new();
    first.stage(&[1, 2])?;
    second.stage(&[3, 4])?;
    assert!(matches!(
        first.matches(&[3, 4]),
        Err(AdmissionError::Mismatch)
    ));
    assert!(matches!(first.advance(0, 2), Err(AdmissionError::Socket)));
    assert!(matches!(first.advance(3, 2), Err(AdmissionError::Socket)));
    assert_eq!(first.remaining(), 2);
    assert_eq!(second.remaining(), 2);
    first.advance(1, 2)?;
    assert_eq!(second.matches(&[3, 4])?, 2);
    assert_eq!(second.remaining(), 2);
    assert!(matches!(first.stage(&[]), Err(AdmissionError::Input)));
    Ok(())
}

#[cfg(feature = "native-http")]
mod receiver {
    use super::{fixed_fixture_hosts, fixture_cipher_budget, run_bounded, run_closed};
    use crate::{HelloStep, ListenerSessionOwner, PendingSocketLogin};
    use ironleaf_attempt_budget_candidate::Cancellation;
    use ironleaf_host::{
        candidate_bootstrap::*, diagnostic_connection::DiagnosticError, gameplay_slice::*,
        slice::SliceHost,
    };
    use ironleaf_integration::{
        flat_initialization::FlatContext,
        section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
        survival_slice::initialize_survival_slice,
    };
    use ironleaf_java::{
        configuration::ConfigurationLimits,
        configuration_exchange::{ConfigurationExchange, ExchangeLimits},
        configuration_nested::NestedLimits,
        gameplay::GameplayLimits,
        gameplay_inventory::InventoryLimits,
    };
    use ironleaf_model::{BlockState, ChunkPos};
    use ironleaf_native_offline_candidate::{KeyMode, NativeLogin};
    use ironleaf_nbt::NbtLimits;
    use ironleaf_sim::inventory::ItemId;
    use ironleaf_wire::frame::FrameLimits;
    use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
    use std::{
        io,
        net::TcpListener,
        time::{Duration, Instant},
    };
    fn show(e: impl core::fmt::Debug) -> String {
        format!("{e:?}")
    }
    fn mapping() -> GameplayMapping {
        GameplayMapping {
            default_state: BlockState(2),
            fill_state: BlockState(9),
            default_id: 0,
            fill_id: 1,
            item: ItemId(23),
            item_id: 1,
        }
    }
    fn limits() -> BootstrapLimits {
        BootstrapLimits {
            maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
            chunk: ironleaf_host::candidate_chunk::CandidateChunkLimits {
                maximum_output_bytes: 131072,
                maximum_cells: 98304,
                maximum_comparisons: 196608,
            },
            gameplay: GameplaySliceLimits {
                gameplay: GameplayLimits {
                    maximum_payload_bytes: 64,
                },
                inventory: InventoryLimits {
                    maximum_payload_bytes: 512,
                },
            },
        }
    }
    fn budget() -> ProjectionCredits {
        ProjectionCredits {
            cells: 98304,
            comparisons: 196608,
        }
    }
    fn host() -> Result<SliceHost, String> {
        let context = FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        };
        let map = StateRegistryMap::new(
            &[
                StateMapping {
                    state: BlockState(2),
                    external_id: 0,
                },
                StateMapping {
                    state: BlockState(9),
                    external_id: 1,
                },
            ],
            MapLimits { maximum_entries: 2 },
        )
        .map_err(show)?;
        let pair = initialize_survival_slice(
            FlatSpec {
                position: ChunkPos { x: 0, z: 0 },
                base_y: 0,
                height: 1,
                default_state: BlockState(2),
                fill_state: BlockState(9),
            },
            context,
            &map,
            ItemId(23),
            FlatLimits {
                maximum_cells: 256,
                maximum_entries: 264,
            },
            &mut FlatCredits {
                cells: 256,
                entries: 256,
            },
        )
        .map_err(show)?;
        SliceHost::new(pair, context, BlockState(9), ItemId(23)).map_err(show)
    }
    fn fixture() -> Result<CandidateBootstrap, String> {
        CandidateBootstrap::new(
            host()?,
            mapping(),
            BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: 63,
            },
            limits(),
            &mut budget(),
        )
        .map_err(show)
    }
    fn exchange_limits() -> ExchangeLimits {
        ExchangeLimits {
            frame: FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 3,
            },
            simple: ConfigurationLimits {
                maximum_payload_bytes: 4096,
                maximum_rest_bytes: 1024,
                maximum_cookie_bytes: 512,
                maximum_list_entries: 64,
            },
            nested: NestedLimits {
                maximum_payload_bytes: 4096,
                maximum_entries: 256,
                maximum_text_bytes: 4096,
                maximum_nbt_bytes: 512,
                maximum_nbt_nodes: 64,
                maximum_work_units: 100000,
                nbt: NbtLimits {
                    maximum_bytes: 512,
                    maximum_depth: 8,
                    maximum_tags: 64,
                    maximum_collection_length: 64,
                    maximum_string_bytes: 256,
                },
            },
            maximum_plan_frames: 33,
            maximum_queued_bytes: 65536,
            maximum_inbound_frames: 64,
            maximum_validation_work: 1_048_576,
        }
    }

    fn exchange() -> Result<ConfigurationExchange, String> {
        ConfigurationExchange::new_core_profile(exchange_limits()).map_err(show)
    }
    fn fixture_file(path: &str, maximum: usize, deadline: Instant) -> Result<Vec<u8>, String> {
        use std::io::Read;
        if Instant::now() >= deadline {
            return Err("fixture preparation expired".to_owned());
        }
        let mut file = std::fs::File::open(path).map_err(show)?;
        let metadata = file.metadata().map_err(show)?;
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > maximum as u64 {
            return Err("fixture file is not a bounded nonempty regular file".to_owned());
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(maximum + 1).map_err(show)?;
        let mut part = [0u8; 4096];
        for _ in 0..128 {
            if Instant::now() >= deadline {
                return Err("fixture preparation expired".to_owned());
            }
            let room = (maximum + 1 - bytes.len()).min(part.len());
            if room == 0 {
                return Err("fixture file grew beyond limit".to_owned());
            }
            let read = file.read(&mut part[..room]);
            if Instant::now() >= deadline {
                return Err("fixture preparation expired".to_owned());
            }
            match read {
                Ok(0) if !bytes.is_empty() => return Ok(bytes),
                Ok(0) => return Err("fixture file became empty".to_owned()),
                Ok(n) => {
                    bytes.extend_from_slice(&part[..n]);
                    if bytes.len() > maximum {
                        return Err("fixture file exceeds limit".to_owned());
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(show(error)),
            }
        }
        Err("fixture read syscall budget exhausted".to_owned())
    }
    fn closed_tls_preparation(deadline: Instant) -> Result<(), String> {
        if std::env::var("SSL_CERT_FILE").as_deref() != Ok("/fixture/ca.pem")
            || std::env::var("SSL_CERT_DIR").as_deref() != Ok("/fixture/empty-certs")
        {
            return Err("exact fixed fixture trust paths missing".to_owned());
        }
        let ca = fixture_file("/fixture/ca.pem", 65536, deadline)?;
        let text = core::str::from_utf8(&ca).map_err(show)?;
        if !text.contains("-----BEGIN CERTIFICATE-----")
            || !text.contains("-----END CERTIFICATE-----")
            || text.contains("PRIVATE KEY")
        {
            return Err(
                "fixture CA must be public certificate PEM, never private key material".to_owned(),
            );
        }
        if Instant::now() >= deadline {
            return Err("fixture preparation expired".to_owned());
        }
        let mut directory = std::fs::read_dir("/fixture/empty-certs").map_err(show)?;
        if directory.next().is_some() {
            return Err("fixture certificate directory must be empty".to_owned());
        }
        fixed_fixture_hosts(&fixture_file("/etc/hosts", 4096, deadline)?).map_err(show)?;
        if Instant::now() >= deadline {
            return Err("fixture preparation expired".to_owned());
        }
        Ok(())
    }
    /// Supported private product-fixture entry. It is ignored unless the receiver
    /// explicitly selects it in a fresh qualified process. Environment opt-in is
    /// intent only: external watchdog, native mappings, closed namespace, TLS CA,
    /// hosts, client and aggregate resource qualification remain prerequisites.
    /// No public listener, URL override, service receipt or identity factory exists.
    #[test]
    #[ignore = "requires independently qualified native/closed TLS/client worker"]
    fn actual_closed_loopback_pipeline() -> Result<(), String> {
        // Includes potentially blocking filesystem preparation and native startup;
        // only an already running external watchdog can preempt those calls.
        let deadline = Instant::now() + Duration::from_secs(10);
        if std::env::var("IRONLEAF_M78_CLOSED_FIXTURE").as_deref() != Ok("qualified-receiver") {
            return Err("explicit qualified-receiver fixture intent missing".to_owned());
        }
        closed_tls_preparation(deadline)?;
        let configuration = exchange()?;
        let bootstrap = fixture()?;
        // Same-owner core exchange reports the fully staged offer/data/Finish plan.
        // This reservation covers Finished<=4096 and sixteen model output segments;
        // it grants no native quota reset or inbound segmentation guarantee.
        let (output_bytes, output_calls) =
            fixture_cipher_budget(bootstrap.staged_bytes(), configuration.output_plan())
                .map_err(show)?;
        println!(
            "M78 core fixture output reservation: {output_bytes} bytes, {output_calls} updates"
        );
        // Deadline starts before the first native constructor. No TLS/HTTP client
        // initialization occurs before native controlled-worker initialization.
        if Instant::now() >= deadline {
            return Err("fixture construction expired".to_owned());
        }
        let login = NativeLogin::new(KeyMode::LegacyLogin1024).map_err(show)?;
        if Instant::now() >= deadline {
            return Err("native construction expired".to_owned());
        }
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 25477)).map_err(show)?;
        listener.set_nonblocking(true).map_err(show)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(show)?;
        runtime.block_on(async move {
            let mut accepted=None;
            for _ in 0..4096 {
                if Instant::now()>=deadline{return Err("accept expired".to_owned());}
                match listener.accept() {
                    Ok((stream,peer))=>{
                        if !peer.ip().is_loopback(){return Err("nonloopback fixture peer".to_owned());}
                        accepted=Some(stream);break;
                    }
                    Err(error) if matches!(error.kind(),io::ErrorKind::WouldBlock|io::ErrorKind::Interrupted)=>{},
                    Err(error)=>return Err(show(error)),
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            // One accepted socket only; there is no accept loop or socket swap.
            drop(listener);
            let stream=accepted.ok_or("finite accept budget exhausted")?;
            let cancellation=Cancellation::new();
            let listener_session=ListenerSessionOwner::new();
            let mut pending=PendingSocketLogin::new(stream,login,deadline,cancellation,&listener_session).map_err(show)?;
            if !pending.is_loopback().map_err(show)?{return Err("pending association not loopback".to_owned());}
            let mut parsed=false;
            for _ in 0..4096 {
                if pending.poll_hello().map_err(show)?==HelloStep::Parsed{parsed=true;break;}
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            if !parsed{return Err("finite introduction budget exhausted".to_owned());}
            let mut owner=pending.into_auth().map_err(show)?;
            let mut ready=false;
            for _ in 0..4096 {
                if owner.poll_io().map_err(show)?.cipher_ready{ready=true;break;}
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            if !ready{return Err("finite KEY budget exhausted".to_owned());}
            let mut connection=run_closed(&mut owner,configuration,bootstrap).await.map_err(show)?;
            let mut health_scheduled=false;
            for _ in 0..4096 {
                match connection.poll() {
                    Ok(_)=>{},
                    // Output-first polling reaches EOF only after retained output
                    // drains. This proves OS acceptance, never peer receipt.
                    Err(DiagnosticError::Eof) if health_scheduled=>{
                        assert!(connection.is_closed());
                        println!("M78 core fixture: model movement and scheduled output drained; peer EOF observed");
                        return Ok(());
                    }
                    Err(error)=>return Err(show(error)),
                }
                let host=connection.bootstrap().gameplay().host();
                if !health_scheduled && connection.bootstrap().ready_for_actions()
                    && host.position()==[8.5,1.0,8.0] && host.accepted_actions()>=2 {
                    health_scheduled=connection.tick().map_err(show)?;
                    if !health_scheduled{return Err("loaded health tick did not schedule output".to_owned());}
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            Err("finite configuration/model/EOF budget exhausted".to_owned())
        })
    }
    #[test]
    #[ignore = "requires independently qualified native/closed TLS/client worker"]
    fn actual_bounded_loopback_pipeline() -> Result<(), String> {
        // Includes potentially blocking filesystem preparation and native startup;
        // only an already running external watchdog can preempt those calls.
        let started = Instant::now();
        let deadline = started + Duration::from_secs(10);
        let whole_deadline = started + Duration::from_secs(30);
        if std::env::var("IRONLEAF_M80_BOUNDED_FIXTURE").as_deref() != Ok("qualified-receiver") {
            return Err("explicit qualified-receiver fixture intent missing".to_owned());
        }
        closed_tls_preparation(deadline)?;
        let configuration = exchange()?;
        let bootstrap = fixture()?;
        // Same-owner core exchange reports the fully staged offer/data/Finish plan.
        // This reservation covers Finished<=4096 and sixteen model output segments;
        // it grants no native quota reset or inbound segmentation guarantee.
        let (output_bytes, output_calls) =
            fixture_cipher_budget(bootstrap.staged_bytes(), configuration.output_plan())
                .map_err(show)?;
        println!(
            "M80 bounded fixture output reservation: {output_bytes} bytes, {output_calls} updates"
        );
        // Deadline starts before the first native constructor. No TLS/HTTP client
        // initialization occurs before native controlled-worker initialization.
        if Instant::now() >= deadline {
            return Err("fixture construction expired".to_owned());
        }
        // Predeclare exact maximum native update counts before native initialization.
        // Finished/configuration/bootstrap controls remain Bootstrap credit; only
        // post-ready complete action envelopes spend Play credit. Segmentation
        // spends actual native updates and may exhaust these finite reservations.
        let bootstrap_calls = output_calls.checked_sub(16).ok_or("invalid fixture plan")?;
        let bootstrap_out = vec![4096usize; bootstrap_calls];
        let plan = ironleaf_cipher_cutover_candidate::SessionPlan::new(
            deadline,
            whole_deadline,
            [
                ironleaf_cipher_cutover_candidate::StageSegments {
                    incoming: &[4096; 2],
                    outgoing: &[],
                },
                ironleaf_cipher_cutover_candidate::StageSegments {
                    incoming: &[4096; 32],
                    outgoing: &bootstrap_out,
                },
                ironleaf_cipher_cutover_candidate::StageSegments {
                    incoming: &[4096; 16],
                    outgoing: &[4096; 16],
                },
                ironleaf_cipher_cutover_candidate::StageSegments {
                    incoming: &[],
                    outgoing: &[512],
                },
            ],
            ironleaf_cipher_cutover_candidate::CompressionPolicy::NoCompression,
        )
        .map_err(show)?;
        let login = NativeLogin::new(KeyMode::LegacyLogin1024).map_err(show)?;
        if Instant::now() >= deadline {
            return Err("native construction expired".to_owned());
        }
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 25477)).map_err(show)?;
        listener.set_nonblocking(true).map_err(show)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(show)?;
        runtime.block_on(async move {
            let mut accepted=None;
            for _ in 0..4096 {
                if Instant::now()>=deadline{return Err("accept expired".to_owned());}
                match listener.accept() {
                    Ok((stream,peer))=>{
                        if !peer.ip().is_loopback(){return Err("nonloopback fixture peer".to_owned());}
                        accepted=Some(stream);break;
                    }
                    Err(error) if matches!(error.kind(),io::ErrorKind::WouldBlock|io::ErrorKind::Interrupted)=>{},
                    Err(error)=>return Err(show(error)),
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            // One accepted socket only; there is no accept loop or socket swap.
            drop(listener);
            let stream=accepted.ok_or("finite accept budget exhausted")?;
            let cancellation=Cancellation::new();
            let listener_session=ListenerSessionOwner::new();
            let mut pending=PendingSocketLogin::new_with_plan(stream,login,plan,cancellation,&listener_session).map_err(show)?;
            if !pending.is_loopback().map_err(show)?{return Err("pending association not loopback".to_owned());}
            let mut parsed=false;
            for _ in 0..4096 {
                if pending.poll_hello().map_err(show)?==HelloStep::Parsed{parsed=true;break;}
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            if !parsed{return Err("finite introduction budget exhausted".to_owned());}
            let mut owner=pending.into_auth().map_err(show)?;
            let mut ready=false;
            for _ in 0..4096 {
                if owner.poll_io().map_err(show)?.cipher_ready{ready=true;break;}
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            if !ready{return Err("finite KEY budget exhausted".to_owned());}
            let mut connection=run_bounded(&mut owner,configuration,bootstrap).await.map_err(show)?;
            let mut health_scheduled=false;
            for _ in 0..4096 {
                match connection.poll() {
                    Ok(_)=>{},
                    // Output-first polling reaches EOF only after retained output
                    // drains. This proves OS acceptance, never peer receipt.
                    Err(DiagnosticError::Eof) if health_scheduled=>{
                        assert!(connection.is_closed());
                        println!("M80 bounded fixture: model movement and scheduled output drained; peer EOF observed");
                        return Ok(());
                    }
                    Err(error)=>return Err(show(error)),
                }
                let host=connection.bootstrap().gameplay().host();
                if !health_scheduled && connection.bootstrap().ready_for_actions()
                    && host.position()==[8.5,1.0,8.0] && host.accepted_actions()>=2 {
                    health_scheduled=connection.tick().map_err(show)?;
                    if !health_scheduled{return Err("loaded health tick did not schedule output".to_owned());}
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            Err("finite configuration/model/EOF budget exhausted".to_owned())
        })
    }
}
