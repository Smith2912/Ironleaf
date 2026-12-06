//! Explicit inactive resident survival checkpoints under the original writer lock.
//! A checkpoint accepts neither a saved record nor a replacement generation.
//! Authentication, physical root admission and native connection dispatch remain
//! external application responsibilities.
use crate::survival_bridge::{
    BridgeError, BridgeLimits, BridgePolicy, CaptureFence, ExternalGeneration, TrustedBridgeInput,
    capture_encoded, restore_record,
};
use ironleaf_host::{motion_checkpoint::capture_snapshot, slice::SliceHost};
use ironleaf_integration::fractional_survival::{
    ControlledAction, ControlledError, ControlledRequest, ControlledSnapshot, FractionalSurvival,
    PreparedControlledInventory,
};
use ironleaf_model::BlockState;
use ironleaf_sim::{crafting::MatchedRecipe, player_motion::MotionProfile};
use ironleaf_storage::{
    host::{
        Durability, HostStore,
        survival::{LoadedSurvival, SurvivalHostError, SurvivalStoreBinding},
    },
    playable::MotionEntry,
    survival_record::{MaterialUnits, SurvivalError, SurvivalProfile, decode_survival_record},
};
use ironleaf_world::LocalBlockPos;
use std::{fmt, time::Instant};

#[derive(Debug)]
pub enum SessionError {
    Policy,
    Allocation,
    Deadline,
    ExistingTarget,
    InitialHasGeneration,
    InvalidGeneration,
    Frozen,
    Stamp,
    Unconfirmed,
    Authority(ControlledError),
    Bridge(BridgeError),
    Record(SurvivalError),
    Store(SurvivalHostError),
}

/// Immutable caller-supplied authority. The opaque rule ID is not authentication.
pub struct SurvivalSessionPolicy {
    input: TrustedBridgeInput,
    bridge: BridgePolicy,
    binding: SurvivalStoreBinding,
    limits: BridgeLimits,
    motion: Option<MotionProfile>,
}

fn copy_slice<T: Copy>(source: &[T]) -> Result<Vec<T>, SessionError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(source.len())
        .map_err(|_| SessionError::Allocation)?;
    result.extend_from_slice(source);
    Ok(result)
}

impl SurvivalSessionPolicy {
    pub fn try_new(
        input: TrustedBridgeInput,
        protected: &[(LocalBlockPos, BlockState)],
        limits: BridgeLimits,
        motion: Option<MotionProfile>,
    ) -> Result<Self, SessionError> {
        let bridge = BridgePolicy::new(input, protected).map_err(SessionError::Bridge)?;
        let p = bridge.stored_profile();
        let profile = SurvivalProfile {
            binding: p.binding,
            items: p.items,
            states: p.states,
            tool_durability: p.tool_durability,
            stack_limit: p.stack_limit,
            protected: copy_slice(&p.protected)?,
        };
        let binding = SurvivalStoreBinding {
            world_id: input.world_id,
            identity_key: input.identity,
            chunk: input.chunk,
            profile,
            source: MaterialUnits {
                wood: input.source_budget.wood,
                stone: input.source_budget.stone,
            },
            protected_positions: copy_slice(protected)?,
        };
        Ok(Self {
            input,
            bridge,
            binding,
            limits,
            motion,
        })
    }

    fn check_owner(&self, owner: &SliceHost) -> Result<(), SessionError> {
        let actual = owner.context();
        let expected = self.input.context;
        if actual.dimension_id != expected.dimension_id
            || actual.biome_id != expected.biome_id
            || actual.minimum_y != expected.minimum_y
            || actual.maximum_y != expected.maximum_y
            || owner.motion_profile() != self.motion
        {
            return Err(SessionError::Policy);
        }
        let view = owner
            .borrow_controlled_snapshot()
            .map_err(SessionError::Authority)?;
        if view.config() != self.input.config {
            return Err(SessionError::Policy);
        }
        Ok(())
    }
}

/// Counters alone miss controls/velocity changes that do not advance a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SavedSourceStamp {
    fence: CaptureFence,
    motion: Option<MotionEntry>,
}
impl SavedSourceStamp {
    fn observe(view: &ControlledSnapshot<'_>) -> Self {
        Self {
            fence: CaptureFence::observe(view),
            motion: view.motion().map(|motion| capture_snapshot(0, 0, motion)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationOutcome {
    NeverAttempted,
    PreparationRefused,
    Confirmed {
        generation: u64,
    },
    VisibleUnconfirmed {
        generation: u64,
    },
    DurableAfterDeadline {
        generation: u64,
    },
    StoreRefusedOrUncertain,
    LostBookend,
    /// Attached authority was dropped before its closed release completed.
    ReleaseAbandoned,
}

/// Complete opaque retained custody. This is not permission to retry or repair.
pub struct RetainedSurvivalParts {
    store: HostStore,
    policy: SurvivalSessionPolicy,
    owner: Option<SliceHost>,
    unadopted_owner: Option<FractionalSurvival>,
    loaded: Option<LoadedSurvival>,
    outcome: PublicationOutcome,
    retain_on_drop: bool,
    confirmed_generation: Option<u64>,
    saved_stamp: Option<SavedSourceStamp>,
    frozen: bool,
    #[cfg(feature = "native-http")]
    release_state: Option<std::sync::Arc<crate::controlled_resident_loop::DeliveryState>>,
}
fn delivery_blocked(parts: &RetainedSurvivalParts) -> bool {
    #[cfg(feature = "native-http")]
    if let Some(state) = &parts.release_state {
        return crate::controlled_resident_loop::blocks_user(state);
    }
    let _ = parts;
    false
}
impl RetainedSurvivalParts {
    pub fn shared_snapshot(&self) -> Result<Option<ControlledSnapshot<'_>>, SessionError> {
        if let Some(owner) = &self.owner {
            return owner
                .borrow_controlled_snapshot()
                .map(Some)
                .map_err(SessionError::Authority);
        }
        self.unadopted_owner
            .as_ref()
            .map(|owner| owner.borrow_controlled_snapshot())
            .transpose()
            .map_err(SessionError::Authority)
    }
    pub fn loaded(&self) -> Option<&LoadedSurvival> {
        self.loaded.as_ref()
    }
    pub fn outcome(&self) -> PublicationOutcome {
        self.outcome
    }
}
impl Drop for RetainedSurvivalParts {
    fn drop(&mut self) {
        let current = self
            .owner
            .as_ref()
            .and_then(|owner| owner.borrow_controlled_snapshot().ok())
            .map(|view| SavedSourceStamp::observe(&view));
        if self.retain_on_drop
            || self.frozen
            || delivery_blocked(self)
            || self.confirmed_generation.is_none()
            || self.saved_stamp.is_none()
            || current != self.saved_stamp
        {
            self.store.retain_reconciliation_marker();
        }
    }
}

pub struct AdmissionFailure {
    error: SessionError,
    retained: RetainedSurvivalParts,
}
impl AdmissionFailure {
    pub fn error(&self) -> &SessionError {
        &self.error
    }
    pub fn retained(&self) -> &RetainedSurvivalParts {
        &self.retained
    }
    pub fn into_retained_parts(self) -> RetainedSurvivalParts {
        self.retained
    }
}
impl fmt::Debug for AdmissionFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdmissionFailure")
            .field("error", &self.error)
            .field("outcome", &self.retained.outcome)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmedCheckpoint {
    generation: u64,
}
impl ConfirmedCheckpoint {
    pub fn generation(self) -> u64 {
        self.generation
    }
}

/// One resident host, one writer store and privately receipted generation history.
pub struct ResidentSurvivalSession {
    parts: RetainedSurvivalParts,
}
impl fmt::Debug for ResidentSurvivalSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResidentSurvivalSession")
            .field("frozen", &self.parts.frozen)
            .field("confirmed_generation", &self.parts.confirmed_generation)
            .finish_non_exhaustive()
    }
}

fn deadline(until: Instant) -> Result<(), SessionError> {
    if Instant::now() >= until {
        Err(SessionError::Deadline)
    } else {
        Ok(())
    }
}

impl ResidentSurvivalSession {
    #[allow(clippy::result_large_err)]
    pub fn adopt_initial(
        store: HostStore,
        owner: SliceHost,
        policy: SurvivalSessionPolicy,
        until: Instant,
    ) -> Result<Self, AdmissionFailure> {
        let parts = RetainedSurvivalParts {
            store,
            owner: Some(owner),
            policy,
            unadopted_owner: None,
            loaded: None,
            outcome: PublicationOutcome::NeverAttempted,
            retain_on_drop: true,
            confirmed_generation: None,
            saved_stamp: None,
            frozen: false,
            #[cfg(feature = "native-http")]
            release_state: None,
        };
        let checked = (|| {
            deadline(until)?;
            let owner = parts.owner.as_ref().ok_or(SessionError::Policy)?;
            parts.policy.check_owner(owner)?;
            let view = owner
                .borrow_controlled_snapshot()
                .map_err(SessionError::Authority)?;
            let stamp = SavedSourceStamp::observe(&view);
            if stamp.fence.persisted_generation.is_some() {
                return Err(SessionError::InitialHasGeneration);
            }
            if parts
                .store
                .probe_survival(&parts.policy.binding, parts.policy.limits.record)
                .map_err(SessionError::Store)?
                .is_some()
            {
                return Err(SessionError::ExistingTarget);
            }
            let _candidate = capture_encoded(
                &view,
                &parts.policy.bridge,
                stamp.fence,
                parts.policy.limits,
            )
            .map_err(SessionError::Bridge)?;
            if SavedSourceStamp::observe(&view) != stamp {
                return Err(SessionError::Stamp);
            }
            deadline(until)
        })();
        match checked {
            Ok(()) => {
                let mut parts = parts;
                parts.retain_on_drop = false;
                Ok(Self { parts })
            }
            Err(error) => Err(AdmissionFailure {
                error,
                retained: parts,
            }),
        }
    }

    #[allow(clippy::result_large_err)]
    pub fn load_confirmed(
        store: HostStore,
        policy: SurvivalSessionPolicy,
        expected_generation: u64,
        until: Instant,
    ) -> Result<Self, AdmissionFailure> {
        let mut parts = RetainedSurvivalParts {
            store,
            owner: None,
            policy,
            unadopted_owner: None,
            loaded: None,
            outcome: PublicationOutcome::NeverAttempted,
            retain_on_drop: true,
            confirmed_generation: None,
            saved_stamp: None,
            frozen: false,
            #[cfg(feature = "native-http")]
            release_state: None,
        };
        let checked = (|| {
            deadline(until)?;
            if expected_generation == 0 {
                return Err(SessionError::InvalidGeneration);
            }
            parts.loaded = Some(
                parts
                    .store
                    .load_survival(
                        &parts.policy.binding,
                        expected_generation,
                        parts.policy.limits.record,
                    )
                    .map_err(SessionError::Store)?,
            );
            let loaded = parts.loaded.as_ref().ok_or(SessionError::Policy)?;
            let generation = loaded.receipt().generation();
            if loaded.receipt().durability() != Durability::FileAndDirectorySynced
                || loaded.receipt().world_id() != parts.policy.input.world_id
            {
                return Err(SessionError::Unconfirmed);
            }
            let owner = restore_record(
                loaded.record(),
                &parts.policy.bridge,
                ExternalGeneration::new(expected_generation, generation)
                    .map_err(SessionError::Bridge)?,
                parts.policy.limits,
                parts.policy.motion,
            )
            .map_err(SessionError::Bridge)?;
            match SliceHost::from_controlled_owner(owner) {
                Ok(host) => parts.owner = Some(host),
                Err(owner) => {
                    parts.unadopted_owner = Some(owner);
                    return Err(SessionError::Policy);
                }
            }
            let owner = parts.owner.as_ref().ok_or(SessionError::Policy)?;
            parts.policy.check_owner(owner)?;
            let view = owner
                .borrow_controlled_snapshot()
                .map_err(SessionError::Authority)?;
            let stamp = SavedSourceStamp::observe(&view);
            let _candidate = capture_encoded(
                &view,
                &parts.policy.bridge,
                stamp.fence,
                parts.policy.limits,
            )
            .map_err(SessionError::Bridge)?;
            if SavedSourceStamp::observe(&view) != stamp {
                return Err(SessionError::Stamp);
            }
            deadline(until)?;
            Ok((generation, stamp))
        })();
        match checked {
            Ok((generation, stamp)) => {
                parts.loaded = None;
                parts.outcome = PublicationOutcome::Confirmed { generation };
                parts.confirmed_generation = Some(generation);
                parts.saved_stamp = Some(stamp);
                parts.retain_on_drop = false;
                Ok(Self { parts })
            }
            Err(error) => Err(AdmissionFailure {
                error,
                retained: parts,
            }),
        }
    }

    pub fn is_frozen(&self) -> bool {
        self.parts.frozen || delivery_blocked(&self.parts)
    }
    pub fn last_confirmed_generation(&self) -> Option<u64> {
        self.parts.confirmed_generation
    }
    #[cfg(feature = "native-http")]
    pub(crate) fn reserve_release_arm(
        &mut self,
        arm: &crate::controlled_resident_loop::ReleaseArm,
    ) -> Result<(), SessionError> {
        if self.is_frozen() {
            return Err(SessionError::Frozen);
        }
        self.parts.release_state = Some(arm.state().clone());
        Ok(())
    }

    #[cfg(feature = "native-http")]
    pub(crate) fn matches_reserved_release_arm(
        &self,
        arm: &crate::controlled_resident_loop::ReleaseArm,
    ) -> bool {
        arm.is_reserved()
            && self
                .parts
                .release_state
                .as_ref()
                .is_some_and(|state| std::sync::Arc::ptr_eq(state, arm.state()))
    }

    /// Compare against the exact identity bound to this resident's policy.
    #[cfg(feature = "native-http")]
    pub(crate) fn matches_session_identity(&self, identity: [u8; 16]) -> bool {
        self.parts.policy.input.identity == identity
    }

    #[cfg(feature = "native-http")]
    pub(crate) fn begin_delivery_retirement(
        &self,
        ticket: &crate::controlled_resident_loop::DeliveryTicket,
        admission: &std::sync::Arc<crate::controlled_resident_loop::DeliveryState>,
        permit: crate::session_pipeline::RetirementPermit,
    ) -> Result<(), SessionError> {
        if self.parts.frozen {
            return Err(SessionError::Frozen);
        }
        let state = self
            .parts
            .release_state
            .as_ref()
            .ok_or(SessionError::Policy)?;
        ticket.begin_retirement(state, admission, self.parts.confirmed_generation, permit)
    }

    pub fn outcome(&self) -> PublicationOutcome {
        self.parts.outcome
    }
    pub fn shared_snapshot(&self) -> Result<ControlledSnapshot<'_>, SessionError> {
        self.parts
            .owner
            .as_ref()
            .ok_or(SessionError::Frozen)?
            .borrow_controlled_snapshot()
            .map_err(SessionError::Authority)
    }
    pub fn controlled_request(&self) -> Result<ControlledRequest, SessionError> {
        if self.is_frozen() {
            return Err(SessionError::Frozen);
        }
        self.parts
            .owner
            .as_ref()
            .ok_or(SessionError::Frozen)?
            .controlled_request()
            .map_err(SessionError::Authority)
    }
    pub fn controlled_recipe_preview(&self) -> Result<Option<MatchedRecipe>, SessionError> {
        self.parts
            .owner
            .as_ref()
            .ok_or(SessionError::Frozen)?
            .controlled_recipe_preview()
            .map_err(SessionError::Authority)
    }
    pub fn prepare_controlled_inventory(
        &mut self,
        request: ControlledRequest,
        action: ControlledAction,
    ) -> Result<PreparedControlledInventory<'_>, SessionError> {
        if self.is_frozen() {
            return Err(SessionError::Frozen);
        }
        self.parts
            .owner
            .as_mut()
            .ok_or(SessionError::Frozen)?
            .prepare_controlled_inventory(request, action)
            .map_err(SessionError::Authority)
    }

    /// Freshly capture this resident owner. No old DTO or supplied epoch enters.
    /// The deadline is an admission/bookend check, not OS fsync cancellation.
    pub fn checkpoint(&mut self, until: Instant) -> Result<ConfirmedCheckpoint, SessionError> {
        checkpoint_parts(&mut self.parts, until)
    }

    /// Move complete opaque custody; this never repairs or removes its marker.
    pub fn into_retained_parts(mut self) -> RetainedSurvivalParts {
        self.parts.retain_on_drop = true;
        self.parts.store.retain_reconciliation_marker();
        self.parts
    }
}

fn checkpoint_parts(
    parts: &mut RetainedSurvivalParts,
    until: Instant,
) -> Result<ConfirmedCheckpoint, SessionError> {
    if delivery_blocked(parts) {
        return Err(SessionError::Frozen);
    }
    checkpoint_parts_inner(parts, until)
}

fn checkpoint_parts_inner(
    parts: &mut RetainedSurvivalParts,
    until: Instant,
) -> Result<ConfirmedCheckpoint, SessionError> {
    let mut state = CheckpointState {
        store: &mut parts.store,
        policy: &parts.policy,
        outcome: &mut parts.outcome,
        confirmed_generation: &mut parts.confirmed_generation,
        saved_stamp: &mut parts.saved_stamp,
        frozen: &mut parts.frozen,
    };
    state.checkpoint(parts.owner.as_ref(), until)
}

/// Disjoint references into one retained resident. No store or owner is copied.
struct CheckpointState<'a> {
    store: &'a mut HostStore,
    policy: &'a SurvivalSessionPolicy,
    outcome: &'a mut PublicationOutcome,
    confirmed_generation: &'a mut Option<u64>,
    saved_stamp: &'a mut Option<SavedSourceStamp>,
    frozen: &'a mut bool,
}

impl CheckpointState<'_> {
    fn freeze(&mut self, outcome: PublicationOutcome) {
        *self.frozen = true;
        *self.outcome = outcome;
        self.store.retain_reconciliation_marker();
    }

    fn checkpoint(
        &mut self,
        owner: Option<&SliceHost>,
        until: Instant,
    ) -> Result<ConfirmedCheckpoint, SessionError> {
        if *self.frozen {
            return Err(SessionError::Frozen);
        }
        *self.outcome = PublicationOutcome::PreparationRefused;
        deadline(until)?;
        let owner = owner.ok_or(SessionError::Policy)?;
        self.policy.check_owner(owner)?;
        let view = owner
            .borrow_controlled_snapshot()
            .map_err(SessionError::Authority)?;
        let stamp = SavedSourceStamp::observe(&view);
        let bytes = capture_encoded(&view, &self.policy.bridge, stamp.fence, self.policy.limits)
            .map_err(SessionError::Bridge)?;
        let record = decode_survival_record(&bytes, self.policy.limits.record)
            .map_err(SessionError::Record)?;
        if SavedSourceStamp::observe(&view) != stamp {
            return Err(SessionError::Stamp);
        }
        deadline(until)?;
        let result = self.store.commit_survival(
            &record,
            &self.policy.binding,
            *self.confirmed_generation,
            self.policy.limits.record,
        );
        let after = SavedSourceStamp::observe(&view);
        drop(view);
        let receipt = match result {
            Ok(receipt) => receipt,
            Err(error) => {
                self.freeze(PublicationOutcome::StoreRefusedOrUncertain);
                return Err(SessionError::Store(error));
            }
        };
        let generation = receipt.generation();
        if receipt.durability() != Durability::FileAndDirectorySynced {
            self.freeze(PublicationOutcome::VisibleUnconfirmed { generation });
            return Err(SessionError::Unconfirmed);
        }
        if after != stamp || receipt.world_id() != self.policy.input.world_id {
            self.freeze(PublicationOutcome::LostBookend);
            return Err(SessionError::Stamp);
        }
        if deadline(until).is_err() {
            self.freeze(PublicationOutcome::DurableAfterDeadline { generation });
            return Err(SessionError::Deadline);
        }
        *self.confirmed_generation = Some(generation);
        *self.saved_stamp = Some(stamp);
        *self.outcome = PublicationOutcome::Confirmed { generation };
        Ok(ConfirmedCheckpoint { generation })
    }
}

#[cfg(test)]
mod saved_stamp_tests {
    use super::*;
    use ironleaf_integration::{
        actors::ActorState, edit_owner::ChunkEditor, flat_initialization::FlatContext,
        fractional_survival::ControlledSurvivalConfig, survival_resources::SurvivalResourceProfile,
    };
    use ironleaf_model::{BlockPos, ChunkPos};
    use ironleaf_sim::{
        crafting::{RecipeRules, SurvivalItems},
        ground_locomotion::GroundControls,
        inventory::{Inventory, ItemId},
    };
    use ironleaf_storage::{
        actors::ActorRecordLimits, playable::PlayableLimits, survival_record::SurvivalLimits,
    };
    use ironleaf_world::{ChunkSnapshot, snapshot::SnapshotLimits};
    fn show(error: impl fmt::Debug) -> String {
        format!("{error:?}")
    }

    // Fresh zero-material fixture isolates real control-only mutation. There are
    // no grants or acquired-item claims in this physics/stamp regression.
    pub(super) fn fixture() -> Result<(SliceHost, SurvivalSessionPolicy), String> {
        fixture_with_config(|config| config)
    }

    pub(super) fn fixture_with_config(
        configure: impl FnOnce(ControlledSurvivalConfig) -> ControlledSurvivalConfig,
    ) -> Result<(SliceHost, SurvivalSessionPolicy), String> {
        let protected: Vec<_> = (0..4)
            .flat_map(|x| (0..4).map(move |z| (LocalBlockPos { x, y: 0, z }, BlockState(99))))
            .collect();
        let items = SurvivalItems {
            log: ItemId(101),
            planks: ItemId(102),
            stick: ItemId(103),
            table: ItemId(104),
            cobblestone: ItemId(105),
            wooden_pickaxe: ItemId(106),
            stone_pickaxe: ItemId(107),
        };
        let profile = SurvivalResourceProfile::new(
            items,
            [0, 10, 11, 12, 13, 14].map(BlockState),
            RecipeRules::new(11, 19, 23).map_err(show)?,
            64,
        )
        .map_err(show)?
        .with_protected_solid(BlockState(99))
        .map_err(show)?;
        let config = configure(ControlledSurvivalConfig::new(profile));
        let context = FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: 0,
            maximum_y: 15,
        };
        let editor = ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: protected.clone(),
            },
            4096,
        )
        .map_err(show)?;
        let mut owner = FractionalSurvival::new_controlled(
            editor,
            ActorState {
                position: BlockPos { x: 1, y: 1, z: 1 },
                inventory: Inventory::new(41, 41, 64).map_err(show)?,
            },
            context,
            config,
        )
        .map_err(show)?;
        let motion = MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?;
        owner.enable_motion(motion).map_err(show)?;
        let owner = SliceHost::from_controlled_owner(owner).map_err(|_| "controlled fixture")?;
        let limits = BridgeLimits {
            capture_entries: 4096,
            record: SurvivalLimits {
                maximum_bytes: 1_048_576,
                maximum_ground_items: 256,
                maximum_tool_durability: 23,
                playable: PlayableLimits {
                    maximum_bytes: 1_048_576,
                    maximum_identities: 1,
                    world: SnapshotLimits {
                        maximum_bytes: 1_048_576,
                        maximum_entries: 4096,
                    },
                    actors: ActorRecordLimits {
                        maximum_bytes: 1_048_576,
                        maximum_actors: 1,
                        maximum_slots_per_actor: 42,
                        maximum_total_slots: 42,
                    },
                },
            },
        };
        let policy = SurvivalSessionPolicy::try_new(
            TrustedBridgeInput {
                world_id: [91; 16],
                identity: [92; 16],
                rule_binding: [93; 16],
                config,
                context,
                chunk: ChunkPos { x: 0, z: 0 },
                source_budget: ironleaf_integration::survival_resources::MaterialUnits {
                    wood: 0,
                    stone: 0,
                },
            },
            &protected,
            limits,
            Some(motion),
        )
        .map_err(show)?;
        Ok((owner, policy))
    }

    #[test]
    fn actual_motion_controls_change_complete_stamp_without_advancing_fence() -> Result<(), String>
    {
        let (mut owner, _policy) = fixture()?;
        let before = SavedSourceStamp::observe(&owner.borrow_controlled_snapshot().map_err(show)?);
        owner
            .prepare_motion_controls(GroundControls {
                crouching: true,
                ..Default::default()
            })
            .map_err(show)?
            .commit();
        let after = SavedSourceStamp::observe(&owner.borrow_controlled_snapshot().map_err(show)?);
        assert_eq!(before.fence, after.fence);
        assert_ne!(before, after);
        let old = before.motion.ok_or("motion")?;
        let new = after.motion.ok_or("motion")?;
        assert_eq!(old.position_bits, new.position_bits);
        assert_eq!(old.vertical_velocity_bits, new.vertical_velocity_bits);
        assert_eq!(old.flags ^ new.flags, 4);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn actual_confirmed_then_control_only_dirty_drop_retains_writer_marker() -> Result<(), String> {
        use ironleaf_storage::{RecordLimits, host::HostError};
        use std::{
            fs, io,
            path::PathBuf,
            sync::atomic::{AtomicU64, Ordering},
            time::Duration,
        };
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        struct OwnedRoot {
            path: PathBuf,
            parent: PathBuf,
        }
        impl Drop for OwnedRoot {
            fn drop(&mut self) {
                let safe = fs::symlink_metadata(&self.path)
                    .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
                    && fs::canonicalize(&self.path)
                        .is_ok_and(|p| p == self.path && p.parent() == Some(self.parent.as_path()))
                    && self
                        .path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("ironleaf-C5-stamp-"));
                if safe {
                    let _ = fs::remove_dir_all(&self.path);
                }
            }
        }
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        let mut chosen = None;
        for _ in 0..32 {
            let path = parent.join(format!(
                "ironleaf-C5-stamp-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    chosen = Some(OwnedRoot {
                        path,
                        parent: parent.clone(),
                    });
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(show(e)),
            }
        }
        let root = chosen.ok_or("bounded owned root")?;
        let io_limits = RecordLimits {
            maximum_bytes: 1_048_576,
            maximum_entries: 4096,
        };
        let store = HostStore::open(&root.path, io_limits).map_err(show)?;
        let (owner, policy) = fixture()?;
        let mut session = ResidentSurvivalSession::adopt_initial(
            store,
            owner,
            policy,
            Instant::now() + Duration::from_secs(20),
        )
        .map_err(show)?;
        assert_eq!(
            session
                .checkpoint(Instant::now() + Duration::from_secs(20))
                .map_err(show)?
                .generation(),
            1
        );
        let before = SavedSourceStamp::observe(&session.shared_snapshot().map_err(show)?);
        session
            .parts
            .owner
            .as_mut()
            .ok_or("owner")?
            .prepare_motion_controls(GroundControls {
                crouching: true,
                ..Default::default()
            })
            .map_err(show)?
            .commit();
        let after = SavedSourceStamp::observe(&session.shared_snapshot().map_err(show)?);
        assert_eq!(before.fence, after.fence);
        assert_ne!(before, after);
        drop(session);
        assert!(root.path.join(".ironleaf-writer.lock").is_file());
        assert!(matches!(
            HostStore::open(&root.path, io_limits),
            Err(HostError::AlreadyLocked)
        ));
        Ok(())
    }
}

/// Opaque exclusive borrow of the original resident host. Store/lock, frozen
/// state and immutable source policy stay borrowed from that same resident.
/// No public constructor, mutable host getter or consuming host extraction.
pub use connection_authority::ResidentAuthority;
#[cfg(feature = "native-http")]
pub(crate) use connection_authority::{ResidentArmBorrowFailure, ResidentArmFailureSlot};
mod connection_authority {
    use ironleaf_host::{
        motion_transaction as MT,
        slice::{OperatorIntent, SliceHost, SliceOutcome},
    };
    use ironleaf_integration::{
        actors::ActorView,
        edit_owner::ChunkEditor,
        flat_initialization::FlatContext,
        fractional_survival::{
            self as F, ControlledAction, ControlledRequest, ControlledSnapshot, FractionalAction,
            PreparedControlledInventory, PreparedSurvivalInventory, PreparedSurvivalMiningMotion,
            PreparedSurvivalMotion,
        },
        ground_pickup as GP, mining_harvest as MH,
        mining_progress::{self as MP, MiningProgress, PreparedMiningChange},
        teleport_pending as TP,
    };
    use ironleaf_model::{BlockPos, BlockState};
    use ironleaf_sim::{
        crafting::MatchedRecipe,
        ground_items::GroundItem,
        ground_locomotion::GroundControls,
        inventory::{InventoryAction, InventoryLayout, ItemId, Stack},
        player_motion::{MotionProfile, MotionSnapshot, PreparedMotionChange},
    };

    use ironleaf_host::session_authority::{AuthorityError as AE, SessionAuthority};

    /// Retains the exact arm or projected resident borrow on refusal. Dropping
    /// this value follows the original abandonment policy; it is not rollback.
    #[cfg(feature = "native-http")]
    #[must_use]
    pub(crate) struct ResidentArmBorrowFailure<'a> {
        error: AE,
        _custody: Box<Option<ResidentArmFailureCustody<'a>>>,
    }
    #[cfg(feature = "native-http")]
    enum ResidentArmFailureCustody<'a> {
        Unprojected {
            _arm: Option<crate::controlled_resident_loop::ReleaseArm>,
            _attached: bool,
        },
        Projected {
            _authority: ResidentAuthority<'a>,
        },
    }
    #[cfg(feature = "native-http")]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum ResidentArmFailureStage {
        /// Whether this invocation performed the RESERVED-to-ATTACHED transition;
        /// false does not assert the arm was actually RESERVED.
        Unprojected {
            attached: bool,
        },
        Projected,
        /// No custody was installed; indicates an internal invariant failure.
        Missing,
    }
    #[cfg(feature = "native-http")]
    impl core::fmt::Debug for ResidentArmBorrowFailure<'_> {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.debug_struct("ResidentArmBorrowFailure")
                .field("error", &self.error)
                .field("stage", &self.stage())
                .finish_non_exhaustive()
        }
    }
    #[cfg(feature = "native-http")]
    impl ResidentArmBorrowFailure<'_> {
        pub(crate) fn error(&self) -> &AE {
            &self.error
        }
        pub(crate) fn stage(&self) -> ResidentArmFailureStage {
            match self._custody.as_ref() {
                Some(ResidentArmFailureCustody::Unprojected { _attached, .. }) => {
                    ResidentArmFailureStage::Unprojected {
                        attached: *_attached,
                    }
                }
                Some(ResidentArmFailureCustody::Projected { .. }) => {
                    ResidentArmFailureStage::Projected
                }
                None => ResidentArmFailureStage::Missing,
            }
        }
    }

    #[cfg(feature = "native-http")]
    pub(crate) struct ResidentArmFailureSlot<'a>(Box<Option<ResidentArmFailureCustody<'a>>>);

    #[cfg(feature = "native-http")]
    impl ResidentArmFailureSlot<'_> {
        pub(crate) fn new() -> Self {
            Self(Box::new(None))
        }
    }

    #[cfg(feature = "native-http")]
    fn retained_arm_failure<'a>(
        error: AE,
        custody: ResidentArmFailureCustody<'a>,
        mut slot: Box<Option<ResidentArmFailureCustody<'a>>>,
    ) -> ResidentArmBorrowFailure<'a> {
        *slot = Some(custody);
        ResidentArmBorrowFailure {
            error,
            _custody: slot,
        }
    }

    pub struct ResidentAuthority<'a> {
        host: &'a mut SliceHost,
        checkpoint: super::CheckpointState<'a>,
        #[cfg(feature = "native-http")]
        release_state:
            &'a mut Option<std::sync::Arc<crate::controlled_resident_loop::DeliveryState>>,
        identity: [u8; 16],
        #[cfg(feature = "native-http")]
        release_arm: Option<crate::controlled_resident_loop::ReleaseArm>,
    }
    impl Drop for ResidentAuthority<'_> {
        fn drop(&mut self) {
            #[cfg(feature = "native-http")]
            if let Some(arm) = self.release_arm.take() {
                arm.abandon();
                self.checkpoint
                    .freeze(super::PublicationOutcome::ReleaseAbandoned);
            }
        }
    }
    impl core::fmt::Debug for ResidentAuthority<'_> {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.write_str("ResidentAuthority { retained_custody: borrowed }")
        }
    }
    impl<'a> ResidentAuthority<'a> {
        #[cfg(any(feature = "native-http", test))]
        fn project(
            parts: &'a mut super::RetainedSurvivalParts,
            identity: [u8; 16],
        ) -> Result<Self, AE> {
            let host = parts.owner.as_mut().ok_or(AE::Frozen)?;
            Ok(Self {
                host,
                checkpoint: super::CheckpointState {
                    store: &mut parts.store,
                    policy: &parts.policy,
                    outcome: &mut parts.outcome,
                    confirmed_generation: &mut parts.confirmed_generation,
                    saved_stamp: &mut parts.saved_stamp,
                    frozen: &mut parts.frozen,
                },
                #[cfg(feature = "native-http")]
                release_state: &mut parts.release_state,
                identity,
                #[cfg(feature = "native-http")]
                release_arm: None,
            })
        }
        fn host(&self) -> &SliceHost {
            self.host
        }
        fn host_mut(&mut self) -> &mut SliceHost {
            self.host
        }
        #[cfg(all(test, feature = "native-http"))]
        pub(super) fn attach_test_arm(
            &mut self,
            arm: crate::controlled_resident_loop::ReleaseArm,
        ) -> Result<(), AE> {
            if self.release_arm.is_some()
                || self
                    .release_state
                    .as_ref()
                    .is_some_and(crate::controlled_resident_loop::blocks_user)
            {
                return Err(AE::Policy);
            }
            *self.release_state = Some(arm.state().clone());
            if !arm.attach() {
                return Err(AE::Policy);
            }
            self.release_arm = Some(arm);
            Ok(())
        }
        /// Check only the resident resource profile against the declared
        /// bindings. This does not qualify native IDs or effective item rules.
        #[cfg(any(feature = "native-http", test))]
        pub(crate) fn check_binding_profile(
            &self,
            bindings: &ironleaf_host::survival_projection::FiniteSurvivalBindings,
        ) -> Result<(), AE> {
            self.check_mutation()?;
            let view = self
                .host()
                .borrow_controlled_snapshot()
                .map_err(AE::Controlled)?;
            if view.config().profile() != bindings.profile() {
                return Err(AE::Policy);
            }
            Ok(())
        }
    }
    impl SessionAuthority for ResidentAuthority<'_> {
        fn apply_controlled_peer_inventory(
            &mut self,
            peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
            input: ironleaf_integration::peer_inventory::ControlledPeerInput<'_>,
            context: ironleaf_integration::peer_inventory::ControlledPeerContext<'_>,
        ) -> Result<
            Result<
                ironleaf_integration::peer_inventory::ControlledPeerTransition,
                ironleaf_integration::peer_inventory::ControlledPeerError,
            >,
            AE,
        > {
            self.check_mutation()?;
            Ok(SliceHost::apply_controlled_peer_inventory(
                self.host_mut(),
                peer,
                input,
                context,
            ))
        }
        fn apply_legacy_peer_inventory(
            &mut self,
            _peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
            _visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
            _input: ironleaf_integration::peer_inventory::LegacyInventoryInput<'_>,
            _wire: ironleaf_integration::peer_inventory::LegacyWireContext,
        ) -> Result<
            Result<
                ironleaf_integration::peer_inventory::LegacyInventoryTransition,
                ironleaf_integration::peer_inventory::LegacyPeerError,
            >,
            AE,
        > {
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn region_table(&self) -> Option<(i32, BlockPos, &[Option<Stack>; 9])> {
            None
        }
        fn apply_region_table_open(
            &mut self,
            _peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
            _visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
            _target: BlockPos,
            _wire: ironleaf_integration::peer_inventory::LegacyWireContext,
        ) -> Result<Result<i32, ironleaf_integration::peer_inventory::LegacyPeerError>, AE>
        {
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn apply_region_table_close(
            &mut self,
            _peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
            _visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
            _wire: ironleaf_integration::peer_inventory::LegacyWireContext,
        ) -> Result<
            Result<
                ironleaf_integration::peer_inventory::LegacyInventoryTransition,
                ironleaf_integration::peer_inventory::LegacyPeerError,
            >,
            AE,
        > {
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn end_controlled_connection(&mut self) -> Result<(), AE> {
            #[cfg(feature = "native-http")]
            if self.release_arm.is_some() {
                return Err(AE::Policy);
            }
            self.check_mutation()?;
            self.host_mut()
                .end_controlled_connection()
                .map_err(AE::Controlled)
        }
        #[cfg(feature = "native-http")]
        fn end_on_closed_release(
            &mut self,
            _proof: ironleaf_host::diagnostic_connection::ClosedReleaseProof<'_, Self>,
        ) -> Result<(), AE> {
            if self.release_arm.is_none() {
                return self.end_controlled_connection();
            }
            self.check_mutation()?;
            if !self.release_arm.as_ref().is_some_and(|arm| arm.begin_end()) {
                self.checkpoint
                    .freeze(super::PublicationOutcome::ReleaseAbandoned);
                return Err(AE::Policy);
            }
            if let Err(error) = self
                .host_mut()
                .end_controlled_connection()
                .map_err(AE::Controlled)
            {
                if let Some(arm) = self.release_arm.as_ref() {
                    arm.end_failed();
                }
                return Err(error);
            }
            let deadline = self.release_arm.as_ref().and_then(|arm| arm.begin_save());
            let Some(deadline) = deadline else {
                self.checkpoint
                    .freeze(super::PublicationOutcome::ReleaseAbandoned);
                if let Some(arm) = self.release_arm.take() {
                    arm.abandon();
                }
                return Ok(());
            };
            let own_saving = self.release_arm.as_ref().is_some_and(|arm| {
                self.release_state.as_ref().is_some_and(|state| {
                    std::sync::Arc::ptr_eq(state, arm.state())
                        && crate::controlled_resident_loop::saving(state)
                })
            });
            if !own_saving {
                self.checkpoint
                    .freeze(super::PublicationOutcome::ReleaseAbandoned);
                if let Some(arm) = self.release_arm.take() {
                    arm.abandon();
                }
                return Ok(());
            }
            let result = self.checkpoint.checkpoint(Some(&*self.host), deadline);
            if result.is_err() {
                *self.checkpoint.frozen = true;
                self.checkpoint.store.retain_reconciliation_marker();
            }
            let delivered = self
                .release_arm
                .as_ref()
                .is_some_and(|arm| arm.finish(result));
            if !delivered {
                *self.checkpoint.frozen = true;
                self.checkpoint.store.retain_reconciliation_marker();
            }
            drop(self.release_arm.take());
            Ok(())
        }
        fn legacy_intent(&mut self, intent: OperatorIntent) -> Result<SliceOutcome, AE> {
            let _ = intent;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn borrow_controlled_snapshot(&self) -> Result<ControlledSnapshot<'_>, AE> {
            self.check_mutation()?;
            SliceHost::borrow_controlled_snapshot(self.host()).map_err(AE::Controlled)
        }
        fn controlled_request(&self) -> Result<ControlledRequest, AE> {
            self.check_mutation()?;
            SliceHost::controlled_request(self.host()).map_err(AE::Controlled)
        }
        fn controlled_recipe_preview(&self) -> Result<Option<MatchedRecipe>, AE> {
            self.check_mutation()?;
            SliceHost::controlled_recipe_preview(self.host()).map_err(AE::Controlled)
        }
        fn prepare_controlled_inventory(
            &mut self,
            request: ControlledRequest,
            action: ControlledAction,
        ) -> Result<PreparedControlledInventory<'_>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_controlled_inventory(self.host_mut(), request, action)
                .map_err(AE::Controlled)
        }
        fn controlled_mining_progress(&self) -> Result<MiningProgress, AE> {
            self.check_mutation()?;
            SliceHost::controlled_mining_progress(self.host()).map_err(AE::Controlled)
        }
        fn prepare_controlled_start<'a>(
            &'a self,
            progress: &'a mut MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<PreparedMiningChange<'a>, AE> {
            let _ = progress;
            let _ = sequence;
            let _ = target;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_controlled_pending_finish<'a>(
            &'a self,
            progress: &'a mut MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<PreparedMiningChange<'a>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_controlled_pending_finish(self.host(), progress, sequence, target)
                .map_err(AE::Controlled)
        }
        fn prepare_controlled_cancel<'a>(
            &'a self,
            progress: &'a mut MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<PreparedMiningChange<'a>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_controlled_cancel(self.host(), progress, sequence, target)
                .map_err(AE::Controlled)
        }
        fn prepare_controlled_harvest<'a>(
            &'a mut self,
            progress: &'a mut MiningProgress,
            request: ControlledRequest,
            sequence: Option<i32>,
            target: BlockPos,
        ) -> Result<PreparedControlledInventory<'a>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_controlled_harvest(
                self.host_mut(),
                progress,
                request,
                sequence,
                target,
            )
            .map_err(AE::Controlled)
        }
        fn prepare_controlled_pickup<'a>(
            &'a mut self,
            progress: &'a mut MiningProgress,
            request: ControlledRequest,
            id: u64,
        ) -> Result<PreparedControlledInventory<'a>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_controlled_pickup(self.host_mut(), progress, request, id)
                .map_err(AE::Controlled)
        }
        fn prepare_controlled_placement<'a>(
            &'a mut self,
            progress: &'a mut MiningProgress,
            request: ControlledRequest,
            sequence: i32,
            support: BlockPos,
            face: u8,
            offhand: bool,
        ) -> Result<PreparedControlledInventory<'a>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_controlled_placement(
                self.host_mut(),
                progress,
                request,
                sequence,
                support,
                face,
                offhand,
            )
            .map_err(AE::Controlled)
        }
        fn resource_config(&self) -> Option<F::ResourceModeConfig> {
            None
        }
        fn ground_items(&self) -> Result<&[GroundItem], AE> {
            self.check_mutation()?;
            Ok(self
                .host()
                .borrow_controlled_snapshot()
                .map_err(AE::Controlled)?
                .ground()
                .items())
        }
        fn prepare_mining_start<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<MP::PreparedMiningChange<'a>, AE> {
            let _ = progress;
            let _ = sequence;
            let _ = target;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_mining_cancel<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<MP::PreparedMiningChange<'a>, AE> {
            let _ = progress;
            let _ = sequence;
            let _ = target;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn harvest_intent(&self, sequence: i32, target: BlockPos) -> Result<MH::HarvestIntent, AE> {
            let _ = sequence;
            let _ = target;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_pending_mining_finish<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<MP::PreparedMiningChange<'a>, AE> {
            let _ = progress;
            let _ = sequence;
            let _ = target;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_resource_harvest<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            intent: MH::HarvestIntent,
        ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
            let _ = progress;
            let _ = intent;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_delayed_resource_harvest<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            intent: MH::HarvestIntent,
        ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
            let _ = progress;
            let _ = intent;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_instant_resource_harvest<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            intent: MH::HarvestIntent,
        ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
            let _ = progress;
            let _ = intent;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn pickup_intent(&self, id: u64) -> Result<GP::PickupIntent, AE> {
            let _ = id;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_resource_pickup(
            &mut self,
            intent: GP::PickupIntent,
        ) -> Result<F::PreparedResourcePickup<'_>, AE> {
            let _ = intent;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_resource_pickup_with_mining<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            intent: GP::PickupIntent,
        ) -> Result<F::PreparedResourcePickup<'a>, AE> {
            let _ = progress;
            let _ = intent;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn drop_intent(
            &self,
            source: ironleaf_sim::inventory::InventorySource,
            count: u32,
        ) -> Result<F::ResourceDropIntent, AE> {
            let _ = source;
            let _ = count;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_resource_drop(
            &mut self,
            intent: F::ResourceDropIntent,
        ) -> Result<F::PreparedResourceDrop<'_>, AE> {
            let _ = intent;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_resource_placement(
            &mut self,
            actor_revision: u64,
            world_revision: u64,
            p: BlockPos,
            expected: BlockState,
            slot: usize,
        ) -> Result<F::PreparedResourcePlacement<'_>, AE> {
            let _ = actor_revision;
            let _ = world_revision;
            let _ = p;
            let _ = expected;
            let _ = slot;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn motion_snapshot(&self) -> Option<MotionSnapshot> {
            SliceHost::motion_snapshot(self.host())
        }
        fn motion_profile(&self) -> Option<MotionProfile> {
            SliceHost::motion_profile(self.host())
        }
        fn motion_tick(&self) -> Option<u64> {
            SliceHost::motion_tick(self.host())
        }
        fn prepare_motion_controls(
            &mut self,
            controls: GroundControls,
        ) -> Result<PreparedMotionChange<'_>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_motion_controls(self.host_mut(), controls).map_err(AE::Model)
        }
        fn prepare_motion_step(
            &mut self,
            expected_actor: u64,
            expected_world: u64,
            next_tick: u64,
            horizontal: [f64; 2],
            maximum_queries: usize,
        ) -> Result<PreparedSurvivalMotion<'_>, AE> {
            let _ = expected_actor;
            let _ = expected_world;
            let _ = next_tick;
            let _ = horizontal;
            let _ = maximum_queries;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_ordered_motion_step(
            &mut self,
            expected_actor: u64,
            expected_world: u64,
            next_tick: u64,
            horizontal: [f64; 2],
            maximum_queries: usize,
            controls: GroundControls,
        ) -> Result<PreparedSurvivalMotion<'_>, AE> {
            let _ = expected_actor;
            let _ = expected_world;
            let _ = next_tick;
            let _ = horizontal;
            let _ = maximum_queries;
            let _ = controls;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn prepare_motion_step_with_mining<'a>(
            &'a mut self,
            progress: &'a mut MP::MiningProgress,
            revisions: (u64, u64),
            next_tick: u64,
            horizontal: [f64; 2],
            maximum_queries: usize,
            controls: Option<GroundControls>,
        ) -> Result<PreparedSurvivalMiningMotion<'a>, AE> {
            let _ = progress;
            let _ = revisions;
            let _ = next_tick;
            let _ = horizontal;
            let _ = maximum_queries;
            let _ = controls;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn policy(&self) -> ironleaf_session_policy::SessionPolicy {
            SliceHost::policy(self.host())
        }
        fn editor(&self) -> &ChunkEditor {
            SliceHost::editor(self.host())
        }
        fn context(&self) -> FlatContext {
            SliceHost::context(self.host())
        }
        fn actor(&self) -> Result<ActorView<'_>, AE> {
            self.check_mutation()?;

            SliceHost::actor(self.host()).map_err(AE::Actor)
        }
        fn cursor(&self) -> Option<Stack> {
            SliceHost::cursor(self.host())
        }
        fn inventory_layout(&self) -> InventoryLayout {
            SliceHost::inventory_layout(self.host())
        }
        fn inventory_session_revision(&self) -> u64 {
            SliceHost::inventory_session_revision(self.host())
        }
        fn prepare_inventory(
            &mut self,
            action: InventoryAction,
        ) -> Result<PreparedSurvivalInventory<'_>, AE> {
            let _ = action;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn place_from_slot(
            &mut self,
            actor_revision: u64,
            world_revision: u64,
            p: BlockPos,
            expected: BlockState,
            slot: usize,
        ) -> Result<FractionalAction, AE> {
            let _ = actor_revision;
            let _ = world_revision;
            let _ = p;
            let _ = expected;
            let _ = slot;
            self.check_mutation()?;
            Err(AE::Mode)
        }
        fn position(&self) -> [f64; 3] {
            SliceHost::position(self.host())
        }
        fn fill_state(&self) -> BlockState {
            SliceHost::fill_state(self.host())
        }
        fn starter_item(&self) -> ItemId {
            SliceHost::starter_item(self.host())
        }
        fn network_input(&self, _input: &[u8]) -> Result<(), AE> {
            SliceHost::network_input(self.host(), _input).map_err(AE::Network)
        }
        fn check_mutation(&self) -> Result<(), AE> {
            if *self.checkpoint.frozen {
                return Err(AE::Frozen);
            }
            #[cfg(feature = "native-http")]
            if let Some(state) = &*self.release_state {
                let own_active = self.release_arm.as_ref().is_some_and(|arm| {
                    std::sync::Arc::ptr_eq(state, arm.state())
                        && crate::controlled_resident_loop::authority_allowed(state)
                });
                if crate::controlled_resident_loop::blocks_user(state) && !own_active {
                    return Err(AE::Frozen);
                }
            }
            if self.identity != self.checkpoint.policy.input.identity {
                return Err(AE::Identity);
            }
            self.checkpoint
                .policy
                .check_owner(self.host())
                .map_err(|_| AE::Policy)?;
            let view = self
                .host()
                .borrow_controlled_snapshot()
                .map_err(AE::Controlled)?;
            if view.world().position() != self.checkpoint.policy.input.chunk
                || view.resources().source != self.checkpoint.policy.input.source_budget
            {
                return Err(AE::Source);
            }
            Ok(())
        }
        fn prepare_current_correction<'op>(
            &'op self,
            pending: &'op mut TP::TeleportPending,
            rotation: [f32; 2],
            intent: MT::CurrentCorrection,
        ) -> Result<MT::PreparedCurrentCorrection<'op>, AE> {
            self.check_mutation()?;
            MT::prepare_current_correction(self.host(), pending, rotation, intent)
                .map_err(AE::Correction)
        }
        fn prepare_motion_ack<'op>(
            &'op self,
            pending: &'op mut TP::TeleportPending,
            value: ironleaf_java::teleport::TeleportAccept,
        ) -> Result<MT::PreparedMotionAck<'op>, AE> {
            self.check_mutation()?;
            MT::prepare_motion_ack(self.host(), pending, value).map_err(AE::Correction)
        }
        fn prepare_controlled_start_in_motion<'op>(
            &'op self,
            progress: &'op mut MP::MiningProgress,
            sequence: i32,
            target: BlockPos,
        ) -> Result<MP::PreparedMiningChange<'op>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_controlled_start_in_motion(self.host(), progress, sequence, target)
                .map_err(AE::Controlled)
        }
        fn prepare_controlled_motion_step_with_mining<'op>(
            &'op mut self,
            progress: &'op mut MP::MiningProgress,
            revisions: (u64, u64),
            next_tick: u64,
            horizontal: [f64; 2],
            maximum_queries: usize,
            controls: Option<GroundControls>,
        ) -> Result<F::PreparedSurvivalMiningMotion<'op>, AE> {
            self.check_mutation()?;
            SliceHost::prepare_controlled_motion_step_with_mining(
                self.host_mut(),
                progress,
                revisions,
                next_tick,
                horizontal,
                maximum_queries,
                controls,
            )
            .map_err(AE::Controlled)
        }
        fn shift_streaming_window(
            &mut self,
            _new_center: ironleaf_model::ChunkPos,
            _leaving: &[ironleaf_model::ChunkPos],
            _entering: Vec<ironleaf_world::ChunkSnapshot>,
        ) -> Result<(), AE> {
            self.check_mutation()?;
            Err(AE::Mode)
        }
    }

    impl super::ResidentSurvivalSession {
        #[cfg(feature = "native-http")]
        pub(crate) fn borrow_authenticated_with_release_arm_lossless<'a>(
            &'a mut self,
            evidence: &ironleaf_auth_admission_candidate::BoundedSessionOwner<'_>,
            arm: Option<crate::controlled_resident_loop::ReleaseArm>,
            slot: ResidentArmFailureSlot<'a>,
        ) -> Result<ResidentAuthority<'a>, ResidentArmBorrowFailure<'a>> {
            let ResidentArmFailureSlot(slot) = slot;
            let identity = match evidence.check().and_then(|_| evidence.uuid()) {
                Ok(identity) => identity,
                Err(_) => {
                    return Err(retained_arm_failure(
                        AE::Identity,
                        ResidentArmFailureCustody::Unprojected {
                            _arm: arm,
                            _attached: false,
                        },
                        slot,
                    ));
                }
            };
            let profile = match evidence.profile() {
                Ok(profile) => profile,
                Err(_) => {
                    return Err(retained_arm_failure(
                        AE::Policy,
                        ResidentArmFailureCustody::Unprojected {
                            _arm: arm,
                            _attached: false,
                        },
                        slot,
                    ));
                }
            };
            self.borrow_arm_after_authentication_with_slot(identity, profile, arm, slot)
        }

        #[cfg(all(feature = "native-http", test))]
        fn borrow_arm_after_authentication<'a>(
            &'a mut self,
            identity: [u8; 16],
            profile: ironleaf_session_policy::SessionPolicy,
            arm: Option<crate::controlled_resident_loop::ReleaseArm>,
        ) -> Result<ResidentAuthority<'a>, ResidentArmBorrowFailure<'a>> {
            self.borrow_arm_after_authentication_with_slot(identity, profile, arm, Box::new(None))
        }

        #[cfg(feature = "native-http")]
        fn borrow_arm_after_authentication_with_slot<'a>(
            &'a mut self,
            identity: [u8; 16],
            profile: ironleaf_session_policy::SessionPolicy,
            arm: Option<crate::controlled_resident_loop::ReleaseArm>,
            slot: Box<Option<ResidentArmFailureCustody<'a>>>,
        ) -> Result<ResidentAuthority<'a>, ResidentArmBorrowFailure<'a>> {
            let parts = &mut self.parts;
            let error = if parts.frozen {
                Some(AE::Frozen)
            } else if identity != parts.policy.input.identity {
                Some(AE::Identity)
            } else if parts.owner.as_ref().is_none() {
                Some(AE::Frozen)
            } else if parts
                .owner
                .as_ref()
                .is_some_and(|host| host.policy() != profile)
            {
                Some(AE::Policy)
            } else {
                None
            };
            if let Some(error) = error {
                return Err(retained_arm_failure(
                    error,
                    ResidentArmFailureCustody::Unprojected {
                        _arm: arm,
                        _attached: false,
                    },
                    slot,
                ));
            }
            let attached = match &arm {
                Some(candidate) => {
                    if !parts
                        .release_state
                        .as_ref()
                        .is_some_and(|state| std::sync::Arc::ptr_eq(state, candidate.state()))
                        || !candidate.attach()
                    {
                        return Err(retained_arm_failure(
                            AE::Policy,
                            ResidentArmFailureCustody::Unprojected {
                                _arm: arm,
                                _attached: false,
                            },
                            slot,
                        ));
                    }
                    true
                }
                None if super::delivery_blocked(parts) => {
                    return Err(retained_arm_failure(
                        AE::Frozen,
                        ResidentArmFailureCustody::Unprojected {
                            _arm: arm,
                            _attached: false,
                        },
                        slot,
                    ));
                }
                None => false,
            };
            let mut authority = match ResidentAuthority::project(parts, identity) {
                Ok(authority) => authority,
                Err(error) => {
                    return Err(retained_arm_failure(
                        error,
                        ResidentArmFailureCustody::Unprojected {
                            _arm: arm,
                            _attached: attached,
                        },
                        slot,
                    ));
                }
            };
            authority.release_arm = arm;
            if let Err(error) = authority.check_mutation() {
                return Err(retained_arm_failure(
                    error,
                    ResidentArmFailureCustody::Projected {
                        _authority: authority,
                    },
                    slot,
                ));
            }
            Ok(authority)
        }
        #[cfg(test)]
        pub(super) fn borrow_checked(
            &mut self,
            identity: [u8; 16],
            profile: ironleaf_session_policy::SessionPolicy,
        ) -> Result<ResidentAuthority<'_>, AE> {
            let parts = &mut self.parts;
            if parts.frozen || super::delivery_blocked(parts) {
                return Err(AE::Frozen);
            }
            if identity != parts.policy.input.identity {
                return Err(AE::Identity);
            }
            let host = parts.owner.as_mut().ok_or(AE::Frozen)?;
            if host.policy() != profile {
                return Err(AE::Policy);
            }
            let authority = ResidentAuthority::project(parts, identity)?;
            authority.check_mutation()?;
            Ok(authority)
        }
    }

    #[cfg(all(test, feature = "native-http"))]
    mod resident_arm_custody_tests {
        include!("resident_arm_custody_tests.rs");
    }
}

#[cfg(test)]
#[path = "controlled_connection_tests.rs"]
mod controlled_connection_tests;

#[cfg(all(test, feature = "native-http"))]
#[path = "session_loop_borrowed_tests.rs"]
mod session_loop_borrowed_tests;
