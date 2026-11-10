//! Private one-peer shared frontend. No method constructs an authenticated owner.
use crate::{
    launch::LaunchPermit,
    session_loop::{OwnedAdmissionProgress, SharedAdmissionSlot},
    session_pipeline::{
        ControlledSocketInput,
        shared_config_terminal::{SharedConfigPoll, SharedTerminalError, SharedTerminalProgress},
    },
    shared_alpha_worker::{SharedAlphaGroup, SharedGroupSlot, SharedGroupSlotFailure},
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_host::{
    diagnostic_connection::{ConfigurationOnlyProgress, DiagnosticProgress},
    uuid_allowlist::UuidAllowlist,
};
use ironleaf_integration::{
    section_projection::ProjectionCredits, shared_alpha_owner::SharedResidentDeclaration,
    shared_initial_plan::InitialPlanLimits, survival_projection::FiniteSurvivalBindings,
};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Vacant,
    Admission,
    Capture,
    Capturing,
    Ack,
    Acknowledging,
    Configuration,
    Loading,
    Play,
    Closed,
    Retired,
    Checkpointed,
    Faulted,
}

/// A future qualified producer must bind these fields to the declared
/// projection and the same independently checked configuration context.
/// The candidate has no values that can construct this owner today.
pub(crate) struct QualifiedSharedContext {
    selection: ProjectionIdentity,
    expected: std::cell::RefCell<Option<QualifiedSharedPlan>>,
    profile: ironleaf_java::core_profile::CandidateCoreProfile,
    _entity_registry: QualifiedItemEntityRegistry,
    _component_registry: QualifiedDamageComponent,
    _static_tag_registry: QualifiedStaticTagRegistry,
    bindings: FiniteSurvivalBindings,
    menu_wire: ironleaf_integration::peer_inventory::MenuWireDeclaration,
    limits: InitialPlanLimits,
    credits: ProjectionCredits,
}
// These are held requirements, not evidence fabricated from source constants.
// In particular, entity qualification requires independent initialized-runtime
// forward and reverse registry observations for minecraft:item. Damage and
// the netherrack/magma static-tag members remain separately unqualified.
enum QualifiedItemEntityRegistry {}
enum QualifiedDamageComponent {}
enum QualifiedStaticTagRegistry {}
impl QualifiedSharedContext {
    pub(crate) fn is_controlled_selection(&self) -> bool {
        self.selection == ProjectionIdentity::ControlledPlaytestV1
    }
    fn preflight(
        &self,
        configuration: &ironleaf_java::configuration_exchange::ConfigurationExchange,
    ) -> bool {
        self.expected
            .try_borrow()
            .ok()
            .and_then(|expected| {
                expected
                    .as_ref()
                    .map(|plan| plan.plan.preflight(configuration).is_ok())
            })
            .unwrap_or(false)
    }
    pub(crate) fn take_expected(&self) -> Option<QualifiedSharedPlan> {
        self.expected.try_borrow_mut().ok()?.take()
    }
    pub(crate) fn bindings(&self) -> &FiniteSurvivalBindings {
        &self.bindings
    }
    pub(crate) fn limits(&self) -> InitialPlanLimits {
        self.limits
    }
    pub(crate) fn credits(&self) -> ProjectionCredits {
        self.credits
    }
}
impl ironleaf_integration::shared_initial_plan::InitialPlanContext for QualifiedSharedContext {
    fn candidate_profile(&self) -> &ironleaf_java::core_profile::CandidateCoreProfile {
        &self.profile
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectionIdentity {
    ControlledPlaytestV1,
}
pub(crate) struct QualifiedSharedPlan {
    plan: ironleaf_host::diagnostic_connection::GuardedConfigurationPlan,
}
impl QualifiedSharedPlan {
    // This helper supplies comparison data only. The held context factory is
    // still responsible for qualifying the independent producer and selection.
    fn from_independent_digest(digest: ironleaf_java::configuration_digest::DigestPlanV1) -> Self {
        Self {
            plan: ironleaf_host::diagnostic_connection::GuardedConfigurationPlan::from_digest(
                digest,
            ),
        }
    }
    pub(crate) fn into_plan(
        self,
    ) -> ironleaf_host::diagnostic_connection::GuardedConfigurationPlan {
        self.plan
    }
}
fn qualified_shared_context()
-> Result<QualifiedSharedContext, ironleaf_auth_admission_candidate::AdmissionError> {
    Err(ironleaf_auth_admission_candidate::AdmissionError::Refused)
}
struct QualifiedSharedStartup {
    bundle: ironleaf_storage::host::shared_alpha::shared_alpha_v2::ResumeBundleV2,
    policy: ironleaf_integration::fractional_survival::ControlledMiningPolicy,
    declaration: SharedResidentDeclaration,
    context: QualifiedSharedContext,
    configuration: ironleaf_java::configuration_exchange::ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    session_policy: ironleaf_session_policy::SessionPolicy,
}
/// Existing producer inputs kept together; this carrier grants no authority.
struct QualifiedSharedStartupInputs {
    storage: ironleaf_storage::host::shared_alpha::shared_alpha_v2::SharedV2Inputs,
    policy: ironleaf_integration::fractional_survival::ControlledMiningPolicy,
    declaration: SharedResidentDeclaration,
    context: QualifiedSharedContext,
    configuration: ironleaf_java::configuration_exchange::ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    session_policy: ironleaf_session_policy::SessionPolicy,
}
/// A failed acquiring producer retains the exact original storage failure.
/// `None` is reserved for a refusal before any store owner was acquired.
/// This is not a cleanup or checkpoint receipt.
#[must_use = "an acquired startup failure must remain in the caller's run frame"]
struct SharedStartupFailure {
    open: Option<Box<ironleaf_storage::host::shared_alpha::shared_alpha_v2::SharedV2ResumeFailure>>,
}
/// Genuine independently qualified inputs do not yet exist. No resource is
/// acquired on this refusal and no candidate-derived value fills this gate.
fn qualified_shared_startup_inputs(
    _config: &crate::config::Config,
) -> Result<QualifiedSharedStartupInputs, SharedStartupFailure> {
    Err(SharedStartupFailure { open: None })
}
fn shared_startup_epoch(
    shared: bool,
    mode: crate::config::WorldMode,
    configured_root: &std::path::Path,
    input_root: &std::path::Path,
    selected: ironleaf_session_policy::SessionPolicy,
    produced: ironleaf_session_policy::SessionPolicy,
) -> Option<u64> {
    if !shared || configured_root != input_root || selected != produced {
        return None;
    }
    match mode {
        crate::config::WorldMode::Resume { epoch } if epoch != 0 && epoch != u64::MAX => {
            Some(epoch)
        }
        _ => None,
    }
}
/// Called after the caller's original permit and clock. Any failed V2 open
/// remains the original boxed failure, including its possible store owner.
fn qualified_shared_startup(
    config: &crate::config::Config,
) -> Result<QualifiedSharedStartup, SharedStartupFailure> {
    let input = qualified_shared_startup_inputs(config)?;
    let epoch = shared_startup_epoch(
        config.shared_frontend(),
        config.world_mode(),
        config.fresh_world(),
        &input.storage.shared.root,
        config.shared_session_policy(),
        input.session_policy,
    )
    .ok_or(SharedStartupFailure { open: None })?;
    let QualifiedSharedStartupInputs {
        storage,
        policy,
        declaration,
        context,
        configuration,
        plan,
        session_policy,
    } = input;
    let bundle =
        ironleaf_storage::host::shared_alpha::shared_alpha_v2::open_resume_v2(storage, epoch)
            .map_err(|open| SharedStartupFailure { open: Some(open) })?;
    Ok(QualifiedSharedStartup {
        bundle,
        policy,
        declaration,
        context,
        configuration,
        plan,
        session_policy,
    })
}
/// Caller-owned stable context reservation, allocated before any shared owner.
/// The measured allocation is charged against the existing pre-Hello budget.
struct StableContextSlot<T> {
    values: Vec<Option<T>>,
    reserved_bytes: usize,
}
impl<T> StableContextSlot<T> {
    fn try_reserve(limit: usize) -> Result<Self, ()> {
        if std::mem::size_of::<Option<T>>() > limit {
            return Err(());
        }
        let mut values = Vec::new();
        values.try_reserve_exact(1).map_err(|_| ())?;
        let reserved_bytes = values
            .capacity()
            .checked_mul(std::mem::size_of::<Option<T>>())
            .ok_or(())?;
        if reserved_bytes > limit {
            return Err(());
        }
        values.push(None);
        Ok(Self {
            values,
            reserved_bytes,
        })
    }
    fn install<'a>(&'a mut self, source: &mut Option<T>) -> Option<&'a T> {
        let slot = self.values.first_mut()?;
        if slot.is_some() || source.is_none() {
            return None;
        }
        *slot = source.take();
        slot.as_ref()
    }
}
pub(crate) struct SharedContextSlot(
    StableContextSlot<QualifiedSharedContext>,
    crate::session_loop::ControlledPlanBinding,
);
impl SharedContextSlot {
    pub(crate) fn try_reserve() -> Result<Self, ()> {
        Ok(Self(
            StableContextSlot::try_reserve(512 * 1024)?,
            crate::session_loop::ControlledPlanBinding::new(),
        ))
    }
    pub(crate) fn reserved_bytes(&self) -> usize {
        self.0.reserved_bytes
    }
}
/// Selection remains behind the existing launch permit and held producer.
pub(crate) fn serve_selected(
    _config: crate::config::Config,
    _permit: &LaunchPermit,
) -> Result<(), crate::launch::LaunchError> {
    let _context = qualified_shared_context()
        .map_err(|_| crate::launch::LaunchError::QualificationIncomplete)?;
    // Native input assembly and the independently qualified bundle producer
    // must be connected before this branch may acquire resources.
    Err(crate::launch::LaunchError::QualificationIncomplete)
}
/// Caller-owned custody for every acquired stage. This frame is declared after
/// admission and dropped before it only on checked success.
#[must_use = "unresolved shared run retains native and model custody"]
pub(crate) struct SharedRunFrame<'session, 'permit> {
    startup: Option<QualifiedSharedStartup>,
    startup_open_failure:
        Option<Box<ironleaf_storage::host::shared_alpha::shared_alpha_v2::SharedV2ResumeFailure>>,
    pending: Option<SharedPending>,
    resume_failure: Option<ironleaf_integration::shared_alpha_owner::SharedV2LoadingStartFailure>,
    frontend: Option<SharedFrontend<'session, 'permit>>,
    login: Option<ironleaf_native_offline_candidate::NativeLogin>,
    runtime: Option<tokio::runtime::Runtime>,
    listener: Option<std::net::TcpListener>,
    stream: Option<std::net::TcpStream>,
    input: Option<SharedPeerInput>,
}
struct SharedPending {
    declaration: SharedResidentDeclaration,
    context: Option<QualifiedSharedContext>,
    configuration: ironleaf_java::configuration_exchange::ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    session_policy: ironleaf_session_policy::SessionPolicy,
}
impl SharedRunFrame<'_, '_> {
    pub(crate) fn new() -> Self {
        Self {
            startup: None,
            startup_open_failure: None,
            pending: None,
            resume_failure: None,
            frontend: None,
            login: None,
            runtime: None,
            listener: None,
            stream: None,
            input: None,
        }
    }
    pub(crate) fn has_custody(&self) -> bool {
        self.startup.is_some()
            || self.startup_open_failure.is_some()
            || self.pending.is_some()
            || self.resume_failure.is_some()
            || self.frontend.is_some()
            || self.login.is_some()
            || self.runtime.is_some()
            || self.listener.is_some()
            || self.stream.is_some()
            || self.input.is_some()
    }
    /// Borrow the actual checkpoint result without releasing any retained owner.
    /// Absence does not establish whether a checkpoint exists outside this frame.
    pub(crate) fn retained_checkpoint_generation(&self) -> Option<u64> {
        self.frontend
            .as_ref()
            .and_then(SharedFrontend::retained_receipt)
            .map(ironleaf_storage::host::shared_alpha::SharedReceipt::generation)
    }
}
/// All fallible steps after a successful factory place their owners in `frame`.
/// A returned fault is merely a classification; the caller must retain the
/// frame, admission and permit or enter its nonreturning fatal boundary.
pub(crate) fn serve_shared_retained<'session, 'permit>(
    config: crate::config::Config,
    permit: &'permit LaunchPermit,
    admission: &'session mut SharedAdmissionSlot,
    context_slot: &'session mut SharedContextSlot,
    frame: &mut SharedRunFrame<'session, 'permit>,
) -> Result<ironleaf_storage::host::shared_alpha::SharedReceipt, FrontendFault> {
    use ironleaf_native_offline_candidate::{KeyMode, NativeLogin};
    if !config.shared_frontend() || config.membership().is_empty() || frame.has_custody() {
        return Err(FrontendFault::Setup);
    }
    let selected_policy = config.shared_session_policy();
    let started = Instant::now();
    let (auth_deadline, whole_deadline) = original_shared_deadlines(started, config.policy())?;
    // Move the original open failure into retained custody before classifying it.
    // In particular, open_resume_v2 can fail with an owned missing-record store;
    // mapping that failure directly to AdmissionError would drop its owner.
    match qualified_shared_startup(&config) {
        Ok(startup) => frame.startup = Some(startup),
        Err(failure) => {
            frame.startup_open_failure = failure.open;
            return Err(FrontendFault::Setup);
        }
    }
    // The selected policy and both original deadlines precede acquisition.
    // Refusal retains the actual startup if the producer disagrees.
    if frame
        .startup
        .as_ref()
        .is_none_or(|startup| !selected_policy_matches(selected_policy, startup.session_policy))
    {
        return Err(FrontendFault::Setup);
    }
    let Some(startup) = frame.startup.take() else {
        return Err(FrontendFault::State);
    };
    let QualifiedSharedStartup {
        bundle,
        policy,
        declaration,
        context,
        configuration,
        plan,
        session_policy,
    } = startup;
    frame.pending = Some(SharedPending {
        declaration,
        context: Some(context),
        configuration,
        plan,
        session_policy,
    });
    let context_bytes = context_slot.reserved_bytes();
    let binding = context_slot.1.clone();
    let Some(pending) = frame.pending.as_mut() else {
        fatal_unresolved(&bundle);
    };
    let context = match context_slot.0.install(&mut pending.context) {
        Some(context) => context,
        None => fatal_unresolved(&bundle),
    };
    let group = match SharedAlphaGroup::resume(bundle, policy) {
        Ok(group) => group,
        Err(failure) => {
            frame.resume_failure = Some(failure);
            return Err(FrontendFault::Setup);
        }
    };
    // No fallible work occurs between acquiring the group and placing it in the frame.
    frame.frontend = Some(SharedFrontend::new(
        group,
        permit,
        Cancellation::new(),
        auth_deadline,
        whole_deadline,
        session_policy,
        context,
        context_bytes,
        binding,
    ));
    let policy = frame
        .pending
        .as_ref()
        .ok_or(FrontendFault::State)?
        .session_policy;
    frame.login = Some(
        NativeLogin::new_with_policy(KeyMode::LegacyLogin1024, policy)
            .map_err(|_| FrontendFault::Setup)?,
    );
    frame.runtime = Some(
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| FrontendFault::Setup)?,
    );
    frame.listener =
        Some(std::net::TcpListener::bind(config.bind()).map_err(|_| FrontendFault::Setup)?);
    frame
        .listener
        .as_ref()
        .ok_or(FrontendFault::State)?
        .set_nonblocking(true)
        .map_err(|_| FrontendFault::Setup)?;
    let runtime = frame.runtime.as_ref().ok_or(FrontendFault::State)?;
    let listener = frame.listener.as_ref().ok_or(FrontendFault::State)?;
    runtime.block_on(accept_retained(listener, &mut frame.stream, auth_deadline))?;
    // No fallible operation occurs while moving these concrete inputs to input.
    if frame.stream.is_none() || frame.login.is_none() || frame.pending.is_none() {
        return Err(FrontendFault::State);
    }
    let membership = config.membership().clone();
    let (Some(stream), Some(login), Some(pending)) = (
        frame.stream.take(),
        frame.login.take(),
        frame.pending.take(),
    ) else {
        fatal_unresolved(frame);
    };
    frame.input = Some(SharedPeerInput {
        declaration: pending.declaration,
        input: ControlledSocketInput {
            stream,
            login,
            configuration: pending.configuration,
            started,
            auth_deadline,
            whole_deadline,
            plan: pending.plan,
        },
        membership,
    });
    let frontend = frame.frontend.as_mut().ok_or(FrontendFault::State)?;
    let runtime = frame.runtime.as_ref().ok_or(FrontendFault::State)?;
    runtime.block_on(run_retained(frontend, admission, &mut frame.input))
}
fn original_shared_deadlines(
    started: Instant,
    finite: crate::config::FinitePolicy,
) -> Result<(Instant, Instant), FrontendFault> {
    let auth = started
        .checked_add(finite.auth_limit)
        .ok_or(FrontendFault::Setup)?;
    let whole = started
        .checked_add(finite.whole_limit)
        .ok_or(FrontendFault::Setup)?;
    if auth <= started || whole < auth {
        return Err(FrontendFault::Setup);
    }
    Ok((auth, whole))
}
fn selected_policy_matches(
    selected: ironleaf_session_policy::SessionPolicy,
    produced: ironleaf_session_policy::SessionPolicy,
) -> bool {
    selected == produced
}
async fn accept_retained(
    listener: &std::net::TcpListener,
    stream: &mut Option<std::net::TcpStream>,
    deadline: Instant,
) -> Result<(), FrontendFault> {
    if stream.is_some() {
        return Err(FrontendFault::State);
    }
    for _ in 0..crate::runtime::MAXIMUM_POLLS {
        if Instant::now() >= deadline {
            return Err(FrontendFault::Expired);
        }
        match listener.accept() {
            Ok((accepted, _)) => {
                *stream = Some(accepted);
                return if Instant::now() >= deadline {
                    Err(FrontendFault::Expired)
                } else {
                    Ok(())
                };
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => return Err(FrontendFault::Admission),
        }
        tokio::time::sleep(crate::runtime::PAUSE).await;
    }
    Err(FrontendFault::Admission)
}
/// Immediate abnormal process termination, without Rust owner drops or a
/// supervisor FINISH. This is unresolved, not native cleanup or a checkpoint.
#[cold]
#[inline(never)]
pub(crate) fn fatal_unresolved<T: ?Sized>(_custody: &T) -> ! {
    use std::io::Write;
    let _ = writeln!(
        std::io::stderr().lock(),
        "shared session fatal unresolved; native closure and supervisor completion are not established; inspect retained checkpoint observation separately"
    );
    std::process::exit(74)
}

/// The caller keeps the separately owned admission slot alive through this
/// frontend. The actual group, peer slot and any setup refusal stay here.
#[must_use = "shared frontend owns unresolved native and model custody"]
pub(crate) struct SharedFrontend<'session, 'permit> {
    group: SharedAlphaGroup,
    slot: Option<SharedGroupSlot<'session>>,
    setup_failure: Option<Box<SharedGroupSlotFailure>>,
    _permit: &'permit LaunchPermit,
    stop: Cancellation,
    auth_deadline: Instant,
    whole_deadline: Instant,
    session_policy: ironleaf_session_policy::SessionPolicy,
    phase: Phase,
    context: &'session QualifiedSharedContext,
    context_bytes: usize,
    binding: crate::session_loop::ControlledPlanBinding,
    retained_receipt: Option<ironleaf_storage::host::shared_alpha::SharedReceipt>,
    retained_error: Option<SharedTerminalError>,
}

pub(crate) struct SharedPeerInput {
    pub declaration: SharedResidentDeclaration,
    pub input: ControlledSocketInput,
    pub membership: UuidAllowlist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrontendFault {
    State,
    Cancelled,
    Expired,
    Setup,
    Admission,
    Configuration,
    Loading,
    Play,
    PollBudget,
    Close,
    Retire,
    Checkpoint,
}

impl<'session, 'permit> SharedFrontend<'session, 'permit> {
    fn new(
        group: SharedAlphaGroup,
        permit: &'permit LaunchPermit,
        stop: Cancellation,
        auth_deadline: Instant,
        whole_deadline: Instant,
        session_policy: ironleaf_session_policy::SessionPolicy,
        context: &'session QualifiedSharedContext,
        context_bytes: usize,
        binding: crate::session_loop::ControlledPlanBinding,
    ) -> Self {
        Self {
            group,
            slot: None,
            setup_failure: None,
            _permit: permit,
            stop,
            auth_deadline,
            whole_deadline,
            session_policy,
            phase: Phase::Vacant,
            context,
            context_bytes,
            binding,
            retained_receipt: None,
            retained_error: None,
        }
    }
    fn active(&self, deadline: Instant) -> Result<(), FrontendFault> {
        if self.stop.is_cancelled() {
            return Err(FrontendFault::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(FrontendFault::Expired);
        }
        Ok(())
    }
    /// On a precondition refusal the input stays in its caller-owned option.
    /// On group refusal the actual input and B handle stay in setup_failure.
    pub(crate) fn prepare(
        &mut self,
        input: &mut Option<SharedPeerInput>,
    ) -> Result<(), FrontendFault> {
        if self.phase != Phase::Vacant || self.slot.is_some() || self.setup_failure.is_some() {
            return Err(FrontendFault::State);
        }
        self.active(self.auth_deadline)?;
        let candidate = input.as_ref().ok_or(FrontendFault::State)?;
        if !self.context.is_controlled_selection()
            || !self.context.preflight(&candidate.input.configuration)
            || !candidate
                .declaration
                .matches_projection(&self.context.bindings, self.context.menu_wire)
        {
            return Err(FrontendFault::Configuration);
        }
        if candidate.input.auth_deadline != self.auth_deadline
            || candidate.input.whole_deadline != self.whole_deadline
        {
            return Err(FrontendFault::State);
        }
        let Some(candidate) = input.take() else {
            return Err(FrontendFault::State);
        };
        match self.group.prepare_slot(
            candidate.declaration,
            candidate.input,
            candidate.membership,
            &self.stop,
            self.context_bytes,
            self.binding.clone(),
        ) {
            Ok(mut slot) => {
                if !slot.install_context(self.context) {
                    self.slot = Some(slot);
                    self.phase = Phase::Faulted;
                    return Err(FrontendFault::Configuration);
                }
                self.slot = Some(slot);
                self.phase = Phase::Admission;
                Ok(())
            }
            Err(failure) => {
                self.setup_failure = Some(failure);
                self.phase = Phase::Faulted;
                Err(FrontendFault::Setup)
            }
        }
    }
    pub(crate) fn poll_admission(&mut self) -> Result<bool, FrontendFault> {
        if self.phase != Phase::Admission {
            return Err(FrontendFault::State);
        }
        self.active(self.auth_deadline)?;
        match self
            .slot
            .as_mut()
            .ok_or(FrontendFault::State)?
            .poll_admission()
        {
            OwnedAdmissionProgress::Pending => Ok(false),
            OwnedAdmissionProgress::HandshakeComplete => {
                self.phase = Phase::Capture;
                Ok(true)
            }
            OwnedAdmissionProgress::Refused => {
                self.phase = Phase::Faulted;
                Err(FrontendFault::Admission)
            }
        }
    }
    /// An abandoned future leaves the slot and admission owner in their real
    /// caller locations; Capturing cannot be retried as a fresh session.
    pub(crate) async fn capture(
        &mut self,
        admission: &'session mut SharedAdmissionSlot,
    ) -> Result<(), FrontendFault> {
        if self.phase != Phase::Capture {
            return Err(FrontendFault::State);
        }
        self.active(self.auth_deadline)?;
        let slot = self.slot.as_mut().ok_or(FrontendFault::State)?;
        if !slot.install_admission(admission) {
            return Err(FrontendFault::Admission);
        }
        self.phase = Phase::Capturing;
        match slot.capture_session(admission).await {
            Ok(()) => {
                self.phase = Phase::Ack;
                Ok(())
            }
            Err(_) => {
                self.phase = Phase::Faulted;
                Err(FrontendFault::Admission)
            }
        }
    }
    pub(crate) async fn acknowledge(&mut self) -> Result<(), FrontendFault> {
        if self.phase != Phase::Ack {
            return Err(FrontendFault::State);
        }
        self.active(self.auth_deadline)?;
        let slot = self.slot.as_mut().ok_or(FrontendFault::State)?;
        if slot.prepare_ack().is_err() {
            self.phase = Phase::Faulted;
            return Err(FrontendFault::Admission);
        }
        self.phase = Phase::Acknowledging;
        match slot.drive_ack(&self.group).await {
            SharedTerminalProgress::Prepared => {
                self.phase = Phase::Configuration;
                Ok(())
            }
            SharedTerminalProgress::Refused | SharedTerminalProgress::HostRefused => {
                self.phase = Phase::Faulted;
                Err(FrontendFault::Admission)
            }
        }
    }
    pub(crate) fn poll_configuration(&mut self) -> Result<bool, FrontendFault> {
        if self.phase != Phase::Configuration {
            return Err(FrontendFault::State);
        }
        self.active(self.whole_deadline)?;
        let slot = self.slot.as_mut().ok_or(FrontendFault::State)?;
        match slot.poll_configuration(&self.group) {
            SharedConfigPoll::Progress(ConfigurationOnlyProgress::Held) => {
                if let Err(error) = slot.start_shared_loading(&mut self.group, self.context) {
                    self.retained_error = Some(error);
                    self.phase = Phase::Faulted;
                    return Err(FrontendFault::Loading);
                }
                self.phase = Phase::Loading;
                Ok(true)
            }
            SharedConfigPoll::Progress(_) => Ok(false),
            SharedConfigPoll::Refused | SharedConfigPoll::Faulted => {
                self.phase = Phase::Faulted;
                Err(FrontendFault::Configuration)
            }
        }
    }
    pub(crate) fn poll_loading(&mut self) -> Result<bool, FrontendFault> {
        if self.phase != Phase::Loading {
            return Err(FrontendFault::State);
        }
        self.active(self.whole_deadline)?;
        match self
            .slot
            .as_mut()
            .ok_or(FrontendFault::State)?
            .poll_shared_loading(&mut self.group)
        {
            Ok(DiagnosticProgress::Quiesced) => {
                self.phase = Phase::Play;
                Ok(true)
            }
            Ok(_) => Ok(false),
            Err(error) => {
                self.retained_error = Some(error);
                self.phase = Phase::Faulted;
                Err(FrontendFault::Loading)
            }
        }
    }
    pub(crate) fn poll_play(&mut self) -> Result<(), FrontendFault> {
        if self.phase != Phase::Play {
            return Err(FrontendFault::State);
        }
        self.active(self.whole_deadline)?;
        let slot = self.slot.as_mut().ok_or(FrontendFault::State)?;
        self.group
            .poll_shared_play(&mut [slot], &self.context.bindings)
            .map_err(|error| {
                self.retained_error = Some(error);
                self.phase = Phase::Faulted;
                FrontendFault::Play
            })
    }
    /// Close is allowed after stop or expiry; it still requires the concrete
    /// terminal's checked native close, not a generic receipt.
    pub(crate) fn close(&mut self) -> Result<(), FrontendFault> {
        if !matches!(self.phase, Phase::Play | Phase::Loading | Phase::Faulted) {
            return Err(FrontendFault::State);
        }
        if let Err(error) = self
            .slot
            .as_mut()
            .ok_or(FrontendFault::State)?
            .close_shared()
        {
            if self.retained_error.is_none() {
                self.retained_error = Some(error);
            }
            return Err(FrontendFault::Close);
        }
        self.phase = Phase::Closed;
        Ok(())
    }
    pub(crate) fn retire(&mut self) -> Result<(), FrontendFault> {
        if self.phase != Phase::Closed {
            return Err(FrontendFault::State);
        }
        let slot = self.slot.as_mut().ok_or(FrontendFault::State)?;
        if let Err(error) = self.group.retire_closed_group(&mut [slot]) {
            if self.retained_error.is_none() {
                self.retained_error = Some(error);
            }
            return Err(FrontendFault::Retire);
        }
        self.phase = Phase::Retired;
        Ok(())
    }
    pub(crate) fn checkpoint(
        &mut self,
    ) -> Result<ironleaf_storage::host::shared_alpha::SharedReceipt, FrontendFault> {
        if self.phase != Phase::Retired {
            return Err(FrontendFault::State);
        }
        self.active(self.whole_deadline)?;
        let slot = self.slot.as_ref().ok_or(FrontendFault::State)?;
        let receipt = match self.group.checkpoint_closed_group(&[slot]) {
            Ok(receipt) => receipt,
            Err(error) => {
                if self.retained_error.is_none() {
                    self.retained_error = Some(error);
                }
                return Err(FrontendFault::Checkpoint);
            }
        };
        self.phase = Phase::Checkpointed;
        Ok(receipt)
    }
    pub(crate) fn terminal_error(&self) -> Option<&SharedTerminalError> {
        self.retained_error
            .as_ref()
            .or_else(|| self.slot.as_ref().and_then(SharedGroupSlot::terminal_error))
    }
    pub(crate) fn retained_receipt(
        &self,
    ) -> Option<&ironleaf_storage::host::shared_alpha::SharedReceipt> {
        self.retained_receipt.as_ref()
    }
    pub(crate) fn rollback_pair_refusal(&mut self) -> Result<(), FrontendFault> {
        let failure = self.setup_failure.as_mut().ok_or(FrontendFault::State)?;
        match self.group.rollback_pair_refusal(failure) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.retained_error = Some(SharedTerminalError::Association(error));
                Err(FrontendFault::Setup)
            }
        }
    }
}

/// The future only borrows its owner and the original admission slot. An
/// error or dropped future leaves those owners in the caller's custody.
pub(crate) async fn run_retained<'session>(
    frontend: &mut SharedFrontend<'session, '_>,
    admission: &'session mut SharedAdmissionSlot,
    input: &mut Option<SharedPeerInput>,
) -> Result<ironleaf_storage::host::shared_alpha::SharedReceipt, FrontendFault> {
    frontend.prepare(input)?;
    let mut admitted = false;
    for _ in 0..crate::runtime::MAXIMUM_POLLS {
        if frontend.poll_admission()? {
            admitted = true;
            break;
        }
        tokio::time::sleep(crate::runtime::PAUSE).await;
    }
    if !admitted {
        return Err(FrontendFault::Admission);
    }
    frontend.capture(admission).await?;
    frontend.acknowledge().await?;
    let mut loading = false;
    for _ in 0..crate::runtime::MAXIMUM_POLLS {
        if frontend.poll_configuration()? {
            loading = true;
            break;
        }
        tokio::time::sleep(crate::runtime::PAUSE).await;
    }
    if !loading {
        return Err(FrontendFault::Configuration);
    }
    let mut playing = false;
    for _ in 0..crate::runtime::MAXIMUM_POLLS {
        if frontend.poll_loading()? {
            playing = true;
            break;
        }
        tokio::time::sleep(crate::runtime::PAUSE).await;
    }
    if !playing {
        return Err(FrontendFault::Loading);
    }
    let cutoff = play_cutoff(
        Instant::now(),
        frontend.whole_deadline,
        frontend.session_policy,
    )?;
    let mut play_error = None;
    let mut control = PlayLoopControl::new(cutoff, frontend.session_policy.polls());
    loop {
        match control.next(Instant::now(), frontend.stop.is_cancelled())? {
            PlayStep::Stop => break,
            PlayStep::Poll => {}
        }
        if let Err(error) = frontend.poll_play() {
            play_error = Some(error);
            break;
        }
        tokio::time::sleep(crate::runtime::PAUSE).await;
    }
    frontend.close()?;
    frontend.retire()?;
    let receipt = frontend.checkpoint()?;
    match play_error {
        Some(error) => {
            frontend.retained_receipt = Some(receipt);
            Err(error)
        }
        None => Ok(receipt),
    }
}

fn play_cutoff(
    ready: Instant,
    whole_deadline: Instant,
    policy: ironleaf_session_policy::SessionPolicy,
) -> Result<Instant, FrontendFault> {
    let reserved = whole_deadline
        .checked_sub(std::time::Duration::from_secs(policy.terminal_seconds()))
        .ok_or(FrontendFault::Expired)?;
    if ready >= reserved {
        return Err(FrontendFault::Expired);
    }
    match policy.play_seconds() {
        Some(seconds) => ready
            .checked_add(std::time::Duration::from_secs(seconds))
            .filter(|play_end| *play_end <= reserved)
            .ok_or(FrontendFault::Expired),
        None => Ok(reserved),
    }
}
fn play_window_open(now: Instant, cutoff: Instant) -> bool {
    now < cutoff
}
#[derive(Debug, PartialEq, Eq)]
enum PlayStep {
    Poll,
    Stop,
}
struct PlayLoopControl {
    cutoff: Instant,
    remaining_polls: usize,
}
impl PlayLoopControl {
    fn new(cutoff: Instant, remaining_polls: usize) -> Self {
        Self {
            cutoff,
            remaining_polls,
        }
    }
    fn next(&mut self, now: Instant, cancelled: bool) -> Result<PlayStep, FrontendFault> {
        if cancelled || !play_window_open(now, self.cutoff) {
            return Ok(PlayStep::Stop);
        }
        self.remaining_polls = self
            .remaining_polls
            .checked_sub(1)
            .ok_or(FrontendFault::PollBudget)?;
        Ok(PlayStep::Poll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_epoch_selection_refuses_fresh_root_profile_and_epoch_mismatch() {
        use crate::config::WorldMode;
        use ironleaf_session_policy::SessionPolicy::{Alpha30, Diagnostic};
        let root = std::path::Path::new("/var/lib/ironleaf-playtest/selected");
        let other = std::path::Path::new("/var/lib/ironleaf-playtest/other");
        let mode = WorldMode::Resume { epoch: 2 };
        assert_eq!(
            shared_startup_epoch(true, mode, root, root, Alpha30, Alpha30),
            Some(2)
        );
        assert_eq!(
            shared_startup_epoch(false, mode, root, root, Alpha30, Alpha30),
            None
        );
        assert_eq!(
            shared_startup_epoch(true, WorldMode::Fresh, root, root, Alpha30, Alpha30),
            None
        );
        assert_eq!(
            shared_startup_epoch(true, mode, root, other, Alpha30, Alpha30),
            None
        );
        assert_eq!(
            shared_startup_epoch(true, mode, root, root, Alpha30, Diagnostic),
            None
        );
        for epoch in [0, u64::MAX] {
            assert_eq!(
                shared_startup_epoch(
                    true,
                    WorldMode::Resume { epoch },
                    root,
                    root,
                    Alpha30,
                    Alpha30
                ),
                None
            );
        }
    }
    #[test]
    fn stable_context_reservation_preserves_missing_and_occupied_inputs() -> Result<(), &'static str>
    {
        assert!(StableContextSlot::<u64>::try_reserve(0).is_err());
        let mut slot = StableContextSlot::<u64>::try_reserve(1024).map_err(|_| "reserve")?;
        let mut absent = None;
        assert!(slot.install(&mut absent).is_none());
        let mut first = Some(7);
        let first_address = slot.install(&mut first).ok_or("install")? as *const u64;
        assert!(first.is_none());
        let mut second = Some(9);
        assert!(slot.install(&mut second).is_none());
        assert_eq!(second, Some(9));
        assert_eq!(
            slot.values[0].as_ref().ok_or("missing")? as *const u64,
            first_address
        );
        Ok(())
    }
    #[test]
    fn original_deadlines_preserve_selected_window_and_reject_overflow() -> Result<(), FrontendFault>
    {
        use std::time::Duration;
        let now = Instant::now();
        let mut finite = crate::config::FinitePolicy::FIXED;
        finite.whole_limit = Duration::from_secs(1830);
        let (auth, whole) = original_shared_deadlines(now, finite)?;
        assert_eq!(auth.duration_since(now), Duration::from_secs(10));
        assert_eq!(whole.duration_since(now), Duration::from_secs(1830));
        finite.whole_limit = Duration::MAX;
        assert!(matches!(
            original_shared_deadlines(now, finite),
            Err(FrontendFault::Setup)
        ));
        use ironleaf_session_policy::SessionPolicy::{Alpha30, Diagnostic};
        assert!(selected_policy_matches(Alpha30, Alpha30));
        assert!(!selected_policy_matches(Alpha30, Diagnostic));
        Ok(())
    }
    const PRIMITIVE_LIMITS: ironleaf_storage::RecordLimits = ironleaf_storage::RecordLimits {
        maximum_bytes: 65536,
        maximum_entries: 1024,
    };
    struct DropProbe(std::path::PathBuf);
    impl Drop for DropProbe {
        fn drop(&mut self) {
            let _ = std::fs::write(self.0.join("probe-dropped"), b"drop");
            let _ = std::fs::write(self.0.join("probe-finish"), b"finish");
        }
    }
    /// Invoked only by the parent test below, not a standalone passing test.
    #[test]
    #[ignore = "child entry invoked by fatal_containment_primitive_retains_marker"]
    fn fatal_containment_child_entry() {
        let root = std::path::PathBuf::from(
            std::env::var_os("IRONLEAF_FATAL_TEST_ROOT").expect("parent root"),
        );
        let panic_case = std::env::var_os("IRONLEAF_FATAL_TEST_PANIC").is_some();
        // Use the production hook before acquiring the marker or DropProbe.
        let _policy = panic_case.then(crate::launch::install_shared_cli_panic_policy);
        let store =
            ironleaf_storage::host::HostStore::open(&root, PRIMITIVE_LIMITS).expect("test marker");
        let probe = DropProbe(root);
        if panic_case {
            fn panic_with_moved_probe(probe: DropProbe) -> ! {
                std::fs::write(probe.0.join("probe-lower-entered"), b"entered")
                    .expect("record moved-owner entry");
                std::hint::black_box(&probe);
                panic!("primitive injected lower-frame panic");
            }
            std::hint::black_box(&store);
            panic_with_moved_probe(probe);
        }
        fatal_unresolved(&(store, probe));
    }
    /// Primitive containment only: no native session or authentication claim.
    #[test]
    fn fatal_containment_primitive_retains_marker() -> Result<(), String> {
        run_primitive_child(false)
    }
    #[test]
    fn fatal_containment_panic_retains_marker() -> Result<(), String> {
        run_primitive_child(true)
    }
    fn run_primitive_child(inject_panic: bool) -> Result<(), String> {
        use std::{
            fs,
            process::{Command, Stdio},
            time::{Duration, Instant, SystemTime, UNIX_EPOCH},
        };
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("ironleaf-fatal-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).map_err(|e| e.to_string())?;
        let mut command = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
        command
            .args([
                "--exact",
                "shared_frontend::tests::fatal_containment_child_entry",
                "--ignored",
            ])
            .env("IRONLEAF_FATAL_TEST_ROOT", &root)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if inject_panic {
            command.env("IRONLEAF_FATAL_TEST_PANIC", "1");
        } else {
            command.env_remove("IRONLEAF_FATAL_TEST_PANIC");
        }
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err("owned child timed out".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        if status.code() != Some(74) {
            return Err(format!("unexpected child status {status}"));
        }
        if inject_panic && !root.join("probe-lower-entered").exists() {
            return Err("moved-owner lower frame was not entered".into());
        }
        if root.join("probe-dropped").exists() || root.join("probe-finish").exists() {
            return Err("test drop or simulated finish hook ran".into());
        }
        if !matches!(
            ironleaf_storage::host::HostStore::open(&root, PRIMITIVE_LIMITS),
            Err(ironleaf_storage::host::HostError::AlreadyLocked)
        ) {
            return Err("test marker did not refuse reopen".into());
        }
        // The marker is owned solely by this isolated test directory.
        fs::remove_dir_all(&root).map_err(|e| e.to_string())?;
        Ok(())
    }
    #[test]
    fn play_cutoff_reserves_terminal_time_and_obeys_ready_limit() -> Result<(), FrontendFault> {
        use ironleaf_session_policy::SessionPolicy;
        use std::time::Duration;
        let start = Instant::now();
        let whole = start + Duration::from_secs(1830);
        let early = start + Duration::from_secs(5);
        let late = start + Duration::from_secs(20);
        assert_eq!(
            play_cutoff(early, whole, SessionPolicy::Alpha30)?,
            start + Duration::from_secs(1805)
        );
        let reserved = whole - Duration::from_secs(SessionPolicy::Alpha30.terminal_seconds());
        assert!(matches!(
            play_cutoff(late, whole, SessionPolicy::Alpha30),
            Err(FrontendFault::Expired)
        ));
        let exactly_fits = reserved - Duration::from_secs(1800);
        assert_eq!(
            play_cutoff(exactly_fits, whole, SessionPolicy::Alpha30)?,
            reserved
        );
        assert!(matches!(
            play_cutoff(
                exactly_fits + Duration::from_nanos(1),
                whole,
                SessionPolicy::Alpha30
            ),
            Err(FrontendFault::Expired)
        ));
        assert!(play_window_open(
            reserved - Duration::from_nanos(1),
            reserved
        ));
        assert!(!play_window_open(reserved, reserved));
        assert!(reserved < whole);
        assert_eq!(
            play_cutoff(
                start,
                start + Duration::from_secs(30),
                SessionPolicy::Diagnostic
            )?,
            start + Duration::from_secs(27)
        );
        let diagnostic_whole = start + Duration::from_secs(30);
        let diagnostic_reserve = diagnostic_whole - Duration::from_secs(3);
        assert_eq!(
            play_cutoff(
                diagnostic_reserve - Duration::from_nanos(1),
                diagnostic_whole,
                SessionPolicy::Diagnostic
            )?,
            diagnostic_reserve
        );
        assert!(matches!(
            play_cutoff(
                diagnostic_reserve,
                diagnostic_whole,
                SessionPolicy::Diagnostic
            ),
            Err(FrontendFault::Expired)
        ));
        assert!(matches!(
            play_cutoff(
                diagnostic_reserve + Duration::from_nanos(1),
                diagnostic_whole,
                SessionPolicy::Diagnostic
            ),
            Err(FrontendFault::Expired)
        ));
        Ok(())
    }
    #[test]
    fn alpha_play_loop_uses_policy_budget_and_never_treats_exhaustion_as_success()
    -> Result<(), FrontendFault> {
        use ironleaf_session_policy::SessionPolicy;
        use std::time::Duration;
        let start = Instant::now();
        let cutoff = start + Duration::from_secs(1800);
        let mut control = PlayLoopControl::new(cutoff, SessionPolicy::Alpha30.polls());
        for i in 0..180_000_u64 {
            assert_eq!(
                control.next(start + Duration::from_millis(i * 10), false)?,
                PlayStep::Poll
            );
        }
        assert_eq!(control.next(cutoff, false)?, PlayStep::Stop);
        let mut exhausted = PlayLoopControl::new(cutoff, 1);
        assert_eq!(exhausted.next(start, false)?, PlayStep::Poll);
        assert!(matches!(
            exhausted.next(start, false),
            Err(FrontendFault::PollBudget)
        ));
        let mut cancelled = PlayLoopControl::new(cutoff, 0);
        assert_eq!(cancelled.next(start, true)?, PlayStep::Stop);
        Ok(())
    }
    #[test]
    fn qualified_shared_context_remains_refused() {
        assert!(matches!(
            qualified_shared_context(),
            Err(ironleaf_auth_admission_candidate::AdmissionError::Refused)
        ));
    }
    #[test]
    fn qualified_shared_startup_remains_refused_before_resources()
    -> Result<(), crate::config::ConfigError> {
        let config = crate::config::Config::check_default()?;
        assert!(matches!(
            qualified_shared_startup(&config),
            Err(SharedStartupFailure { open: None })
        ));
        Ok(())
    }
}
