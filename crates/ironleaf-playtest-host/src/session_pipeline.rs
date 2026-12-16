//! Original bounded same-socket encrypted playtest orchestration.
//! Construction performs no listener enablement or host/runtime qualification.
//! This module uses actual sealed service custody; no identity or cleanup factory.
#![cfg(feature = "native-http")]
use ironleaf_auth_admission_candidate::{
    AdmissionError, BoundedSessionOwner, ConnectionAdmissionOwner,
};
use ironleaf_host::candidate_bootstrap::CandidateBootstrap;
use ironleaf_host::diagnostic_connection::GuardedConfigurationPlan;
use ironleaf_java::{
    configuration_exchange::ConfigurationExchange,
    driver::{CandidateTransport, ReadResult, TransportFault, WriteResult},
    login::{self, ClientboundLogin, LoginLimits, Properties, Property, ServerboundLogin},
};
use ironleaf_wire::frame::{
    FrameLimits, decode_compressed, decode_uncompressed, encode_compressed, encode_uncompressed,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

pub use crate::session_loop::{ControlledConnectionOutcome, DeclaredAdmission};

const SEGMENT: usize = 4096;
static NEXT_CONNECTION_GENERATION: AtomicU64 = AtomicU64::new(1);

// Process-local and never reused, including after a failed handoff. This is not
// a persistent epoch, a subscriber identity, or a proof of Play readiness.
fn allocate_generation(counter: &AtomicU64) -> Result<u64, AdmissionError> {
    let mut current = counter.load(Ordering::Relaxed);
    loop {
        let next = current.checked_add(1).ok_or(AdmissionError::Exhausted)?;
        if current == 0 {
            return Err(AdmissionError::Exhausted);
        }
        match counter.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Ok(current),
            Err(observed) => current = observed,
        }
    }
}

#[cfg(test)]
mod connection_generation_tests {
    use super::*;

    #[test]
    fn prepared_storage_is_bounded_and_returns_occupied_value() -> Result<(), &'static str> {
        let mut slot = PreparedStorage::<u64>::try_reserve().map_err(|_| "reserve")?;
        assert!(
            slot.values
                .capacity()
                .checked_mul(std::mem::size_of::<u64>())
                .is_some_and(|bytes| bytes <= MAX_PREPARED_STORAGE_BYTES)
        );
        let capacity = slot.values.capacity();
        assert!(slot.get().is_none());
        slot.insert(17).map_err(|_| "first insert")?;
        assert_eq!(slot.insert(19), Err(19));
        assert_eq!(slot.get(), Some(&17));
        *slot.get_mut().ok_or("lost value")? = 23;
        assert_eq!(slot.get(), Some(&23));
        assert_eq!(slot.values.capacity(), capacity);
        assert_eq!(slot.values.len(), 1);
        assert!(PreparedStorage::<u64>::try_reserve_with_limit(7).is_err());
        Ok(())
    }

    #[test]
    fn prepared_slot_refuses_unreserved_and_taken_storage() -> Result<(), &'static str> {
        struct Script;
        impl CandidateTransport for Script {
            fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
                Ok(ReadResult::Pending)
            }
            fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
                Ok(WriteResult::Pending)
            }
        }
        impl ironleaf_java::driver::BoundedTransport for Script {
            fn begin_play(&mut self) -> Result<(), TransportFault> {
                Ok(())
            }
            fn before_action(&mut self) -> Result<(), TransportFault> {
                Ok(())
            }
        }
        let mut slot = ConfigPhaseSlot::<'static, Script>::try_reserve().map_err(|_| "reserve")?;
        assert!(slot.prepared_vacant());
        assert!(ConfigPhaseSlot::<'static, Script>::try_reserve_with_limit(0).is_err());
        let phase_bytes = slot
            .phase
            .capacity()
            .checked_mul(std::mem::size_of::<Option<ConfigOnlyPhase<'static, Script>>>())
            .ok_or("overflow")?;
        let prepared_bytes = slot
            .prepared
            .as_ref()
            .ok_or("missing storage")?
            .values
            .capacity()
            .checked_mul(std::mem::size_of::<ConfigOnlyPreattached<'static, Script>>())
            .ok_or("overflow")?;
        assert!(
            phase_bytes
                .checked_add(prepared_bytes)
                .is_some_and(|bytes| bytes <= MAX_PREPARED_STORAGE_BYTES)
        );
        let retained = slot.take_vacant_prepared().ok_or("missing storage")?;
        assert!(!slot.prepared_vacant());
        assert!(slot.take_vacant_prepared().is_none());
        assert!(retained.get().is_none());
        slot.prepared = Some(retained);
        assert!(slot.prepared_vacant());
        Ok(())
    }

    #[test]
    fn prepared_storage_cancel_and_refusal_do_not_grow_or_consume_value() -> Result<(), &'static str>
    {
        let mut storage = PreparedStorage::<u64>::try_reserve().map_err(|_| "reserve")?;
        let capacity = storage.values.capacity();
        // Cancellation before the handoff never inserts into the reserved slot.
        assert!(storage.can_insert());
        assert!(storage.get().is_none());
        assert_eq!(storage.values.capacity(), capacity);
        storage.insert(5).map_err(|_| "first insert")?;
        assert!(!storage.can_insert());
        assert_eq!(storage.insert(9), Err(9));
        assert_eq!(storage.get(), Some(&5));
        assert_eq!(storage.values.capacity(), capacity);
        Ok(())
    }

    #[test]
    fn generation_never_wraps_or_reuses_after_exhaustion() -> Result<(), AdmissionError> {
        let counter = AtomicU64::new(u64::MAX - 1);
        assert_eq!(allocate_generation(&counter)?, u64::MAX - 1);
        assert!(allocate_generation(&counter).is_err());
        assert!(allocate_generation(&counter).is_err());
        assert!(allocate_generation(&AtomicU64::new(0)).is_err());
        Ok(())
    }

    #[test]
    fn seal_identity_check_refuses_wrong_identity_or_zero_generation() {
        let seal = AuthenticatedConnectionSeal {
            uuid: [7; 16],
            generation: 5,
            play_entered: false,
        };
        assert!(seal.check_identity([7; 16]).is_ok());
        assert_eq!(seal.check_identity([8; 16]), Err(AdmissionError::Mismatch));
        let zero = AuthenticatedConnectionSeal {
            uuid: [7; 16],
            generation: 0,
            play_entered: false,
        };
        assert_eq!(zero.check_identity([7; 16]), Err(AdmissionError::Mismatch));
    }

    #[test]
    fn concurrent_allocations_are_distinct() -> Result<(), AdmissionError> {
        let counter = AtomicU64::new(1);
        let mut generations = std::thread::scope(|scope| {
            let mut threads = Vec::new();
            for _ in 0..8 {
                threads.push(scope.spawn(|| allocate_generation(&counter)));
            }
            let mut values = Vec::new();
            for thread in threads {
                values.push(thread.join().map_err(|_| AdmissionError::Input)??);
            }
            Ok::<_, AdmissionError>(values)
        })?;
        generations.sort_unstable();
        assert_eq!(generations, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(allocate_generation(&counter)?, 9);
        Ok(())
    }
}

// This moves only with the transport that owns the authenticated session.
// Login acknowledgment establishes neither configuration nor Play readiness.
struct AuthenticatedConnectionSeal {
    uuid: [u8; 16],
    generation: u64,
    play_entered: bool,
}
impl AuthenticatedConnectionSeal {
    fn issue(session: &BoundedSessionOwner<'_>) -> Result<Self, AdmissionError> {
        Ok(Self {
            uuid: session.uuid()?,
            generation: allocate_generation(&NEXT_CONNECTION_GENERATION)?,
            play_entered: false,
        })
    }

    fn check_identity(&self, identity: [u8; 16]) -> Result<(), AdmissionError> {
        if self.generation == 0 || self.uuid != identity {
            return Err(AdmissionError::Mismatch);
        }
        Ok(())
    }
    fn check(&self, session: &BoundedSessionOwner<'_>) -> Result<(), AdmissionError> {
        if self.generation == 0 {
            return Err(AdmissionError::Mismatch);
        }
        self.check_identity(session.uuid()?)
    }
}
// Explicit first-slice NoCompression framing; compressed sessions opt in via threshold.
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
fn acknowledged_prefix_with_compression(
    bytes: &[u8],
    compression_threshold: Option<usize>,
) -> Result<Option<usize>, AdmissionError> {
    let Some(threshold) = compression_threshold else {
        return acknowledged_prefix(bytes);
    };
    let Some(packet) =
        decode_compressed(bytes, threshold, framing()).map_err(|_| AdmissionError::Input)?
    else {
        return Ok(None);
    };
    if !matches!(
        login::decode_serverbound(packet.id, &packet.payload, login_limits())
            .map_err(|_| AdmissionError::Input)?,
        ServerboundLogin::Acknowledged
    ) {
        return Err(AdmissionError::Mismatch);
    }
    Ok(Some(packet.consumed))
}
#[path = "native_output_custody.rs"]
pub(crate) mod native_output_custody;
#[path = "shared_config_terminal.rs"]
pub(crate) mod shared_config_terminal;

// Inline optional fields avoid allocating while custody is being detached.
// Constructors below maintain at most one populated branch.
struct ClosedNativeOutput {
    captured: Option<native_output_custody::NativeOutputState>,
    unavailable: Option<(native_output_custody::NativeOutputReceiver, Option<u64>)>,
}
/// Opaque owner for a preallocated custody slot. No mutable slot access is
/// exposed to callers; an empty slot is reserved only before authentication.
#[derive(Debug)]
pub struct NativeCustodySlot<T> {
    value: Box<Option<T>>,
}
pub(crate) struct NativeCustodyReservation<T> {
    value: Box<Option<T>>,
}
impl<T> NativeCustodyReservation<T> {
    pub(crate) fn reserve() -> Self {
        Self {
            value: Box::new(None),
        }
    }
    pub(crate) fn retain(mut self, value: T) -> NativeCustodySlot<T> {
        *self.value = Some(value);
        NativeCustodySlot { value: self.value }
    }
}
impl<T> NativeCustodySlot<T> {
    pub(crate) fn get_mut(&mut self) -> Option<&mut T> {
        self.value.as_mut().as_mut()
    }
    pub(crate) fn same_slot(&self, other: &Self) -> bool {
        core::ptr::eq(self.value.as_ref(), other.value.as_ref())
    }
    pub fn retained(&self) -> Option<&T> {
        self.value.as_ref().as_ref()
    }
    pub(crate) fn into_inner(mut self) -> Option<T> {
        self.value.take()
    }
}

/// Moved once from the exact transport; metadata is historical, not authority.
#[must_use = "native receiver and resolver must remain in custody"]
pub struct TakenNativeCustody {
    receiver: native_output_custody::NativeOutputReceiver,
    resolver: ironleaf_host::diagnostic_connection::HostTerminalResolver,
    generation: Option<u64>,
    identity: Option<[u8; 16]>,
    close_identity: Option<ironleaf_auth_admission_candidate::NativeSessionIdentity>,
}
impl TakenNativeCustody {
    pub(crate) fn matches_configuration<T: ironleaf_java::driver::BoundedTransport>(
        &self,
        core: &ironleaf_host::diagnostic_connection::ConfigurationOnly<T>,
    ) -> bool {
        self.generation.is_some_and(|generation| generation != 0)
            && self.identity.is_some()
            && core.matches_terminal_resolver(&self.resolver)
    }
    pub(crate) fn matches_config_core<T: ironleaf_java::driver::BoundedTransport>(
        &self,
        core: &ConfigCore<T>,
    ) -> bool {
        self.generation.is_some_and(|generation| generation != 0)
            && self.identity.is_some()
            && core.matches_terminal_resolver(&self.resolver)
    }
    pub(crate) fn matches_resident(
        &self,
        resident: &crate::survival_session::ResidentSurvivalSession,
    ) -> bool {
        self.identity
            .is_some_and(|identity| resident.matches_session_identity(identity))
    }
}
pub use crate::controlled_resident_loop::{ConfigOnlyPreattached, ConfigOnlyResultSlot};
/// Native admission before the fenced handoff may refuse without a bundle;
/// after the handoff boundary, the actual unstarted host and native pair stay
/// together. The authority type may retain a resident borrow.
#[must_use = "unstarted native custody must remain owned"]
pub struct UnstartedNativeCustody<A: ironleaf_host::session_authority::SessionAuthority> {
    host: ironleaf_host::diagnostic_connection::FrozenUnstartedHost<A>,
    taken: Option<TakenNativeCustody>,
    preauth_resolver: Option<ironleaf_host::diagnostic_connection::HostTerminalResolver>,
    reason: Option<AdmissionError>,
    login_frame: Vec<u8>,
    login_written: usize,
    credit_snapshot: Option<(usize, usize)>,
}
impl<A: ironleaf_host::session_authority::SessionAuthority> std::fmt::Debug
    for UnstartedNativeCustody<A>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnstartedNativeCustody")
            .field("retained_counts", &self.host.retained_counts())
            .field(
                "pair_retained",
                &(self.taken.is_some() || self.preauth_resolver.is_some()),
            )
            .field(
                "pair_matches",
                &(self
                    .taken
                    .as_ref()
                    .is_some_and(|taken| self.host.matches_terminal_resolver(&taken.resolver))
                    || self
                        .preauth_resolver
                        .as_ref()
                        .is_some_and(|resolver| self.host.matches_terminal_resolver(resolver))),
            )
            .field("reason", &self.reason)
            .field("login_frame_len", &self.login_frame.len())
            .field("login_written", &self.login_written)
            .field("credit_snapshot", &self.credit_snapshot)
            .finish_non_exhaustive()
    }
}
/// The real configuration and controlled construction stage remain owned on refusal.
#[must_use]
pub struct ControlledBootstrapCustody<A: ironleaf_host::session_authority::SessionAuthority> {
    configuration: ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    expected_configuration: GuardedPlanStorage,
    stage: ControlledBootstrapStage<A>,
    credits_cells: usize,
    credits_comparisons: usize,
}
enum ControlledBootstrapStage<A: ironleaf_host::session_authority::SessionAuthority> {
    BindingRefused(A),
    Constructor(Box<ironleaf_host::candidate_bootstrap::ControlledBootstrapFailure<A>>),
}
impl<A: ironleaf_host::session_authority::SessionAuthority> std::fmt::Debug
    for ControlledBootstrapCustody<A>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut debug = f.debug_struct("ControlledBootstrapCustody");
        debug
            .field(
                "configuration_initial",
                &self.configuration.is_initial_output_boundary(),
            )
            .field("maximum_bytes", &self.plan.limits.maximum_bytes)
            .field(
                "expected_configuration_lengths",
                &self
                    .expected_configuration
                    .0
                    .first()
                    .map(GuardedConfigurationPlan::retained_lengths),
            )
            .field("credits_cells", &self.credits_cells)
            .field("credits_comparisons", &self.credits_comparisons);
        match &self.stage {
            ControlledBootstrapStage::BindingRefused(authority) => {
                debug.field("binding_refused_policy", &authority.policy().label());
            }
            ControlledBootstrapStage::Constructor(failure) => {
                debug.field("constructor_refusal", failure);
            }
        }
        debug.finish_non_exhaustive()
    }
}
#[must_use]
pub struct ControlledPreAuthorityCustody {
    configuration: ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    arm: Option<crate::controlled_resident_loop::ReleaseArm>,
    expected_configuration: Option<GuardedConfigurationPlan>,
    retained_guarded_storage: Option<GuardedPlanStorage>,
    purpose: ControlledPurpose,
    error: AdmissionError,
    credits_cells: usize,
    credits_comparisons: usize,
}
pub(crate) fn retain_controlled_pre_authority(
    configuration: ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    arm: Option<crate::controlled_resident_loop::ReleaseArm>,
    purpose: ControlledPurpose,
    error: AdmissionError,
    credits: &ironleaf_integration::section_projection::ProjectionCredits,
) -> ControlledPreAuthorityCustody {
    ControlledPreAuthorityCustody {
        configuration,
        plan,
        arm,
        expected_configuration: None,
        retained_guarded_storage: None,
        purpose,
        error,
        credits_cells: credits.cells,
        credits_comparisons: credits.comparisons,
    }
}
impl std::fmt::Debug for ControlledPreAuthorityCustody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControlledPreAuthorityCustody")
            .field(
                "configuration_initial",
                &self.configuration.is_initial_output_boundary(),
            )
            .field("arm_retained", &self.arm.is_some())
            .field(
                "guarded_storage_retained",
                &self.retained_guarded_storage.is_some(),
            )
            .field("purpose", &self.purpose)
            .field(
                "expected_configuration",
                &self
                    .expected_configuration
                    .as_ref()
                    .map(GuardedConfigurationPlan::retained_lengths),
            )
            .field("error", &self.error)
            .field("credits_cells", &self.credits_cells)
            .field("credits_comparisons", &self.credits_comparisons)
            .field("maximum_bytes", &self.plan.limits.maximum_bytes)
            .finish_non_exhaustive()
    }
}
#[must_use]
pub struct ControlledArmBorrowCustody<'r> {
    configuration: ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    expected_configuration: GuardedPlanStorage,
    failure: crate::survival_session::ResidentArmBorrowFailure<'r>,
    credits_cells: usize,
    credits_comparisons: usize,
}
impl std::fmt::Debug for ControlledArmBorrowCustody<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControlledArmBorrowCustody")
            .field(
                "configuration_initial",
                &self.configuration.is_initial_output_boundary(),
            )
            .field("maximum_bytes", &self.plan.limits.maximum_bytes)
            .field(
                "expected_configuration_lengths",
                &self
                    .expected_configuration
                    .0
                    .first()
                    .map(GuardedConfigurationPlan::retained_lengths),
            )
            .field("failure_error", &self.failure.error())
            .field("failure_stage", &self.failure.stage())
            .field("credits_cells", &self.credits_cells)
            .field("credits_comparisons", &self.credits_comparisons)
            .finish_non_exhaustive()
    }
}
pub enum ControlledFinishFailure<'a, 'r, A: ironleaf_host::session_authority::SessionAuthority> {
    ConfigurationRetained(ConfigOnlyResultSlot<'r, BoundedEncryptedTransport<'a>>),
    /// The outer caller still owns the phase slot; this carries no authority.
    ConfigurationCompleted,
    PreAuthority(NativeCustodySlot<ControlledPreAuthorityCustody>),
    ArmBorrow(NativeCustodySlot<ControlledArmBorrowCustody<'r>>),
    Unstarted(NativeCustodySlot<UnstartedNativeCustody<A>>),
    Bootstrap(NativeCustodySlot<ControlledBootstrapCustody<A>>),
}
impl<A: ironleaf_host::session_authority::SessionAuthority> std::fmt::Debug
    for ControlledFinishFailure<'_, '_, A>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConfigurationRetained(_) => {
                f.write_str("ConfigurationRetained { custody: retained }")
            }
            Self::ConfigurationCompleted => {
                f.write_str("ConfigurationCompleted { outer_slot: held }")
            }
            Self::PreAuthority(custody) => f.debug_tuple("PreAuthority").field(custody).finish(),
            Self::ArmBorrow(custody) => f.debug_tuple("ArmBorrow").field(custody).finish(),
            Self::Unstarted(custody) => f.debug_tuple("Unstarted").field(custody).finish(),
            Self::Bootstrap(custody) => f.debug_tuple("Bootstrap").field(custody).finish(),
        }
    }
}
pub enum NativeFinishFailure<A: ironleaf_host::session_authority::SessionAuthority> {
    Admission(AdmissionError),
    Unstarted(NativeCustodySlot<UnstartedNativeCustody<A>>),
}
impl<A: ironleaf_host::session_authority::SessionAuthority> From<AdmissionError>
    for NativeFinishFailure<A>
{
    fn from(error: AdmissionError) -> Self {
        Self::Admission(error)
    }
}
fn retain_pre_auth<A: ironleaf_host::session_authority::SessionAuthority>(
    configuration: ConfigurationExchange,
    bootstrap: CandidateBootstrap<A>,
    fence: ironleaf_host::diagnostic_connection::HostTerminalFence,
    resolver: ironleaf_host::diagnostic_connection::HostTerminalResolver,
    plan: Option<GuardedConfigurationPlan>,
    error: AdmissionError,
    slot: NativeCustodyReservation<UnstartedNativeCustody<A>>,
) -> NativeFinishFailure<A> {
    let slot = slot.retain(retain_pre_auth_custody(
        configuration,
        bootstrap,
        fence,
        resolver,
        plan,
        error,
    ));
    NativeFinishFailure::Unstarted(slot)
}
fn retain_pre_auth_custody<A: ironleaf_host::session_authority::SessionAuthority>(
    configuration: ConfigurationExchange,
    bootstrap: CandidateBootstrap<A>,
    fence: ironleaf_host::diagnostic_connection::HostTerminalFence,
    resolver: ironleaf_host::diagnostic_connection::HostTerminalResolver,
    plan: Option<GuardedConfigurationPlan>,
    error: AdmissionError,
) -> UnstartedNativeCustody<A> {
    let tail = ironleaf_host::diagnostic_connection::RetainedLoginTail::new([0; SEGMENT], 0, 0);
    let host = ironleaf_host::diagnostic_connection::FrozenUnstartedHost::retain_unstarted(
        configuration,
        bootstrap,
        plan,
        fence,
        tail,
    );
    UnstartedNativeCustody {
        host,
        taken: None,
        preauth_resolver: Some(resolver),
        reason: Some(error),
        login_frame: Vec::new(),
        login_written: 0,
        credit_snapshot: None,
    }
}
impl<A: ironleaf_host::session_authority::SessionAuthority> std::fmt::Debug
    for NativeFinishFailure<A>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Admission(error) => f.debug_tuple("Admission").field(error).finish(),
            Self::Unstarted(value) => f.debug_tuple("Unstarted").field(value).finish(),
        }
    }
}
/// Private model/output custody; no settlement, writer, or client receipt.
#[must_use = "unresolved native custody must remain owned"]
pub struct ClosedNativeCustody {
    host: ironleaf_host::diagnostic_connection::FrozenClosedHost,
    native: ClosedNativeOutput,
    _resolver: Option<ironleaf_host::diagnostic_connection::HostTerminalResolver>,
    _identity: Option<[u8; 16]>,
    result: Box<Option<crate::launch::LaunchError>>,
    pair_matches: bool,
}
pub(crate) struct RegionCheckpointParts {
    pub(crate) parts: ironleaf_integration::fractional_survival::FractionalSessionParts,
    pub(crate) selected_slot: u8,
    pub(crate) rotation: [f32; 2],
    pub(crate) wear_totals: (u64, u64),
    pub(crate) player_uuid: [u8; 16],
    pub(crate) session_error: Option<crate::launch::LaunchError>,
}
#[derive(Debug)]
pub(crate) enum RegionCheckpointExtractError {
    Unsupported(Box<ClosedNativeCustody>),
    Retirement(Box<ironleaf_integration::fractional_survival::FractionalRetirementFailure>),
}
impl ClosedNativeCustody {
    pub(crate) fn new(
        host: ironleaf_host::diagnostic_connection::FrozenClosedHost,
        taken: Option<TakenNativeCustody>,
        result: Box<Option<crate::launch::LaunchError>>,
    ) -> Self {
        let (native, resolver, identity, pair_matches) = match taken {
            Some(TakenNativeCustody {
                receiver,
                resolver,
                generation,
                identity,
                close_identity: _,
            }) => {
                let pair_matches = host.matches_terminal_resolver(&resolver);
                let native = match generation {
                    Some(value) => match receiver.take(value) {
                        Ok(state) => ClosedNativeOutput {
                            captured: Some(state),
                            unavailable: None,
                        },
                        Err(receiver) => ClosedNativeOutput {
                            captured: None,
                            unavailable: Some((receiver, generation)),
                        },
                    },
                    None => ClosedNativeOutput {
                        captured: None,
                        unavailable: Some((receiver, None)),
                    },
                };
                (native, Some(resolver), identity, pair_matches)
            }
            None => (
                ClosedNativeOutput {
                    captured: None,
                    unavailable: None,
                },
                None,
                None,
                false,
            ),
        };
        Self {
            host,
            native,
            _resolver: resolver,
            _identity: identity,
            result,
            pair_matches,
        }
    }
    pub(crate) fn into_region_checkpoint_parts(
        self,
    ) -> Result<RegionCheckpointParts, RegionCheckpointExtractError> {
        if !self.pair_matches || self._identity.is_none() || !self.host.play_started() {
            return Err(RegionCheckpointExtractError::Unsupported(Box::new(self)));
        }
        let Self {
            host,
            native,
            _resolver,
            _identity,
            result,
            pair_matches,
        } = self;
        let Some(player_uuid) = _identity else {
            return Err(RegionCheckpointExtractError::Unsupported(Box::new(Self {
                host,
                native,
                _resolver,
                _identity,
                result,
                pair_matches,
            })));
        };
        match host.into_region_parts() {
            Ok((parts, selected_slot, rotation, wear_totals)) => Ok(RegionCheckpointParts {
                parts,
                selected_slot,
                rotation,
                wear_totals,
                player_uuid,
                session_error: *result,
            }),
            Err(ironleaf_host::diagnostic_connection::RegionPartsError::Unsupported(host)) => {
                Err(RegionCheckpointExtractError::Unsupported(Box::new(Self {
                    host: *host,
                    native,
                    _resolver,
                    _identity: Some(player_uuid),
                    result,
                    pair_matches,
                })))
            }
            Err(ironleaf_host::diagnostic_connection::RegionPartsError::Retirement(error)) => {
                Err(RegionCheckpointExtractError::Retirement(error))
            }
        }
    }
}
impl std::fmt::Debug for ClosedNativeCustody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let native = if let Some(state) = &self.native.captured {
            (
                true,
                state.has_unknown_outcome(),
                state.retained_segment(),
                state.identity_and_attempt().0,
            )
        } else if let Some((_, generation)) = &self.native.unavailable {
            (false, true, (0, 0), *generation)
        } else {
            (false, true, (0, 0), None)
        };
        f.debug_struct("ClosedNativeCustody")
            .field("host", &self.host)
            .field("native_capture", &native)
            .field("pair_matches", &self.pair_matches)
            .field("session_error", &self.result.is_some())
            .finish_non_exhaustive()
    }
}

pub struct BoundedEncryptedTransport<'a> {
    session: BoundedSessionOwner<'a>,
    login_seal: Option<AuthenticatedConnectionSeal>,
    pending: native_output_custody::NativeOutputWriter,
    terminal_receiver: Cell<
        Option<(
            native_output_custody::NativeOutputReceiver,
            ironleaf_host::diagnostic_connection::HostTerminalResolver,
        )>,
    >,
    pending_writes: usize,
    usage_witness: CipherUsageWitness,
    failure_witness: TransportFailureWitness,
}

impl ironleaf_host::diagnostic_connection::ConfigurationTransportObservation
    for BoundedEncryptedTransport<'_>
{
    type Custody = TakenNativeCustody;

    fn observes_live_custody(&self, custody: &Self::Custody) -> bool {
        let Some(seal) = self.login_seal.as_ref() else {
            return false;
        };
        self.session.check().is_ok()
            && seal.check(&self.session).is_ok()
            && custody.generation == Some(seal.generation)
            && custody.identity == Some(seal.uuid)
    }
}
#[derive(Clone)]
pub struct CipherUsageWitness(
    Rc<Cell<Option<ironleaf_native_offline_candidate::NativeDuplexUsage>>>,
);
impl CipherUsageWitness {
    /// No value means no actual session usage has yet been observed.
    pub fn get(&self) -> Option<ironleaf_native_offline_candidate::NativeDuplexUsage> {
        self.0.get()
    }
    fn reserve() -> Self {
        Self(Rc::new(Cell::new(None)))
    }
    fn initialize(
        &self,
        usage: ironleaf_native_offline_candidate::NativeDuplexUsage,
    ) -> Result<(), AdmissionError> {
        if self.0.get().is_some() {
            return Err(AdmissionError::Mismatch);
        }
        self.0.set(Some(usage));
        Ok(())
    }
    fn update(
        &self,
        usage: ironleaf_native_offline_candidate::NativeDuplexUsage,
    ) -> Result<(), AdmissionError> {
        if self.0.get().is_none() {
            return Err(AdmissionError::Refused);
        }
        self.0.set(Some(usage));
        Ok(())
    }
}
/// First failure survives driver close/drop; fixed labels carry no payload or identity.
#[derive(Clone, Default)]
pub struct TransportFailureWitness(Rc<Cell<Option<TransportFailure>>>);
#[derive(Clone, Copy)]
struct TransportFailure {
    operation: TransportOperation,
    error: AdmissionError,
}
#[derive(Clone, Copy)]
enum TransportOperation {
    ReadCheck,
    ReadPlaintext,
    ReadUsage,
    Write,
    StageShutdown,
    WriteShutdown,
    BeginPlay,
    BeforeAction,
}
impl TransportOperation {
    fn label(self) -> &'static str {
        match self {
            Self::ReadCheck => "read-check",
            Self::ReadPlaintext => "read-plaintext",
            Self::ReadUsage => "read-usage",
            Self::Write => "write",
            Self::StageShutdown => "stage-shutdown",
            Self::WriteShutdown => "write-shutdown",
            Self::BeginPlay => "begin-play",
            Self::BeforeAction => "before-action",
        }
    }
}
impl TransportFailureWitness {
    fn record(&self, operation: TransportOperation, error: AdmissionError) -> TransportFault {
        if self.0.get().is_none() {
            self.0.set(Some(TransportFailure { operation, error }));
        }
        TransportFault
    }
    pub fn labels(&self) -> (&'static str, &'static str) {
        self.0.get().map_or(("none", "none"), |failure| {
            (failure.operation.label(), admission_category(failure.error))
        })
    }
}
impl BoundedEncryptedTransport<'_> {
    // A one-shot move of custody, not a live session validation or Ready proof.
    pub(crate) fn take_terminal_custody(&self) -> Option<TakenNativeCustody> {
        let (receiver, resolver) = self.terminal_receiver.take()?;
        Some(TakenNativeCustody {
            receiver,
            resolver,
            generation: self.login_seal.as_ref().map(|seal| seal.generation),
            identity: self.login_seal.as_ref().map(|seal| seal.uuid),
            close_identity: None,
        })
    }
    /// Move terminal custody only after rechecking the actual seal against the
    /// same live session. Failure leaves the native receiver/resolver untouched.
    /// This is not shared-model authorization or delivery evidence.
    fn take_sealed_terminal_custody(&self) -> Result<TakenNativeCustody, AdmissionError> {
        let seal = self.login_seal.as_ref().ok_or(AdmissionError::Refused)?;
        seal.check(&self.session)?;
        let close_identity = self.session.session_identity()?;
        let mut custody = self
            .take_terminal_custody()
            .ok_or(AdmissionError::Refused)?;
        custody.close_identity = Some(close_identity);
        Ok(custody)
    }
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
    pub fn failure_witness(&self) -> TransportFailureWitness {
        self.failure_witness.clone()
    }
    pub fn usage_witness(&self) -> CipherUsageWitness {
        self.usage_witness.clone()
    }
    pub(crate) fn checked_original_window(
        &self,
        window: crate::session_window::SessionWindow,
    ) -> Result<(CipherUsageWitness, TransportFailureWitness), crate::launch::LaunchError> {
        if self.usage_witness.get().is_none() {
            return Err(crate::launch::LaunchError::Runtime(
                "cipher usage unavailable",
            ));
        }
        self.session
            .deadline()
            .map_err(|_| crate::launch::LaunchError::Runtime("sealed whole deadline unavailable"))
            .and_then(|deadline| {
                self.session
                    .profile()
                    .map_err(|_| {
                        crate::launch::LaunchError::Runtime("sealed session policy unavailable")
                    })
                    .and_then(|profile| {
                        window
                            .check_actual(deadline, profile, std::time::Instant::now())
                            .map_err(|_| {
                                crate::launch::LaunchError::Runtime(
                                    "sealed original window expired or mismatched",
                                )
                            })
                            .map(|()| (self.usage_witness(), self.failure_witness()))
                    })
            })
    }
    fn refresh_usage_witness(&self) -> Result<(), AdmissionError> {
        self.usage_witness.update(self.session.cipher_usage()?)
    }
}
impl CandidateTransport for BoundedEncryptedTransport<'_> {
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        self.session.check().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::Write, error)
        })?;
        if self.pending.remaining().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::Write, error)
        })? == 0
        {
            let source = &source[..source.len().min(SEGMENT)];
            self.pending.stage(source).map_err(|error| {
                self.failure_witness
                    .record(TransportOperation::Write, error)
            })?;
            self.session.stage_output(source).map_err(|error| {
                let _ = self.pending.stage_unknown();
                self.failure_witness
                    .record(TransportOperation::Write, error)
            })?;
            self.pending.staged().map_err(|error| {
                self.failure_witness
                    .record(TransportOperation::Write, error)
            })?;
            self.refresh_usage_witness().map_err(|error| {
                let _ = self.pending.stage_unknown();
                self.failure_witness
                    .record(TransportOperation::Write, error)
            })?;
            if self
                .session
                .cipher_output()
                .map_err(|error| {
                    let _ = self.pending.stage_unknown();
                    self.failure_witness
                        .record(TransportOperation::Write, error)
                })?
                .len()
                != source.len()
            {
                let _ = self.pending.stage_unknown();
                return Err(self
                    .failure_witness
                    .record(TransportOperation::Write, AdmissionError::Input));
            }
        }
        let offered = self.pending.offer(source).map_err(|error| {
            self.failure_witness
                .record(TransportOperation::Write, error)
        })?;
        let result = self.session.write_cipher(offered).map_err(|error| {
            let _ = self.pending.unknown(offered);
            self.failure_witness
                .record(TransportOperation::Write, error)
        })?;
        let Some(actual) = result else {
            self.pending.pending(offered).map_err(|error| {
                self.failure_witness
                    .record(TransportOperation::Write, error)
            })?;
            self.pending_writes = self.pending_writes.saturating_add(1);
            return Ok(WriteResult::Pending);
        };
        // Same CFB8 segment: logical plaintext receipt equals actual OS count.
        if actual == 0 || actual > offered {
            let _ = self.pending.unknown(offered);
            return Err(self
                .failure_witness
                .record(TransportOperation::Write, AdmissionError::Input));
        }
        self.pending.advance(actual, offered).map_err(|error| {
            self.failure_witness
                .record(TransportOperation::Write, error)
        })?;
        self.session.check().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::Write, error)
        })?;
        Ok(WriteResult::Bytes(actual))
    }
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.session.check().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::ReadCheck, error)
        })?;
        if self.pending.remaining().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::ReadCheck, error)
        })? != 0
        {
            return Ok(ReadResult::Pending);
        }
        let cap = destination.len().min(SEGMENT);
        if cap == 0 {
            return Err(self
                .failure_witness
                .record(TransportOperation::ReadPlaintext, AdmissionError::Input));
        }
        match self.session.read_plaintext(&mut destination[..cap]) {
            Ok(Some(n)) if n > 0 && n <= cap => {
                self.refresh_usage_witness().map_err(|error| {
                    self.failure_witness
                        .record(TransportOperation::ReadUsage, error)
                })?;
                Ok(ReadResult::Bytes(n))
            }
            Ok(None) => Ok(ReadResult::Pending),
            Err(AdmissionError::SocketEof) => Ok(ReadResult::Eof),
            Err(error) => Err(self
                .failure_witness
                .record(TransportOperation::ReadPlaintext, error)),
            Ok(Some(_)) => Err(self
                .failure_witness
                .record(TransportOperation::ReadPlaintext, AdmissionError::Input)),
        }
    }
}
impl ironleaf_java::driver::BoundedTransport for BoundedEncryptedTransport<'_> {
    fn stage_shutdown(&mut self, frame: &[u8]) -> Result<(), TransportFault> {
        if self.pending.remaining().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::StageShutdown, error)
        })? != 0
            || frame.is_empty()
            || frame.len() > 512
        {
            return Err(self
                .failure_witness
                .record(TransportOperation::StageShutdown, AdmissionError::Input));
        }
        self.pending.stage(frame).map_err(|error| {
            self.failure_witness
                .record(TransportOperation::StageShutdown, error)
        })?;
        self.session.stage_shutdown_output(frame).map_err(|error| {
            let _ = self.pending.stage_unknown();
            self.failure_witness
                .record(TransportOperation::StageShutdown, error)
        })?;
        self.pending.staged().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::StageShutdown, error)
        })?;
        self.refresh_usage_witness().map_err(|error| {
            let _ = self.pending.stage_unknown();
            self.failure_witness
                .record(TransportOperation::StageShutdown, error)
        })?;
        if self
            .session
            .cipher_output()
            .map_err(|error| {
                let _ = self.pending.stage_unknown();
                self.failure_witness
                    .record(TransportOperation::StageShutdown, error)
            })?
            .len()
            != frame.len()
        {
            let _ = self.pending.stage_unknown();
            return Err(self
                .failure_witness
                .record(TransportOperation::StageShutdown, AdmissionError::Input));
        }
        Ok(())
    }
    fn write_shutdown(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        let offered = self.pending.offer(source).map_err(|error| {
            self.failure_witness
                .record(TransportOperation::WriteShutdown, error)
        })?;
        let result = self.session.write_cipher(offered).map_err(|error| {
            let _ = self.pending.unknown(offered);
            self.failure_witness
                .record(TransportOperation::WriteShutdown, error)
        })?;
        let Some(actual) = result else {
            self.pending.pending(offered).map_err(|error| {
                self.failure_witness
                    .record(TransportOperation::WriteShutdown, error)
            })?;
            return Ok(WriteResult::Pending);
        };
        if actual == 0 || actual > offered {
            let _ = self.pending.unknown(offered);
            return Err(self
                .failure_witness
                .record(TransportOperation::WriteShutdown, AdmissionError::Socket));
        }
        self.pending.advance(actual, offered).map_err(|error| {
            self.failure_witness
                .record(TransportOperation::WriteShutdown, error)
        })?;
        // Native write_cipher already checks clock and returns its final actual
        // count after intentional close. Never convert that success via recheck.
        Ok(WriteResult::Bytes(actual))
    }
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        self.login_seal
            .as_ref()
            .ok_or(AdmissionError::Refused)
            .and_then(|seal| seal.check(&self.session))
            .map_err(|error| {
                self.failure_witness
                    .record(TransportOperation::BeginPlay, error)
            })?;
        self.session.enter_play().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::BeginPlay, error)
        })?;
        if let Some(seal) = &mut self.login_seal {
            seal.play_entered = true;
        }
        Ok(())
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        self.login_seal
            .as_ref()
            .ok_or(AdmissionError::Refused)
            .and_then(|seal| {
                seal.check(&self.session)?;
                if !seal.play_entered {
                    return Err(AdmissionError::Refused);
                }
                Ok(())
            })
            .map_err(|error| {
                self.failure_witness
                    .record(TransportOperation::BeforeAction, error)
            })?;
        self.session.action().map_err(|error| {
            self.failure_witness
                .record(TransportOperation::BeforeAction, error)
        })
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

pub(crate) fn budget_admission_error(
    error: ironleaf_attempt_budget_candidate::BudgetError,
) -> AdmissionError {
    match error {
        ironleaf_attempt_budget_candidate::BudgetError::InvalidDeadline => AdmissionError::Input,
        ironleaf_attempt_budget_candidate::BudgetError::Cancelled => AdmissionError::Cancelled,
        ironleaf_attempt_budget_candidate::BudgetError::Deadline => AdmissionError::Expired,
    }
}

// The supervised future returns status only. A session produced immediately
// before the supervisor's final deadline check already belongs to the slot.
async fn capture_session<'a>(
    owner: &'a mut ConnectionAdmissionOwner,
    stop: Option<&ironleaf_attempt_budget_candidate::Cancellation>,
    deadline: std::time::Instant,
) -> Result<BoundedSessionOwner<'a>, AdmissionError> {
    let mut session = None;
    let capture = async {
        let acquired = owner.obtain_bounded_session().await?;
        session = Some(acquired);
        Ok::<(), AdmissionError>(())
    };
    if let Some(stop) = stop {
        let budget = ironleaf_attempt_budget_candidate::AttemptBudget::new(deadline, stop.clone())
            .map_err(budget_admission_error)?;
        match budget.supervise(capture).await {
            Ok(result) => result?,
            Err(error) => return Err(budget_admission_error(error)),
        }
    } else {
        capture.await?;
    }
    session.ok_or(AdmissionError::Refused)
}

/// Borrowed cancellation and the original authentication deadline travel together.
#[derive(Clone, Copy)]
pub struct NativeTiming<'a> {
    pub stop: Option<&'a ironleaf_attempt_budget_candidate::Cancellation>,
    pub auth_deadline: std::time::Instant,
}

struct HostTerminalPair<A: ironleaf_host::session_authority::SessionAuthority> {
    unstarted_slot: NativeCustodyReservation<UnstartedNativeCustody<A>>,
    fence: ironleaf_host::diagnostic_connection::HostTerminalFence,
    resolver: ironleaf_host::diagnostic_connection::HostTerminalResolver,
    ack: Box<AckTransfer>,
}

/// Vacant allocations are made before the controlled entry starts hello.
/// They contain no transport or resident until a later real ACK handoff.
pub(crate) struct ConfigOnlyReservations<
    'a,
    'r,
    H = ironleaf_host::diagnostic_connection::VacantFencedCore<BoundedEncryptedTransport<'a>>,
> {
    pub(crate) host: H,
    owner: Option<ConfigOnlyPhaseSlot<'a, 'r>>,
    writer: native_output_custody::NativeOutputWriter,
    receiver: native_output_custody::NativeOutputReceiver,
    fence: ironleaf_host::diagnostic_connection::HostTerminalFence,
    resolver: ironleaf_host::diagnostic_connection::HostTerminalResolver,
    usage: CipherUsageWitness,
    failure: TransportFailureWitness,
}
pub(crate) type ConfigOnlyPhaseSlot<'a, 'r> = ConfigPhaseSlot<'r, BoundedEncryptedTransport<'a>>;

// Single pre-Hello reservation for the eventual Prepared owner. A full or
// unavailable slot returns the value to its caller without growing the buffer.
// This capacity is additional to the existing phase and native reservations.
const MAX_PREPARED_STORAGE_BYTES: usize = 64 * 1024;
pub(crate) struct PreparedStorage<T> {
    values: Vec<T>,
}
impl<T> PreparedStorage<T> {
    #[cfg(test)]
    fn try_reserve() -> Result<Self, ()> {
        Self::try_reserve_with_limit(MAX_PREPARED_STORAGE_BYTES)
    }

    fn try_reserve_with_limit(limit: usize) -> Result<Self, ()> {
        let size = std::mem::size_of::<T>();
        if size > limit {
            return Err(());
        }
        let mut values = Vec::new();
        values.try_reserve_exact(1).map_err(|_| ())?;
        let bytes = values.capacity().checked_mul(size).ok_or(())?;
        if bytes > limit {
            return Err(());
        }
        Ok(Self { values })
    }

    fn can_insert(&self) -> bool {
        self.values.is_empty() && self.values.capacity() > 0
    }

    #[cfg(test)]
    fn insert(&mut self, value: T) -> Result<(), T> {
        if !self.can_insert() {
            return Err(value);
        }
        self.values.push(value);
        Ok(())
    }

    pub(crate) fn get(&self) -> Option<&T> {
        self.values.first()
    }

    pub(crate) fn get_mut(&mut self) -> Option<&mut T> {
        self.values.first_mut()
    }
}

pub(crate) struct ConfigPhaseSlot<'r, T: ironleaf_java::driver::BoundedTransport> {
    phase: Vec<Option<ConfigOnlyPhase<'r, T>>>,
    prepared: Option<PreparedStorage<ConfigOnlyPreattached<'r, T>>>,
    remaining_bytes: usize,
}
impl<'r, T: ironleaf_java::driver::BoundedTransport> ConfigPhaseSlot<'r, T> {
    pub(crate) fn try_reserve() -> Result<Self, ()> {
        Self::try_reserve_with_limit(MAX_PREPARED_STORAGE_BYTES)
    }
    fn try_reserve_with_limit(limit: usize) -> Result<Self, ()> {
        let mut phase = Vec::<Option<ConfigOnlyPhase<'r, T>>>::new();
        phase.try_reserve_exact(1).map_err(|_| ())?;
        let phase_bytes = phase
            .capacity()
            .checked_mul(std::mem::size_of::<Option<ConfigOnlyPhase<'r, T>>>())
            .ok_or(())?;
        let remaining = limit.checked_sub(phase_bytes).ok_or(())?;
        let prepared =
            PreparedStorage::<ConfigOnlyPreattached<'r, T>>::try_reserve_with_limit(remaining)?;
        let prepared_bytes = prepared
            .values
            .capacity()
            .checked_mul(std::mem::size_of::<ConfigOnlyPreattached<'r, T>>())
            .ok_or(())?;
        if phase_bytes.checked_add(prepared_bytes).ok_or(())? > limit {
            return Err(());
        }
        phase.push(None);
        Ok(Self {
            phase,
            prepared: Some(prepared),
            remaining_bytes: limit - phase_bytes - prepared_bytes,
        })
    }
    pub(crate) fn remaining_core_bytes(&self) -> usize {
        self.remaining_bytes
    }
    pub(crate) fn prepared_vacant(&self) -> bool {
        self.prepared
            .as_ref()
            .is_some_and(PreparedStorage::can_insert)
    }
    fn take_vacant_prepared(&mut self) -> Option<PreparedStorage<ConfigOnlyPreattached<'r, T>>> {
        if !self.prepared_vacant() {
            return None;
        }
        self.prepared.take()
    }
}
impl<'r, T: ironleaf_java::driver::BoundedTransport> std::ops::Deref for ConfigPhaseSlot<'r, T> {
    type Target = Option<ConfigOnlyPhase<'r, T>>;
    fn deref(&self) -> &Self::Target {
        &self.phase[0]
    }
}
impl<'r, T: ironleaf_java::driver::BoundedTransport> std::ops::DerefMut for ConfigPhaseSlot<'r, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.phase[0]
    }
}

/// Reserve the exact config-only native/host/ACK parts together, before I/O.
pub(crate) fn reserve_config_only_parts<'a, 'r>(
    host: ironleaf_host::diagnostic_connection::VacantFencedCore<BoundedEncryptedTransport<'a>>,
) -> (ConfigOnlyReservations<'a, 'r>, Box<AckTransfer>) {
    reserve_config_only_parts_with_host(host)
}
#[cfg(test)]
pub(crate) type PairedHostReservation<'a> = ironleaf_host::diagnostic_connection::CarrierVacant<
    crate::session_loop::AdmissionPhase,
    BoundedEncryptedTransport<'a>,
>;
#[cfg(test)]
pub(crate) type PairedConfigReservations<'a, 'r> =
    ConfigOnlyReservations<'a, 'r, Option<PairedHostReservation<'a>>>;
#[cfg(test)]
pub(crate) type ReadyConfigReservations<'a, 'r> =
    ConfigOnlyReservations<'a, 'r, PairedHostReservation<'a>>;
#[cfg(test)]
pub(crate) fn take_ready_config_reservations<'a, 'r>(
    storage: &mut Option<PairedConfigReservations<'a, 'r>>,
) -> Result<ReadyConfigReservations<'a, 'r>, AdmissionError> {
    if storage.as_ref().is_none_or(|parts| parts.host.is_none()) {
        return Err(AdmissionError::Refused);
    }
    let Some(parts) = storage.take() else {
        return Err(AdmissionError::Refused);
    };
    match parts {
        ConfigOnlyReservations {
            host: Some(host),
            owner,
            writer,
            receiver,
            fence,
            resolver,
            usage,
            failure,
        } => Ok(ConfigOnlyReservations {
            host,
            owner,
            writer,
            receiver,
            fence,
            resolver,
            usage,
            failure,
        }),
        parts => {
            *storage = Some(parts);
            Err(AdmissionError::Refused)
        }
    }
}
#[cfg(test)]
pub(crate) fn restore_pending_config_reservations<'a, 'r>(
    parts: ReadyConfigReservations<'a, 'r>,
) -> PairedConfigReservations<'a, 'r> {
    let ConfigOnlyReservations {
        host,
        owner,
        writer,
        receiver,
        fence,
        resolver,
        usage,
        failure,
    } = parts;
    ConfigOnlyReservations {
        host: Some(host),
        owner,
        writer,
        receiver,
        fence,
        resolver,
        usage,
        failure,
    }
}
pub(crate) fn reserve_config_only_parts_with_host<'a, 'r, H>(
    host: H,
) -> (ConfigOnlyReservations<'a, 'r, H>, Box<AckTransfer>) {
    let (writer, receiver) = native_output_custody::pair();
    let (fence, resolver) = ironleaf_host::diagnostic_connection::host_terminal_pair();
    (
        ConfigOnlyReservations {
            host,
            owner: None,
            writer,
            receiver,
            fence,
            resolver,
            usage: CipherUsageWitness::reserve(),
            failure: TransportFailureWitness::default(),
        },
        AckTransfer::vacant(),
    )
}

pub(crate) struct ControlledReservations<'a, 'r> {
    pub(crate) config_only: Option<ConfigOnlyReservations<'a, 'r>>,
    pub(crate) cipher_buffers: Option<ironleaf_cipher_cutover_candidate::CipherBufferReservation>,
    pub(crate) guarded_plan: Option<GuardedPlanStorage>,
    pub ack: Box<AckTransfer>,
    pub entry: NativeCustodyReservation<ControlledSocketEntryState>,
    pub preauthority: NativeCustodyReservation<ControlledPreAuthorityCustody>,
    pub arm_borrow: NativeCustodyReservation<ControlledArmBorrowCustody<'r>>,
    pub bootstrap: NativeCustodyReservation<
        ControlledBootstrapCustody<crate::survival_session::ResidentAuthority<'r>>,
    >,
    pub unstarted: NativeCustodyReservation<
        UnstartedNativeCustody<crate::survival_session::ResidentAuthority<'r>>,
    >,
    pub arm_failure: crate::survival_session::ResidentArmFailureSlot<'r>,
}
impl<'a, 'r> ControlledReservations<'a, 'r> {
    pub(crate) fn take_config_slot(&mut self) -> Option<ConfigOnlyPhaseSlot<'a, 'r>> {
        self.config_only.as_mut()?.owner.take()
    }
    pub(crate) fn reserve() -> Self {
        Self {
            config_only: None,
            cipher_buffers: None,
            guarded_plan: None,
            ack: AckTransfer::vacant(),
            entry: NativeCustodyReservation::reserve(),
            preauthority: NativeCustodyReservation::reserve(),
            arm_borrow: NativeCustodyReservation::reserve(),
            bootstrap: NativeCustodyReservation::reserve(),
            unstarted: NativeCustodyReservation::reserve(),
            arm_failure: crate::survival_session::ResidentArmFailureSlot::new(),
        }
    }
    pub(crate) fn reserve_for(
        purpose: ControlledPurpose,
        phase: Option<ConfigOnlyPhaseSlot<'a, 'r>>,
        host: Option<
            ironleaf_host::diagnostic_connection::VacantFencedCore<BoundedEncryptedTransport<'a>>,
        >,
    ) -> Self {
        let mut reservations = Self::reserve();
        if let (ControlledPurpose::ConfigurationOnly, Some(host)) = (purpose, host) {
            let (writer, receiver) = native_output_custody::pair();
            let (fence, resolver) = ironleaf_host::diagnostic_connection::host_terminal_pair();
            reservations.config_only = Some(ConfigOnlyReservations {
                host,
                owner: phase,
                writer,
                receiver,
                fence,
                resolver,
                usage: CipherUsageWitness::reserve(),
                failure: TransportFailureWitness::default(),
            });
        }
        reservations
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlledPurpose {
    Legacy,
    ConfigurationOnly,
}
pub(crate) struct ControlledArmAndReservations<'a, 'r, 'q> {
    pub purpose: ControlledPurpose,
    pub arm: Option<crate::controlled_resident_loop::ReleaseArm>,
    pub reservations: ControlledReservations<'a, 'r>,
    pub config_slot: Option<&'q mut ConfigOnlyPhaseSlot<'a, 'r>>,
}
pub(crate) struct ControlledRunOptions<'s, 'a, 'r, 'q> {
    pub custody: ControlledArmAndReservations<'a, 'r, 'q>,
    pub timing: NativeTiming<'s>,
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
    resumed: Option<&ironleaf_host::session_custody::SessionCustody>,
    maximum_bootstrap_bytes: usize,
    timing: NativeTiming<'_>,
) -> Result<
    (
        ironleaf_host::diagnostic_connection::BoundedConnection<BoundedEncryptedTransport<'a>>,
        [u8; 16],
    ),
    NativeFinishFailure<ironleaf_host::session_authority::OwnedSliceAuthority>,
> {
    let NativeTiming {
        stop,
        auth_deadline,
    } = timing;
    // This entry is reached after the caller's hello/handshake; reserve before
    // its service-auth capture and before LoginFinished/ACK I/O.
    let ack = AckTransfer::vacant();
    let unstarted_slot = NativeCustodyReservation::reserve();
    let (fence, resolver) = ironleaf_host::diagnostic_connection::host_terminal_pair();
    if !configuration.is_initial_output_boundary()
        || bootstrap.retained_bootstrap() != bootstrap.initial_packet_count()
        || bootstrap.loaded()
        || bootstrap.batch_received()
    {
        log_login_diagnostic(format_args!("stage=initial-boundary category=input"));
        return Err(retain_pre_auth(
            configuration,
            bootstrap,
            fence,
            resolver,
            None,
            AdmissionError::Input,
            unstarted_slot,
        ));
    }
    let evidence = match capture_session(owner, stop, auth_deadline).await {
        Ok(evidence) => evidence,
        Err(error) => {
            log_login_diagnostic(format_args!(
                "stage=session-service-evidence category={}",
                admission_category(error)
            ));
            return Err(retain_pre_auth(
                configuration,
                bootstrap,
                fence,
                resolver,
                None,
                error,
                unstarted_slot,
            ));
        }
    };
    if let Err(error) = evidence.check() {
        log_login_diagnostic(format_args!(
            "stage=session-evidence-check category={}",
            admission_category(error)
        ));
        return Err(retain_pre_auth(
            configuration,
            bootstrap,
            fence,
            resolver,
            None,
            error,
            unstarted_slot,
        ));
    }
    let uuid = match evidence.uuid() {
        Ok(value) => value,
        Err(error) => {
            log_login_diagnostic(format_args!(
                "stage=verified-uuid category={}",
                admission_category(error)
            ));
            return Err(retain_pre_auth(
                configuration,
                bootstrap,
                fence,
                resolver,
                None,
                error,
                unstarted_slot,
            ));
        }
    };
    if !membership.contains(&uuid) {
        log_login_diagnostic(format_args!("stage=allowlist-membership category=refused"));
        return Err(retain_pre_auth(
            configuration,
            bootstrap,
            fence,
            resolver,
            None,
            AdmissionError::Refused,
            unstarted_slot,
        ));
    }
    let bootstrap = if let Some(saved) = resumed {
        if !saved.matches_identity(&uuid) {
            return Err(retain_pre_auth(
                configuration,
                bootstrap,
                fence,
                resolver,
                None,
                AdmissionError::Refused,
                unstarted_slot,
            ));
        }
        match crate::assembly::bootstrap_from_template(saved, &bootstrap) {
            Ok(restored) => restored,
            Err(_) => {
                return Err(retain_pre_auth(
                    configuration,
                    bootstrap,
                    fence,
                    resolver,
                    None,
                    AdmissionError::Input,
                    unstarted_slot,
                ));
            }
        }
    } else {
        bootstrap
    };
    finish_bounded(
        evidence,
        configuration,
        bootstrap,
        maximum_bootstrap_bytes,
        ConfigurationHandoff::Legacy,
        HostTerminalPair {
            fence,
            resolver,
            unstarted_slot,
            ack,
        },
        NativeTiming {
            stop,
            auth_deadline,
        },
    )
    .await
    .map_err(|custody| {
        let category = custody
            .retained()
            .and_then(|retained| retained.reason)
            .map_or("host-construction", admission_category);
        log_login_diagnostic(format_args!(
            "stage=login-finished-handoff category={category}"
        ));
        NativeFinishFailure::Unstarted(custody)
    })
}

/// Select the constructor explicitly at the original LoginFinished ACK.
/// A guarded handoff owns its comparison input; it cannot degrade to legacy.
enum ConfigurationHandoff {
    Legacy,
    Guarded(GuardedPlanStorage),
}
pub(crate) struct GuardedPlanStorage(Vec<GuardedConfigurationPlan>);
impl GuardedPlanStorage {
    pub(crate) fn try_reserve(maximum_bytes: usize) -> Result<Self, ()> {
        let mut slot = Vec::<GuardedConfigurationPlan>::new();
        slot.try_reserve_exact(1).map_err(|_| ())?;
        let bytes = slot
            .capacity()
            .checked_mul(std::mem::size_of::<GuardedConfigurationPlan>())
            .ok_or(())?;
        if bytes > maximum_bytes {
            return Err(());
        }
        Ok(Self(slot))
    }
    fn vacant(&self) -> bool {
        self.0.is_empty() && self.0.capacity() > 0
    }
    // The slot always returns to its caller, including on refusal.
    // No allocation is safe after the guarded handoff.
    fn retain(
        mut self,
        plan: GuardedConfigurationPlan,
    ) -> (Self, Option<GuardedConfigurationPlan>) {
        if !self.vacant() {
            return (self, Some(plan));
        }
        self.0.push(plan);
        (self, None)
    }
    fn take(mut self) -> Option<GuardedConfigurationPlan> {
        self.0.pop()
    }
}

// This owner stays outside the supervised ACK future. The future only borrows
// it and returns the consumed ACK length, never an owner or transport.
struct NativeTransferCapsule<'a, A: ironleaf_host::session_authority::SessionAuthority> {
    ack_owner: NativeAckOwner<BoundedEncryptedTransport<'a>>,
    configuration: ConfigurationExchange,
    bootstrap: CandidateBootstrap<A>,
    fence: ironleaf_host::diagnostic_connection::HostTerminalFence,
    handoff: ConfigurationHandoff,
    deadline: std::time::Instant,
    uuid: [u8; 16],
}
// One actual same-session owner for all ACK bytes and offsets. The native
// receiver/resolver remains in this transport until its one-shot transfer.
// Its boxed transfer storage is reserved before the controlled hello.
struct NativeAckOwner<T: CandidateTransport> {
    transport: T,
    transfer: Box<AckTransfer>,
}
/// Internal phases stored in the one pre-ACK allocation. No variant implies
/// that native output was delivered or that a shared session is ready.
pub(crate) enum ConfigHostSlot<T: ironleaf_java::driver::BoundedTransport> {
    Legacy(ironleaf_host::diagnostic_connection::VacantFencedCore<T>),
    #[cfg(test)]
    Carrier(
        ironleaf_host::diagnostic_connection::CarrierVacant<crate::session_loop::AdmissionPhase, T>,
    ),
}
pub(crate) enum ConfigFilledHost<T: ironleaf_java::driver::BoundedTransport> {
    Legacy(ironleaf_host::diagnostic_connection::FilledFencedCore<T>),
    #[cfg(test)]
    Carrier(
        ironleaf_host::diagnostic_connection::CarrierFilled<crate::session_loop::AdmissionPhase, T>,
    ),
}
pub(crate) enum ConfigBuildFailure<T: ironleaf_java::driver::BoundedTransport> {
    Legacy(ironleaf_host::diagnostic_connection::CoreOnlyBuildFailure<T>),
    #[cfg(test)]
    Carrier(
        ironleaf_host::diagnostic_connection::CarrierBuildFailure<
            crate::session_loop::AdmissionPhase,
            T,
        >,
    ),
}
/// The staging type remains private behind the configuration result interface.
pub struct ConfigCore<T: ironleaf_java::driver::BoundedTransport> {
    inner: ConfigCoreInner<T>,
}
enum ConfigCoreInner<T: ironleaf_java::driver::BoundedTransport> {
    Legacy(ironleaf_host::diagnostic_connection::ConfigurationOnly<T>),
    #[cfg(test)]
    Carrier(
        ironleaf_host::diagnostic_connection::CarrierConfigurationOnly<
            crate::session_loop::AdmissionPhase,
            T,
        >,
    ),
}
impl<T: ironleaf_java::driver::BoundedTransport> ConfigHostSlot<T> {
    fn fill(
        self,
        input: ironleaf_host::diagnostic_connection::FencedCoreInputs<T>,
    ) -> ConfigFilledHost<T> {
        match self {
            Self::Legacy(host) => ConfigFilledHost::Legacy(host.fill(input)),
            #[cfg(test)]
            Self::Carrier(host) => ConfigFilledHost::Carrier(host.fill(input)),
        }
    }
}
impl<T: ironleaf_java::driver::BoundedTransport> ConfigFilledHost<T> {
    fn prepare(self) -> Result<ConfigCore<T>, ConfigBuildFailure<T>> {
        match self {
            Self::Legacy(host) => host
                .prepare()
                .map(|core| ConfigCore {
                    inner: ConfigCoreInner::Legacy(core),
                })
                .map_err(ConfigBuildFailure::Legacy),
            #[cfg(test)]
            Self::Carrier(host) => host
                .prepare()
                .map(|core| ConfigCore {
                    inner: ConfigCoreInner::Carrier(core),
                })
                .map_err(ConfigBuildFailure::Carrier),
        }
    }
}
impl<T: ironleaf_java::driver::BoundedTransport> ConfigBuildFailure<T> {
    pub(crate) fn error(&self) -> &ironleaf_host::diagnostic_connection::DiagnosticError {
        match self {
            Self::Legacy(failure) => failure.error(),
            #[cfg(test)]
            Self::Carrier(failure) => failure.error(),
        }
    }
}
impl<T: ironleaf_java::driver::BoundedTransport> ConfigCore<T> {
    pub(crate) fn matches_terminal_resolver(
        &self,
        resolver: &ironleaf_host::diagnostic_connection::HostTerminalResolver,
    ) -> bool {
        match &self.inner {
            ConfigCoreInner::Legacy(core) => core.matches_terminal_resolver(resolver),
            #[cfg(test)]
            ConfigCoreInner::Carrier(core) => core.matches_terminal_resolver(resolver),
        }
    }
    pub(crate) fn poll(
        &mut self,
    ) -> Result<
        ironleaf_host::diagnostic_connection::ConfigurationOnlyProgress,
        ironleaf_host::diagnostic_connection::DiagnosticError,
    > {
        match &mut self.inner {
            ConfigCoreInner::Legacy(core) => core.poll(),
            #[cfg(test)]
            ConfigCoreInner::Carrier(core) => core.poll(),
        }
    }
    pub(crate) fn stop_local(&mut self) {
        match &mut self.inner {
            ConfigCoreInner::Legacy(core) => core.stop_local(),
            #[cfg(test)]
            ConfigCoreInner::Carrier(core) => core.stop_local(),
        }
    }
}

#[expect(
    clippy::large_enum_variant,
    reason = "The ACK, refusal and prepared phases share one slot reserved before the network handoff. Allocating a box on failure is unsafe for custody."
)]
pub(crate) enum ConfigOnlyPhase<'r, T: ironleaf_java::driver::BoundedTransport> {
    /// Actual owned session while the ACK operation borrows it.
    AckPending(ConfigOnlyAckFailure<'r, T>),
    HostBuildFailed(ConfigOnlyHostBuildFailure<'r, T>),
    Prepared(PreparedStorage<ConfigOnlyPreattached<'r, T>>),
}
pub(crate) struct ConfigOnlyAckFailure<'r, T: ironleaf_java::driver::BoundedTransport> {
    ack_owner: NativeAckOwner<T>,
    configuration: ConfigurationExchange,
    expected: GuardedConfigurationPlan,
    fence: ironleaf_host::diagnostic_connection::HostTerminalFence,
    host_slot: ConfigHostSlot<T>,
    arm: crate::controlled_resident_loop::ReleaseArm,
    resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    plan: crate::assembly::ControlledConnectionPlan,
    _auth_deadline: std::time::Instant,
    _expected_window: Option<(std::time::Instant, ironleaf_session_policy::SessionPolicy)>,
    deadline: Option<std::time::Instant>,
    policy: Option<ironleaf_session_policy::SessionPolicy>,
    uuid: [u8; 16],
    taken: Option<TakenNativeCustody>,
    error: Option<AdmissionError>,
    credits_cells: usize,
    credits_comparisons: usize,
}
pub(crate) struct ConfigOnlyHostBuildFailure<'r, T: ironleaf_java::driver::BoundedTransport> {
    pub(crate) host: ConfigBuildFailure<T>,
    _native: TakenNativeCustody,
    _arm: crate::controlled_resident_loop::ReleaseArm,
    _resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    _plan: crate::assembly::ControlledConnectionPlan,
    _login_frame: Vec<u8>,
    _login_written: usize,
    _credits_cells: usize,
    _credits_comparisons: usize,
}
#[cfg(test)]
/// Consume only the opaque seed minted by the checked paired capsule.
/// No caller-supplied UUID, plan, or session can independently mint a phase.
pub(crate) fn into_checked_ack_phase<'a, 'r>(
    checked: crate::session_loop::CheckedConfigAck<'a, 'r>,
) -> ConfigOnlyPhase<'r, BoundedEncryptedTransport<'a>> {
    let crate::session_loop::CheckedConfigAckParts {
        session,
        configuration,
        plan,
        reservations,
        ack,
        arm,
        resident,
        expected,
        identity,
        auth_deadline,
        whole_deadline,
        policy,
        credits_cells,
        credits_comparisons,
    } = checked.into_parts();
    let ConfigOnlyReservations {
        host,
        owner: _,
        writer,
        receiver,
        fence,
        resolver,
        usage,
        failure,
    } = reservations;
    let transport = BoundedEncryptedTransport {
        session,
        login_seal: None,
        pending: writer,
        terminal_receiver: Cell::new(Some((receiver, resolver))),
        pending_writes: 0,
        usage_witness: usage,
        failure_witness: failure,
    };
    ConfigOnlyPhase::AckPending(ConfigOnlyAckFailure {
        ack_owner: NativeAckOwner {
            transport,
            transfer: ack,
        },
        configuration,
        expected,
        fence,
        host_slot: ConfigHostSlot::Carrier(host),
        arm,
        resident,
        plan,
        _auth_deadline: auth_deadline,
        _expected_window: Some((whole_deadline, policy)),
        deadline: None,
        policy: None,
        uuid: identity,
        taken: None,
        error: None,
        credits_cells,
        credits_comparisons,
    })
}
pub(crate) struct AckTransfer {
    frame: Vec<u8>,
    written: usize,
    ack: [u8; SEGMENT],
    ack_len: usize,
    compression_threshold: Option<usize>,
}
impl AckTransfer {
    fn vacant() -> Box<Self> {
        Box::new(Self {
            frame: Vec::new(),
            written: 0,
            ack: [0; SEGMENT],
            ack_len: 0,
            compression_threshold: None,
        })
    }
    fn step(
        &mut self,
        transport: &mut impl CandidateTransport,
    ) -> Result<Option<usize>, AdmissionError> {
        if self.written < self.frame.len() {
            let remaining = self.frame.len() - self.written;
            match transport
                .write(&self.frame[self.written..])
                .map_err(|_| AdmissionError::Socket)?
            {
                WriteResult::Bytes(n) if n > 0 && n <= remaining => self.written += n,
                WriteResult::Bytes(_) => return Err(AdmissionError::Socket),
                WriteResult::Pending => {}
            }
        } else {
            let remaining = self.ack.len() - self.ack_len;
            if remaining == 0 {
                return Err(AdmissionError::Input);
            }
            match transport
                .read(&mut self.ack[self.ack_len..])
                .map_err(|_| AdmissionError::Socket)?
            {
                ReadResult::Bytes(n) if n > 0 && n <= remaining => self.ack_len += n,
                ReadResult::Bytes(_) | ReadResult::Eof => return Err(AdmissionError::Socket),
                ReadResult::Pending => {}
            }
            if let Some(consumed) = acknowledged_prefix_with_compression(
                &self.ack[..self.ack_len],
                self.compression_threshold,
            )? {
                return Ok(Some(consumed));
            }
            if self.ack_len == self.ack.len() {
                return Err(AdmissionError::Input);
            }
        }
        Ok(None)
    }
}
// The actual retained ACK operation borrows the same transport and transfer
// owners. Its result does not establish Configuration or Play readiness.
async fn acknowledge_retained_transfer(
    transport: &mut BoundedEncryptedTransport<'_>,
    transfer: &mut AckTransfer,
    authenticated_uuid: [u8; 16],
) -> Result<usize, AdmissionError> {
    for _ in 0..4096 {
        transport.session.check()?;
        if let Some(consumed) = transfer.step(transport)? {
            transport.refresh_usage_witness()?;
            let seal = AuthenticatedConnectionSeal::issue(&transport.session)?;
            if seal.uuid != authenticated_uuid {
                return Err(AdmissionError::Mismatch);
            }
            transport.pending.bind(seal.generation)?;
            transport.login_seal = Some(seal);
            return Ok(consumed);
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    Err(AdmissionError::Exhausted)
}
#[cfg(test)]
/// A dropped borrowed ACK future latches cancellation in the still-owned phase.
/// It never treats the latch as socket closure or peer receipt.
struct ConfigAckPollGuard<'s, 'a, 'r> {
    phase: &'s mut ConfigOnlyPhaseSlot<'a, 'r>,
    settled: bool,
}
#[cfg(test)]
impl Drop for ConfigAckPollGuard<'_, '_, '_> {
    fn drop(&mut self) {
        if !self.settled {
            if let Some(ConfigOnlyPhase::AckPending(state)) = self.phase.as_mut() {
                if state.error.is_none() {
                    state.error = Some(AdmissionError::Cancelled);
                }
            }
        }
    }
}
#[cfg(test)]
/// Drive the same preallocated actual phase. Errors and cancellation remain in
/// its outer owner; no retry, delivery or Ready is inferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfigAckOutcome {
    Prepared,
    HostBuildRefused,
}
#[cfg(test)]
pub(crate) async fn drive_config_ack_phase<'a, 'r>(
    phase: &mut ConfigOnlyPhaseSlot<'a, 'r>,
    stop: Option<&ironleaf_attempt_budget_candidate::Cancellation>,
) -> Result<ConfigAckOutcome, AdmissionError> {
    if !phase.prepared_vacant() {
        return Err(AdmissionError::Refused);
    }
    let auth_deadline = match phase.as_mut() {
        Some(ConfigOnlyPhase::AckPending(state)) if state.error.is_none() => state._auth_deadline,
        Some(ConfigOnlyPhase::AckPending(state)) => {
            return Err(state.error.unwrap_or(AdmissionError::Refused));
        }
        _ => return Err(AdmissionError::Refused),
    };
    let mut guard = ConfigAckPollGuard {
        phase,
        settled: false,
    };
    let prepared = match guard.phase.as_mut() {
        Some(ConfigOnlyPhase::AckPending(state)) => (|| -> Result<(), AdmissionError> {
            if std::time::Instant::now() >= auth_deadline {
                return Err(AdmissionError::Expired);
            }
            if !state.resident.matches_session_identity(state.uuid)
                || !state.resident.matches_reserved_release_arm(&state.arm)
            {
                return Err(AdmissionError::Mismatch);
            }
            let transport = &state.ack_owner.transport;
            let actual_deadline = transport.session.deadline()?;
            let actual_policy = transport.session.profile()?;
            if state._expected_window != Some((actual_deadline, actual_policy)) {
                return Err(AdmissionError::Mismatch);
            }
            state.deadline = Some(actual_deadline);
            state.policy = Some(actual_policy);
            transport
                .usage_witness
                .initialize(transport.session.cipher_usage()?)?;
            state.ack_owner.transfer.compression_threshold =
                state.configuration.compression_threshold();
            state.ack_owner.transfer.frame = encode_verified_login_transfer_frames(
                &transport.session,
                state.uuid,
                state.configuration.compression_threshold(),
            )?;
            Ok(())
        })(),
        _ => Err(AdmissionError::Refused),
    };
    if let Err(error) = prepared {
        if let Some(ConfigOnlyPhase::AckPending(state)) = guard.phase.as_mut() {
            state.error = Some(error);
        }
        guard.settled = true;
        return Err(error);
    }
    let acknowledgment = match guard.phase.as_mut() {
        Some(ConfigOnlyPhase::AckPending(state)) => {
            let transfer = &mut state.ack_owner;
            let future = acknowledge_retained_transfer(
                &mut transfer.transport,
                &mut transfer.transfer,
                state.uuid,
            );
            if let Some(stop) = stop {
                match ironleaf_attempt_budget_candidate::AttemptBudget::new(
                    auth_deadline,
                    stop.clone(),
                ) {
                    Ok(budget) => match budget.supervise(future).await {
                        Ok(result) => result,
                        Err(error) => Err(budget_admission_error(error)),
                    },
                    Err(error) => Err(budget_admission_error(error)),
                }
            } else {
                future.await
            }
        }
        _ => Err(AdmissionError::Refused),
    };
    let consumed = match acknowledgment {
        Ok(consumed) => consumed,
        Err(error) => {
            if let Some(ConfigOnlyPhase::AckPending(state)) = guard.phase.as_mut() {
                state.error = Some(error);
            }
            guard.settled = true;
            return Err(error);
        }
    };
    if let Some(ConfigOnlyPhase::AckPending(state)) = guard.phase.as_mut() {
        state.taken = match state.ack_owner.transport.take_sealed_terminal_custody() {
            Ok(native) => Some(native),
            Err(error) => {
                state.error = Some(error);
                guard.settled = true;
                return Err(error);
            }
        };
        if state
            .taken
            .as_ref()
            .is_none_or(|native| !native.matches_resident(state.resident))
            || state.deadline.is_none()
            || state.policy.is_none()
        {
            state.error = Some(AdmissionError::Mismatch);
            guard.settled = true;
            return Err(AdmissionError::Mismatch);
        }
    } else {
        guard.settled = true;
        return Err(AdmissionError::Refused);
    }
    let Some(phase) = guard.phase.take() else {
        guard.settled = true;
        return Err(AdmissionError::Refused);
    };
    let ConfigOnlyPhase::AckPending(mut state) = phase else {
        **guard.phase = Some(phase);
        guard.settled = true;
        return Err(AdmissionError::Refused);
    };
    let native = match state.taken.take() {
        Some(native) => native,
        None => {
            **guard.phase = Some(ConfigOnlyPhase::AckPending(state));
            guard.settled = true;
            return Err(AdmissionError::Refused);
        }
    };
    let (deadline, policy) = match (state.deadline, state.policy) {
        (Some(deadline), Some(policy)) => (deadline, policy),
        _ => {
            state.taken = Some(native);
            **guard.phase = Some(ConfigOnlyPhase::AckPending(state));
            guard.settled = true;
            return Err(AdmissionError::Refused);
        }
    };
    let Some(mut prepared_storage) = guard.phase.take_vacant_prepared() else {
        state.taken = Some(native);
        **guard.phase = Some(ConfigOnlyPhase::AckPending(state));
        guard.settled = true;
        return Err(AdmissionError::Refused);
    };
    let NativeAckOwner {
        transport,
        transfer,
    } = state.ack_owner;
    let AckTransfer {
        frame,
        written,
        ack,
        ack_len,
        compression_threshold: _,
    } = *transfer;
    let tail = ironleaf_host::diagnostic_connection::RetainedLoginTail::new(ack, consumed, ack_len);
    let host = state
        .host_slot
        .fill(ironleaf_host::diagnostic_connection::FencedCoreInputs {
            transport,
            configuration: state.configuration,
            policy,
            deadline,
            tail,
            plan: Some(state.expected),
            fence: state.fence,
        })
        .prepare();
    let (next_phase, outcome) = match host {
        Ok(core) => {
            prepared_storage.values.push(ConfigOnlyPreattached {
                core,
                native,
                arm: state.arm,
                resident: state.resident,
                _plan: state.plan,
                _login_frame: frame,
                _login_written: written,
                _credits_cells: state.credits_cells,
                _credits_comparisons: state.credits_comparisons,
                poll_error: None,
            });
            (
                ConfigOnlyPhase::Prepared(prepared_storage),
                ConfigAckOutcome::Prepared,
            )
        }
        Err(host) => (
            ConfigOnlyPhase::HostBuildFailed(ConfigOnlyHostBuildFailure {
                host,
                _native: native,
                _arm: state.arm,
                _resident: state.resident,
                _plan: state.plan,
                _login_frame: frame,
                _login_written: written,
                _credits_cells: state.credits_cells,
                _credits_comparisons: state.credits_comparisons,
            }),
            ConfigAckOutcome::HostBuildRefused,
        ),
    };
    **guard.phase = Some(next_phase);
    guard.settled = true;
    Ok(outcome)
}

impl<A: ironleaf_host::session_authority::SessionAuthority> NativeTransferCapsule<'_, A> {
    async fn acknowledged(&mut self) -> Result<usize, AdmissionError> {
        let ack_owner = &mut self.ack_owner;
        acknowledge_retained_transfer(&mut ack_owner.transport, &mut ack_owner.transfer, self.uuid)
            .await
    }
}

fn dispatch_configuration_handoff<C, R>(
    handoff: ConfigurationHandoff,
    context: C,
    legacy: impl FnOnce(C) -> R,
    guarded: impl FnOnce(C, GuardedConfigurationPlan) -> R,
    missing: impl FnOnce(C) -> R,
) -> R {
    match handoff {
        ConfigurationHandoff::Legacy => legacy(context),
        ConfigurationHandoff::Guarded(slot) => match slot.take() {
            Some(plan) => guarded(context, plan),
            None => missing(context),
        },
    }
}

/// The independently qualified expected transcript is not yet available.
/// This is not derived from the exchange or from a caller-provided fingerprint.
/// Keep this refusal before resident attachment until the producer is qualified.
pub(crate) fn qualified_controlled_configuration_plan()
-> Result<GuardedConfigurationPlan, AdmissionError> {
    Err(AdmissionError::Refused)
}

// Derive the actual LoginFinished frame from the already service-verified
// session. This produces neither a seal nor a configuration/Play grant.
fn encode_verified_login_finished_payload(
    evidence: &BoundedSessionOwner<'_>,
    uuid: [u8; 16],
) -> Result<(i32, Vec<u8>), AdmissionError> {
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
    Ok((packet.id(), payload))
}

fn encode_verified_login_finished(
    evidence: &BoundedSessionOwner<'_>,
    uuid: [u8; 16],
) -> Result<Vec<u8>, AdmissionError> {
    let (id, payload) = encode_verified_login_finished_payload(evidence, uuid)?;
    encode_uncompressed(id, &payload, framing()).map_err(|_| AdmissionError::Input)
}

fn encode_verified_login_transfer_frames(
    evidence: &BoundedSessionOwner<'_>,
    uuid: [u8; 16],
    compression_threshold: Option<usize>,
) -> Result<Vec<u8>, AdmissionError> {
    let Some(threshold) = compression_threshold else {
        return encode_verified_login_finished(evidence, uuid);
    };
    let signed_threshold = i32::try_from(threshold).map_err(|_| AdmissionError::Input)?;
    let set_compression = ClientboundLogin::Compression {
        threshold: signed_threshold,
    };
    let comp_payload = login::encode_clientbound(&set_compression, login_limits())
        .map_err(|_| AdmissionError::Input)?;
    let mut frames = encode_uncompressed(set_compression.id(), &comp_payload, framing())
        .map_err(|_| AdmissionError::Input)?;

    let (finished_id, finished_payload) = encode_verified_login_finished_payload(evidence, uuid)?;
    let finished_frame = encode_compressed(finished_id, &finished_payload, threshold, framing())
        .map_err(|_| AdmissionError::Input)?;
    frames
        .try_reserve(finished_frame.len())
        .map_err(|_| AdmissionError::Input)?;
    frames.extend_from_slice(&finished_frame);
    Ok(frames)
}

/// Same original authenticated LoginFinished/actual ACK/cipher handoff for both
/// owned and borrowed controllers. Policy hooks never manufacture admission.
async fn finish_bounded<'a, A: ironleaf_host::session_authority::SessionAuthority>(
    evidence: BoundedSessionOwner<'a>,
    configuration: ConfigurationExchange,
    bootstrap: CandidateBootstrap<A>,
    maximum_bootstrap_bytes: usize,
    handoff: ConfigurationHandoff,
    terminal: HostTerminalPair<A>,
    timing: NativeTiming<'_>,
) -> Result<
    (
        ironleaf_host::diagnostic_connection::BoundedConnection<BoundedEncryptedTransport<'a>, A>,
        [u8; 16],
    ),
    NativeCustodySlot<UnstartedNativeCustody<A>>,
> {
    let HostTerminalPair {
        fence,
        resolver,
        unstarted_slot,
        mut ack,
    } = terminal;
    let NativeTiming {
        stop,
        auth_deadline,
    } = timing;
    let prepared = (|| -> Result<_, AdmissionError> {
        evidence.check()?;
        let uuid = evidence.uuid()?;
        if bootstrap.staged_bytes() > maximum_bootstrap_bytes {
            return Err(AdmissionError::Input);
        }
        let frame = encode_verified_login_transfer_frames(
            &evidence,
            uuid,
            configuration.compression_threshold(),
        )?;
        if evidence.profile()? != bootstrap.policy() {
            return Err(AdmissionError::Mismatch);
        }
        let deadline = evidence.deadline()?;
        let usage_witness = CipherUsageWitness::reserve();
        usage_witness.initialize(evidence.cipher_usage()?)?;
        Ok((uuid, frame, deadline, usage_witness))
    })();
    let (uuid, frame, deadline, usage_witness) = match prepared {
        Ok(value) => value,
        Err(error) => {
            let plan = match handoff {
                ConfigurationHandoff::Legacy => None,
                ConfigurationHandoff::Guarded(slot) => slot.take(),
            };
            let unstarted_slot = unstarted_slot.retain(retain_pre_auth_custody(
                configuration,
                bootstrap,
                fence,
                resolver,
                plan,
                error,
            ));
            return Err(unstarted_slot);
        }
    };
    let (pending, terminal_receiver) = native_output_custody::pair();
    let transport = BoundedEncryptedTransport {
        session: evidence,
        login_seal: None,
        pending,
        terminal_receiver: Cell::new(Some((terminal_receiver, resolver))),
        pending_writes: 0,
        usage_witness,
        failure_witness: TransportFailureWitness::default(),
    };
    let mut capsule = NativeTransferCapsule {
        ack_owner: {
            ack.frame = frame;
            ack.compression_threshold = configuration.compression_threshold();
            NativeAckOwner {
                transport,
                transfer: ack,
            }
        },
        configuration,
        bootstrap,
        fence,
        handoff,
        deadline,
        uuid,
    };
    let acknowledgment = if let Some(stop) = stop {
        match ironleaf_attempt_budget_candidate::AttemptBudget::new(auth_deadline, stop.clone()) {
            Ok(budget) => match budget.supervise(capsule.acknowledged()).await {
                Ok(result) => result,
                Err(error) => Err(budget_admission_error(error)),
            },
            Err(error) => Err(budget_admission_error(error)),
        }
    } else {
        capsule.acknowledged().await
    };
    let NativeTransferCapsule {
        ack_owner,
        configuration,
        bootstrap,
        fence,
        handoff,
        deadline,
        uuid,
    } = capsule;
    let NativeAckOwner {
        transport,
        transfer,
    } = ack_owner;
    let AckTransfer {
        frame,
        written,
        ack,
        ack_len,
        compression_threshold: _,
    } = *transfer;
    let consumed = match acknowledgment {
        Ok(consumed) => consumed,
        Err(error) => {
            let taken = transport.take_terminal_custody();
            drop(transport);
            let plan = match handoff {
                ConfigurationHandoff::Legacy => None,
                ConfigurationHandoff::Guarded(slot) => slot.take(),
            };
            let tail =
                ironleaf_host::diagnostic_connection::RetainedLoginTail::new(ack, 0, ack_len);
            let host = ironleaf_host::diagnostic_connection::FrozenUnstartedHost::retain_unstarted(
                configuration,
                bootstrap,
                plan,
                fence,
                tail,
            );
            let unstarted_slot = unstarted_slot.retain(UnstartedNativeCustody {
                host,
                taken,
                preauth_resolver: None,
                reason: Some(error),
                login_frame: frame,
                login_written: written,
                credit_snapshot: None,
            });
            return Err(unstarted_slot);
        }
    };
    let tail = ironleaf_host::diagnostic_connection::RetainedLoginTail::new(ack, consumed, ack_len);
    let context = (transport, configuration, bootstrap, deadline, tail, fence);
    dispatch_configuration_handoff(
        handoff,
        context,
        |(transport, configuration, bootstrap, deadline, tail, fence)| {
            ironleaf_host::diagnostic_connection::BoundedConnection::new_bounded_fenced(
                transport,
                configuration,
                bootstrap,
                deadline,
                tail,
                fence,
            )
        },
        |(transport, configuration, bootstrap, deadline, tail, fence), plan| {
            ironleaf_host::diagnostic_connection::BoundedConnection::new_bounded_guarded_fenced(
                transport,
                configuration,
                bootstrap,
                deadline,
                tail,
                Some(plan),
                fence,
            )
        },
        |(transport, configuration, bootstrap, deadline, tail, fence)| {
            ironleaf_host::diagnostic_connection::BoundedConnection::new_bounded_guarded_fenced(
                transport,
                configuration,
                bootstrap,
                deadline,
                tail,
                None,
                fence,
            )
        },
    )
    .map(|connection| (connection, uuid))
    .map_err(|failure| {
        let taken = failure.transport().take_terminal_custody();
        let host = failure.freeze();
        unstarted_slot.retain(UnstartedNativeCustody {
            host,
            taken,
            preauth_resolver: None,
            reason: None,
            login_frame: frame,
            login_written: written,
            credit_snapshot: None,
        })
    })
}

/// Actual service admission precedes resident attachment. The factory currently
/// refuses missing qualified native bindings before any model borrow, Play or
/// output. Callers cannot pass registry words or a claimed service identity.
pub async fn run_bounded_controlled<'a, 'r>(
    owner: &'a mut ConnectionAdmissionOwner,
    configuration: ConfigurationExchange,
    resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
    plan: crate::assembly::ControlledConnectionPlan,
    credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
    timing: NativeTiming<'_>,
) -> Result<
    (
        ironleaf_host::diagnostic_connection::BoundedConnection<
            BoundedEncryptedTransport<'a>,
            crate::survival_session::ResidentAuthority<'r>,
        >,
        [u8; 16],
    ),
    ControlledFinishFailure<'a, 'r, crate::survival_session::ResidentAuthority<'r>>,
> {
    let NativeTiming {
        stop,
        auth_deadline,
    } = timing;
    run_bounded_controlled_with_release_arm(
        owner,
        configuration,
        resident,
        membership,
        plan,
        credits,
        ControlledRunOptions {
            custody: ControlledArmAndReservations {
                purpose: ControlledPurpose::Legacy,
                arm: None,
                config_slot: None,
                reservations: ControlledReservations::reserve(),
            },
            timing: NativeTiming {
                stop,
                auth_deadline,
            },
        },
    )
    .await
}

pub(crate) async fn run_bounded_controlled_with_release_arm<'a, 'r>(
    owner: &'a mut ConnectionAdmissionOwner,
    configuration: ConfigurationExchange,
    resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
    plan: crate::assembly::ControlledConnectionPlan,
    credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
    options: ControlledRunOptions<'_, 'a, 'r, '_>,
) -> Result<
    (
        ironleaf_host::diagnostic_connection::BoundedConnection<
            BoundedEncryptedTransport<'a>,
            crate::survival_session::ResidentAuthority<'r>,
        >,
        [u8; 16],
    ),
    ControlledFinishFailure<'a, 'r, crate::survival_session::ResidentAuthority<'r>>,
> {
    let ControlledRunOptions { custody, timing } = options;
    let ControlledArmAndReservations {
        purpose,
        arm,
        reservations,
        config_slot,
    } = custody;
    let ControlledReservations {
        config_only,
        cipher_buffers: _,
        guarded_plan,
        ack,
        entry: _entry,
        preauthority,
        arm_borrow,
        bootstrap: bootstrap_slot,
        unstarted: unstarted_slot,
        arm_failure: arm_failure_slot,
    } = reservations;
    let NativeTiming {
        stop,
        auth_deadline,
    } = timing;
    macro_rules! retain_pre_authority {
        ($error:expr) => {
            return Err(ControlledFinishFailure::PreAuthority(preauthority.retain(
                retain_controlled_pre_authority(configuration, plan, arm, purpose, $error, credits),
            )))
        };
    }
    if !configuration.is_initial_output_boundary() {
        retain_pre_authority!(AdmissionError::Input);
    }
    let evidence = match capture_session(owner, stop, auth_deadline).await {
        Ok(value) => value,
        Err(error) => retain_pre_authority!(error),
    };
    if let Err(error) = evidence.check() {
        retain_pre_authority!(error);
    }
    let identity = match evidence.uuid() {
        Ok(value) => value,
        Err(error) => retain_pre_authority!(error),
    };
    if !membership.contains(&identity) {
        retain_pre_authority!(AdmissionError::Refused);
    }
    let (bindings, wire) = match crate::assembly::qualified_controlled_bindings() {
        Ok(value) => value,
        Err(error) => retain_pre_authority!(error),
    };
    let expected_configuration = match qualified_controlled_configuration_plan() {
        Ok(value) => value,
        Err(error) => retain_pre_authority!(error),
    };
    if expected_configuration.preflight(&configuration).is_err() {
        let mut retained = retain_controlled_pre_authority(
            configuration,
            plan,
            arm,
            purpose,
            AdmissionError::Mismatch,
            credits,
        );
        retained.expected_configuration = Some(expected_configuration);
        return Err(ControlledFinishFailure::PreAuthority(
            preauthority.retain(retained),
        ));
    }
    if purpose == ControlledPurpose::ConfigurationOnly {
        let (reserved, slot, arm) = match (config_only, config_slot, arm) {
            (Some(reserved), Some(slot), Some(arm)) if slot.is_none() => (reserved, slot, arm),
            (_, _, arm) => {
                let mut retained = retain_controlled_pre_authority(
                    configuration,
                    plan,
                    arm,
                    purpose,
                    AdmissionError::Refused,
                    credits,
                );
                retained.expected_configuration = Some(expected_configuration);
                return Err(ControlledFinishFailure::PreAuthority(
                    preauthority.retain(retained),
                ));
            }
        };
        let ConfigOnlyReservations {
            host,
            owner: _,
            writer,
            receiver,
            fence,
            resolver,
            usage,
            failure,
        } = reserved;
        let transport = BoundedEncryptedTransport {
            session: evidence,
            login_seal: None,
            pending: writer,
            terminal_receiver: Cell::new(Some((receiver, resolver))),
            pending_writes: 0,
            usage_witness: usage,
            failure_witness: failure,
        };
        **slot = Some(ConfigOnlyPhase::AckPending(ConfigOnlyAckFailure {
            ack_owner: NativeAckOwner {
                transport,
                transfer: ack,
            },
            configuration,
            expected: expected_configuration,
            fence,
            host_slot: ConfigHostSlot::Legacy(host),
            arm,
            resident,
            plan,
            _auth_deadline: auth_deadline,
            _expected_window: None,
            deadline: None,
            policy: None,
            uuid: identity,
            taken: None,
            error: None,
            credits_cells: credits.cells,
            credits_comparisons: credits.comparisons,
        }));
        if !slot.prepared_vacant() {
            if let Some(ConfigOnlyPhase::AckPending(state)) = slot.as_mut() {
                state.error = Some(AdmissionError::Refused);
            }
            return Err(ControlledFinishFailure::ConfigurationCompleted);
        }
        // All preparation touches the exact retained session and slot. A failed
        // observation remains in the outer slot; no default usage is created.
        let prepared = match slot.as_mut() {
            Some(ConfigOnlyPhase::AckPending(state)) => (|| -> Result<(), AdmissionError> {
                if !state.resident.matches_session_identity(state.uuid)
                    || !state.resident.matches_reserved_release_arm(&state.arm)
                {
                    return Err(AdmissionError::Mismatch);
                }
                let transport = &state.ack_owner.transport;
                state.deadline = Some(transport.session.deadline()?);
                state.policy = Some(transport.session.profile()?);
                transport
                    .usage_witness
                    .initialize(transport.session.cipher_usage()?)?;
                state.ack_owner.transfer.compression_threshold =
                    state.configuration.compression_threshold();
                state.ack_owner.transfer.frame = encode_verified_login_transfer_frames(
                    &transport.session,
                    state.uuid,
                    state.configuration.compression_threshold(),
                )?;
                Ok(())
            })(),
            _ => Err(AdmissionError::Refused),
        };
        if let Err(error) = prepared {
            if let Some(ConfigOnlyPhase::AckPending(state)) = slot.as_mut() {
                state.error = Some(error);
            }
            return Err(ControlledFinishFailure::ConfigurationCompleted);
        }
        // The supervisor only borrows the phase already owned by run_one.
        let acknowledgment = match slot.as_mut() {
            Some(ConfigOnlyPhase::AckPending(state)) => {
                let transfer = &mut state.ack_owner;
                let future = acknowledge_retained_transfer(
                    &mut transfer.transport,
                    &mut transfer.transfer,
                    state.uuid,
                );
                if let Some(stop) = stop {
                    match ironleaf_attempt_budget_candidate::AttemptBudget::new(
                        auth_deadline,
                        stop.clone(),
                    ) {
                        Ok(budget) => match budget.supervise(future).await {
                            Ok(result) => result,
                            Err(error) => Err(budget_admission_error(error)),
                        },
                        Err(error) => Err(budget_admission_error(error)),
                    }
                } else {
                    future.await
                }
            }
            _ => Err(AdmissionError::Refused),
        };
        let consumed = match acknowledgment {
            Ok(consumed) => consumed,
            Err(error) => {
                if let Some(ConfigOnlyPhase::AckPending(state)) = slot.as_mut() {
                    state.error = Some(error);
                }
                return Err(ControlledFinishFailure::ConfigurationCompleted);
            }
        };
        if let Some(ConfigOnlyPhase::AckPending(state)) = slot.as_mut() {
            state.taken = state.ack_owner.transport.take_terminal_custody();
            if state
                .taken
                .as_ref()
                .is_none_or(|native| !native.matches_resident(state.resident))
                || state.deadline.is_none()
                || state.policy.is_none()
            {
                state.error = Some(AdmissionError::Mismatch);
                return Err(ControlledFinishFailure::ConfigurationCompleted);
            }
        } else {
            return Err(ControlledFinishFailure::ConfigurationCompleted);
        }
        let Some(phase) = slot.take() else {
            return Err(ControlledFinishFailure::ConfigurationCompleted);
        };
        let ConfigOnlyPhase::AckPending(mut state) = phase else {
            **slot = Some(phase);
            return Err(ControlledFinishFailure::ConfigurationCompleted);
        };
        let native = match state.taken.take() {
            Some(native) => native,
            None => {
                **slot = Some(ConfigOnlyPhase::AckPending(state));
                return Err(ControlledFinishFailure::ConfigurationCompleted);
            }
        };
        let (deadline, policy) = match (state.deadline, state.policy) {
            (Some(deadline), Some(policy)) => (deadline, policy),
            _ => {
                state.taken = Some(native);
                **slot = Some(ConfigOnlyPhase::AckPending(state));
                return Err(ControlledFinishFailure::ConfigurationCompleted);
            }
        };
        let Some(mut prepared_storage) = slot.take_vacant_prepared() else {
            state.taken = Some(native);
            **slot = Some(ConfigOnlyPhase::AckPending(state));
            return Err(ControlledFinishFailure::ConfigurationCompleted);
        };
        let NativeAckOwner {
            transport,
            transfer,
        } = state.ack_owner;
        let AckTransfer {
            frame,
            written,
            ack,
            ack_len,
            compression_threshold: _,
        } = *transfer;
        let tail =
            ironleaf_host::diagnostic_connection::RetainedLoginTail::new(ack, consumed, ack_len);
        let host = state
            .host_slot
            .fill(ironleaf_host::diagnostic_connection::FencedCoreInputs {
                transport,
                configuration: state.configuration,
                policy,
                deadline,
                tail,
                plan: Some(state.expected),
                fence: state.fence,
            })
            .prepare();
        **slot = Some(match host {
            Ok(core) => {
                prepared_storage.values.push(ConfigOnlyPreattached {
                    core,
                    native,
                    arm: state.arm,
                    resident: state.resident,
                    _plan: state.plan,
                    _login_frame: frame,
                    _login_written: written,
                    _credits_cells: state.credits_cells,
                    _credits_comparisons: state.credits_comparisons,
                    poll_error: None,
                });
                ConfigOnlyPhase::Prepared(prepared_storage)
            }
            Err(host) => ConfigOnlyPhase::HostBuildFailed(ConfigOnlyHostBuildFailure {
                host,
                _native: native,
                _arm: state.arm,
                _resident: state.resident,
                _plan: state.plan,
                _login_frame: frame,
                _login_written: written,
                _credits_cells: state.credits_cells,
                _credits_comparisons: state.credits_comparisons,
            }),
        });
        return Err(ControlledFinishFailure::ConfigurationCompleted);
    }
    let guarded_plan = match guarded_plan {
        Some(slot) => match slot.retain(expected_configuration) {
            (slot, None) => slot,
            (slot, Some(expected)) => {
                let mut retained = retain_controlled_pre_authority(
                    configuration,
                    plan,
                    arm,
                    purpose,
                    AdmissionError::Refused,
                    credits,
                );
                retained.expected_configuration = Some(expected);
                retained.retained_guarded_storage = Some(slot);
                return Err(ControlledFinishFailure::PreAuthority(
                    preauthority.retain(retained),
                ));
            }
        },
        None => {
            let mut retained = retain_controlled_pre_authority(
                configuration,
                plan,
                arm,
                purpose,
                AdmissionError::Refused,
                credits,
            );
            retained.expected_configuration = Some(expected_configuration);
            return Err(ControlledFinishFailure::PreAuthority(
                preauthority.retain(retained),
            ));
        }
    };
    let authority = match resident.borrow_authenticated_with_release_arm_lossless(
        &evidence,
        arm,
        arm_failure_slot,
    ) {
        Ok(authority) => authority,
        Err(failure) => {
            return Err(ControlledFinishFailure::ArmBorrow(arm_borrow.retain(
                ControlledArmBorrowCustody {
                    configuration,
                    plan,
                    expected_configuration: guarded_plan,
                    failure,
                    credits_cells: credits.cells,
                    credits_comparisons: credits.comparisons,
                },
            )));
        }
    };
    if authority.check_binding_profile(&bindings).is_err() {
        return Err(ControlledFinishFailure::Bootstrap(bootstrap_slot.retain(
            ControlledBootstrapCustody {
                configuration,
                plan,
                expected_configuration: guarded_plan,
                stage: ControlledBootstrapStage::BindingRefused(authority),
                credits_cells: credits.cells,
                credits_comparisons: credits.comparisons,
            },
        )));
    }
    let maximum = plan.limits.maximum_bytes;
    let bootstrap_result = CandidateBootstrap::new_controlled_motion_lossless(
        authority,
        bindings,
        wire,
        plan.spec,
        plan.limits,
        plan.finite,
        credits,
    );
    let bootstrap = match bootstrap_result {
        Ok(bootstrap) => bootstrap,
        Err(failure) => {
            return Err(ControlledFinishFailure::Bootstrap(bootstrap_slot.retain(
                ControlledBootstrapCustody {
                    configuration,
                    plan,
                    expected_configuration: guarded_plan,
                    stage: ControlledBootstrapStage::Constructor(failure),
                    credits_cells: credits.cells,
                    credits_comparisons: credits.comparisons,
                },
            )));
        }
    };
    let (fence, resolver) = ironleaf_host::diagnostic_connection::host_terminal_pair();
    finish_bounded(
        evidence,
        configuration,
        bootstrap,
        maximum,
        ConfigurationHandoff::Guarded(guarded_plan),
        HostTerminalPair {
            fence,
            resolver,
            unstarted_slot,
            ack,
        },
        NativeTiming {
            stop,
            auth_deadline,
        },
    )
    .await
    .map_err(|mut custody| {
        if let Some(value) = custody.get_mut() {
            value.credit_snapshot = Some((credits.cells, credits.comparisons));
        }
        ControlledFinishFailure::Unstarted(custody)
    })
}

/// Compose the actual sealed controlled entry with the original shared driver
/// and terminal release. The native mapping factory remains refused; this is
/// not a listener or an authenticated fixture/registry override.
///
/// The context is issued only at the original pre-authentication boundary. Its
/// public name does not expose a clock, cancellation or identity constructor.
/// ```compile_fail
/// use ironleaf_playtest_host::session_pipeline::DeclaredAdmission;
/// fn cannot_clone(context: DeclaredAdmission) { let _ = context.clone(); }
/// ```
/// ```compile_fail
/// use ironleaf_playtest_host::session_pipeline::DeclaredAdmission;
/// fn cannot_construct() { let _ = DeclaredAdmission { }; }
/// ```
/// ```compile_fail
/// use ironleaf_playtest_host::session_pipeline::DeclaredAdmission;
/// fn cannot_extract(admission: &mut DeclaredAdmission) { let _ = &mut admission.owner; }
/// ```
/// ```compile_fail
/// use ironleaf_playtest_host::{
///     assembly::ControlledConnectionPlan,
///     session_pipeline::{run_controlled_session, BoundedEncryptedTransport, ControlledConnectionOutcome, DeclaredAdmission},
///     survival_session::{ResidentAuthority, ResidentSurvivalSession},
/// };
/// async fn cannot_escape_local<'r>(
///     mut local: DeclaredAdmission,
///     configuration: ironleaf_java::configuration_exchange::ConfigurationExchange,
///     resident: &'r mut ResidentSurvivalSession,
///     membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
///     plan: ControlledConnectionPlan,
///     credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
/// ) -> ControlledConnectionOutcome<'r, BoundedEncryptedTransport<'static>, ResidentAuthority<'r>> {
///     run_controlled_session(&mut local, configuration, resident, membership, plan, credits, None).await
/// }
/// ```
pub async fn run_controlled_session<'a, 'r>(
    context: &'a mut DeclaredAdmission,
    configuration: ConfigurationExchange,
    resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
    plan: crate::assembly::ControlledConnectionPlan,
    credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
    stop: Option<&ironleaf_attempt_budget_candidate::Cancellation>,
) -> ControlledConnectionOutcome<
    'r,
    BoundedEncryptedTransport<'a>,
    crate::survival_session::ResidentAuthority<'r>,
> {
    crate::session_loop::run_declared_controlled(
        context,
        (configuration, plan),
        resident,
        membership,
        credits,
        stop,
        ControlledArmAndReservations {
            purpose: ControlledPurpose::Legacy,
            arm: None,
            config_slot: None,
            reservations: ControlledReservations::reserve(),
        },
    )
    .await
}

/// Actual accepted socket and native login, with the original server clocks.
/// These inputs cannot construct an authenticated identity or resident authority.
/// The profile comes from `login`; there is no independent policy override.
pub struct ControlledSocketInput {
    pub stream: std::net::TcpStream,
    pub login: ironleaf_native_offline_candidate::NativeLogin,
    pub configuration: ConfigurationExchange,
    pub started: std::time::Instant,
    pub auth_deadline: std::time::Instant,
    pub whole_deadline: std::time::Instant,
    pub plan: crate::assembly::ControlledConnectionPlan,
}

/// Only failures before the controlled connection transfer are outer errors.
/// The preparation error retains its actual type and any existing owned state.
#[must_use]
pub struct ControlledSocketEntryError {
    state: NativeCustodySlot<ControlledSocketEntryState>,
}
pub(crate) struct ControlledSocketEntryState {
    purpose: ControlledPurpose,
    cause: ControlledSocketEntryCause,
    input: ControlledSocketCustody,
    arm: Option<crate::controlled_resident_loop::ReleaseArm>,
}
#[derive(Debug)]
enum ControlledSocketEntryCause {
    Occupied,
    Reservation(String),
    Preparation(crate::launch::LaunchError),
}
// The two branches are populated exclusively by the constructors below.
struct ControlledSocketCustody {
    whole: Option<ControlledSocketInput>,
    after: Option<ControlledSocketAfterPreparation>,
}
struct ControlledSocketAfterPreparation {
    configuration: ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    started: std::time::Instant,
    auth_deadline: std::time::Instant,
    whole_deadline: std::time::Instant,
}
impl ControlledSocketEntryError {
    /// Read the exact reservation refusal without releasing retained custody.
    pub fn reservation_error(&self) -> Option<&str> {
        match &self.state.retained()?.cause {
            ControlledSocketEntryCause::Reservation(error) => Some(error.as_str()),
            _ => None,
        }
    }
    /// Read the exact preparation failure without extracting the retained owner.
    pub fn preparation_error(&self) -> Option<&crate::launch::LaunchError> {
        match &self.state.retained()?.cause {
            ControlledSocketEntryCause::Preparation(error) => Some(error),
            _ => None,
        }
    }
}
impl std::fmt::Debug for ControlledSocketEntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some(state) = self.state.retained() else {
            return f
                .debug_struct("ControlledSocketEntryError")
                .field("state", &"missing")
                .finish();
        };
        let mut result = f.debug_struct("ControlledSocketEntryError");
        result
            .field("cause", &state.cause)
            .field("purpose", &state.purpose)
            .field("arm_retained", &state.arm.is_some());
        if let Some(input) = &state.input.whole {
            result
                .field("input_stage", &"whole")
                .field(
                    "configuration_initial",
                    &input.configuration.is_initial_output_boundary(),
                )
                .field("maximum_bytes", &input.plan.limits.maximum_bytes)
                .field(
                    "deadlines",
                    &(input.started, input.auth_deadline, input.whole_deadline),
                );
        } else if let Some(input) = &state.input.after {
            result
                .field("input_stage", &"socket-login-consumed")
                .field(
                    "configuration_initial",
                    &input.configuration.is_initial_output_boundary(),
                )
                .field("maximum_bytes", &input.plan.limits.maximum_bytes)
                .field(
                    "deadlines",
                    &(input.started, input.auth_deadline, input.whole_deadline),
                );
        } else {
            result.field("input_stage", &"missing");
        }
        result.finish_non_exhaustive()
    }
}

/// Prepare the actual socket before authenticated attachment to the separately
/// owned resident, then return the complete existing controlled outcome without
/// flattening it.
/// ROOT must retain the existing prelaunch/native-construction supervision.
/// This library entry does not enable the production frontend or listener, and
/// the native binding factory still refuses unqualified mappings.
///
/// `slot` belongs to the outer caller. An occupied slot is refused before any
/// preparation or resident mutation. Every pre-connection error drops the unused
/// incoming socket/login under their existing ownership rules. Successful
/// preparation stores one opaque admission in the previously empty slot, which
/// stays occupied after *all* delegated outcomes, including admission refusal.
/// Occupancy alone is not authenticated identity, Play or save evidence. There
/// is no automatic clear, replacement or reconnect retry.
///
/// Both outer owners must outlive the complete returned outcome, especially a
/// retained `ReleaseBlocked` connection. Poll the connected tail to a consistent
/// outcome; do not wrap it in a timeout that drops the connection-owning future.
/// No legacy store, save conversion or persistence-root selection occurs here.
///
/// A connection cannot escape an admission slot local to this call:
/// ```compile_fail
/// use ironleaf_playtest_host::{
///     session_pipeline::{run_controlled_socket, BoundedEncryptedTransport,
///         ControlledConnectionOutcome, ControlledSocketEntryError, ControlledSocketInput},
///     survival_session::{ResidentAuthority, ResidentSurvivalSession},
/// };
/// async fn cannot_escape_local<'r>(
///     resident: &'r mut ResidentSurvivalSession,
///     input: ControlledSocketInput,
///     membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
///     credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
/// ) -> Result<ControlledConnectionOutcome<'r, BoundedEncryptedTransport<'static>,
///     ResidentAuthority<'r>>, ControlledSocketEntryError> {
///     let mut local = None;
///     run_controlled_socket(&mut local, resident, input, membership, credits, None).await
/// }
/// ```
/// Resident authority cannot escape a resident owner local to this call:
/// ```compile_fail
/// use ironleaf_playtest_host::{
///     session_pipeline::{run_controlled_socket, BoundedEncryptedTransport,
///         ControlledConnectionOutcome, ControlledSocketEntryError, ControlledSocketInput,
///         DeclaredAdmission},
///     survival_session::{ResidentAuthority, ResidentSurvivalSession},
/// };
/// async fn cannot_escape_local_resident<'a>(
///     slot: &'a mut Option<DeclaredAdmission>,
///     mut local: ResidentSurvivalSession,
///     input: ControlledSocketInput,
///     membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
///     credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
/// ) -> Result<ControlledConnectionOutcome<'r, BoundedEncryptedTransport<'a>,
///     ResidentAuthority<'static>>, ControlledSocketEntryError> {
///     run_controlled_socket(slot, &mut local, input, membership, credits, None).await
/// }
/// ```
/// The pending future exclusively borrows the outer slot before its first poll:
/// ```compile_fail
/// use ironleaf_playtest_host::{
///     session_pipeline::{run_controlled_socket, ControlledSocketInput, DeclaredAdmission},
///     survival_session::ResidentSurvivalSession,
/// };
/// async fn cannot_reset_pending(
///     slot: &mut Option<DeclaredAdmission>,
///     resident: &mut ResidentSurvivalSession,
///     input: ControlledSocketInput,
///     membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
///     credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
/// ) {
///     let pending = run_controlled_socket(slot, resident, input, membership, credits, None);
///     *slot = None;
///     let _ = pending.await;
/// }
/// ```
/// A retained blocked connection also keeps that exclusive borrow:
/// ```compile_fail
/// use ironleaf_playtest_host::{
///     session_pipeline::{run_controlled_socket, ControlledConnectionOutcome,
///         ControlledSocketInput, DeclaredAdmission},
///     survival_session::ResidentSurvivalSession,
/// };
/// async fn cannot_reset_blocked(
///     slot: &mut Option<DeclaredAdmission>,
///     resident: &mut ResidentSurvivalSession,
///     input: ControlledSocketInput,
///     membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
///     credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
/// ) {
///     if let Ok(ControlledConnectionOutcome::ReleaseBlocked { connection, .. }) =
///         run_controlled_socket(slot, resident, input, membership, credits, None).await {
///         *slot = None;
///         drop(connection);
///     }
/// }
/// ```
pub async fn run_controlled_socket<'a, 'r>(
    slot: &'a mut Option<DeclaredAdmission>,
    resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    input: ControlledSocketInput,
    membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
    credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
    stop: Option<&ironleaf_attempt_budget_candidate::Cancellation>,
) -> Result<
    ControlledConnectionOutcome<
        'r,
        BoundedEncryptedTransport<'a>,
        crate::survival_session::ResidentAuthority<'r>,
    >,
    ControlledSocketEntryError,
> {
    run_controlled_socket_inner(
        AdmissionDestination::Raw(slot),
        resident,
        input,
        membership,
        credits,
        stop,
        (
            ControlledReservations::reserve(),
            ControlledPurpose::Legacy,
            None,
        ),
    )
    .await
}

/// Owns the exact inserted admission and its private attempt identity.
/// No mutable access or replacement of the inner admission is exposed.
pub(crate) struct AdmissionSlot {
    admission: Option<DeclaredAdmission>,
    bound: Option<std::sync::Arc<crate::controlled_resident_loop::DeliveryState>>,
}
pub(crate) struct RetirementPermit(());
// Only tests may probe the resident-side identity check without constructing an
// authenticated DeclaredAdmission or claiming a successful retirement.
#[cfg(test)]
pub(crate) fn test_retirement_permit() -> RetirementPermit {
    RetirementPermit(())
}
#[cfg(test)]
/// Private-field witness that the exact slot, resident, release arm and
/// receiver were checked together. It is not authentication evidence.
pub(crate) struct ConfigCapturePermit<'a> {
    admission: &'a mut DeclaredAdmission,
}
#[cfg(test)]
impl<'a> ConfigCapturePermit<'a> {
    pub(crate) fn into_admission(self) -> &'a mut DeclaredAdmission {
        self.admission
    }
}
impl AdmissionSlot {
    // Reserved for the controlled frontend owner, which is not wired yet.
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self {
            admission: None,
            bound: None,
        }
    }
    #[cfg(test)]
    /// Install only the exact completed owner after its current deadline and
    /// cancellation checks. An occupied slot or refused handoff leaves both
    /// this slot and the caller-owned admission unchanged.
    pub(crate) fn install_completed<S: crate::session_loop::AdmissionStorage>(
        &mut self,
        checked: crate::session_loop::CheckedAdmissionInstall<'_, S>,
    ) -> bool {
        let (source, arm, stop) = checked.into_parts();
        if self.admission.is_some() || self.bound.is_some() || !arm.is_reserved() {
            return false;
        }
        let Some(admission) = source.take_completed(stop) else {
            return false;
        };
        self.bound = Some(arm.state().clone());
        self.admission = Some(admission);
        true
    }

    #[cfg(test)]
    /// Borrow the exact previously installed admission for one acquisition.
    /// The caller owns `capsule` outside the future and retains both the
    /// actual session and errors if a final supervisor check refuses.
    pub(crate) async fn capture_config_session_into<'a, 'r>(
        &'a mut self,
        capsule: &mut crate::controlled_resident_loop::ConfigOnlyPreAuthCapsule<'a, 'r>,
        resident: &crate::survival_session::ResidentSurvivalSession,
        stop: Option<&ironleaf_attempt_budget_candidate::Cancellation>,
    ) -> Result<(), AdmissionError> {
        let binding = self.bound.as_ref().ok_or(AdmissionError::Refused)?;
        if !capsule.matches_reserved_owner(binding, resident) {
            return Err(AdmissionError::Mismatch);
        }
        let admission = self.admission.as_mut().ok_or(AdmissionError::Refused)?;
        let permit = ConfigCapturePermit { admission };
        crate::session_loop::capture_config_session_into(permit, capsule, stop).await
    }

    // Reserved for that owner after its authenticated admission is released.
    #[allow(dead_code)]
    pub(crate) fn acknowledge_and_retire(
        &mut self,
        resident: &mut crate::survival_session::ResidentSurvivalSession,
        ticket: crate::controlled_resident_loop::DeliveryTicket,
    ) -> Result<crate::survival_session::ConfirmedCheckpoint, crate::survival_session::SessionError>
    {
        let binding = self
            .bound
            .as_ref()
            .ok_or(crate::survival_session::SessionError::Policy)?;
        if self.admission.is_none() {
            return Err(crate::survival_session::SessionError::Policy);
        }
        resident.begin_delivery_retirement(&ticket, binding, RetirementPermit(()))?;
        // The resident remains fenced throughout owner destruction, including unwind.
        drop(self.admission.take());
        let checkpoint = ticket.finish_retirement(RetirementPermit(()))?;
        self.bound = None;
        Ok(checkpoint)
    }
}
enum AdmissionDestination<'a> {
    Raw(&'a mut Option<DeclaredAdmission>),
    Owned(
        &'a mut AdmissionSlot,
        crate::controlled_resident_loop::ReleaseArm,
    ),
}
pub(crate) async fn run_owned_controlled_socket<'a, 'r>(
    slot: &'a mut AdmissionSlot,
    resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    input: ControlledSocketInput,
    membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
    credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
    stop: Option<&ironleaf_attempt_budget_candidate::Cancellation>,
    custody: (
        crate::controlled_resident_loop::ReleaseArm,
        ControlledReservations<'a, 'r>,
        ControlledPurpose,
        Option<&mut ConfigOnlyPhaseSlot<'a, 'r>>,
    ),
) -> Result<
    ControlledConnectionOutcome<
        'r,
        BoundedEncryptedTransport<'a>,
        crate::survival_session::ResidentAuthority<'r>,
    >,
    ControlledSocketEntryError,
> {
    let (arm, reservations, purpose, config_slot) = custody;
    let destination = AdmissionDestination::Owned(slot, arm);
    run_controlled_socket_inner(
        destination,
        resident,
        input,
        membership,
        credits,
        stop,
        (reservations, purpose, config_slot),
    )
    .await
}
async fn run_controlled_socket_inner<'a, 'r>(
    destination: AdmissionDestination<'a>,
    resident: &'r mut crate::survival_session::ResidentSurvivalSession,
    input: ControlledSocketInput,
    membership: &ironleaf_host::uuid_allowlist::UuidAllowlist,
    credits: &mut ironleaf_integration::section_projection::ProjectionCredits,
    stop: Option<&ironleaf_attempt_budget_candidate::Cancellation>,
    requested: (
        ControlledReservations<'a, 'r>,
        ControlledPurpose,
        Option<&mut ConfigOnlyPhaseSlot<'a, 'r>>,
    ),
) -> Result<
    ControlledConnectionOutcome<
        'r,
        BoundedEncryptedTransport<'a>,
        crate::survival_session::ResidentAuthority<'r>,
    >,
    ControlledSocketEntryError,
> {
    // Every slot was reserved by the outer entry before socket I/O.
    let (reservations, purpose, config_slot) = requested;
    let ControlledReservations {
        config_only,
        cipher_buffers,
        guarded_plan,
        ack,
        entry: entry_slot,
        preauthority,
        arm_borrow,
        bootstrap,
        unstarted,
        arm_failure,
    } = reservations;
    if match &destination {
        AdmissionDestination::Raw(slot) => slot.is_some(),
        AdmissionDestination::Owned(slot, _) => slot.admission.is_some() || slot.bound.is_some(),
    } {
        let arm = match destination {
            AdmissionDestination::Raw(_) => None,
            AdmissionDestination::Owned(_, arm) => Some(arm),
        };
        return Err(ControlledSocketEntryError {
            state: entry_slot.retain(ControlledSocketEntryState {
                purpose,
                cause: ControlledSocketEntryCause::Occupied,
                input: ControlledSocketCustody {
                    whole: Some(input),
                    after: None,
                },
                arm,
            }),
        });
    }
    let policy = input.login.policy();
    let reservation = match crate::assembly::controlled_session_plan(
        input.started,
        input.auth_deadline,
        input.whole_deadline,
        policy,
        &input.configuration,
        &input.plan,
    ) {
        Ok(value) => value,
        Err(error) => {
            let arm = match destination {
                AdmissionDestination::Raw(_) => None,
                AdmissionDestination::Owned(_, arm) => Some(arm),
            };
            return Err(ControlledSocketEntryError {
                state: entry_slot.retain(ControlledSocketEntryState {
                    purpose,
                    cause: ControlledSocketEntryCause::Reservation(error),
                    input: ControlledSocketCustody {
                        whole: Some(input),
                        after: None,
                    },
                    arm,
                }),
            });
        }
    };
    let ControlledSocketInput {
        stream,
        login,
        configuration,
        started,
        auth_deadline,
        whole_deadline,
        plan,
    } = input;
    let admission_result = crate::session_loop::prepare_declared_admission(
        crate::session_loop::AdmissionInput {
            stream,
            login,
            plan: reservation,
            policy,
            started,
            auth_deadline,
            whole_deadline,
            buffers: cipher_buffers,
        },
        stop,
    )
    .await;
    let admission = match admission_result {
        Ok(value) => value,
        Err(error) => {
            let arm = match destination {
                AdmissionDestination::Raw(_) => None,
                AdmissionDestination::Owned(_, arm) => Some(arm),
            };
            return Err(ControlledSocketEntryError {
                state: entry_slot.retain(ControlledSocketEntryState {
                    purpose,
                    cause: ControlledSocketEntryCause::Preparation(error),
                    input: ControlledSocketCustody {
                        whole: None,
                        after: Some(ControlledSocketAfterPreparation {
                            configuration,
                            plan,
                            started,
                            auth_deadline,
                            whole_deadline,
                        }),
                    },
                    arm,
                }),
            });
        }
    };
    // The exclusive slot borrow spans preparation: the checked None cannot
    // change while awaiting. Insert exactly once, and retain Some on all paths.
    let (admission, arm) = match destination {
        AdmissionDestination::Raw(slot) => (slot.insert(admission), None),
        AdmissionDestination::Owned(slot, arm) => {
            slot.bound = Some(arm.state().clone());
            (slot.admission.insert(admission), Some(arm))
        }
    };
    Ok(crate::session_loop::run_declared_controlled(
        admission,
        (configuration, plan),
        resident,
        membership,
        credits,
        stop,
        ControlledArmAndReservations {
            purpose,
            arm,
            config_slot,
            reservations: ControlledReservations {
                config_only,
                cipher_buffers: None,
                guarded_plan,
                ack,
                entry: entry_slot,
                preauthority,
                arm_borrow,
                bootstrap,
                unstarted,
                arm_failure,
            },
        },
    )
    .await)
}

/// Diagnostic delivery must not replace a retained refusal if stderr is closed.
pub(crate) fn log_login_diagnostic(details: core::fmt::Arguments<'_>) {
    use std::io::Write;
    let _ = writeln!(
        std::io::stderr().lock(),
        "Original login diagnostic {details}"
    );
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
    fn config_ack_missing_storage_refuses_before_accessing_empty_phase() -> Result<(), &'static str>
    {
        use std::{
            future::Future,
            task::{Context, Poll, Waker},
        };
        let mut slot = ConfigOnlyPhaseSlot::try_reserve().map_err(|_| "reserve")?;
        let retained_storage = slot.prepared.take().ok_or("missing reservation")?;
        let phase_address = &*slot as *const _;
        {
            let mut future = std::pin::pin!(drive_config_ack_phase(&mut slot, None));
            assert!(matches!(
                future
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop())),
                Poll::Ready(Err(AdmissionError::Refused))
            ));
        }
        assert!(std::ptr::eq(phase_address, &*slot));
        assert!(slot.is_none());
        assert!(retained_storage.get().is_none());
        assert!(!slot.prepared_vacant());
        Ok(())
    }

    #[test]
    fn dropping_borrowed_partial_ack_future_retains_transfer_owner() -> Result<(), AdmissionError> {
        use std::{
            future::Future,
            task::{Context, Poll, Waker},
        };
        struct Script;
        impl CandidateTransport for Script {
            fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
                Ok(ReadResult::Pending)
            }
            fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
                Ok(WriteResult::Bytes(1))
            }
        }
        let mut owner = NativeAckOwner {
            transport: Script,
            transfer: AckTransfer::vacant(),
        };
        owner.transfer.frame = vec![7, 8, 9];
        let reserved = &*owner.transfer as *const AckTransfer;
        let mut future = Box::pin(async {
            owner.transfer.step(&mut owner.transport)?;
            std::future::pending::<()>().await;
            Ok::<(), AdmissionError>(())
        });
        assert!(matches!(
            future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop())),
            Poll::Pending
        ));
        drop(future);
        assert!(std::ptr::eq(reserved, &*owner.transfer));
        assert_eq!(owner.transfer.frame, [7, 8, 9]);
        assert_eq!(owner.transfer.written, 1);
        assert_eq!(owner.transfer.ack_len, 0);
        Ok(())
    }

    #[test]
    fn ack_transfer_retains_fragmented_ack_and_coalesced_tail() -> Result<(), AdmissionError> {
        struct Script {
            next: usize,
        }
        impl CandidateTransport for Script {
            fn read(&mut self, output: &mut [u8]) -> Result<ReadResult, TransportFault> {
                let bytes: &[u8] = match self.next {
                    0 => &[1],
                    1 => &[3, 2, 0, 0],
                    _ => return Ok(ReadResult::Pending),
                };
                output[..bytes.len()].copy_from_slice(bytes);
                self.next += 1;
                Ok(ReadResult::Bytes(bytes.len()))
            }
            fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
                Ok(WriteResult::Pending)
            }
        }
        let mut transfer = AckTransfer::vacant();
        let mut transport = Script { next: 0 };
        assert_eq!(transfer.step(&mut transport)?, None);
        assert_eq!(transfer.ack_len, 1);
        assert_eq!(transfer.step(&mut transport)?, Some(2));
        assert_eq!(&transfer.ack[..transfer.ack_len], &[1, 3, 2, 0, 0]);
        assert_eq!(&transfer.ack[2..transfer.ack_len], &[2, 0, 0]);
        Ok(())
    }

    #[test]
    fn controlled_expected_plan_remains_unavailable() {
        assert!(matches!(
            qualified_controlled_configuration_plan(),
            Err(AdmissionError::Refused)
        ));
    }

    #[test]
    fn guarded_handoff_selects_guard_and_retains_ack_tail() -> Result<(), AdmissionError> {
        let input = [1, 3, 2, 0, 0];
        let consumed = acknowledged_prefix(&input)?.ok_or(AdmissionError::Input)?;
        let plan =
            GuardedConfigurationPlan::new(vec![1], vec![2]).map_err(|_| AdmissionError::Input)?;
        let legacy_called = std::cell::Cell::new(false);
        let guarded_called = std::cell::Cell::new(false);
        let storage =
            GuardedPlanStorage::try_reserve(64 * 1024).map_err(|_| AdmissionError::Input)?;
        let (storage, refused) = storage.retain(plan);
        assert!(refused.is_none());
        let result = dispatch_configuration_handoff(
            ConfigurationHandoff::Guarded(storage),
            (&input[consumed..], 42_u8),
            |_| {
                legacy_called.set(true);
                false
            },
            |(tail, deadline), _owned_plan| {
                guarded_called.set(true);
                tail == [2, 0, 0] && deadline == 42
            },
            |_| false,
        );
        assert!(result);
        assert!(!legacy_called.get());
        assert!(guarded_called.get());
        Ok(())
    }

    #[test]
    fn legacy_handoff_is_explicit_and_retains_input() {
        let guarded_called = std::cell::Cell::new(false);
        let result = dispatch_configuration_handoff(
            ConfigurationHandoff::Legacy,
            (&[2, 0, 0][..], 42_u8),
            |(tail, deadline)| tail == [2, 0, 0] && deadline == 42,
            |_, _| {
                guarded_called.set(true);
                false
            },
            |_| false,
        );
        assert!(result);
        assert!(!guarded_called.get());
    }
    #[test]
    fn guarded_plan_storage_refuses_missing_and_occupied_without_legacy_fallback()
    -> Result<(), AdmissionError> {
        assert!(
            std::mem::size_of::<ConfigurationHandoff>()
                < std::mem::size_of::<GuardedConfigurationPlan>()
        );
        assert!(GuardedPlanStorage::try_reserve(0).is_err());
        let slot = GuardedPlanStorage::try_reserve(64 * 1024).map_err(|_| AdmissionError::Input)?;
        let plan =
            GuardedConfigurationPlan::new(vec![1], vec![2]).map_err(|_| AdmissionError::Input)?;
        let (slot, refused) = slot.retain(plan);
        assert!(refused.is_none());
        let other =
            GuardedConfigurationPlan::new(vec![3], vec![4]).map_err(|_| AdmissionError::Input)?;
        let (slot, other) = slot.retain(other);
        let other = other.ok_or(AdmissionError::Mismatch)?;
        assert_eq!(other.retained_lengths(), (1, 1));
        assert_eq!(
            slot.take().ok_or(AdmissionError::Input)?.retained_lengths(),
            (1, 1)
        );
        let empty =
            GuardedPlanStorage::try_reserve(64 * 1024).map_err(|_| AdmissionError::Input)?;
        let result = dispatch_configuration_handoff(
            ConfigurationHandoff::Guarded(empty),
            7,
            |_| false,
            |_, _| false,
            |value| value == 7,
        );
        assert!(result);
        Ok(())
    }

    #[test]
    fn first_failure_survives_owner_drop_and_preserves_closed_categories() {
        let witness = TransportFailureWitness::default();
        let retained = witness.clone();
        assert_eq!(retained.labels(), ("none", "none"));
        witness.record(TransportOperation::ReadCheck, AdmissionError::Expired);
        witness.record(TransportOperation::StageShutdown, AdmissionError::Cutover);
        drop(witness);
        assert_eq!(retained.labels(), ("read-check", "expired"));
        let witness = TransportFailureWitness::default();
        witness.record(TransportOperation::ReadPlaintext, AdmissionError::Cutover);
        assert_eq!(witness.labels(), ("read-plaintext", "crypto-cutover"));
        let witness = TransportFailureWitness::default();
        witness.record(TransportOperation::Write, AdmissionError::Socket);
        assert_eq!(witness.labels(), ("write", "socket"));
    }

    #[test]
    fn acknowledged_prefix_retains_only_bounded_coalesced_tail() -> Result<(), AdmissionError> {
        assert_eq!(acknowledged_prefix(&[])?, None);
        assert_eq!(acknowledged_prefix(&[1])?, None);
        assert_eq!(acknowledged_prefix(&[1, 3])?, Some(2));
        assert_eq!(acknowledged_prefix(&[1, 3, 2, 0, 0])?, Some(2));
        assert!(acknowledged_prefix(&[2, 3, 0]).is_err());
        Ok(())
    }

    #[test]
    fn compressed_acknowledged_prefix_and_transfer_accept_compressed_ack_and_tail()
    -> Result<(), AdmissionError> {
        assert_eq!(acknowledged_prefix_with_compression(&[], Some(256))?, None);
        assert_eq!(
            acknowledged_prefix_with_compression(&[2, 0], Some(256))?,
            None
        );
        assert_eq!(
            acknowledged_prefix_with_compression(&[2, 0, 3], Some(256))?,
            Some(3)
        );
        assert_eq!(
            acknowledged_prefix_with_compression(&[2, 0, 3, 2, 0, 0], Some(256))?,
            Some(3)
        );
        assert!(acknowledged_prefix_with_compression(&[1, 3], Some(256)).is_err());

        // Compressed ACK with threshold = 0 (DataLength = 1, zlib payload for [3]).
        let compressed_ack =
            encode_compressed(3, &[], 0, framing()).map_err(|_| AdmissionError::Input)?;
        assert_eq!(
            acknowledged_prefix_with_compression(&compressed_ack, Some(0))?,
            Some(compressed_ack.len())
        );

        struct Script {
            next: usize,
        }
        impl CandidateTransport for Script {
            fn read(&mut self, output: &mut [u8]) -> Result<ReadResult, TransportFault> {
                let bytes: &[u8] = match self.next {
                    0 => &[2, 0],
                    1 => &[3, 9, 0],
                    _ => return Ok(ReadResult::Pending),
                };
                output[..bytes.len()].copy_from_slice(bytes);
                self.next += 1;
                Ok(ReadResult::Bytes(bytes.len()))
            }
            fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
                Ok(WriteResult::Pending)
            }
        }
        let mut transfer = AckTransfer::vacant();
        transfer.compression_threshold = Some(256);
        let mut transport = Script { next: 0 };
        assert_eq!(transfer.step(&mut transport)?, None);
        assert_eq!(transfer.step(&mut transport)?, Some(3));
        assert_eq!(&transfer.ack[3..transfer.ack_len], &[9, 0]);
        Ok(())
    }
}

impl ironleaf_host::diagnostic_connection::SharedTransportShutdown
    for BoundedEncryptedTransport<'_>
{
    type Receipt = ironleaf_auth_admission_candidate::NativeCloseReceipt;
    type Error = ironleaf_auth_admission_candidate::NativeCloseError;
    fn shutdown_checked(&mut self) -> Result<Self::Receipt, Self::Error> {
        self.session.close_checked()
    }
}

#[cfg(test)]
mod checked_ack_host_tests {
    use super::*;

    #[test]
    fn missing_host_refuses_before_moving_reservations_and_retains_ack_and_pairs()
    -> Result<(), String> {
        let (parts, ack): (PairedConfigReservations<'static, 'static>, _) =
            reserve_config_only_parts_with_host(None);
        let mut storage = Some(parts);
        let before = storage.as_ref().ok_or("missing reservation")? as *const _;
        let writer = &storage.as_ref().ok_or("missing writer")?.writer as *const _;
        let ack_pointer = &*ack as *const _;
        for _ in 0..2 {
            assert!(take_ready_config_reservations(&mut storage).is_err());
            let retained = storage.as_ref().ok_or("lost reservation on missing host")?;
            assert_eq!(retained as *const _, before);
            assert_eq!(&retained.writer as *const _, writer);
            assert!(retained.host.is_none());
            assert_eq!(&*ack as *const _, ack_pointer);
        }
        Ok(())
    }

    #[test]
    fn ready_seed_has_nonoptional_host_and_restore_keeps_native_pair_and_ack() -> Result<(), String>
    {
        // Only a vacant storage fixture, not an authentication or ACK receipt.
        let carrier = crate::session_loop::AdmissionCarrier::<'static>::try_reserve(64 * 1024)
            .map_err(|e| format!("{e:?}"))?;
        let host = carrier.into_host().map_err(|_| "empty storage refused")?;
        let (mut parts, ack): (PairedConfigReservations<'static, 'static>, _) =
            reserve_config_only_parts_with_host(Some(host));
        // Unit output-pair generation, not a fabricated authenticated session.
        parts.writer.bind(17).map_err(|e| format!("{e:?}"))?;
        parts
            .writer
            .stage(&[2, 3, 5])
            .map_err(|e| format!("{e:?}"))?;
        parts.writer.staged().map_err(|e| format!("{e:?}"))?;
        let mut storage = Some(parts);
        let ack_pointer = &*ack as *const _;
        let ready = take_ready_config_reservations(&mut storage).map_err(|e| format!("{e:?}"))?;
        assert!(storage.is_none());
        assert!(take_ready_config_reservations(&mut storage).is_err());
        storage = Some(restore_pending_config_reservations(ready));
        assert!(storage.as_ref().is_some_and(|parts| parts.host.is_some()));
        assert_eq!(&*ack as *const _, ack_pointer);
        // Recover the same concrete writer/receiver pair after round-trip storage moves.
        let ready = take_ready_config_reservations(&mut storage).map_err(|e| format!("{e:?}"))?;
        assert_eq!(ready.writer.remaining().map_err(|e| format!("{e:?}"))?, 3);
        drop(ready.writer);
        let terminal = ready
            .receiver
            .take(17)
            .map_err(|_| "original pair not recoverable")?;
        assert!(terminal.matches_retained_segment(&[2, 3, 5]));
        assert_eq!(terminal.identity_and_attempt().0, Some(17));
        Ok(())
    }
}
