//! Original read-only public layout probe. No model, account, socket, world,
//! store, transport session or gameplay controller is constructed or executed.
use ironleaf_host::{
    candidate_bootstrap::{BootstrapError, CandidateBootstrap},
    diagnostic_connection::{
        BoundedConnection, DiagnosticConnection, DiagnosticError, TerminalSessionFailure,
    },
    gameplay_slice::{GameplaySlice, GameplaySliceError, OutputPacket},
    session_custody::SessionCustody,
    survival_projection::FiniteSurvivalBindings,
};
use ironleaf_java::driver::{
    BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult,
};
use ironleaf_playtest_host::{
    session_custody::{CustodyStoreFailure, SavedSession, SessionStore},
    survival_session::ResidentAuthority,
};
use ironleaf_sim::inventory::{InventoryAction, Stack};

// Type witness only: main never constructs or calls this transport. Its hooks
// cannot confer admission, and deliberately refuse both policy transitions.
struct ProbeTransport;
impl CandidateTransport for ProbeTransport {
    fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
        Ok(ReadResult::Pending)
    }
    fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
        Ok(WriteResult::Pending)
    }
}
impl BoundedTransport for ProbeTransport {
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        Err(TransportFault)
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        Err(TransportFault)
    }
}
fn layout<T>() {
    println!(
        "layout type={} size={} align={}",
        std::any::type_name::<T>(),
        std::mem::size_of::<T>(),
        std::mem::align_of::<T>()
    );
}
fn main() {
    println!(
        "scope=public-type-layout-only os={} arch={} debug_assertions={} linux_fault_frame_measured=false",
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(debug_assertions)
    );
    layout::<Stack>();
    layout::<Option<Stack>>();
    layout::<InventoryAction>();
    layout::<OutputPacket>();
    layout::<FiniteSurvivalBindings>();
    layout::<GameplaySlice>();
    layout::<CandidateBootstrap>();
    layout::<DiagnosticConnection<ProbeTransport>>();
    layout::<BoundedConnection<ProbeTransport>>();
    layout::<TerminalSessionFailure<ProbeTransport>>();
    layout::<GameplaySlice<ResidentAuthority<'static>>>();
    layout::<CandidateBootstrap<ResidentAuthority<'static>>>();
    layout::<BoundedConnection<ProbeTransport, ResidentAuthority<'static>>>();
    layout::<SessionCustody>();
    layout::<SessionStore>();
    layout::<SavedSession>();
    layout::<CustodyStoreFailure>();
    layout::<Result<GameplaySlice, GameplaySliceError>>();
    layout::<Result<CandidateBootstrap, BootstrapError>>();
    layout::<Result<BoundedConnection<ProbeTransport>, DiagnosticError>>();
    layout::<Result<(SessionStore, Option<CandidateBootstrap>), CustodyStoreFailure>>();
    layout::<Result<SessionCustody, TerminalSessionFailure<ProbeTransport>>>();
}
