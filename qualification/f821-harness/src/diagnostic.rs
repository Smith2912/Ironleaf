//! Original scripted diagnostics: no socket, authentication or native execution.
use ironleaf_host::{
    candidate_bootstrap::*,
    diagnostic_connection::*,
    gameplay_slice::*,
    slice::{NetworkRefusal, SliceHost},
};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    configuration::ConfigurationLimits,
    configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
    driver::{CandidateTransport, ReadResult, TransportFault, WriteResult},
    gameplay::GameplayLimits,
    gameplay_inventory::InventoryLimits,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::NbtLimits;
use ironleaf_sim::inventory::ItemId;
use ironleaf_wire::frame::FrameLimits;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
use std::{
    cell::RefCell,
    rc::Rc,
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
            maximum_body_bytes: 1024,
            maximum_length_prefix_bytes: 3,
        },
        simple: ConfigurationLimits {
            maximum_payload_bytes: 1024,
            maximum_rest_bytes: 1024,
            maximum_cookie_bytes: 512,
            maximum_list_entries: 64,
        },
        nested: NestedLimits {
            maximum_payload_bytes: 1024,
            maximum_entries: 64,
            maximum_text_bytes: 512,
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
        maximum_plan_frames: 32,
        maximum_queued_bytes: 1024,
        maximum_inbound_frames: 64,
        maximum_validation_work: 1_048_576,
    }
}

fn exchange() -> Result<ConfigurationExchange, String> {
    let packet = configuration_nested::decode_clientbound(
        7,
        &[1, b'r', 1, 1, b'a', 1, 10, 0],
        exchange_limits().nested,
    )
    .map_err(show)?;
    ConfigurationExchange::new(
        &[CandidateConfigurationPayload::Nested(packet)],
        exchange_limits(),
    )
    .map_err(show)
}
#[derive(Default)]
struct KernelTrace {
    reads: usize,
    writes: usize,
    bytes: usize,
    partial: usize,
    pending: usize,
    last_write_pending: bool,
    drops: usize,
}
struct TcpTransport {
    stream: std::net::TcpStream,
    trace: Rc<RefCell<KernelTrace>>,
}
impl Drop for TcpTransport {
    fn drop(&mut self) {
        self.trace.borrow_mut().drops += 1;
    }
}
impl CandidateTransport for TcpTransport {
    fn read(&mut self, d: &mut [u8]) -> Result<ReadResult, TransportFault> {
        use std::io::Read;
        self.trace.borrow_mut().reads += 1;
        match self.stream.read(d) {
            Ok(0) => Ok(ReadResult::Eof),
            Ok(n) => Ok(ReadResult::Bytes(n)),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) =>
            {
                Ok(ReadResult::Pending)
            }
            Err(_) => Err(TransportFault),
        }
    }
    fn write(&mut self, s: &[u8]) -> Result<WriteResult, TransportFault> {
        use std::io::Write;
        let mut t = self.trace.borrow_mut();
        t.writes += 1;
        t.last_write_pending = false;
        match self.stream.write(s) {
            Ok(n) => {
                t.bytes += n;
                if n > 0 && n < s.len() {
                    t.partial += 1
                }
                Ok(WriteResult::Bytes(n))
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) =>
            {
                t.pending += 1;
                t.last_write_pending = true;
                Ok(WriteResult::Pending)
            }
            Err(_) => Err(TransportFault),
        }
    }
}
pub async fn run(case: &str, deadline: Instant) -> Result<(), String> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 25477)).map_err(show)?;
    listener.set_nonblocking(true).map_err(show)?;
    let controls = std::net::TcpListener::bind(("127.0.0.1", 25479)).map_err(show)?;
    controls.set_nonblocking(true).map_err(show)?;
    super::marker("listeners-ready")?;
    let mut ctl = super::accept(&controls, deadline).await?;
    drop(controls);
    ctl.set_nonblocking(true).map_err(show)?;
    let stream = super::accept(&listener, deadline).await?;
    drop(listener);
    stream.set_nonblocking(true).map_err(show)?;
    socket2::SockRef::from(&stream)
        .set_send_buffer_size(1024)
        .map_err(show)?;
    let trace = Rc::new(RefCell::new(KernelTrace::default()));
    let transport = TcpTransport {
        stream,
        trace: trace.clone(),
    };
    let mut connection =
        DiagnosticConnection::new_diagnostic(transport, exchange()?, fixture()?, deadline)
            .map_err(show)?;
    if connection.network_input(&[1, 3]) != Err(NetworkRefusal::AuthenticationUnavailable) {
        return Err("diagnostic minted authority".into());
    }
    let mut health = false;
    let mut notified = false;
    let mut done = false;
    for _ in 0..4096 {
        match connection.poll() {
            Ok(_) => {}
            Err(DiagnosticError::EarlyInput) if case == "diag-early-ack" => {
                if connection.bootstrap().queued_bootstrap() != 16 || !connection.is_closed() {
                    return Err("early ACK custody".into());
                }
                super::status(&mut ctl, "early-input")?;
                done = true;
                break;
            }
            Err(DiagnosticError::Eof) if case == "diag-full" && health => {
                done = true;
                break;
            }
            Err(DiagnosticError::Transport) if case == "diag-pending-rst" && notified => {
                done = true;
                break;
            }
            Err(e) => return Err(show(e)),
        }
        if case == "diag-pending-rst" && trace.borrow().last_write_pending && !notified {
            super::status(&mut ctl, "actual-pending-output")?;
            notified = true;
        }
        let host = connection.bootstrap().gameplay().host();
        if case == "diag-full"
            && !health
            && connection.bootstrap().ready_for_actions()
            && host.position() == [8.5, 1.0, 8.0]
            && host.accepted_actions() >= 2
        {
            health = connection.tick().map_err(show)?;
            if !health {
                return Err("health not scheduled".into());
            }
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    if !done {
        return Err("diagnostic loop cap or unavailable kernel pending-output prerequisite".into());
    }
    connection.close();
    drop(connection);
    let t = trace.borrow();
    if t.drops != 1 {
        return Err("transport drop".into());
    }
    super::marker(&format!(
        "diagnostic kernel reads={} writes={} bytes={} actual_partial={} pending={} health={health}; no deterministic mock counts",
        t.reads, t.writes, t.bytes, t.partial, t.pending
    ))?;
    super::status(&mut ctl, "passed")?;
    Ok(())
}
