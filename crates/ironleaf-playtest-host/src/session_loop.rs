//! Shared original accepted-socket session loop. Front ends own launch policy;
//! no listener, authentication receipt factory, runtime or persistent store here.
use crate::{
    handshake_pump::{HandshakePump, Progress as HandshakeProgress},
    launch::LaunchError,
    session_pipeline,
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::{
    AdmissionError, HelloStep, ListenerSessionOwner, PendingSocketLogin,
};
use ironleaf_host::{
    candidate_bootstrap::{BootstrapError, CandidateBootstrap},
    diagnostic_connection::{DiagnosticError, DiagnosticProgress},
    session_authority::SessionAuthority,
    tick_scheduler::{SessionTickDriver, TickDecision},
    uuid_allowlist::UuidAllowlist,
};
use ironleaf_java::configuration_exchange::ConfigurationExchange;
use ironleaf_java::driver::BoundedTransport;
use ironleaf_native_offline_candidate::NativeLogin;
use std::{
    net::TcpStream,
    time::{Duration, Instant},
};
const MAXIMUM_POLLS: usize = 4096;
const PAUSE: Duration = Duration::from_millis(10);

/// Original pre-authentication clock and cancellation lineage. This is not
/// authentication evidence. Only this module can construct it at SessionInput.
#[must_use]
pub struct DeclaredAdmission {
    owner: ironleaf_auth_admission_candidate::ConnectionAdmissionOwner,
    declared: OriginalSessionContext,
    binding: Option<ControlledPlanBinding>,
}
/// Minted only when the original input is split before Hello. Not identity.
#[derive(Clone)]
pub(crate) struct ControlledPlanBinding(std::rc::Rc<()>);
impl ControlledPlanBinding {
    pub(crate) fn new() -> Self {
        Self(std::rc::Rc::new(()))
    }
    pub(crate) fn same(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
}
struct OriginalSessionContext {
    window: crate::session_window::SessionWindow,
    cancellation: Cancellation,
}
impl OriginalSessionContext {
    fn new(
        started: Instant,
        auth_deadline: Instant,
        whole_deadline: Instant,
        policy: ironleaf_session_policy::SessionPolicy,
        plan: &ironleaf_cipher_cutover_candidate::SessionPlan,
    ) -> Result<Self, LaunchError> {
        if plan.auth_deadline() != auth_deadline
            || plan.whole_deadline() != whole_deadline
            || plan.profile() != policy
        {
            return Err(LaunchError::Runtime(
                "original session plan/window mismatch",
            ));
        }
        let window = crate::session_window::SessionWindow::checked(
            started,
            auth_deadline,
            whole_deadline,
            policy,
            Instant::now(),
        )
        .map_err(|_| LaunchError::Runtime("original session window rejected"))?;
        Ok(Self {
            window,
            cancellation: Cancellation::new(),
        })
    }
    fn complete(
        self,
        owner: ironleaf_auth_admission_candidate::ConnectionAdmissionOwner,
    ) -> DeclaredAdmission {
        DeclaredAdmission {
            owner,
            declared: self,
            binding: None,
        }
    }
}

/// A release error retains the same complete connection and prior semantic
/// result by move. An allocation on this failure path cannot preserve that rule.
#[must_use]
#[allow(clippy::large_enum_variant)]
pub enum ControlledConnectionOutcome<'r, T: BoundedTransport, A: SessionAuthority> {
    AdmissionRefused(AdmissionError),
    Unstarted(session_pipeline::NativeCustodySlot<session_pipeline::UnstartedNativeCustody<A>>),
    BootstrapRefused(
        session_pipeline::NativeCustodySlot<session_pipeline::ControlledBootstrapCustody<A>>,
    ),
    PreAuthority(
        session_pipeline::NativeCustodySlot<session_pipeline::ControlledPreAuthorityCustody>,
    ),
    ArmBorrow(
        session_pipeline::NativeCustodySlot<session_pipeline::ControlledArmBorrowCustody<'r>>,
    ),
    ConfigurationRetained(crate::session_pipeline::ConfigOnlyResultSlot<'r, T>),
    /// Non-owning marker; the calling controlled entry retains the actual slot.
    ConfigurationCompleted,
    NativeBlocked {
        connection: ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
        taken: Option<session_pipeline::TakenNativeCustody>,
        result: Result<(), LaunchError>,
    },
    Released {
        result: Result<(), LaunchError>,
    },
    ReleaseBlocked {
        connection: ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
        error: Option<BootstrapError>,
        result: Result<(), LaunchError>,
    },
}

#[cfg(test)]
pub(crate) fn release_controlled_connection<'r, T: BoundedTransport, A: SessionAuthority>(
    connection: ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    result: Result<(), LaunchError>,
) -> ControlledConnectionOutcome<'r, T, A> {
    match connection.release_closed() {
        Ok(()) => ControlledConnectionOutcome::Released { result },
        Err((connection, error)) => ControlledConnectionOutcome::ReleaseBlocked {
            connection,
            error,
            result,
        },
    }
}

#[cfg(test)]
pub(crate) async fn drive_controlled_connection<'r, T, A, F>(
    connection: ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    window: crate::session_window::SessionWindow,
    shutdown_frame: &[u8],
    stop: Option<&Cancellation>,
    cancellation: &Cancellation,
    report_transport_failure: F,
) -> ControlledConnectionOutcome<'r, T, A>
where
    T: BoundedTransport,
    A: SessionAuthority,
    F: Fn(),
{
    let (connection, result) = drive_connection(
        connection,
        window.started(),
        window.whole_deadline(),
        stop,
        report_transport_failure,
    )
    .await;
    let (connection, result) = quiesce_connection(
        connection,
        window.whole_deadline(),
        shutdown_frame,
        result,
        stop,
        cancellation,
    )
    .await;
    release_controlled_connection(connection, result)
}

/// Unforgeable within sibling modules: only this module creates this checked
/// move after real membership, resident, factory, and original-window checks.
pub(crate) struct CheckedConfigAck<'a, 'r> {
    parts: CheckedConfigAckParts<'a, 'r>,
}
pub(crate) struct CheckedConfigAckParts<'a, 'r> {
    pub(crate) session: ironleaf_auth_admission_candidate::BoundedSessionOwner<'a>,
    pub(crate) configuration: ConfigurationExchange,
    pub(crate) plan: crate::assembly::ControlledConnectionPlan,
    pub(crate) reservations: session_pipeline::ConfigOnlyReservations<'a, 'r>,
    pub(crate) ack: Box<session_pipeline::AckTransfer>,
    pub(crate) arm: crate::controlled_resident_loop::ReleaseArm,
    pub(crate) resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    pub(crate) expected: ironleaf_host::diagnostic_connection::GuardedConfigurationPlan,
    pub(crate) identity: [u8; 16],
    pub(crate) auth_deadline: Instant,
    pub(crate) whole_deadline: Instant,
    pub(crate) policy: ironleaf_session_policy::SessionPolicy,
    pub(crate) credits_cells: usize,
    pub(crate) credits_comparisons: usize,
}
impl<'a, 'r> CheckedConfigAck<'a, 'r> {
    pub(crate) fn into_parts(self) -> CheckedConfigAckParts<'a, 'r> {
        self.parts
    }
}

fn captured_window_matches(
    expected_deadline: Instant,
    expected_policy: ironleaf_session_policy::SessionPolicy,
    actual_deadline: Instant,
    actual_policy: ironleaf_session_policy::SessionPolicy,
) -> bool {
    expected_deadline == actual_deadline && expected_policy == actual_policy
}

/// Only the capsule can construct this checked install request. It carries
/// structural custody references, not identity or authentication evidence.
pub(crate) struct CheckedAdmissionInstall<'s> {
    source: &'s mut CallerOwnedAdmission,
    arm: &'s crate::controlled_resident_loop::ReleaseArm,
    stop: Option<&'s Cancellation>,
}
impl<'s> CheckedAdmissionInstall<'s> {
    pub(crate) fn into_parts(
        self,
    ) -> (
        &'s mut CallerOwnedAdmission,
        &'s crate::controlled_resident_loop::ReleaseArm,
        Option<&'s Cancellation>,
    ) {
        (self.source, self.arm, self.stop)
    }
}

// A one-shot reservation token, not identity or authentication evidence.
struct ResidentReservationAvailable;

/// Caller-owned pre-authentication inputs and exact acquisition result.
/// It must live outside any future borrowing it; Drop is not settlement.
#[must_use = "pre-authentication resources remain in caller custody"]
pub(crate) struct ConfigOnlyPreAuthCapsule<'a, 'r> {
    binding: crate::session_loop::ControlledPlanBinding,
    resident_reservation: Option<ResidentReservationAvailable>,
    whole_deadline: Instant,
    auth_deadline: Instant,
    policy: ironleaf_session_policy::SessionPolicy,
    configuration: Option<ironleaf_java::configuration_exchange::ConfigurationExchange>,
    plan: Option<crate::assembly::ControlledConnectionPlan>,
    reservations: Option<crate::session_pipeline::ConfigOnlyReservations<'a, 'r>>,
    ack: Option<Box<crate::session_pipeline::AckTransfer>>,
    phase: Option<crate::session_pipeline::ConfigOnlyPhaseSlot<'a, 'r>>,
    arm: Option<crate::controlled_resident_loop::ReleaseArm>,
    receiver: Option<crate::controlled_resident_loop::ReleaseReceiver>,
    session: Option<ironleaf_auth_admission_candidate::BoundedSessionOwner<'a>>,
    capture_error: Option<ironleaf_auth_admission_candidate::AdmissionError>,
}
impl<'a, 'r> ConfigOnlyPreAuthCapsule<'a, 'r> {
    /// Reserve the real release pair and empty phase before any Hello I/O.
    pub(crate) fn new(
        configuration: ironleaf_java::configuration_exchange::ConfigurationExchange,
        plan: crate::assembly::ControlledConnectionPlan,
        auth_deadline: Instant,
        whole_deadline: Instant,
        policy: ironleaf_session_policy::SessionPolicy,
        binding: crate::session_loop::ControlledPlanBinding,
        phase: crate::session_pipeline::ConfigOnlyPhaseSlot<'a, 'r>,
        host: ironleaf_host::diagnostic_connection::VacantFencedCore<
            session_pipeline::BoundedEncryptedTransport<'a>,
        >,
    ) -> Self {
        let (receiver, arm) = crate::controlled_resident_loop::channel(whole_deadline);
        let (reservations, ack) = crate::session_pipeline::reserve_config_only_parts(host);
        Self {
            binding,
            resident_reservation: Some(ResidentReservationAvailable),
            whole_deadline,
            auth_deadline,
            policy,
            configuration: Some(configuration),
            plan: Some(plan),
            reservations: Some(reservations),
            ack: Some(ack),
            phase: Some(phase),
            arm: Some(arm),
            receiver: Some(receiver),
            session: None,
            capture_error: None,
        }
    }
    /// Bind the actual resident to this exact reserved arm before admission.
    pub(crate) fn reserve_resident(
        &mut self,
        resident: &mut crate::survival_session::ResidentSurvivalSession,
    ) -> Result<(), crate::survival_session::SessionError> {
        if self.resident_reservation.is_none() {
            return Err(crate::survival_session::SessionError::Policy);
        }
        let arm = self
            .arm
            .as_ref()
            .ok_or(crate::survival_session::SessionError::Policy)?;
        if !self
            .receiver
            .as_ref()
            .is_some_and(|receiver| receiver.matches_arm(arm))
            || !arm.is_reserved()
        {
            return Err(crate::survival_session::SessionError::Policy);
        }
        // Failed reservation leaves the token and actual resident unchanged.
        resident.reserve_release_arm(arm)?;
        self.resident_reservation = None;
        Ok(())
    }
    /// Install the actual completed admission only after this capsule has
    /// successfully reserved a resident. No raw arm escapes the capsule.
    pub(crate) fn install_admission(
        &self,
        slot: &mut session_pipeline::AdmissionSlot,
        source: &mut CallerOwnedAdmission,
        stop: Option<&Cancellation>,
    ) -> bool {
        if self.resident_reservation.is_some()
            || !source
                .binding
                .as_ref()
                .is_some_and(|binding| self.binding.same(binding))
        {
            return false;
        }
        let Some(arm) = self.arm.as_ref() else {
            return false;
        };
        if !arm.is_reserved()
            || !self
                .receiver
                .as_ref()
                .is_some_and(|receiver| receiver.matches_arm(arm))
        {
            return false;
        }
        slot.install_completed(CheckedAdmissionInstall { source, arm, stop })
    }
    pub(crate) fn matches_binding(
        &self,
        binding: &crate::session_loop::ControlledPlanBinding,
    ) -> bool {
        self.binding.same(binding)
    }
    pub(crate) fn whole_deadline(&self) -> Instant {
        self.whole_deadline
    }
    pub(crate) fn auth_deadline(&self) -> Instant {
        self.auth_deadline
    }
    pub(crate) fn matches_reserved_owner(
        &self,
        binding: &std::sync::Arc<crate::controlled_resident_loop::DeliveryState>,
        resident: &crate::survival_session::ResidentSurvivalSession,
    ) -> bool {
        match (self.arm.as_ref(), self.receiver.as_ref()) {
            (Some(arm), Some(receiver)) => {
                std::sync::Arc::ptr_eq(binding, arm.state())
                    && receiver.matches_arm(arm)
                    && resident.matches_reserved_release_arm(arm)
            }
            _ => false,
        }
    }
    /// Qualify using the actual captured session and resident, then move the
    /// entire owned bundle into the already allocated ACK slot synchronously.
    /// Any refusal leaves every input in this capsule; no packet is offered.
    pub(crate) fn prepare_ack(
        &mut self,
        resident: &'r mut crate::survival_session::ResidentSurvivalSession,
        membership: &UuidAllowlist,
        credits: &ironleaf_integration::section_projection::ProjectionCredits,
        stop: Option<&Cancellation>,
    ) -> Result<(), AdmissionError> {
        if stop.is_some_and(Cancellation::is_cancelled) {
            return Err(AdmissionError::Cancelled);
        }
        if Instant::now() >= self.auth_deadline {
            return Err(AdmissionError::Expired);
        }
        if self.capture_error.is_some()
            || self.session.is_none()
            || self.configuration.is_none()
            || self.plan.is_none()
            || self.reservations.is_none()
            || self.ack.is_none()
            || self.arm.is_none()
            || self.receiver.is_none()
            || self.phase.as_ref().is_none_or(|phase| phase.is_some())
        {
            return Err(AdmissionError::Refused);
        }
        let session = self.session.as_ref().ok_or(AdmissionError::Refused)?;
        session.check()?;
        let identity = session.uuid()?;
        if !captured_window_matches(
            self.whole_deadline,
            self.policy,
            session.deadline()?,
            session.profile()?,
        ) {
            return Err(AdmissionError::Mismatch);
        }
        if !membership.contains(&identity) {
            return Err(AdmissionError::Refused);
        }
        let arm = self.arm.as_ref().ok_or(AdmissionError::Refused)?;
        if !resident.matches_session_identity(identity)
            || !resident.matches_reserved_release_arm(arm)
            || !self
                .receiver
                .as_ref()
                .is_some_and(|receiver| receiver.matches_arm(arm))
        {
            return Err(AdmissionError::Mismatch);
        }
        // Both existing qualified factories remain mandatory; no fallback IDs.
        let (_bindings, _wire) = crate::assembly::qualified_controlled_bindings()?;
        let expected = session_pipeline::qualified_controlled_configuration_plan()?;
        expected
            .preflight(self.configuration.as_ref().ok_or(AdmissionError::Refused)?)
            .map_err(|_| AdmissionError::Mismatch)?;
        // The factories must not silently extend the original auth window.
        if stop.is_some_and(Cancellation::is_cancelled) {
            return Err(AdmissionError::Cancelled);
        }
        if Instant::now() >= self.auth_deadline {
            return Err(AdmissionError::Expired);
        }
        session.check()?;
        let parts = (
            self.session.take(),
            self.configuration.take(),
            self.plan.take(),
            self.reservations.take(),
            self.ack.take(),
            self.arm.take(),
        );
        match parts {
            (
                Some(session),
                Some(configuration),
                Some(plan),
                Some(reservations),
                Some(ack),
                Some(arm),
            ) => {
                let Some(phase) = self.phase.as_mut() else {
                    self.session = Some(session);
                    self.configuration = Some(configuration);
                    self.plan = Some(plan);
                    self.reservations = Some(reservations);
                    self.ack = Some(ack);
                    self.arm = Some(arm);
                    return Err(AdmissionError::Refused);
                };
                if phase.is_some() || !phase.prepared_vacant() {
                    self.session = Some(session);
                    self.configuration = Some(configuration);
                    self.plan = Some(plan);
                    self.reservations = Some(reservations);
                    self.ack = Some(ack);
                    self.arm = Some(arm);
                    return Err(AdmissionError::Refused);
                }
                let checked = CheckedConfigAck {
                    parts: CheckedConfigAckParts {
                        session,
                        configuration,
                        plan,
                        reservations,
                        ack,
                        arm,
                        resident,
                        expected,
                        identity,
                        auth_deadline: self.auth_deadline,
                        whole_deadline: self.whole_deadline,
                        policy: self.policy,
                        credits_cells: credits.cells,
                        credits_comparisons: credits.comparisons,
                    },
                };
                **phase = Some(session_pipeline::into_checked_ack_phase(checked));
                Ok(())
            }
            (session, configuration, plan, reservations, ack, arm) => {
                self.session = session;
                self.configuration = configuration;
                self.plan = plan;
                self.reservations = reservations;
                self.ack = ack;
                self.arm = arm;
                Err(AdmissionError::Refused)
            }
        }
    }
    /// Borrow the actual phase during ACK; dropping this future latches the
    /// phase as cancelled while the outer capsule retains all its owners.
    pub(crate) async fn drive_ack(
        &mut self,
        stop: Option<&Cancellation>,
    ) -> Result<session_pipeline::ConfigAckOutcome, AdmissionError> {
        let phase = self.phase.as_mut().ok_or(AdmissionError::Refused)?;
        session_pipeline::drive_config_ack_phase(phase, stop).await
    }
    /// Transfer phase and its exact release receiver together, once. Pre-auth
    /// refusal leaves the still-owned inputs in this capsule.
    pub(crate) fn take_retained_result(
        &mut self,
    ) -> Option<
        crate::controlled_resident_loop::ConfigOnlyResultSlot<
            'r,
            session_pipeline::BoundedEncryptedTransport<'a>,
        >,
    > {
        if self.session.is_some()
            || self.configuration.is_some()
            || self.plan.is_some()
            || self.reservations.is_some()
            || self.ack.is_some()
            || self.arm.is_some()
            || self.phase.as_ref().is_none_or(|phase| phase.is_none())
        {
            return None;
        }
        match (self.phase.take(), self.receiver.take()) {
            (Some(phase), Some(receiver)) => Some(
                crate::controlled_resident_loop::ConfigOnlyResultSlot::new_with_receiver(
                    phase, receiver,
                ),
            ),
            (phase, receiver) => {
                self.phase = phase;
                self.receiver = receiver;
                None
            }
        }
    }
    /// Read-only preflight: the paired configuration and plan cannot be
    /// replaced by a caller after their pre-Hello derivation.
    pub(crate) fn capture_ready(&self) -> bool {
        self.session.is_none()
            && self.capture_error.is_none()
            && self.phase.as_ref().is_some_and(|phase| phase.is_none())
            && self
                .configuration
                .as_ref()
                .is_some_and(|configuration| configuration.is_initial_output_boundary())
            && self.plan.is_some()
            && self.reservations.is_some()
            && self.ack.is_some()
    }
}

/// Capture into an owner outside the supervised future. If the supervisor
/// refuses after acquisition, the actual session is already held in capsule.
/// The original declaration supplies the only authentication deadline.
pub(crate) async fn capture_config_session_into<'a, 'r>(
    permit: crate::session_pipeline::ConfigCapturePermit<'a>,
    capsule: &mut crate::controlled_resident_loop::ConfigOnlyPreAuthCapsule<'a, 'r>,
    stop: Option<&Cancellation>,
) -> Result<(), AdmissionError> {
    let admission = permit.into_admission();
    if !admission
        .binding
        .as_ref()
        .is_some_and(|binding| capsule.matches_binding(binding))
        || admission.declared.window.auth_deadline() != capsule.auth_deadline()
        || admission.declared.window.whole_deadline() != capsule.whole_deadline()
    {
        return Err(AdmissionError::Mismatch);
    }
    if !capsule.capture_ready() {
        return Err(AdmissionError::Refused);
    }
    let deadline = admission.declared.window.auth_deadline();
    if admission.declared.cancellation.is_cancelled() || Instant::now() >= deadline {
        capsule.capture_error = Some(AdmissionError::Expired);
        return Err(AdmissionError::Expired);
    }
    let result = if let Some(stop) = stop {
        match ironleaf_attempt_budget_candidate::AttemptBudget::new(deadline, stop.clone()) {
            Ok(budget) => match budget
                .supervise(async {
                    let acquired = admission.owner.obtain_bounded_session().await?;
                    capsule.session = Some(acquired);
                    Ok::<(), AdmissionError>(())
                })
                .await
            {
                Ok(result) => result,
                Err(error) => Err(session_pipeline::budget_admission_error(error)),
            },
            Err(error) => Err(session_pipeline::budget_admission_error(error)),
        }
    } else {
        match admission.owner.obtain_bounded_session().await {
            Ok(acquired) => {
                capsule.session = Some(acquired);
                Ok(())
            }
            Err(error) => Err(error),
        }
    };
    if let Err(error) = result {
        capsule.capture_error = Some(error);
    }
    result
}

pub(crate) async fn run_declared_controlled<'a, 'r>(
    admission: &'a mut DeclaredAdmission,
    configuration_and_plan: (
        ConfigurationExchange,
        crate::assembly::ControlledConnectionPlan,
    ),
    resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
    credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
    stop: Option<&ironleaf_attempt_budget_candidate::Cancellation>,
    custody: session_pipeline::ControlledArmAndReservations<'a, 'r, '_>,
) -> ControlledConnectionOutcome<
    'r,
    session_pipeline::BoundedEncryptedTransport<'a>,
    crate::survival_session::ResidentAuthority<'r>,
> {
    let session_pipeline::ControlledArmAndReservations {
        purpose,
        arm,
        reservations,
        config_slot,
    } = custody;
    let session_pipeline::ControlledReservations {
        config_only,
        cipher_buffers,
        guarded_plan,
        ack,
        entry,
        preauthority,
        arm_borrow,
        bootstrap,
        unstarted,
        arm_failure,
    } = reservations;
    let (configuration, plan) = configuration_and_plan;
    let DeclaredAdmission {
        owner, declared, ..
    } = admission;
    let window = declared.window;
    let cancellation = &declared.cancellation;
    if let Err(error) = window.check_live(std::time::Instant::now()) {
        owner.transport_fault();
        cancellation.cancel();
        let error = match error {
            crate::session_window::WindowError::Expired => AdmissionError::Expired,
            _ => AdmissionError::Input,
        };
        return ControlledConnectionOutcome::PreAuthority(preauthority.retain(
            session_pipeline::retain_controlled_pre_authority(
                configuration,
                plan,
                arm,
                purpose,
                error,
                credits,
            ),
        ));
    }
    let shutdown_frame = match crate::session_loop::fixed_shutdown_frame() {
        Ok(frame) => frame,
        Err(_) => {
            owner.transport_fault();
            cancellation.cancel();
            return ControlledConnectionOutcome::PreAuthority(preauthority.retain(
                session_pipeline::retain_controlled_pre_authority(
                    configuration,
                    plan,
                    arm,
                    purpose,
                    AdmissionError::Input,
                    credits,
                ),
            ));
        }
    };
    // Only the authentication transfer keeps the existing dropping supervision.
    // Once a connection is returned, every ordinary error retains it through
    // explicit close/release; never supervise the connection-owning tail.
    // The inner session transfer supervises only futures borrowing its outer
    // owners; do not wrap this owner-bearing future in another supervisor.
    let transferred = session_pipeline::run_bounded_controlled_with_release_arm(
        owner,
        configuration,
        resident,
        membership,
        plan,
        credits,
        session_pipeline::ControlledRunOptions {
            custody: session_pipeline::ControlledArmAndReservations {
                purpose,
                arm,
                config_slot,
                reservations: session_pipeline::ControlledReservations {
                    config_only,
                    cipher_buffers,
                    guarded_plan,
                    ack,
                    entry,
                    preauthority,
                    arm_borrow,
                    bootstrap,
                    unstarted,
                    arm_failure,
                },
            },
            timing: session_pipeline::NativeTiming {
                stop,
                auth_deadline: window.auth_deadline(),
            },
        },
    )
    .await;
    let (mut connection, _verified_uuid) = match transferred {
        Ok(value) => value,
        Err(session_pipeline::ControlledFinishFailure::ConfigurationCompleted) => {
            return ControlledConnectionOutcome::ConfigurationCompleted;
        }
        Err(session_pipeline::ControlledFinishFailure::ConfigurationRetained(custody)) => {
            return ControlledConnectionOutcome::ConfigurationRetained(custody);
        }
        Err(session_pipeline::ControlledFinishFailure::Unstarted(custody)) => {
            cancellation.cancel();
            return ControlledConnectionOutcome::Unstarted(custody);
        }
        Err(session_pipeline::ControlledFinishFailure::PreAuthority(custody)) => {
            cancellation.cancel();
            return ControlledConnectionOutcome::PreAuthority(custody);
        }
        Err(session_pipeline::ControlledFinishFailure::ArmBorrow(custody)) => {
            cancellation.cancel();
            return ControlledConnectionOutcome::ArmBorrow(custody);
        }
        Err(session_pipeline::ControlledFinishFailure::Bootstrap(custody)) => {
            cancellation.cancel();
            return ControlledConnectionOutcome::BootstrapRefused(custody);
        }
    };
    let taken = connection
        .transport()
        .and_then(|transport| transport.take_terminal_custody());
    if taken.is_none() {
        connection.close();
        cancellation.cancel();
        return ControlledConnectionOutcome::NativeBlocked {
            connection,
            taken,
            result: Err(LaunchError::Runtime("native terminal custody unavailable")),
        };
    }
    // work_deadline() is phase-dependent and cannot establish this equality.
    // All fallible metadata operations borrow the complete connection; no ?
    // can discard it after the actual entry has returned it.
    let checked = connection
        .transport()
        .ok_or(LaunchError::Runtime("controlled transport missing"))
        .and_then(|transport| transport.checked_original_window(window));
    let (usage_witness, failure_witness) = match checked {
        Ok(witnesses) => witnesses,
        Err(error) => {
            // No drive/drain with invalid metadata, expired or caller-substituted
            // time. Actual native transport Drop closes its original custody.
            connection.close();
            cancellation.cancel();
            return ControlledConnectionOutcome::NativeBlocked {
                connection,
                taken,
                result: Err(error),
            };
        }
    };
    let (connection, result) = drive_connection(
        connection, window.started(), window.whole_deadline(), stop, || {
            let (operation, category) = failure_witness.labels();
            if let Some(usage) = usage_witness.get() {
                eprintln!(
                    "Original transport diagnostic operation={} category={} usage=last-observed incoming_updates={} incoming_bytes={} outgoing_updates={} outgoing_bytes={}",
                    operation, category, usage.incoming().updates(), usage.incoming().bytes(),
                    usage.outgoing().updates(), usage.outgoing().bytes(),
                );
            } else {
                eprintln!("Original transport diagnostic operation={} category={} usage=unavailable", operation, category);
            }
        },
    ).await;
    let (connection, result) = quiesce_connection(
        connection,
        window.whole_deadline(),
        &shutdown_frame,
        result,
        stop,
        cancellation,
    )
    .await;
    ControlledConnectionOutcome::NativeBlocked {
        connection,
        taken,
        result,
    }
}

pub(crate) fn fixed_shutdown_frame() -> Result<Vec<u8>, LaunchError> {
    let body = ironleaf_java::play_disconnect::encode_literal("Private playtest finished")
        .map_err(|_| LaunchError::Runtime("fixed disconnect literal rejected"))?;
    ironleaf_wire::frame::encode_uncompressed(
        ironleaf_java::play_disconnect::PACKET_ID,
        &body,
        ironleaf_wire::frame::FrameLimits {
            maximum_body_bytes: 511,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(|_| LaunchError::Runtime("fixed disconnect framing rejected"))
}
fn fresh(deadline: Instant) -> Result<(), LaunchError> {
    if Instant::now() >= deadline {
        Err(LaunchError::Runtime("original deadline expired"))
    } else {
        Ok(())
    }
}
fn check_stop(stop: Option<&Cancellation>) -> Result<(), LaunchError> {
    if stop.is_some_and(Cancellation::is_cancelled) {
        Err(LaunchError::Runtime("development stop requested"))
    } else {
        Ok(())
    }
}
/// Original socket/window inputs only; none supplies service identity or admission.
pub(crate) struct AdmissionInput {
    pub stream: TcpStream,
    pub login: NativeLogin,
    pub plan: ironleaf_cipher_cutover_candidate::SessionPlan,
    pub policy: ironleaf_session_policy::SessionPolicy,
    pub started: Instant,
    pub auth_deadline: Instant,
    pub whole_deadline: Instant,
    pub buffers: Option<ironleaf_cipher_cutover_candidate::CipherBufferReservation>,
}

/// A bounded pre-admission poll result; it conveys no service identity or Play readiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnedAdmissionProgress {
    Pending,
    HandshakeComplete,
    Refused,
}
/// Actual local owner location; no variant proves transport closure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetainedAdmissionStage {
    Input,
    SetupFailure,
    Hello,
    Handshake,
    Orphan,
    Empty,
}

/// The actual socket/login and each subsequent admission owner stay here while
/// a caller awaits between `poll_step` calls. Dropping this owner is not settlement.
#[must_use = "caller-owned admission state remains unresolved"]
pub(crate) struct CallerOwnedAdmission {
    input: Option<AdmissionInput>,
    binding: Option<ControlledPlanBinding>,
    declared: Option<OriginalSessionContext>,
    hello: Vec<ironleaf_auth_admission_candidate::RetainedAuthTransition>,
    setup_failure: Vec<ironleaf_auth_admission_candidate::RetainedPendingSetupFailure>,
    context: Vec<DeclaredAdmission>,
    orphan_owner: Vec<ironleaf_auth_admission_candidate::ConnectionAdmissionOwner>,
    pump: Option<HandshakePump>,
    hello_polls: usize,
    complete: bool,
    error: Option<LaunchError>,
}
struct AdmissionStageStorage {
    hello: Vec<ironleaf_auth_admission_candidate::RetainedAuthTransition>,
    setup_failure: Vec<ironleaf_auth_admission_candidate::RetainedPendingSetupFailure>,
    context: Vec<DeclaredAdmission>,
    orphan_owner: Vec<ironleaf_auth_admission_candidate::ConnectionAdmissionOwner>,
}
fn reserve_admission_stage<T>(remaining: &mut usize) -> Result<Vec<T>, ()> {
    let mut values = Vec::new();
    values.try_reserve_exact(1).map_err(|_| ())?;
    let bytes = values
        .capacity()
        .checked_mul(std::mem::size_of::<T>())
        .ok_or(())?;
    *remaining = remaining.checked_sub(bytes).ok_or(())?;
    Ok(values)
}
impl AdmissionStageStorage {
    fn try_reserve(mut remaining: usize) -> Result<Self, ()> {
        Ok(Self {
            hello: reserve_admission_stage(&mut remaining)?,
            setup_failure: reserve_admission_stage(&mut remaining)?,
            context: reserve_admission_stage(&mut remaining)?,
            orphan_owner: reserve_admission_stage(&mut remaining)?,
        })
    }
    #[cfg(test)]
    fn reserved_bytes(&self) -> Option<usize> {
        self.hello
            .capacity()
            .checked_mul(std::mem::size_of::<
                ironleaf_auth_admission_candidate::RetainedAuthTransition,
            >())?
            .checked_add(
                self.setup_failure
                    .capacity()
                    .checked_mul(std::mem::size_of::<
                        ironleaf_auth_admission_candidate::RetainedPendingSetupFailure,
                    >())?,
            )?
            .checked_add(
                self.context
                    .capacity()
                    .checked_mul(std::mem::size_of::<DeclaredAdmission>())?,
            )?
            .checked_add(
                self.orphan_owner
                    .capacity()
                    .checked_mul(std::mem::size_of::<
                        ironleaf_auth_admission_candidate::ConnectionAdmissionOwner,
                    >())?,
            )
    }
}
impl CallerOwnedAdmission {
    fn new(input: AdmissionInput, stages: AdmissionStageStorage) -> Self {
        Self {
            input: Some(input),
            binding: None,
            declared: None,
            hello: stages.hello,
            setup_failure: stages.setup_failure,
            context: stages.context,
            orphan_owner: stages.orphan_owner,
            pump: None,
            hello_polls: 0,
            complete: false,
            error: None,
        }
    }
    fn refuse(&mut self, error: LaunchError) -> OwnedAdmissionProgress {
        self.error = Some(error);
        OwnedAdmissionProgress::Refused
    }
    /// Perform one bounded synchronous phase step. The caller retains this
    /// owner before, during and after any asynchronous scheduling wait.
    pub(crate) fn poll_step(&mut self, stop: Option<&Cancellation>) -> OwnedAdmissionProgress {
        if self.error.is_some() {
            return OwnedAdmissionProgress::Refused;
        }
        if stop.is_some_and(Cancellation::is_cancelled) {
            if let Some(declared) = self.declared.as_ref() {
                declared.cancellation.cancel();
            }
            if let Some(hello) = self.hello.first_mut() {
                let _ = hello.poll_hello();
            }
            if let Some(context) = self.context.first_mut() {
                context.owner.transport_fault();
                context.declared.cancellation.cancel();
            }
            self.complete = false;
            return self.refuse(LaunchError::Runtime("development stop requested"));
        }
        if self.complete {
            let valid = self.context.first().is_some_and(|context| {
                !context.declared.cancellation.is_cancelled()
                    && fresh(context.declared.window.auth_deadline()).is_ok()
            });
            if valid {
                return OwnedAdmissionProgress::HandshakeComplete;
            }
            if let Some(context) = self.context.first_mut() {
                context.owner.transport_fault();
                context.declared.cancellation.cancel();
            }
            self.complete = false;
            return self.refuse(LaunchError::Runtime(
                "original auth deadline or cancellation refused readiness",
            ));
        }
        if self.input.is_some()
            && (!self.hello.is_empty()
                || self.hello.capacity() == 0
                || !self.setup_failure.is_empty()
                || self.setup_failure.capacity() == 0)
        {
            return self.refuse(LaunchError::Runtime("admission storage unavailable"));
        }
        if let Some(input) = self.input.take() {
            let declared = match OriginalSessionContext::new(
                input.started,
                input.auth_deadline,
                input.whole_deadline,
                input.policy,
                &input.plan,
            ) {
                Ok(declared) => declared,
                Err(error) => {
                    self.input = Some(input);
                    return self.refuse(error);
                }
            };
            let AdmissionInput {
                stream,
                login,
                plan,
                buffers,
                ..
            } = input;
            let listener = ListenerSessionOwner::new();
            let pending = match buffers {
                Some(buffers) => PendingSocketLogin::new_with_plan_retaining_reserved(
                    stream,
                    login,
                    plan,
                    declared.cancellation.clone(),
                    &listener,
                    buffers,
                ),
                None => PendingSocketLogin::new_with_plan_retaining(
                    stream,
                    login,
                    plan,
                    declared.cancellation.clone(),
                    &listener,
                ),
            };
            match pending {
                Ok(pending) => self
                    .hello
                    .push(ironleaf_auth_admission_candidate::RetainedAuthTransition::new(pending)),
                Err(failure) => {
                    self.setup_failure.push(failure);
                    self.declared = Some(declared);
                    return self.refuse(LaunchError::Runtime("same-socket login custody rejected"));
                }
            }
            self.declared = Some(declared);
            return OwnedAdmissionProgress::Pending;
        }
        if !self.hello.is_empty() {
            let Some(declared) = self.declared.as_ref() else {
                return self.refuse(LaunchError::Runtime("declared owner unavailable"));
            };
            if self.hello_polls >= MAXIMUM_POLLS || fresh(declared.window.auth_deadline()).is_err()
            {
                declared.cancellation.cancel();
                if let Some(hello) = self.hello.first_mut() {
                    let _ = hello.poll_hello();
                }
                return self.refuse(LaunchError::Runtime("introduction budget exhausted"));
            }
            self.hello_polls += 1;
            let step = match self.hello.first_mut() {
                Some(hello) => hello.poll_hello(),
                None => return self.refuse(LaunchError::Runtime("hello owner unavailable")),
            };
            match step {
                Ok(HelloStep::Pending) => return OwnedAdmissionProgress::Pending,
                Err(_) => return self.refuse(LaunchError::Runtime("login introduction rejected")),
                Ok(HelloStep::Parsed) => {}
            }
            if !self.context.is_empty()
                || self.context.capacity() == 0
                || !self.orphan_owner.is_empty()
                || self.orphan_owner.capacity() == 0
            {
                return self.refuse(LaunchError::Runtime("admission storage unavailable"));
            }
            let owner = match self.hello.first_mut() {
                Some(hello) => match hello.into_auth_once() {
                    Ok(owner) => owner,
                    Err(_) => {
                        return self
                            .refuse(LaunchError::Runtime("same-socket auth transfer rejected"));
                    }
                },
                None => return self.refuse(LaunchError::Runtime("hello owner unavailable")),
            };
            // The exact transport is now in `owner`; the completed Hello
            // transition contains no authority and has already wiped its tail.
            self.hello.clear();
            let Some(declared) = self.declared.take() else {
                self.orphan_owner.push(owner);
                return self.refuse(LaunchError::Runtime("declared owner unavailable"));
            };
            self.pump = Some(HandshakePump::new(declared.window.auth_deadline()));
            self.context.push(declared.complete(owner));
            return OwnedAdmissionProgress::Pending;
        }
        let (Some(context), Some(pump)) = (self.context.first_mut(), self.pump.as_mut()) else {
            return self.refuse(LaunchError::Runtime("handshake owner unavailable"));
        };
        let window = context.declared.window;
        let cancellation = &context.declared.cancellation;
        let step = pump.poll(Instant::now(), cancellation.is_cancelled(), || {
            let step = context
                .owner
                .poll_io()
                .map_err(|_| LaunchError::Runtime("retained handshake rejected"))?;
            Ok(if step.closed {
                HandshakeProgress::Closed
            } else if step.cipher_ready {
                HandshakeProgress::Ready
            } else {
                HandshakeProgress::Pending
            })
        });
        match step {
            Ok(HandshakeProgress::Pending) => OwnedAdmissionProgress::Pending,
            Ok(HandshakeProgress::Ready)
                if !cancellation.is_cancelled() && fresh(window.auth_deadline()).is_ok() =>
            {
                self.complete = true;
                OwnedAdmissionProgress::HandshakeComplete
            }
            Ok(_) => {
                context.owner.transport_fault();
                cancellation.cancel();
                self.refuse(LaunchError::Runtime(
                    "handshake did not reach cipher readiness",
                ))
            }
            Err(error) => {
                context.owner.transport_fault();
                cancellation.cancel();
                self.refuse(error)
            }
        }
    }
    pub(crate) fn error(&self) -> Option<&LaunchError> {
        self.error.as_ref()
    }
    /// In particular, stop before the first poll leaves Input owned, while a
    /// setup failure can retain an acquired lease until explicitly released.
    pub(crate) fn retained_stage(&self) -> RetainedAdmissionStage {
        if self.input.is_some() {
            RetainedAdmissionStage::Input
        } else if !self.setup_failure.is_empty() {
            RetainedAdmissionStage::SetupFailure
        } else if !self.hello.is_empty() {
            RetainedAdmissionStage::Hello
        } else if !self.context.is_empty() {
            RetainedAdmissionStage::Handshake
        } else if !self.orphan_owner.is_empty() {
            RetainedAdmissionStage::Orphan
        } else {
            RetainedAdmissionStage::Empty
        }
    }
    /// Drop only the retained setup-failure resources locally. This is not a
    /// peer receipt or proof of OS closure and does not permit retry.
    pub(crate) fn release_failed_setup_local(&mut self) -> bool {
        match self.setup_failure.first_mut() {
            Some(failure) => {
                failure.release_local();
                true
            }
            None => false,
        }
    }
    /// Move the exact completed admission once, only after its real handshake.
    pub(crate) fn take_completed(
        &mut self,
        stop: Option<&Cancellation>,
    ) -> Option<DeclaredAdmission> {
        if !self.complete || self.poll_step(stop) != OwnedAdmissionProgress::HandshakeComplete {
            return None;
        }
        self.complete = false;
        let mut context = self.context.pop()?;
        context.binding = self.binding.take();
        Some(context)
    }
}

/// Opaque checked shared seed. Only this module can construct it, after the
/// actual paired session and the existing qualification factories succeed.
pub(crate) struct CheckedSharedAck<'a> {
    parts: CheckedSharedAckParts<'a>,
}
pub(crate) struct CheckedSharedAckParts<'a> {
    pub(crate) session: ironleaf_auth_admission_candidate::BoundedSessionOwner<'a>,
    pub(crate) configuration: ConfigurationExchange,
    pub(crate) plan: crate::assembly::ControlledConnectionPlan,
    pub(crate) reservations: session_pipeline::ConfigOnlyReservations<'a, 'static>,
    pub(crate) ack: Box<session_pipeline::AckTransfer>,
    pub(crate) expected: ironleaf_host::diagnostic_connection::GuardedConfigurationPlan,
    pub(crate) context: &'a crate::shared_frontend::QualifiedSharedContext,
    pub(crate) handle: ironleaf_integration::shared_alpha_owner::SharedV2LoadingHandle,
    pub(crate) membership: UuidAllowlist,
    pub(crate) auth_deadline: Instant,
    pub(crate) whole_deadline: Instant,
    pub(crate) policy: ironleaf_session_policy::SessionPolicy,
    pub(crate) stop: Cancellation,
}
impl<'a> CheckedSharedAck<'a> {
    pub(crate) fn into_parts(self) -> CheckedSharedAckParts<'a> {
        self.parts
    }
}

/// Owns the exact shared pre-Hello inputs across borrowed work. The real B
/// owner remains separate and must outlive all handle-dependent operations.
#[must_use = "shared pre-authentication custody remains unresolved"]
pub(crate) struct SharedConfigPreAuth<'a> {
    binding: ControlledPlanBinding,
    auth_deadline: Instant,
    whole_deadline: Instant,
    policy: ironleaf_session_policy::SessionPolicy,
    stop: Cancellation,
    configuration: Option<ConfigurationExchange>,
    plan: Option<crate::assembly::ControlledConnectionPlan>,
    handle: Option<ironleaf_integration::shared_alpha_owner::SharedV2LoadingHandle>,
    membership: Option<UuidAllowlist>,
    reservations: Option<session_pipeline::ConfigOnlyReservations<'a, 'static>>,
    ack: Option<Box<session_pipeline::AckTransfer>>,
    session: Option<ironleaf_auth_admission_candidate::BoundedSessionOwner<'a>>,
    capture_error: Option<AdmissionError>,
    expected: Option<ironleaf_host::diagnostic_connection::GuardedConfigurationPlan>,
    context: Option<&'a crate::shared_frontend::QualifiedSharedContext>,
    terminal: session_pipeline::shared_config_terminal::SharedTerminalSlot<'a>,
}
#[must_use = "a refused input and handle remain owned"]
pub(crate) enum PairedSharedPreparation<'a> {
    Ready {
        admission: SharedCallerAdmission,
        capsule: SharedConfigPreAuth<'a>,
    },
    Refused {
        input: Box<crate::session_pipeline::ControlledSocketInput>,
        handle: ironleaf_integration::shared_alpha_owner::SharedV2LoadingHandle,
        membership: UuidAllowlist,
        error: std::borrow::Cow<'static, str>,
    },
}
/// Derive the actual SessionPlan once from the exact original input, before
/// Hello. This operation neither authenticates nor proves B health.
pub(crate) fn prepare_paired_shared<'a>(
    input: crate::session_pipeline::ControlledSocketInput,
    handle: ironleaf_integration::shared_alpha_owner::SharedV2LoadingHandle,
    membership: UuidAllowlist,
    stop: &Cancellation,
) -> PairedSharedPreparation<'a> {
    prepare_paired_shared_boxed(Box::new(input), handle, membership, stop)
}

/// Reuse the exact caller-owned input allocation, including on refusal.
pub(crate) fn prepare_paired_shared_boxed<'a>(
    input: Box<crate::session_pipeline::ControlledSocketInput>,
    handle: ironleaf_integration::shared_alpha_owner::SharedV2LoadingHandle,
    membership: UuidAllowlist,
    stop: &Cancellation,
) -> PairedSharedPreparation<'a> {
    prepare_paired_shared_boxed_with_context(input, handle, membership, stop, 0, None)
}
pub(crate) fn prepare_paired_shared_boxed_with_context<'a>(
    input: Box<crate::session_pipeline::ControlledSocketInput>,
    handle: ironleaf_integration::shared_alpha_owner::SharedV2LoadingHandle,
    membership: UuidAllowlist,
    stop: &Cancellation,
    context_bytes: usize,
    reserved_binding: Option<ControlledPlanBinding>,
) -> PairedSharedPreparation<'a> {
    let policy = input.login.policy();
    let actual_plan = match crate::assembly::controlled_session_plan(
        input.started,
        input.auth_deadline,
        input.whole_deadline,
        policy,
        &input.configuration,
        &input.plan,
    ) {
        Ok(plan) => plan,
        Err(error) => {
            return PairedSharedPreparation::Refused {
                input,
                handle,
                membership,
                error: std::borrow::Cow::Owned(error),
            };
        }
    };
    let ((input, handle, membership), terminal) =
        match reserve_before_input_split((input, handle, membership), || {
            session_pipeline::shared_config_terminal::SharedTerminalSlot::try_reserve_after_context(
                context_bytes,
            )
        }) {
            Ok(parts) => parts,
            Err((input, handle, membership)) => {
                return PairedSharedPreparation::Refused {
                    input,
                    handle,
                    membership,
                    error: std::borrow::Cow::Borrowed(
                        "shared terminal storage reservation refused",
                    ),
                };
            }
        };
    let host = match ironleaf_host::diagnostic_connection::VacantFencedCore::try_reserve(
        terminal.remaining_core_bytes(),
    ) {
        Ok(host) => host,
        Err(_) => {
            return PairedSharedPreparation::Refused {
                input,
                handle,
                membership,
                error: std::borrow::Cow::Borrowed("shared host core reservation refused"),
            };
        }
    };
    let buffer_budget = terminal
        .remaining_core_bytes()
        .checked_sub(host.reserved_core_bytes().unwrap_or(usize::MAX))
        .unwrap_or(0);
    let buffers = match ironleaf_cipher_cutover_candidate::CipherBufferReservation::try_reserve(
        buffer_budget,
    ) {
        Ok(buffers) => buffers,
        Err(_) => {
            return PairedSharedPreparation::Refused {
                input,
                handle,
                membership,
                error: std::borrow::Cow::Borrowed("cipher storage reservation refused"),
            };
        }
    };
    let stage_budget = buffer_budget
        .checked_sub(buffers.reserved_bytes().unwrap_or(usize::MAX))
        .unwrap_or(0);
    let stages = match AdmissionStageStorage::try_reserve(stage_budget) {
        Ok(stages) => stages,
        Err(()) => {
            return PairedSharedPreparation::Refused {
                input,
                handle,
                membership,
                error: std::borrow::Cow::Borrowed("admission storage reservation refused"),
            };
        }
    };
    let crate::session_pipeline::ControlledSocketInput {
        stream,
        login,
        configuration,
        started,
        auth_deadline,
        whole_deadline,
        plan,
    } = *input;
    let binding = reserved_binding.unwrap_or_else(ControlledPlanBinding::new);
    let mut admission = CallerOwnedAdmission::new(
        AdmissionInput {
            stream,
            login,
            plan: actual_plan,
            policy,
            started,
            auth_deadline,
            whole_deadline,
            buffers: Some(buffers),
        },
        stages,
    );
    admission.binding = Some(binding.clone());
    let (reservations, ack) = session_pipeline::reserve_config_only_parts(host);
    let admission = SharedCallerAdmission {
        source: admission,
        stop: stop.clone(),
    };
    let capsule = SharedConfigPreAuth {
        binding,
        auth_deadline,
        whole_deadline,
        policy,
        stop: stop.clone(),
        configuration: Some(configuration),
        plan: Some(plan),
        handle: Some(handle),
        membership: Some(membership),
        reservations: Some(reservations),
        ack: Some(ack),
        session: None,
        capture_error: None,
        expected: None,
        context: None,
        terminal,
    };
    PairedSharedPreparation::Ready { admission, capsule }
}

/// The original stop source is bound before Hello and cannot be replaced by a
/// later poll caller. This wrapper grants no authentication or readiness.
pub(crate) struct SharedCallerAdmission {
    source: CallerOwnedAdmission,
    stop: Cancellation,
}
impl SharedCallerAdmission {
    pub(crate) fn poll(&mut self) -> OwnedAdmissionProgress {
        self.source.poll_step(Some(&self.stop))
    }
    pub(crate) fn error(&self) -> Option<&LaunchError> {
        self.source.error()
    }
    pub(crate) fn retained_stage(&self) -> RetainedAdmissionStage {
        self.source.retained_stage()
    }
    pub(crate) fn release_failed_setup_local(&mut self) -> bool {
        self.source.release_failed_setup_local()
    }
}

/// This slot owns only the exact real completed admission. It does not create
/// an association, UUID, server readiness or native cleanup receipt.
#[must_use = "the actual admission remains owned"]
pub(crate) struct SharedAdmissionSlot {
    admission: Option<DeclaredAdmission>,
}
impl SharedAdmissionSlot {
    pub(crate) fn new() -> Self {
        Self { admission: None }
    }
    pub(crate) fn install(
        &mut self,
        capsule: &SharedConfigPreAuth<'_>,
        source: &mut SharedCallerAdmission,
    ) -> bool {
        if self.admission.is_some()
            || !source
                .source
                .binding
                .as_ref()
                .is_some_and(|value| capsule.binding.same(value))
        {
            return false;
        }
        let Some(admission) = source.source.take_completed(Some(&capsule.stop)) else {
            return false;
        };
        self.admission = Some(admission);
        true
    }
    /// Retain the actual acquired session before the supervisor's final check.
    pub(crate) async fn capture<'a>(
        &'a mut self,
        capsule: &mut SharedConfigPreAuth<'a>,
    ) -> Result<(), AdmissionError> {
        if capsule.session.is_some() || capsule.capture_error.is_some() {
            return Err(AdmissionError::Refused);
        }
        let admission = self.admission.as_mut().ok_or(AdmissionError::Refused)?;
        if !admission
            .binding
            .as_ref()
            .is_some_and(|binding| capsule.binding.same(binding))
            || admission.declared.window.auth_deadline() != capsule.auth_deadline
            || admission.declared.window.whole_deadline() != capsule.whole_deadline
            || admission.declared.window.policy() != capsule.policy
        {
            return Err(AdmissionError::Mismatch);
        }
        if admission.declared.cancellation.is_cancelled() {
            capsule.capture_error = Some(AdmissionError::Cancelled);
            return Err(AdmissionError::Cancelled);
        }
        if Instant::now() >= capsule.auth_deadline {
            capsule.capture_error = Some(AdmissionError::Expired);
            return Err(AdmissionError::Expired);
        }
        let stop = capsule.stop.clone();
        let result = match ironleaf_attempt_budget_candidate::AttemptBudget::new(
            capsule.auth_deadline,
            stop,
        ) {
            Ok(budget) => match budget
                .supervise(async {
                    let session = admission.owner.obtain_bounded_session().await?;
                    capsule.session = Some(session);
                    Ok::<(), AdmissionError>(())
                })
                .await
            {
                Ok(result) => result,
                Err(error) => Err(session_pipeline::budget_admission_error(error)),
            },
            Err(error) => Err(session_pipeline::budget_admission_error(error)),
        };
        if let Err(error) = result {
            capsule.capture_error = Some(error);
        }
        result
    }
}

// Moves a plan only from the same owner placed in the paired slot. Occupied
// slots and missing plans leave both the old owner and source untouched.
fn install_context_pair<'a, C, P, Q>(
    owner_slot: &mut Option<&'a C>,
    plan_slot: &mut Option<Q>,
    owner: &'a C,
    take_plan: impl FnOnce(&C) -> Option<P>,
    convert: impl FnOnce(P) -> Q,
) -> bool {
    if owner_slot.is_some() || plan_slot.is_some() {
        return false;
    }
    let Some(plan) = take_plan(owner) else {
        return false;
    };
    *plan_slot = Some(convert(plan));
    *owner_slot = Some(owner);
    true
}

impl<'a> SharedConfigPreAuth<'a> {
    pub(crate) fn install_context(
        &mut self,
        context: &'a crate::shared_frontend::QualifiedSharedContext,
    ) -> bool {
        if self.expected.is_some()
            || self.context.is_some()
            || self.session.is_some()
            || self.capture_error.is_some()
            || !context.is_controlled_selection()
        {
            return false;
        }
        install_context_pair(
            &mut self.context,
            &mut self.expected,
            context,
            |context| context.take_expected(),
            |value| value.into_plan(),
        )
    }
    pub(crate) fn shared_terminal(
        &mut self,
    ) -> &mut session_pipeline::shared_config_terminal::SharedTerminalSlot<'a> {
        &mut self.terminal
    }
    pub(crate) fn shared_terminal_ref(
        &self,
    ) -> &session_pipeline::shared_config_terminal::SharedTerminalSlot<'a> {
        &self.terminal
    }

    /// Drive only the phase owned by this capsule; outer cancellation never
    /// moves the B handle, native pair or partial ACK state.
    pub(crate) async fn drive_ack(
        &mut self,
        owner: &ironleaf_integration::shared_alpha_owner::SharedAlphaOwner,
    ) -> session_pipeline::shared_config_terminal::SharedTerminalProgress {
        self.terminal.drive_ack(owner).await
    }
    pub(crate) fn poll_configuration(
        &mut self,
        owner: &ironleaf_integration::shared_alpha_owner::SharedAlphaOwner,
    ) -> session_pipeline::shared_config_terminal::SharedConfigPoll {
        self.terminal.poll_configuration(owner)
    }
    /// Borrow the exact retained terminal error, if any; no custody is moved.
    pub(crate) fn terminal_error(
        &self,
    ) -> Option<&session_pipeline::shared_config_terminal::SharedTerminalError> {
        self.terminal.error()
    }
    /// Borrow the host builder's actual retained error, if host setup refused.
    pub(crate) fn host_error(
        &self,
    ) -> Option<&ironleaf_host::diagnostic_connection::DiagnosticError> {
        self.terminal.host_error()
    }
    /// Refusal retains actual inputs. No identity, session or handle is fabricated.
    pub(crate) fn prepare_ack(&mut self) -> Result<(), AdmissionError> {
        if self.stop.is_cancelled() {
            return Err(AdmissionError::Cancelled);
        }
        if Instant::now() >= self.auth_deadline {
            return Err(AdmissionError::Expired);
        }
        if self.capture_error.is_some()
            || self.session.is_none()
            || self.configuration.is_none()
            || self.plan.is_none()
            || self.handle.is_none()
            || self.membership.is_none()
            || self.reservations.is_none()
            || self.ack.is_none()
        {
            return Err(AdmissionError::Refused);
        }
        let session = self.session.as_ref().ok_or(AdmissionError::Refused)?;
        session.check()?;
        if !captured_window_matches(
            self.whole_deadline,
            self.policy,
            session.deadline()?,
            session.profile()?,
        ) {
            return Err(AdmissionError::Mismatch);
        }
        let uuid = session.uuid()?;
        if !self
            .membership
            .as_ref()
            .is_some_and(|membership| membership.contains(&uuid))
        {
            return Err(AdmissionError::Refused);
        }
        if !self
            .context
            .as_ref()
            .is_some_and(|context| context.is_controlled_selection())
        {
            return Err(AdmissionError::Refused);
        }
        self.expected
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .preflight(self.configuration.as_ref().ok_or(AdmissionError::Refused)?)
            .map_err(|_| AdmissionError::Mismatch)?;
        if self.stop.is_cancelled() {
            return Err(AdmissionError::Cancelled);
        }
        if Instant::now() >= self.auth_deadline {
            return Err(AdmissionError::Expired);
        }
        session.check()?;
        let parts = (
            self.session.take(),
            self.configuration.take(),
            self.plan.take(),
            self.handle.take(),
            self.membership.take(),
            self.reservations.take(),
            self.ack.take(),
            self.expected.take(),
            self.context.take(),
        );
        match parts {
            (
                Some(session),
                Some(configuration),
                Some(plan),
                Some(handle),
                Some(membership),
                Some(reservations),
                Some(ack),
                Some(expected),
                Some(context),
            ) => {
                let mut seed = Some(CheckedSharedAck {
                    parts: CheckedSharedAckParts {
                        session,
                        configuration,
                        plan,
                        reservations,
                        ack,
                        expected,
                        context,
                        handle,
                        membership,
                        auth_deadline: self.auth_deadline,
                        whole_deadline: self.whole_deadline,
                        policy: self.policy,
                        stop: self.stop.clone(),
                    },
                });
                if self.terminal.install(&mut seed) {
                    return Ok(());
                }
                if let Some(seed) = seed {
                    let CheckedSharedAckParts {
                        session,
                        configuration,
                        plan,
                        reservations,
                        ack,
                        handle,
                        membership,
                        expected,
                        context,
                        ..
                    } = seed.into_parts();
                    self.session = Some(session);
                    self.configuration = Some(configuration);
                    self.plan = Some(plan);
                    self.reservations = Some(reservations);
                    self.ack = Some(ack);
                    self.handle = Some(handle);
                    self.membership = Some(membership);
                    self.expected = Some(expected);
                    self.context = Some(context);
                }
                Err(AdmissionError::Refused)
            }
            (
                session,
                configuration,
                plan,
                handle,
                membership,
                reservations,
                ack,
                expected,
                context,
            ) => {
                self.session = session;
                self.configuration = configuration;
                self.plan = plan;
                self.handle = handle;
                self.membership = membership;
                self.reservations = reservations;
                self.ack = ack;
                self.expected = expected;
                self.context = context;
                Err(AdmissionError::Refused)
            }
        }
    }
}

/// A single pre-Hello derivation owns the input on refusal. Ready means only
/// that the same immutable plan inputs were paired; no identity is asserted.
#[must_use = "refused input and prepared admission require custody"]
pub(crate) enum PairedControlledPreparation<'a, 'r> {
    Ready {
        admission: CallerOwnedAdmission,
        capsule: crate::controlled_resident_loop::ConfigOnlyPreAuthCapsule<'a, 'r>,
    },
    Refused {
        input: Box<crate::session_pipeline::ControlledSocketInput>,
        error: std::borrow::Cow<'static, str>,
    },
}
fn reserve_before_input_split<I, R>(
    input: I,
    reserve: impl FnOnce() -> Result<R, ()>,
) -> Result<(I, R), I> {
    match reserve() {
        Ok(reservation) => Ok((input, reservation)),
        Err(()) => Err(input),
    }
}
pub(crate) fn prepare_paired_controlled<'a, 'r>(
    input: crate::session_pipeline::ControlledSocketInput,
) -> PairedControlledPreparation<'a, 'r> {
    // Allocate failure custody before any admission I/O or ownership split.
    let input = Box::new(input);
    let policy = input.login.policy();
    let actual_plan = match crate::assembly::controlled_session_plan(
        input.started,
        input.auth_deadline,
        input.whole_deadline,
        policy,
        &input.configuration,
        &input.plan,
    ) {
        Ok(plan) => plan,
        Err(error) => {
            return PairedControlledPreparation::Refused {
                input,
                error: std::borrow::Cow::Owned(error),
            };
        }
    };
    let (input, phase) =
        match reserve_before_input_split(input, session_pipeline::ConfigPhaseSlot::try_reserve) {
            Ok(parts) => parts,
            Err(input) => {
                return PairedControlledPreparation::Refused {
                    input,
                    error: std::borrow::Cow::Borrowed("configuration storage reservation refused"),
                };
            }
        };
    let host = match ironleaf_host::diagnostic_connection::VacantFencedCore::try_reserve(
        phase.remaining_core_bytes(),
    ) {
        Ok(host) => host,
        Err(_) => {
            return PairedControlledPreparation::Refused {
                input,
                error: std::borrow::Cow::Borrowed("configuration host core reservation refused"),
            };
        }
    };
    let buffer_budget = phase
        .remaining_core_bytes()
        .checked_sub(host.reserved_core_bytes().unwrap_or(usize::MAX))
        .unwrap_or(0);
    let buffers = match ironleaf_cipher_cutover_candidate::CipherBufferReservation::try_reserve(
        buffer_budget,
    ) {
        Ok(buffers) => buffers,
        Err(_) => {
            return PairedControlledPreparation::Refused {
                input,
                error: std::borrow::Cow::Borrowed("cipher storage reservation refused"),
            };
        }
    };
    let stage_budget = buffer_budget
        .checked_sub(buffers.reserved_bytes().unwrap_or(usize::MAX))
        .unwrap_or(0);
    let stages = match AdmissionStageStorage::try_reserve(stage_budget) {
        Ok(stages) => stages,
        Err(()) => {
            return PairedControlledPreparation::Refused {
                input,
                error: std::borrow::Cow::Borrowed("admission storage reservation refused"),
            };
        }
    };
    let crate::session_pipeline::ControlledSocketInput {
        stream,
        login,
        configuration,
        started,
        auth_deadline,
        whole_deadline,
        plan,
    } = *input;
    let binding = ControlledPlanBinding(std::rc::Rc::new(()));
    let mut admission = CallerOwnedAdmission::new(
        AdmissionInput {
            stream,
            login,
            plan: actual_plan,
            policy,
            started,
            auth_deadline,
            whole_deadline,
            buffers: Some(buffers),
        },
        stages,
    );
    admission.binding = Some(binding.clone());
    let capsule = crate::controlled_resident_loop::ConfigOnlyPreAuthCapsule::new(
        configuration,
        plan,
        auth_deadline,
        whole_deadline,
        policy,
        binding,
        phase,
        host,
    );
    PairedControlledPreparation::Ready { admission, capsule }
}

/// Prepare the actual same-socket owner before any resident borrow. The returned
/// opaque value is owned by the outer caller, beyond every later borrowed
/// controlled connection. This performs no service UUID membership decision,
/// model attachment, Play output, checkpoint or native-binding qualification.
pub(crate) async fn prepare_declared_admission(
    input: AdmissionInput,
    stop: Option<&Cancellation>,
) -> Result<DeclaredAdmission, LaunchError> {
    let AdmissionInput {
        stream,
        login,
        plan,
        policy,
        started,
        auth_deadline,
        whole_deadline,
        buffers,
    } = input;
    check_stop(stop)?;
    let listener_session = ListenerSessionOwner::new();
    let declared =
        OriginalSessionContext::new(started, auth_deadline, whole_deadline, policy, &plan)?;
    let mut pending = match buffers {
        Some(buffers) => PendingSocketLogin::new_with_plan_retaining_reserved(
            stream,
            login,
            plan,
            declared.cancellation.clone(),
            &listener_session,
            buffers,
        )
        .map_err(|_| LaunchError::Runtime("same-socket login custody rejected"))?,
        None => PendingSocketLogin::new_with_plan(
            stream,
            login,
            plan,
            declared.cancellation.clone(),
            &listener_session,
        )
        .map_err(|_| LaunchError::Runtime("same-socket login custody rejected"))?,
    };
    let mut parsed = false;
    for _ in 0..MAXIMUM_POLLS {
        check_stop(stop)?;
        fresh(declared.window.auth_deadline())?;
        match pending
            .poll_hello()
            .map_err(|_| LaunchError::Runtime("login introduction rejected"))?
        {
            HelloStep::Parsed => {
                parsed = true;
                break;
            }
            HelloStep::Pending => tokio::time::sleep(PAUSE).await,
        }
    }
    if !parsed {
        return Err(LaunchError::Runtime(
            "login introduction poll budget exhausted",
        ));
    }
    let owner = pending
        .into_auth()
        .map_err(|_| LaunchError::Runtime("same-socket auth transfer rejected"))?;
    // This is the only completion point: the exact pending login above received
    // declared.cancellation, and its actual owner is paired immediately here.
    let mut context = declared.complete(owner);
    let DeclaredAdmission {
        owner, declared, ..
    } = &mut context;
    let window = declared.window;
    let cancellation = &declared.cancellation;
    // Write the actual retained challenge and process its response on this
    // socket before service/hash/session transfer can require the cipher pair.
    let mut pump = HandshakePump::new(window.auth_deadline());
    loop {
        check_stop(stop)?;
        let step = pump.poll(Instant::now(), cancellation.is_cancelled(), || {
            let step = owner
                .poll_io()
                .map_err(|_| LaunchError::Runtime("retained handshake rejected"))?;
            Ok(if step.closed {
                HandshakeProgress::Closed
            } else if step.cipher_ready {
                HandshakeProgress::Ready
            } else {
                HandshakeProgress::Pending
            })
        });
        match step {
            Ok(HandshakeProgress::Ready) => {
                if cancellation.is_cancelled() || fresh(window.auth_deadline()).is_err() {
                    owner.transport_fault();
                    cancellation.cancel();
                    return Err(LaunchError::Runtime(
                        "original auth deadline or cancellation refused readiness",
                    ));
                }
                break;
            }
            Ok(HandshakeProgress::Pending) => {
                tokio::time::sleep(
                    PAUSE.min(
                        window
                            .auth_deadline()
                            .saturating_duration_since(Instant::now()),
                    ),
                )
                .await;
            }
            Err(error) => {
                owner.transport_fault();
                cancellation.cancel();
                return Err(error);
            }
            Ok(HandshakeProgress::Closed) => {
                owner.transport_fault();
                cancellation.cancel();
                return Err(LaunchError::Runtime(
                    "handshake did not reach cipher readiness",
                ));
            }
        }
    }
    Ok(context)
}

#[cfg(test)]
mod admission_preparation_tests {
    use super::*;
    use ironleaf_cipher_cutover_candidate::{CompressionPolicy, SessionPlan, StageSegments};
    use ironleaf_session_policy::SessionPolicy;

    #[test]
    fn structural_context_pair_retains_source_on_occupied_or_missing_plan() {
        struct Structural(std::cell::RefCell<Option<u8>>);
        let first = Structural(std::cell::RefCell::new(Some(7)));
        let second = Structural(std::cell::RefCell::new(Some(9)));
        let mut owner = None;
        let mut plan = None;
        assert!(install_context_pair(
            &mut owner,
            &mut plan,
            &first,
            |v| v.0.borrow_mut().take(),
            |v| v
        ));
        assert_eq!(plan, Some(7));
        assert!(std::ptr::eq(*owner.as_ref().expect("installed"), &first));
        assert!(!install_context_pair(
            &mut owner,
            &mut plan,
            &second,
            |v| v.0.borrow_mut().take(),
            |v| v
        ));
        assert_eq!(*second.0.borrow(), Some(9));
        assert_eq!(plan, Some(7));
        let mut vacant_owner = None;
        let mut vacant_plan: Option<u8> = None;
        assert!(!install_context_pair(
            &mut vacant_owner,
            &mut vacant_plan,
            &first,
            |v| v.0.borrow_mut().take(),
            |v| v
        ));
        assert!(vacant_owner.is_none() && vacant_plan.is_none());
    }

    #[test]
    fn controlled_native_type_combined_prehello_reservations_fit_64k() -> Result<(), String> {
        type Transport = crate::session_pipeline::BoundedEncryptedTransport<'static>;
        let phase = crate::session_pipeline::ConfigPhaseSlot::<'static, Transport>::try_reserve()
            .map_err(|_| "phase reservation")?;
        let after_phase = phase.remaining_core_bytes();
        let host =
            ironleaf_host::diagnostic_connection::VacantFencedCore::<Transport>::try_reserve(
                after_phase,
            )
            .map_err(|e| format!("{e:?}"))?;
        let host_bytes = host.reserved_core_bytes().ok_or("host overflow")?;
        let after_host = after_phase.checked_sub(host_bytes).ok_or("host budget")?;
        let buffers =
            ironleaf_cipher_cutover_candidate::CipherBufferReservation::try_reserve(after_host)
                .map_err(|e| format!("{e:?}"))?;
        let cipher_bytes = buffers.reserved_bytes().ok_or("cipher overflow")?;
        let after_cipher = after_host
            .checked_sub(cipher_bytes)
            .ok_or("cipher budget")?;
        let stages =
            AdmissionStageStorage::try_reserve(after_cipher).map_err(|_| "admission budget")?;
        let stage_bytes = stages.reserved_bytes().ok_or("stage overflow")?;
        let phase_bytes = (64usize * 1024)
            .checked_sub(after_phase)
            .ok_or("phase budget")?;
        let total = phase_bytes
            .checked_add(host_bytes)
            .and_then(|v| v.checked_add(cipher_bytes))
            .and_then(|v| v.checked_add(stage_bytes))
            .ok_or("total overflow")?;
        assert!(total <= 64 * 1024);
        assert!(AdmissionStageStorage::try_reserve(0).is_err());
        let input = Box::new([3u8, 5]);
        let original = &*input as *const _;
        let retained = match reserve_before_input_split(input, || {
            ironleaf_host::diagnostic_connection::VacantFencedCore::<Transport>::try_reserve(0)
                .map_err(|_| ())
        }) {
            Err(input) => input,
            Ok(_) => return Err("zero budget accepted".into()),
        };
        assert!(std::ptr::eq(original, &*retained));
        Ok(())
    }
    #[test]
    fn shared_native_type_combined_prehello_reservations_fit_512k() -> Result<(), String> {
        type Transport = crate::session_pipeline::BoundedEncryptedTransport<'static>;
        let context = crate::shared_frontend::SharedContextSlot::try_reserve()
            .map_err(|_| "context reservation")?;
        let terminal =
            crate::session_pipeline::shared_config_terminal::SharedTerminalSlot::try_reserve_after_context(context.reserved_bytes())
                .map_err(|_| "terminal reservation")?;
        let after_terminal = terminal.remaining_core_bytes();
        let host =
            ironleaf_host::diagnostic_connection::VacantFencedCore::<Transport>::try_reserve(
                after_terminal,
            )
            .map_err(|e| format!("{e:?}"))?;
        let host_bytes = host.reserved_core_bytes().ok_or("host overflow")?;
        let after_host = after_terminal
            .checked_sub(host_bytes)
            .ok_or("host budget")?;
        let buffers =
            ironleaf_cipher_cutover_candidate::CipherBufferReservation::try_reserve(after_host)
                .map_err(|e| format!("{e:?}"))?;
        let cipher_bytes = buffers.reserved_bytes().ok_or("cipher overflow")?;
        let after_cipher = after_host
            .checked_sub(cipher_bytes)
            .ok_or("cipher budget")?;
        let stages =
            AdmissionStageStorage::try_reserve(after_cipher).map_err(|_| "admission budget")?;
        let stage_bytes = stages.reserved_bytes().ok_or("stage overflow")?;
        let terminal_bytes = (512usize * 1024)
            .checked_sub(after_terminal)
            .ok_or("terminal budget")?;
        let total = terminal_bytes
            .checked_add(host_bytes)
            .and_then(|v| v.checked_add(cipher_bytes))
            .and_then(|v| v.checked_add(stage_bytes))
            .ok_or("total overflow")?;
        assert!(total <= 512 * 1024);
        Ok(())
    }

    #[test]
    fn admission_stage_reservations_are_bounded_and_vacant() -> Result<(), &'static str> {
        assert!(AdmissionStageStorage::try_reserve(0).is_err());
        let stages = AdmissionStageStorage::try_reserve(512 * 1024).map_err(|_| "reserve")?;
        assert!(stages.hello.is_empty() && stages.hello.capacity() > 0);
        assert!(stages.setup_failure.is_empty() && stages.setup_failure.capacity() > 0);
        assert!(stages.context.is_empty() && stages.context.capacity() > 0);
        assert!(stages.orphan_owner.is_empty() && stages.orphan_owner.capacity() > 0);
        let capacities = [
            stages.hello.capacity().checked_mul(std::mem::size_of::<
                ironleaf_auth_admission_candidate::RetainedAuthTransition,
            >()),
            stages
                .setup_failure
                .capacity()
                .checked_mul(std::mem::size_of::<
                    ironleaf_auth_admission_candidate::RetainedPendingSetupFailure,
                >()),
            stages
                .context
                .capacity()
                .checked_mul(std::mem::size_of::<DeclaredAdmission>()),
            stages
                .orphan_owner
                .capacity()
                .checked_mul(std::mem::size_of::<
                    ironleaf_auth_admission_candidate::ConnectionAdmissionOwner,
                >()),
        ];
        let total = capacities
            .into_iter()
            .try_fold(0usize, |total, bytes| total.checked_add(bytes?))
            .ok_or("capacity overflow")?;
        assert!(total <= 512 * 1024);
        Ok(())
    }

    #[test]
    fn shared_storage_reservation_refusal_keeps_unsplit_tuple() -> Result<(), &'static str> {
        let input = Box::new([2_u8, 4]);
        let original = &*input as *const _;
        let tuple = (input, 7_u64, 11_u64);
        let retained = match reserve_before_input_split(tuple, || -> Result<(), ()> { Err(()) }) {
            Err(tuple) => tuple,
            Ok(_) => return Err("reservation accepted"),
        };
        assert!(std::ptr::eq(original, &*retained.0));
        assert_eq!((retained.1, retained.2), (7, 11));
        Ok(())
    }

    #[test]
    fn prepared_reservation_failure_retains_exact_unsplit_input() -> Result<(), &'static str> {
        let original = Box::new([3_u8, 5, 8]);
        let pointer = &*original as *const _;
        let retained = match reserve_before_input_split(original, || -> Result<(), ()> { Err(()) })
        {
            Err(input) => input,
            Ok(_) => return Err("failed reservation accepted"),
        };
        assert!(std::ptr::eq(pointer, &*retained));
        assert_eq!(*retained, [3, 5, 8]);
        Ok(())
    }

    fn metadata_plan(
        profile: SessionPolicy,
        auth: Instant,
        whole: Instant,
    ) -> Result<SessionPlan, String> {
        // These zero-budget metadata plans never enter a pending login, native
        // I/O, service admission or resident. They test only the original
        // declared window's binding to the plan before any socket is attached.
        match profile {
            SessionPolicy::Diagnostic => SessionPlan::new(
                auth,
                whole,
                std::array::from_fn(|_| StageSegments {
                    incoming: &[],
                    outgoing: &[],
                }),
                CompressionPolicy::NoCompression,
            ),
            SessionPolicy::Railway60 => SessionPlan::railway60(auth, whole),
            SessionPolicy::Alpha30 => SessionPlan::alpha30(auth, whole),
        }
        .map_err(|error| format!("{error:?}"))
    }

    // This real native/loopback fixture is deliberately ignored until a
    // separate allocation authorizes its execution.
    fn owned_admission_fixture() -> Result<(CallerOwnedAdmission, TcpStream), String> {
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .map_err(|e| e.to_string())?;
        let peer = TcpStream::connect(listener.local_addr().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let (stream, _) = listener.accept().map_err(|e| e.to_string())?;
        let login = NativeLogin::new(ironleaf_native_offline_candidate::KeyMode::LegacyLogin1024)
            .map_err(|e| format!("{e:?}"))?;
        let started = Instant::now();
        let auth_deadline = started + Duration::from_secs(5);
        let whole_deadline = started + Duration::from_secs(20);
        let policy = SessionPolicy::Diagnostic;
        let plan = metadata_plan(policy, auth_deadline, whole_deadline)?;
        Ok((
            CallerOwnedAdmission::new(
                AdmissionInput {
                    stream,
                    login,
                    plan,
                    policy,
                    started,
                    auth_deadline,
                    whole_deadline,
                    buffers: None,
                },
                AdmissionStageStorage::try_reserve(512 * 1024).map_err(|_| "stage reservation")?,
            ),
            peer,
        ))
    }
    #[test]
    #[ignore = "requires separately authorized native and loopback fixture allocation"]
    fn stop_before_first_poll_retains_actual_input() -> Result<(), String> {
        let (mut owner, _peer) = owned_admission_fixture()?;
        let stop = Cancellation::new();
        stop.cancel();
        assert_eq!(
            owner.poll_step(Some(&stop)),
            OwnedAdmissionProgress::Refused
        );
        assert_eq!(owner.retained_stage(), RetainedAdmissionStage::Input);
        assert!(owner.take_completed(Some(&stop)).is_none());
        assert!(!owner.release_failed_setup_local());
        Ok(())
    }
    #[test]
    #[ignore = "requires separately authorized native and loopback fixture allocation"]
    fn dropping_borrowing_wait_retains_actual_hello_owner() -> Result<(), String> {
        use std::{
            future::Future,
            sync::Arc,
            task::{Context, Poll, Wake, Waker},
        };
        struct Noop;
        impl Wake for Noop {
            fn wake(self: Arc<Self>) {}
        }
        let (mut owner, _peer) = owned_admission_fixture()?;
        let mut run = Box::pin(async {
            let progress = owner.poll_step(None);
            std::future::pending::<()>().await;
            progress
        });
        let waker = Waker::from(Arc::new(Noop));
        let mut context = Context::from_waker(&waker);
        assert!(matches!(run.as_mut().poll(&mut context), Poll::Pending));
        drop(run);
        assert_eq!(owner.retained_stage(), RetainedAdmissionStage::Hello);
        assert!(owner.take_completed(None).is_none());
        Ok(())
    }

    #[test]
    fn captured_window_requires_the_original_policy_and_deadline() {
        let deadline = Instant::now() + Duration::from_secs(10);
        assert!(captured_window_matches(
            deadline,
            SessionPolicy::Diagnostic,
            deadline,
            SessionPolicy::Diagnostic
        ));
        assert!(!captured_window_matches(
            deadline,
            SessionPolicy::Diagnostic,
            deadline + Duration::from_nanos(1),
            SessionPolicy::Diagnostic
        ));
        assert!(!captured_window_matches(
            deadline,
            SessionPolicy::Diagnostic,
            deadline,
            SessionPolicy::Railway60
        ));
    }

    #[test]
    fn original_pre_auth_plan_binding_preserves_both_policy_windows_without_admission()
    -> Result<(), String> {
        for profile in [
            SessionPolicy::Diagnostic,
            SessionPolicy::Railway60,
            SessionPolicy::Alpha30,
        ] {
            let started = Instant::now();
            let auth = started + Duration::from_secs(9);
            let whole = started + Duration::from_secs(profile.whole_seconds() - 1);
            let plan = metadata_plan(profile, auth, whole)?;
            let declared = OriginalSessionContext::new(started, auth, whole, profile, &plan)
                .map_err(|error| format!("{error:?}"))?;
            assert_eq!(declared.window.started(), started);
            assert_eq!(declared.window.auth_deadline(), auth);
            assert_eq!(declared.window.whole_deadline(), whole);
            assert_eq!(declared.window.policy(), profile);
            assert!(!declared.cancellation.is_cancelled());
        }
        Ok(())
    }

    #[test]
    fn substituted_auth_whole_or_policy_cannot_rebind_the_pre_auth_plan() -> Result<(), String> {
        let started = Instant::now();
        let auth = started + Duration::from_secs(9);
        let whole = started + Duration::from_secs(29);
        let plan = metadata_plan(SessionPolicy::Diagnostic, auth, whole)?;
        for (auth, whole, profile) in [
            (
                auth + Duration::from_nanos(1),
                whole,
                SessionPolicy::Diagnostic,
            ),
            (
                auth,
                whole + Duration::from_nanos(1),
                SessionPolicy::Diagnostic,
            ),
            (auth, whole, SessionPolicy::Railway60),
        ] {
            assert!(matches!(
                OriginalSessionContext::new(started, auth, whole, profile, &plan),
                Err(LaunchError::Runtime(
                    "original session plan/window mismatch"
                ))
            ));
        }
        Ok(())
    }
}

pub(crate) struct SessionInput<'a> {
    pub stream: TcpStream,
    pub login: NativeLogin,
    pub plan: ironleaf_cipher_cutover_candidate::SessionPlan,
    pub configuration: ConfigurationExchange,
    pub bootstrap: CandidateBootstrap,
    pub membership: &'a UuidAllowlist,
    pub started: Instant,
    pub auth_deadline: Instant,
    pub whole_deadline: Instant,
    pub resumed: Option<&'a ironleaf_host::session_custody::SessionCustody>,
    pub maximum_bootstrap_bytes: usize,
}
pub(crate) async fn run(
    input: SessionInput<'_>,
    stop: Option<&Cancellation>,
) -> Result<
    (
        ironleaf_host::session_custody::SessionCustody,
        Result<(), LaunchError>,
    ),
    LaunchError,
> {
    let SessionInput {
        stream,
        login,
        plan,
        configuration,
        bootstrap,
        membership,
        started,
        auth_deadline,
        whole_deadline,
        resumed,
        maximum_bootstrap_bytes,
    } = input;
    let policy = bootstrap.policy();
    eprintln!(
        "Original session policy profile={} whole_seconds={} envelopes={} frames={} polls={} cipher_updates={} cipher_bytes_per_direction={}",
        policy.label(),
        policy.whole_seconds(),
        policy.envelopes(),
        policy.frames(),
        policy.polls(),
        policy.cipher_updates(),
        policy.cipher_bytes()
    );
    check_stop(stop)?;
    let shutdown_frame = fixed_shutdown_frame()?;
    // Preallocate the terminal error owner before authentication or output.
    let mut result_slot = Box::new(None);
    // Reserve the terminal owner before authentication or any output.
    let closed_slot = session_pipeline::NativeCustodyReservation::reserve();
    let mut context = prepare_declared_admission(
        AdmissionInput {
            stream,
            login,
            plan,
            policy,
            started,
            auth_deadline,
            whole_deadline,
            buffers: None,
        },
        stop,
    )
    .await?;
    let DeclaredAdmission {
        owner, declared, ..
    } = &mut context;
    let window = declared.window;
    let cancellation = &declared.cancellation;
    // Authentication and ACK are supervised internally over borrowed state;
    // this owner-bearing future must not be wrapped in another supervisor.
    let transferred = session_pipeline::run_bounded(
        owner,
        configuration,
        bootstrap,
        membership,
        resumed,
        maximum_bootstrap_bytes,
        session_pipeline::NativeTiming {
            stop,
            auth_deadline: window.auth_deadline(),
        },
    )
    .await;
    let (connection, _verified_uuid) = match transferred {
        Ok(value) => value,
        Err(session_pipeline::NativeFinishFailure::Admission(error)) => {
            eprintln!(
                "Original login diagnostic stage=bounded-session-transfer category={}",
                session_pipeline::admission_category(error)
            );
            return Err(LaunchError::Runtime(
                "sealed bounded session transfer rejected",
            ));
        }
        Err(session_pipeline::NativeFinishFailure::Unstarted(custody)) => {
            return Err(LaunchError::UnstartedNative(custody));
        }
    };
    // Clone readonly witnesses before poll can fail closed and drop the transport.
    let Some(transport) = connection.transport() else {
        *result_slot = Some(LaunchError::Runtime("transport missing"));
        let host = connection.detach_closed();
        let closed_slot = closed_slot.retain(session_pipeline::ClosedNativeCustody::new(
            host,
            None,
            result_slot,
        ));
        return Err(LaunchError::ClosedNative(closed_slot));
    };
    let usage_witness = transport.usage_witness();
    let failure_witness = transport.failure_witness();
    // Preallocate error custody before driving; the native pair moves exactly
    // once from this exact transport and is never authentication evidence.
    let taken = transport.take_terminal_custody();
    if taken.is_none() {
        *result_slot = Some(LaunchError::Runtime("native terminal custody unavailable"));
        let host = connection.detach_closed();
        let closed_slot = closed_slot.retain(session_pipeline::ClosedNativeCustody::new(
            host,
            taken,
            result_slot,
        ));
        return Err(LaunchError::ClosedNative(closed_slot));
    }
    let (connection, result) = drive_connection(
        connection,
        window.started(),
        window.whole_deadline(),
        stop,
        || {
            let (operation, category) = failure_witness.labels();
            if let Some(usage) = usage_witness.get() {
                eprintln!(
                    "Original transport diagnostic operation={} category={} usage=last-observed incoming_updates={} incoming_bytes={} outgoing_updates={} outgoing_bytes={}",
                    operation, category, usage.incoming().updates(), usage.incoming().bytes(),
                    usage.outgoing().updates(), usage.outgoing().bytes(),
                );
            } else {
                eprintln!("Original transport diagnostic operation={} category={} usage=unavailable", operation, category);
            }
        },
    )
    .await;
    let (connection, result) = quiesce_connection(
        connection,
        window.whole_deadline(),
        &shutdown_frame,
        result,
        stop,
        cancellation,
    )
    .await;
    *result_slot = result.err();
    let host = connection.detach_closed();
    // `transferred` can retain a borrow of `context` until its destructor.
    // Scope exit drops it first, then the admission owner, after the detached
    // host and native custody have moved into the return value.
    let closed_slot = closed_slot.retain(session_pipeline::ClosedNativeCustody::new(
        host,
        taken,
        result_slot,
    ));
    Err(LaunchError::ClosedNative(closed_slot))
}

/// Drive an already admitted connection without taking over its authority.
/// Every run outcome returns the complete same typed connection for terminal
/// handling. Neither a protocol failure nor cancellation retires its model.
pub(crate) async fn drive_connection<T, A, F>(
    mut connection: ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    started: Instant,
    whole_deadline: Instant,
    stop: Option<&Cancellation>,
    report_transport_failure: F,
) -> (
    ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    Result<(), LaunchError>,
)
where
    T: ironleaf_java::driver::BoundedTransport,
    A: ironleaf_host::session_authority::SessionAuthority,
    F: Fn(),
{
    let policy = connection.bootstrap().policy();
    let play_deadline = whole_deadline - Duration::from_secs(policy.terminal_seconds());
    let result = async {
        let deadline_ns = u64::try_from(whole_deadline.duration_since(started).as_nanos())
            .map_err(|_| LaunchError::Runtime("scheduler deadline overflow"))?;
        let mut scheduler = SessionTickDriver::new(0, deadline_ns, 50_000_000)
            .map_err(|_| LaunchError::Runtime("finite scheduler rejected"))?;
        eprintln!(
            "{}",
            crate::session_diagnostics::line(
                "session-entered",
                None,
                connection.observation(),
                connection.diagnostics()
            )
        );
        for _ in 0..policy.polls() {
            if stop.is_some_and(Cancellation::is_cancelled) {
                eprintln!(
                    "{}",
                    crate::session_diagnostics::line(
                        "development-stop",
                        None,
                        connection.observation(),
                        connection.diagnostics()
                    )
                );
                return Ok(());
            }
            if Instant::now() >= play_deadline.min(connection.work_deadline()) {
                eprintln!(
                    "{}",
                    crate::session_diagnostics::line(
                        "play-deadline",
                        None,
                        connection.observation(),
                        connection.diagnostics()
                    )
                );
                return Ok(());
            }
            fresh(whole_deadline)?;
            let before = (connection.observation(), connection.diagnostics());
            let progress = connection.poll().map_err(|error| {
                eprintln!(
                    "{}",
                    crate::session_diagnostics::line(
                        "poll-refused",
                        Some(&error),
                        connection.observation(),
                        connection.diagnostics()
                    )
                );
                report_transport_failure();
                LaunchError::Runtime("bounded connection refused; see session diagnostic")
            })?;
            let after = (connection.observation(), connection.diagnostics());
            if crate::session_diagnostics::changed(before, after) {
                eprintln!(
                    "{}",
                    crate::session_diagnostics::line("progress", None, after.0, after.1)
                );
            }
            match progress {
                DiagnosticProgress::Closed | DiagnosticProgress::Quiesced => return Ok(()),
                DiagnosticProgress::Pending
                | DiagnosticProgress::Input
                | DiagnosticProgress::Output => {}
            }
            let elapsed_ns = u64::try_from(started.elapsed().as_nanos())
                .map_err(|_| LaunchError::Runtime("scheduler timestamp overflow"))?;
            let ready = connection.scheduling_ready();
            let decision = scheduler
                .poll(
                    elapsed_ns,
                    ready,
                    connection.bootstrap().gameplay().ground_tick(),
                )
                .map_err(|_| LaunchError::Runtime("session scheduler refused"))?;
            if decision == TickDecision::Expired {
                return Err(LaunchError::Runtime("original deadline expired"));
            }
            if matches!(decision, TickDecision::Ready(_))
                && connection.bootstrap().ready_for_actions()
                && connection.bootstrap().queued_bootstrap() == 0
                && connection.bootstrap().gameplay().queued_outputs() == 0
            {
                fresh(whole_deadline)?;
                match connection.tick() {
                    Ok(_) => {}
                    Err(DiagnosticError::Bootstrap(BootstrapError::OutputPending)) => {}
                    Err(error) => {
                        eprintln!(
                            "{}",
                            crate::session_diagnostics::line(
                                "tick-refused",
                                Some(&error),
                                connection.observation(),
                                connection.diagnostics()
                            )
                        );
                        return Err(LaunchError::Runtime("bounded model tick rejected"));
                    }
                }
            }
            let wake_at_ns = match decision {
                TickDecision::Wait { wake_at_ns } => wake_at_ns,
                TickDecision::Ready(batch) => batch.wake_at_ns,
                TickDecision::Expired => {
                    return Err(LaunchError::Runtime("original deadline expired"));
                }
            };
            let pause = Duration::from_nanos(wake_at_ns)
                .saturating_sub(started.elapsed())
                .min(whole_deadline.saturating_duration_since(Instant::now()))
                .min(PAUSE);
            tokio::time::sleep(pause).await;
        }
        eprintln!(
            "{}",
            crate::session_diagnostics::line(
                "session-poll-limit",
                None,
                connection.observation(),
                connection.diagnostics()
            )
        );
        Err(LaunchError::Runtime("whole-session poll budget exhausted"))
    }
    .await;
    (connection, result)
}

#[cfg(test)]
async fn finish_connection<T: ironleaf_java::driver::BoundedTransport>(
    connection: ironleaf_host::diagnostic_connection::BoundedConnection<T>,
    whole_deadline: Instant,
    shutdown_frame: &[u8],
    result: Result<(), LaunchError>,
    stop: Option<&Cancellation>,
    cancellation: &Cancellation,
    verified_uuid: [u8; 16],
) -> Result<
    (
        ironleaf_host::session_custody::SessionCustody,
        Result<(), LaunchError>,
    ),
    ironleaf_host::diagnostic_connection::TerminalSessionFailure<T>,
> {
    let (connection, result) = quiesce_connection(
        connection,
        whole_deadline,
        shutdown_frame,
        result,
        stop,
        cancellation,
    )
    .await;
    let custody = terminal_custody(connection, verified_uuid)?;
    Ok((custody, result))
}

/// Output drain and transport close preserve typed authority on every outcome.
/// A drained/closed connection is not a resident-release or checkpoint receipt.
pub(crate) async fn quiesce_connection<T, A>(
    mut connection: ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    whole_deadline: Instant,
    shutdown_frame: &[u8],
    mut result: Result<(), LaunchError>,
    stop: Option<&Cancellation>,
    cancellation: &Cancellation,
) -> (
    ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    Result<(), LaunchError>,
)
where
    T: ironleaf_java::driver::BoundedTransport,
    A: ironleaf_host::session_authority::SessionAuthority,
{
    if stop.is_some_and(Cancellation::is_cancelled) && !connection.observation().play_started {
        connection.close();
        cancellation.cancel();
        return (connection, result);
    }
    // At most one second inside the existing three-second terminal window;
    // no reads/ticks/new control requests, and no fabricated final packet.
    let drain_deadline = (Instant::now() + std::time::Duration::from_secs(1))
        .min(whole_deadline - std::time::Duration::from_secs(2));
    let mut output_drained = false;
    if !connection.is_closed() {
        for _ in 0..MAXIMUM_POLLS {
            if Instant::now() >= drain_deadline {
                break;
            }
            match connection.poll_quiesce() {
                Ok(DiagnosticProgress::Quiesced) => {
                    output_drained = true;
                    break;
                }
                Ok(DiagnosticProgress::Closed) => break,
                Ok(_) => {
                    tokio::time::sleep(
                        PAUSE.min(drain_deadline.saturating_duration_since(Instant::now())),
                    )
                    .await
                }
                Err(_) => break,
            }
        }
    }
    if result.is_ok() && !output_drained {
        result = Err(LaunchError::Runtime(
            "terminal retained output drain unconfirmed",
        ));
    }
    let mut final_frame_drained = false;
    if output_drained && !connection.is_closed() {
        for _ in 0..MAXIMUM_POLLS {
            if Instant::now() >= drain_deadline {
                break;
            }
            match connection.poll_shutdown_frame(shutdown_frame) {
                Ok(true) => {
                    final_frame_drained = true;
                    break;
                }
                Ok(false) => {
                    tokio::time::sleep(
                        PAUSE.min(drain_deadline.saturating_duration_since(Instant::now())),
                    )
                    .await
                }
                Err(_) => break,
            }
        }
    }
    if result.is_ok() && !final_frame_drained {
        result = Err(LaunchError::Runtime(
            "final disconnect frame drain unconfirmed",
        ));
    }
    // Actual output count is not peer receipt, world save or worker cleanup.
    connection.close();
    cancellation.cancel();
    (connection, result)
}

#[cfg(test)]
fn terminal_custody<T: ironleaf_java::driver::BoundedTransport>(
    connection: ironleaf_host::diagnostic_connection::BoundedConnection<T>,
    identity: [u8; 16],
) -> Result<
    ironleaf_host::session_custody::SessionCustody,
    ironleaf_host::diagnostic_connection::TerminalSessionFailure<T>,
> {
    match connection.close_into_session_parts() {
        Ok(parts) => {
            Ok(ironleaf_host::session_custody::SessionCustody::from_motion_parts(parts, identity))
        }
        Err(failure) => Err(failure),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_host::diagnostic_connection::BoundedConnection;
    use ironleaf_java::driver::{
        BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult,
    };
    use std::{
        cell::Cell,
        future::Future,
        pin::pin,
        rc::Rc,
        task::{Context, Poll, Waker},
    };
    struct Mock(Rc<Cell<usize>>);
    impl Drop for Mock {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    impl CandidateTransport for Mock {
        fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
            Err(TransportFault)
        }
        fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
            Err(TransportFault)
        }
    }
    impl BoundedTransport for Mock {
        fn stage_shutdown(&mut self, _: &[u8]) -> Result<(), TransportFault> {
            Err(TransportFault)
        }
        fn write_shutdown(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
            Err(TransportFault)
        }
        fn begin_play(&mut self) -> Result<(), TransportFault> {
            Err(TransportFault)
        }
        fn before_action(&mut self) -> Result<(), TransportFault> {
            Err(TransportFault)
        }
    }
    #[test]
    fn development_stop_in_configuration_closes_without_io_and_preserves_prior_refusal()
    -> Result<(), String> {
        for prior in [Ok(()), Err(LaunchError::Runtime("prior protocol refusal"))] {
            let (configuration, bootstrap) = crate::assembly::assemble()?;
            let snapshot = bootstrap
                .gameplay()
                .host()
                .editor()
                .prepare_checkpoint()
                .map_err(|e| format!("{e:?}"))?;
            let drops = Rc::new(Cell::new(0));
            let deadline = Instant::now() + Duration::from_secs(30);
            let connection = BoundedConnection::new_bounded(
                Mock(drops.clone()),
                configuration,
                bootstrap,
                deadline,
            )
            .map_err(|e| format!("{e:?}"))?;
            let stop = Cancellation::new();
            stop.cancel();
            let native_cancel = Cancellation::new();
            let expected = if prior.is_ok() {
                None
            } else {
                Some("prior protocol refusal")
            };
            // The immediate stop path can be polled directly without a Tokio
            // runtime, timer, socket, thread or native implementation.
            let mut future = pin!(finish_connection(
                connection,
                deadline,
                &[],
                prior,
                Some(&stop),
                &native_cancel,
                [1; 16],
            ));
            let Poll::Ready(result) = future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            else {
                return Err("configuration stop waited instead of closing".into());
            };
            let (editor, result) = result.map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                result,
                expected.map_or(Ok(()), |message| Err(LaunchError::Runtime(message)))
            );
            assert_eq!(
                editor
                    .editor()
                    .prepare_checkpoint()
                    .map_err(|e| format!("{e:?}"))?,
                snapshot
            );
            assert!(native_cancel.is_cancelled());
            assert_eq!(drops.get(), 1);
        }
        Ok(())
    }
}
