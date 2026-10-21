//! Opt-in coherent native session persistence using the existing PlayableRecord.
//! Opening/loading data does not authenticate its identity or enable a listener.
use ironleaf_host::{
    gameplay_slice::ToolProjection,
    session_custody::{LIMITS, MAXIMUM_WORLD_ENTRIES, SessionCustody},
};
use ironleaf_storage::{
    RecordLimits,
    host::{Durability, HostStore},
};
use std::{path::Path, time::Instant};

#[cfg(test)]
#[path = "resource_hand_tests.rs"]
mod resource_hand_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustodyStoreError {
    Configuration,
    Root,
    Open,
    Load,
    Record,
    Save,
    Unconfirmed,
    Deadline,
    Frozen,
    Projection,
}
/// Independent save authority, captured from the owned fresh template or exact
/// loaded record. Validation of a newly constructed ledger cannot replace it.
#[derive(Debug, Clone, Copy)]
struct HandResourceBoundary {
    ledger: ironleaf_integration::mining_resources::MiningResourceSnapshot,
    ground_revision: u64,
    tick: u64,
    next_id: u64,
}
impl HandResourceBoundary {
    fn capture(
        snapshot: &ironleaf_integration::resource_custody::ResourceSessionSnapshot,
    ) -> Result<Self, CustodyStoreError> {
        let ledger = snapshot.ledger;
        if ledger.profile.material() != ironleaf_model::BlockState(9)
            || ledger.profile.resource() != ironleaf_sim::inventory::ItemId(23)
            || ledger.profile.resource_stack_limit() != 8
            || ledger.tool_budget != 0
            || ledger.spent_wear != 0
            || ledger.broken_tools != 0
            || !snapshot.ground.entries.is_empty()
        {
            return Err(CustodyStoreError::Record);
        }
        Ok(Self {
            ledger,
            ground_revision: snapshot.ground.revision,
            tick: snapshot.ground.tick,
            next_id: snapshot.ground.next_id,
        })
    }
    fn accepts(
        self,
        snapshot: &ironleaf_integration::resource_custody::ResourceSessionSnapshot,
    ) -> bool {
        let Ok(next) = Self::capture(snapshot) else {
            return false;
        };
        next.ledger.profile == self.ledger.profile
            && next.ledger.material_budget == self.ledger.material_budget
            && next.ledger.tool_budget == self.ledger.tool_budget
            && next.ledger.revision >= self.ledger.revision
            && next.ledger.destroyed_material >= self.ledger.destroyed_material
            && next.ground_revision == self.ground_revision
            && next.next_id == self.next_id
            && next.tick >= self.tick
    }
}
#[derive(Debug, Clone, Copy)]
enum ResourceAuthority {
    Legacy,
    Hand(HandResourceBoundary),
    Tool(ToolResourceBoundary),
    Unsupported,
}
/// Pins the complete fresh/resumed resource source independently of the
/// candidate ledger. World-to-inventory transfer may grow inventory while the
/// original material/tool budgets, spent wear and destroyed units stay fenced.
#[derive(Debug, Clone, Copy)]
struct ToolResourceBoundary {
    ledger: ironleaf_integration::mining_resources::MiningResourceSnapshot,
    ground_revision: u64,
    tick: u64,
    next_id: u64,
}
impl ToolResourceBoundary {
    fn capture(
        snapshot: &ironleaf_integration::resource_custody::ResourceSessionSnapshot,
    ) -> Result<Self, CustodyStoreError> {
        let ledger = snapshot.ledger;
        // Recognition is a finite allowlist, not policy selection or migration.
        // Template binding and every successor checkpoint still require the
        // exact captured profile and original source budgets/counter lineage.
        let known = crate::yard_policy::YardPolicy::ALL
            .into_iter()
            .any(|policy| {
                crate::assembly::resource_yard_config_for(policy)
                    .is_ok_and(|config| ledger.profile == config.profile())
            });
        if !known
            || ledger.tool_budget != 1
            || ledger.spent_wear > 131
            || ledger.broken_tools > 1
            || snapshot.ground.entries.len() > 16
        {
            return Err(CustodyStoreError::Record);
        }
        Ok(Self {
            ledger,
            ground_revision: snapshot.ground.revision,
            tick: snapshot.ground.tick,
            next_id: snapshot.ground.next_id,
        })
    }
    fn accepts(
        self,
        snapshot: &ironleaf_integration::resource_custody::ResourceSessionSnapshot,
    ) -> bool {
        let Ok(next) = Self::capture(snapshot) else {
            return false;
        };
        next.ledger.profile == self.ledger.profile
            && next.ledger.material_budget == self.ledger.material_budget
            && next.ledger.tool_budget == self.ledger.tool_budget
            && next.ledger.revision >= self.ledger.revision
            && next.ledger.destroyed_material >= self.ledger.destroyed_material
            && next.ledger.spent_wear >= self.ledger.spent_wear
            && next.ledger.broken_tools >= self.ledger.broken_tools
            && next.ground_revision >= self.ground_revision
            && next.tick >= self.tick
            && next.next_id >= self.next_id
    }
}
impl ResourceAuthority {
    fn from_custody(custody: &SessionCustody) -> Self {
        if custody.resource_snapshot().is_some() && custody.motion_snapshot().is_none() {
            Self::Unsupported
        } else {
            Self::from_snapshot(custody.resource_snapshot())
        }
    }
    fn item_ceiling(self, actual: u64) -> Option<u64> {
        match self {
            Self::Tool(boundary) => boundary
                .ledger
                .material_budget
                .checked_add(boundary.ledger.tool_budget),
            _ => Some(actual),
        }
    }
    fn from_snapshot(
        snapshot: Option<&ironleaf_integration::resource_custody::ResourceSessionSnapshot>,
    ) -> Self {
        match snapshot {
            None => Self::Legacy,
            Some(snapshot) => match HandResourceBoundary::capture(snapshot) {
                Ok(boundary) => Self::Hand(boundary),
                Err(_) => match ToolResourceBoundary::capture(snapshot) {
                    Ok(boundary) => Self::Tool(boundary),
                    Err(_) => Self::Unsupported,
                },
            },
        }
    }
    fn allows(
        self,
        snapshot: Option<&ironleaf_integration::resource_custody::ResourceSessionSnapshot>,
    ) -> bool {
        match (self, snapshot) {
            (Self::Legacy, None) => true,
            (Self::Hand(expected), Some(snapshot)) => expected.accepts(snapshot),
            (Self::Tool(expected), Some(snapshot)) => expected.accepts(snapshot),
            _ => false,
        }
    }
}
pub struct SessionStore {
    store: HostStore,
    epoch: Option<u64>,
    resumed: Option<SessionCustody>,
    frozen: bool,
    expected_identity: Option<[u8; 16]>,
    maximum_items: Option<u64>,
    expected_resources: ResourceAuthority,
}
impl std::fmt::Debug for SessionStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionStore")
            .field("epoch", &self.epoch)
            .finish_non_exhaustive()
    }
}
#[must_use = "retain the store fence and all private session custody on failure"]
pub struct CustodyStoreFailure {
    pub owner: Option<SessionStore>,
    pub custody: Option<SessionCustody>,
    pub error: CustodyStoreError,
}
impl std::fmt::Debug for CustodyStoreFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustodyStoreFailure")
            .field("error", &self.error)
            .field("private_state", &"retained")
            .finish()
    }
}
impl CustodyStoreFailure {
    pub fn retain_reconciliation_marker(&mut self) {
        if let Some(owner) = &mut self.owner {
            owner.store.retain_reconciliation_marker();
        }
    }
}
pub struct SavedSession {
    pub owner: SessionStore,
    pub custody: SessionCustody,
    pub generation: u64,
}
impl SessionStore {
    /// Root must already exist. Fresh mode accepts only an empty owned root;
    /// resume requires an explicit nonzero epoch and strict sync/namespace checks.
    #[allow(clippy::result_large_err)]
    pub fn open(root: &Path, epoch: Option<u64>) -> Result<Self, CustodyStoreFailure> {
        let failure = |error| CustodyStoreFailure {
            owner: None,
            custody: None,
            error,
        };
        if !root.is_absolute() || epoch == Some(0) {
            return Err(failure(CustodyStoreError::Configuration));
        }
        let protected: &[&Path] = if cfg!(unix) {
            &[Path::new("/pumpkin")]
        } else {
            &[]
        };
        match epoch {
            None => ironleaf_storage::fresh_root::validate_fresh_root(root, protected)
                .map_err(|_| failure(CustodyStoreError::Root))?,
            Some(_) => ironleaf_storage::resume_root::validate_resume_root(root, protected)
                .map_err(|_| failure(CustodyStoreError::Root))?,
        };
        let store = HostStore::open(
            root,
            RecordLimits {
                maximum_bytes: 65536,
                maximum_entries: MAXIMUM_WORLD_ENTRIES,
            },
        )
        .map_err(|_| failure(CustodyStoreError::Open))?;
        let mut owner = Self {
            store,
            epoch,
            resumed: None,
            frozen: false,
            expected_identity: None,
            maximum_items: None,
            expected_resources: ResourceAuthority::Legacy,
        };
        if let Some(epoch) = epoch {
            let loaded =
                match owner
                    .store
                    .load_playable(crate::config::WORLD_NAMESPACE, epoch, LIMITS)
                {
                    Ok(loaded) => loaded,
                    Err(_) => {
                        return Err(CustodyStoreFailure {
                            owner: Some(owner),
                            custody: None,
                            error: CustodyStoreError::Load,
                        });
                    }
                };
            match SessionCustody::from_record(loaded.record(), epoch) {
                Ok(custody) => {
                    owner.expected_identity = Some(loaded.record().identities[0].key);
                    owner.expected_resources = ResourceAuthority::from_custody(&custody);
                    owner.maximum_items =
                        owner.expected_resources.item_ceiling(custody.item_count());
                    if owner.maximum_items.is_none() {
                        return Err(CustodyStoreFailure {
                            owner: Some(owner),
                            custody: Some(custody),
                            error: CustodyStoreError::Record,
                        });
                    }
                    owner.resumed = Some(custody);
                }
                Err(_) => {
                    return Err(CustodyStoreFailure {
                        owner: Some(owner),
                        custody: None,
                        error: CustodyStoreError::Record,
                    });
                }
            }
        }
        Ok(owner)
    }
    pub fn resumed(&self) -> Option<&SessionCustody> {
        self.resumed.as_ref()
    }
    pub fn epoch(&self) -> Option<u64> {
        self.epoch
    }
    /// A terminal model handback failed before a coherent checkpoint could be
    /// built. Preserve the writer marker instead of allowing a supervised fresh
    /// retry to refill from an older record. Reconciliation is an explicit task.
    pub fn retain_uncertain_session(&mut self) {
        self.frozen = true;
        self.store.retain_reconciliation_marker();
    }
    /// Retains decoded player custody and the writer fence if a structurally
    /// valid saved world cannot enter this finite model. This private projection
    /// reserves output capacity; it grants no identity or login authority.
    #[allow(clippy::result_large_err)]
    pub fn prepare_reservation(
        mut self,
        policy: ironleaf_session_policy::SessionPolicy,
    ) -> Result<
        (
            Self,
            Option<ironleaf_host::candidate_bootstrap::CandidateBootstrap>,
        ),
        CustodyStoreFailure,
    > {
        if !matches!(self.expected_resources, ResourceAuthority::Legacy) {
            self.frozen = true;
            self.store.retain_reconciliation_marker();
            return Err(CustodyStoreFailure {
                owner: Some(self),
                custody: None,
                error: CustodyStoreError::Projection,
            });
        }
        self.prepare_projection(|saved| crate::assembly::bootstrap_from_session(saved, policy))
    }
    /// The same unchanged bootstrap later enters sealed service admission. Mode,
    /// profile and clock are derived from its owner rather than selected twice.
    #[allow(clippy::result_large_err)]
    pub fn prepare_bootstrap_reservation(
        mut self,
        template: &ironleaf_host::candidate_bootstrap::CandidateBootstrap,
    ) -> Result<
        (
            Self,
            Option<ironleaf_host::candidate_bootstrap::CandidateBootstrap>,
        ),
        CustodyStoreFailure,
    > {
        if let Err(error) = self.bind_resource_template(template) {
            self.frozen = true;
            self.store.retain_reconciliation_marker();
            return Err(CustodyStoreFailure {
                owner: Some(self),
                custody: None,
                error,
            });
        }
        self.prepare_projection(|saved| crate::assembly::bootstrap_from_template(saved, template))
    }
    fn bind_resource_template(
        &mut self,
        template: &ironleaf_host::candidate_bootstrap::CandidateBootstrap,
    ) -> Result<(), CustodyStoreError> {
        if self.frozen {
            return Err(CustodyStoreError::Frozen);
        }
        let Some(config) = template.gameplay().host().resource_config() else {
            return if matches!(self.expected_resources, ResourceAuthority::Legacy) {
                Ok(())
            } else {
                Err(CustodyStoreError::Projection)
            };
        };
        if matches!(self.expected_resources, ResourceAuthority::Legacy)
            && (self.epoch.is_some() || self.resumed.is_some())
        {
            return Err(CustodyStoreError::Projection);
        }
        if template.queued_bootstrap() != ironleaf_host::candidate_bootstrap::BOOTSTRAP_PACKETS
            || template.loaded()
            || template.batch_received()
        {
            return Err(CustodyStoreError::Projection);
        }
        let fresh;
        let (snapshot, count) = match self.resumed.as_ref() {
            Some(saved) => (
                saved
                    .resource_snapshot()
                    .ok_or(CustodyStoreError::Projection)?,
                saved.item_count(),
            ),
            None => {
                fresh = template
                    .gameplay()
                    .host()
                    .resource_snapshot()
                    .map_err(|_| CustodyStoreError::Projection)?
                    .ok_or(CustodyStoreError::Projection)?;
                let actor = template
                    .gameplay()
                    .host()
                    .actor()
                    .map_err(|_| CustodyStoreError::Projection)?;
                let count = actor
                    .inventory
                    .slots()
                    .iter()
                    .copied()
                    .chain([template.gameplay().host().cursor()])
                    .flatten()
                    .map(|stack| u64::from(stack.count()))
                    .sum();
                (&fresh, count)
            }
        };
        if snapshot.ledger.profile != config.profile() {
            return Err(CustodyStoreError::Projection);
        }
        let boundary = ResourceAuthority::from_snapshot(Some(snapshot));
        let qualified = match (template.gameplay().tool_projection(), boundary) {
            (None, ResourceAuthority::Hand(_)) => true,
            (Some(tool), ResourceAuthority::Tool(_)) => {
                tool.item == config.profile().tool()
                    && tool.item_id == ToolProjection::STONE_PICKAXE_26_3_ITEM_ID
                    && tool.durability == 131
            }
            _ => false,
        };
        if !qualified {
            return Err(CustodyStoreError::Projection);
        }
        if !matches!(self.expected_resources, ResourceAuthority::Legacy)
            && !self.expected_resources.allows(Some(snapshot))
            || self.maximum_items.is_some_and(|maximum| count > maximum)
        {
            return Err(CustodyStoreError::Projection);
        }
        self.expected_resources = boundary;
        self.maximum_items = Some(
            boundary
                .item_ceiling(count)
                .ok_or(CustodyStoreError::Projection)?,
        );
        Ok(())
    }
    #[allow(clippy::result_large_err)]
    fn prepare_projection(
        mut self,
        project: impl FnOnce(
            &SessionCustody,
        )
            -> Result<ironleaf_host::candidate_bootstrap::CandidateBootstrap, String>,
    ) -> Result<
        (
            Self,
            Option<ironleaf_host::candidate_bootstrap::CandidateBootstrap>,
        ),
        CustodyStoreFailure,
    > {
        let projected = if self.frozen {
            Err(CustodyStoreError::Frozen)
        } else {
            self.resumed
                .as_ref()
                .map(project)
                .transpose()
                .map_err(|_| CustodyStoreError::Projection)
        };
        match projected {
            Ok(reservation) => Ok((self, reservation)),
            Err(error) => {
                self.frozen = true;
                self.store.retain_reconciliation_marker();
                Err(CustodyStoreFailure {
                    owner: Some(self),
                    custody: None,
                    error,
                })
            }
        }
    }
    #[allow(clippy::result_large_err)]
    pub fn checkpoint(
        mut self,
        custody: SessionCustody,
        deadline: Instant,
    ) -> Result<SavedSession, CustodyStoreFailure> {
        let result = (|| {
            if self.frozen {
                return Err(CustodyStoreError::Frozen);
            }
            if Instant::now() >= deadline {
                return Err(CustodyStoreError::Deadline);
            }
            if self
                .expected_identity
                .is_some_and(|identity| !custody.matches_identity(&identity))
                || self
                    .maximum_items
                    .is_some_and(|maximum| custody.item_count() > maximum)
            {
                return Err(CustodyStoreError::Record);
            }
            if !self.expected_resources.allows(custody.resource_snapshot()) {
                return Err(CustodyStoreError::Record);
            }
            if matches!(
                self.expected_resources,
                ResourceAuthority::Hand(_) | ResourceAuthority::Tool(_)
            ) && custody.motion_snapshot().is_none()
            {
                return Err(CustodyStoreError::Record);
            }
            let record = custody
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|_| CustodyStoreError::Record)?;
            let receipt = self
                .store
                .commit_playable(&record, self.epoch, LIMITS)
                .map_err(|_| CustodyStoreError::Save)?;
            self.epoch = Some(receipt.generation());
            self.expected_identity = Some(record.identities[0].key);
            self.expected_resources = ResourceAuthority::from_custody(&custody);
            self.maximum_items = Some(
                self.expected_resources
                    .item_ceiling(custody.item_count())
                    .ok_or(CustodyStoreError::Record)?,
            );
            self.resumed = None;
            if receipt.durability() != Durability::FileAndDirectorySynced {
                return Err(CustodyStoreError::Unconfirmed);
            }
            if Instant::now() >= deadline {
                return Err(CustodyStoreError::Deadline);
            }
            Ok(receipt.generation())
        })();
        match result {
            Ok(generation) => Ok(SavedSession {
                owner: self,
                custody,
                generation,
            }),
            Err(error) => {
                self.frozen = true;
                self.store.retain_reconciliation_marker();
                Err(CustodyStoreFailure {
                    owner: Some(self),
                    custody: Some(custody),
                    error,
                })
            }
        }
    }
}

#[allow(clippy::result_large_err)]
pub fn prepare_optional_reservation(
    owner: Option<SessionStore>,
    policy: ironleaf_session_policy::SessionPolicy,
) -> Result<
    (
        Option<SessionStore>,
        Option<ironleaf_host::candidate_bootstrap::CandidateBootstrap>,
    ),
    CustodyStoreFailure,
> {
    match owner {
        Some(owner) => owner
            .prepare_reservation(policy)
            .map(|(owner, reservation)| (Some(owner), reservation)),
        None => Ok((None, None)),
    }
}

#[allow(clippy::result_large_err)]
pub fn prepare_optional_bootstrap_reservation(
    owner: Option<SessionStore>,
    template: &ironleaf_host::candidate_bootstrap::CandidateBootstrap,
) -> Result<
    (
        Option<SessionStore>,
        Option<ironleaf_host::candidate_bootstrap::CandidateBootstrap>,
    ),
    CustodyStoreFailure,
> {
    match owner {
        Some(owner) => owner
            .prepare_bootstrap_reservation(template)
            .map(|(owner, reservation)| (Some(owner), reservation)),
        None => Ok((None, None)),
    }
}

/// Explicit local opt-in. No default path, epoch probing, directory creation,
/// missing-data regeneration, or live deployment configuration is supplied.
#[allow(clippy::result_large_err)]
pub fn optional_from_environment() -> Result<Option<SessionStore>, CustodyStoreFailure> {
    let configuration = crate::session_lifecycle::SessionPersistence::from_pair(
        std::env::var_os(crate::session_lifecycle::ROOT_ENV),
        std::env::var_os(crate::session_lifecycle::EPOCH_ENV),
    )
    .map_err(|_| CustodyStoreFailure {
        owner: None,
        custody: None,
        error: CustodyStoreError::Configuration,
    })?;
    optional_from_configuration(&configuration)
}

/// A prevalidated explicit opt-in still needs the actual owned-root, exact epoch,
/// and coherent-record checks. This never creates storage or discovers an epoch.
#[allow(clippy::result_large_err)]
pub fn optional_from_configuration(
    configuration: &crate::session_lifecycle::SessionPersistence,
) -> Result<Option<SessionStore>, CustodyStoreFailure> {
    match (configuration.root(), configuration.epoch()) {
        (None, None) => Ok(None),
        (Some(root), Some(epoch)) => {
            SessionStore::open(root, epoch.expected_generation()).map(Some)
        }
        _ => Err(CustodyStoreFailure {
            owner: None,
            custody: None,
            error: CustodyStoreError::Configuration,
        }),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn drained_template_refuses_reservation_without_losing_saved_motion_or_fence()
    -> Result<(), String> {
        let root = Root::new()?;
        let mut store = SessionStore::open(&root.0, None).map_err(|e| format!("{e:?}"))?;
        let saved = motion_fixture()?;
        let before = saved
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|e| format!("{e:?}"))?;
        let (_, mut template) = crate::assembly::assemble_motion(
            ironleaf_session_policy::SessionPolicy::Diagnostic,
            ironleaf_sim::player_motion::MotionProfile::new(0.5, 0.125, 1.0, 4.0)
                .map_err(|e| format!("{e:?}"))?,
        )?;
        assert!(template.pop_output().is_some());
        store.resumed = Some(saved);
        let failed = store
            .prepare_bootstrap_reservation(&template)
            .err()
            .ok_or("template refusal")?;
        assert_eq!(failed.error, CustodyStoreError::Projection);
        let retained = failed
            .owner
            .as_ref()
            .ok_or("store")?
            .resumed()
            .ok_or("saved")?;
        assert_eq!(
            retained
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        assert_eq!(retained.item_count(), 8);
        drop(failed);
        assert!(root.0.join(".ironleaf-writer.lock").is_file());
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(SessionStore::open(&root.0, None).is_err());
        Ok(())
    }

    #[test]
    fn same_owned_template_profile_drives_reservation_and_private_reprojection()
    -> Result<(), String> {
        use ironleaf_sim::player_motion::MotionProfile;
        let root = Root::new()?;
        let mut store = SessionStore::open(&root.0, None).map_err(|e| format!("{e:?}"))?;
        let saved = motion_fixture()?;
        let before = saved
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|e| format!("{e:?}"))?;
        let profile = MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(|e| format!("{e:?}"))?;
        let (_, template) = crate::assembly::assemble_motion(
            ironleaf_session_policy::SessionPolicy::Railway60,
            profile,
        )?;
        assert_eq!(template.gameplay().host().motion_profile(), Some(profile));
        store.resumed = Some(saved); // Private decoded fixture, never sealed identity.
        let (store, reservation) = store
            .prepare_bootstrap_reservation(&template)
            .map_err(|e| format!("{e:?}"))?;
        let mut reservation = reservation.ok_or("motion reservation")?;
        let saved = store.resumed().ok_or("retained original")?;
        let mut projected = crate::assembly::bootstrap_from_template(saved, &template)?;
        assert_eq!(reservation.staged_bytes(), projected.staged_bytes());
        for candidate in [&reservation, &projected] {
            assert_eq!(candidate.policy(), template.policy());
            assert_eq!(candidate.gameplay().host().motion_profile(), Some(profile));
            assert_eq!(
                candidate.gameplay().host().motion_snapshot(),
                saved.motion_snapshot()
            );
            assert_eq!(
                candidate.gameplay().ground_tick(),
                template.gameplay().ground_tick()
            );
            assert_eq!(
                candidate
                    .gameplay()
                    .host()
                    .actor()
                    .map_err(|e| format!("{e:?}"))?
                    .inventory,
                &saved.actor().inventory
            );
            assert_eq!(
                candidate.gameplay().host().cursor(),
                saved.cursor().cursor()
            );
        }
        let mut packets = 0;
        while let Some(left) = reservation.pop_output() {
            let right = projected.pop_output().ok_or("missing projected packet")?;
            assert_eq!(left.id(), right.id());
            assert_eq!(left.as_bytes(), right.as_bytes());
            packets += 1;
        }
        assert_eq!(
            packets,
            ironleaf_host::candidate_bootstrap::BOOTSTRAP_PACKETS
        );
        assert!(projected.pop_output().is_none());
        assert_eq!(
            saved
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        assert_eq!(saved.item_count(), 8);
        Ok(())
    }

    #[test]
    fn invalid_motion_projection_keeps_decoded_custody_and_fence_in_template_path()
    -> Result<(), String> {
        let root = Root::new()?;
        let mut store = SessionStore::open(&root.0, None).map_err(|e| format!("{e:?}"))?;
        let mut record = motion_fixture()?
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|e| format!("{e:?}"))?;
        record.actors.entries[0].position.y = 0;
        record.motions[0].position_bits[1] = 0.5f64.to_bits(); // Inside the real floor.
        let saved = SessionCustody::from_record(&record, 1).map_err(|e| format!("{e:?}"))?;
        let (_, template) = crate::assembly::assemble_motion(
            ironleaf_session_policy::SessionPolicy::Diagnostic,
            ironleaf_sim::player_motion::MotionProfile::new(0.5, 0.125, 1.0, 4.0)
                .map_err(|e| format!("{e:?}"))?,
        )?;
        store.resumed = Some(saved);
        let failed = store
            .prepare_bootstrap_reservation(&template)
            .err()
            .ok_or("expected geometry refusal")?;
        assert_eq!(failed.error, CustodyStoreError::Projection);
        let retained = failed
            .owner
            .as_ref()
            .ok_or("store")?
            .resumed()
            .ok_or("saved")?;
        assert_eq!(
            retained
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            record
        );
        assert_eq!(retained.item_count(), 8);
        drop(failed);
        assert!(root.0.join(".ironleaf-writer.lock").is_file());
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(SessionStore::open(&root.0, None).is_err());
        Ok(())
    }
    use super::*;
    use ironleaf_sim::inventory::{ClickButton, InventoryAction, Stack};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Result<Self, String> {
            let base = fs::canonicalize(std::env::temp_dir()).map_err(|error| error.to_string())?;
            for _ in 0..32 {
                let path = base.join(format!(
                    "ironleaf-custody-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error.to_string()),
                }
            }
            Err("owned temporary root capacity".into())
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> Result<SessionCustody, String> {
        let (_, bootstrap) = crate::assembly::assemble()?;
        let ironleaf_integration::fractional_survival::FractionalSessionParts {
            editor,
            mut actor,
            mut cursor,
            motion,
            resources: _,
        } = bootstrap
            .into_session_parts()
            .map_err(|error| format!("{error:?}"))?;
        assert!(motion.is_none());
        let _ = cursor
            .prepare(
                &mut actor.inventory,
                ironleaf_sim::inventory::InventoryLayout::player_custody(),
                0,
                InventoryAction::Click {
                    slot: 0,
                    button: ClickButton::Right,
                },
                41,
            )
            .map_err(|error| format!("{error:?}"))?
            .commit();
        Ok(SessionCustody::from_parts(editor, actor, cursor, [7; 16]))
    }
    fn auxiliary_fixture() -> Result<SessionCustody, String> {
        let mut record = fixture()?
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|error| format!("{error:?}"))?;
        record.actors.entries[0].inventory.fill(None);
        for (slot, count) in [(0, 2), (36, 1), (39, 1), (40, 2), (41, 2)] {
            record.actors.entries[0].inventory[slot] =
                Some(ironleaf_storage::actors::StoredStack {
                    item: 23,
                    count,
                    wear: None,
                });
        }
        SessionCustody::from_record(&record, 1).map_err(|error| format!("{error:?}"))
    }
    #[test]
    fn legacy_cursor_upgrade_and_new_auxiliary_projection_keep_distinct_custody()
    -> Result<(), String> {
        let mut legacy = fixture()?
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|error| format!("{error:?}"))?;
        let carried = legacy.actors.entries[0].inventory[41];
        legacy.actors.entries[0].inventory.truncate(36);
        legacy.actors.entries[0].inventory.push(carried);
        let saved =
            SessionCustody::from_record(&legacy, 1).map_err(|error| format!("{error:?}"))?;
        assert_eq!(saved.actor().inventory.slots().len(), 36);
        let projected = crate::assembly::bootstrap_from_session(
            &saved,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
        )?;
        let host = projected.gameplay().host();
        assert_eq!(
            host.actor()
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots()
                .len(),
            41
        );
        assert_eq!(host.cursor().map(Stack::count), Some(4));
        assert!(
            host.actor()
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots()[36..]
                .iter()
                .all(Option::is_none)
        );
        assert_eq!(saved.actor().inventory.slots().len(), 36); // Borrowed original unchanged.

        let saved = auxiliary_fixture()?;
        let projected = crate::assembly::bootstrap_from_session(
            &saved,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
        )?;
        assert_eq!(
            projected
                .gameplay()
                .host()
                .actor()
                .map_err(|error| format!("{error:?}"))?
                .inventory,
            &saved.actor().inventory
        );
        assert_eq!(
            projected.gameplay().host().cursor(),
            saved.cursor().cursor()
        );
        assert_eq!(saved.item_count(), 8);
        Ok(())
    }
    #[test]
    fn failed_auxiliary_checkpoint_retains_cursor_inputs_offhand_and_sentinel() -> Result<(), String>
    {
        let root = Root::new()?;
        let owner = SessionStore::open(&root.0, None).map_err(|error| format!("{error:?}"))?;
        fs::write(
            root.0.join("playable.ilpf.tmp"),
            b"owned auxiliary sentinel",
        )
        .map_err(|error| error.to_string())?;
        let custody = auxiliary_fixture()?;
        let before = custody
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|error| format!("{error:?}"))?;
        let failure = owner
            .checkpoint(custody, Instant::now() + Duration::from_secs(2))
            .err()
            .ok_or("expected sentinel refusal")?;
        assert_eq!(failure.error, CustodyStoreError::Save);
        let retained = failure
            .custody
            .as_ref()
            .ok_or("retained auxiliary custody")?;
        assert_eq!(
            retained
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|error| format!("{error:?}"))?,
            before
        );
        assert_eq!(retained.item_count(), 8);
        assert_eq!(
            fs::read(root.0.join("playable.ilpf.tmp")).map_err(|error| error.to_string())?,
            b"owned auxiliary sentinel"
        );
        assert!(!root.0.join("playable.ilpf").exists());
        Ok(())
    }
    #[test]
    fn restored_bootstrap_projects_current_storage_and_cursor_without_refill() -> Result<(), String>
    {
        let original = fixture()?;
        let mut record = original
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|error| format!("{error:?}"))?;
        let restored =
            SessionCustody::from_record(&record, 1).map_err(|error| format!("{error:?}"))?;
        let bootstrap = crate::assembly::bootstrap_from_session(
            &restored,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
        )?;
        assert_eq!(
            bootstrap.gameplay().host().cursor().map(Stack::count),
            Some(4)
        );
        assert_eq!(
            bootstrap
                .gameplay()
                .host()
                .actor()
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots()[0]
                .map(Stack::count),
            Some(4)
        );
        record.actors.entries[0].inventory.fill(None);
        let empty =
            SessionCustody::from_record(&record, 2).map_err(|error| format!("{error:?}"))?;
        let bootstrap = crate::assembly::bootstrap_from_session(
            &empty,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
        )?;
        assert_eq!(bootstrap.gameplay().host().cursor(), None);
        assert!(
            bootstrap
                .gameplay()
                .host()
                .actor()
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots()
                .iter()
                .all(Option::is_none)
        );
        Ok(())
    }
    #[test]
    fn expired_checkpoint_preserves_cursor_storage_and_owned_writer_fence() -> Result<(), String> {
        let root = Root::new()?;
        let owner = SessionStore::open(&root.0, None).map_err(|error| format!("{error:?}"))?;
        let failed = owner
            .checkpoint(fixture()?, Instant::now())
            .err()
            .ok_or("expected deadline refusal")?;
        assert_eq!(failed.error, CustodyStoreError::Deadline);
        let custody = failed.custody.as_ref().ok_or("missing retained custody")?;
        assert_eq!(custody.cursor().cursor().map(Stack::count), Some(4));
        assert_eq!(
            custody.actor().inventory.slots()[0].map(Stack::count),
            Some(4)
        );
        assert!(failed.owner.is_some());
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(SessionStore::open(&root.0, None).is_err());
        let owner = failed.owner.ok_or("retained owner")?;
        let custody = failed.custody.ok_or("retained custody")?;
        let failed = owner
            .checkpoint(custody, Instant::now() + Duration::from_secs(2))
            .err()
            .ok_or("frozen owner must refuse retry")?;
        assert_eq!(failed.error, CustodyStoreError::Frozen);
        assert_eq!(
            failed
                .custody
                .as_ref()
                .ok_or("retained cursor")?
                .cursor()
                .cursor()
                .map(Stack::count),
            Some(4)
        );
        Ok(())
    }
    #[test]
    fn unsupported_saved_world_projection_retains_decoded_cursor_and_writer_fence()
    -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = SessionStore::open(&root.0, None).map_err(|error| format!("{error:?}"))?;
        let mut record = fixture()?
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|error| format!("{error:?}"))?;
        // Structurally valid opaque world state unsupported by the finite
        // bootstrap mapping. Decoded data supplies no authentication evidence.
        record
            .world
            .entries
            .first_mut()
            .ok_or("missing finite ground entry")?
            .1 = ironleaf_model::BlockState(99);
        let custody =
            SessionCustody::from_record(&record, 1).map_err(|error| format!("{error:?}"))?;
        owner.resumed = Some(custody);
        let failed = owner
            .prepare_reservation(ironleaf_session_policy::SessionPolicy::Diagnostic)
            .err()
            .ok_or("expected unsupported projection refusal")?;
        assert_eq!(failed.error, CustodyStoreError::Projection);
        let owner = failed.owner.as_ref().ok_or("retained store owner")?;
        assert!(owner.frozen);
        let custody = owner.resumed().ok_or("retained decoded player")?;
        assert_eq!(custody.cursor().cursor().map(Stack::count), Some(4));
        assert_eq!(
            custody.actor().inventory.slots()[0].map(Stack::count),
            Some(4)
        );
        assert_eq!(custody.item_count(), 8);
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(SessionStore::open(&root.0, None).is_err());
        drop(failed);
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        Ok(())
    }
    #[test]
    fn resumed_identity_and_count_ceiling_reject_replacement_or_refill_before_write()
    -> Result<(), String> {
        for (identity, maximum) in [([8; 16], 8), ([7; 16], 0)] {
            let root = Root::new()?;
            let mut owner =
                SessionStore::open(&root.0, None).map_err(|error| format!("{error:?}"))?;
            // Private decoded-state policy fixture, not sealed authentication.
            owner.expected_identity = Some(identity);
            owner.maximum_items = Some(maximum);
            let failed = owner
                .checkpoint(fixture()?, Instant::now() + Duration::from_secs(2))
                .err()
                .ok_or("expected identity/count refusal")?;
            assert_eq!(failed.error, CustodyStoreError::Record);
            assert_eq!(
                failed
                    .custody
                    .as_ref()
                    .ok_or("retained custody")?
                    .item_count(),
                8
            );
            assert!(!root.0.join("playable.ilpf").exists());
        }
        Ok(())
    }
    #[test]
    fn save_rejection_preserves_cursor_and_does_not_replace_temp() -> Result<(), String> {
        let root = Root::new()?;
        let owner = SessionStore::open(&root.0, None).map_err(|error| format!("{error:?}"))?;
        fs::write(root.0.join("playable.ilpf.tmp"), b"owned sentinel")
            .map_err(|error| error.to_string())?;
        let failed = owner
            .checkpoint(fixture()?, Instant::now() + Duration::from_secs(2))
            .err()
            .ok_or("expected temp refusal")?;
        assert_eq!(failed.error, CustodyStoreError::Save);
        assert!(failed.owner.is_some());
        assert_eq!(
            failed
                .custody
                .as_ref()
                .ok_or("custody")?
                .cursor()
                .cursor()
                .map(Stack::count),
            Some(4)
        );
        assert_eq!(
            fs::read(root.0.join("playable.ilpf.tmp")).map_err(|error| error.to_string())?,
            b"owned sentinel"
        );
        assert!(!root.0.join("playable.ilpf").exists());
        Ok(())
    }
    #[test]
    fn uncertain_terminal_handoff_leaves_reconciliation_marker_after_drop() -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = SessionStore::open(&root.0, None).map_err(|error| format!("{error:?}"))?;
        owner.retain_uncertain_session();
        assert!(owner.frozen);
        drop(owner);
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(SessionStore::open(&root.0, None).is_err());
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn auxiliary_durable_roundtrip_preserves_all_roles_and_cursor() -> Result<(), String> {
        let root = Root::new()?;
        let owner = SessionStore::open(&root.0, None).map_err(|error| format!("{error:?}"))?;
        let custody = auxiliary_fixture()?;
        let before = custody
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|error| format!("{error:?}"))?;
        let saved = owner
            .checkpoint(custody, Instant::now() + Duration::from_secs(2))
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(saved.generation, 1);
        drop(saved);
        let restored =
            SessionStore::open(&root.0, Some(1)).map_err(|error| format!("{error:?}"))?;
        let custody = restored.resumed().ok_or("missing auxiliary player")?;
        assert_eq!(
            custody
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|error| format!("{error:?}"))?,
            before
        );
        assert_eq!(custody.item_count(), 8);
        assert!(custody.matches_identity(&[7; 16]));
        Ok(())
    }
    #[test]
    #[cfg(unix)]
    fn coherent_durable_roundtrip_requires_exact_epoch_and_retains_all_counts() -> Result<(), String>
    {
        let root = Root::new()?;
        let owner = SessionStore::open(&root.0, None).map_err(|error| format!("{error:?}"))?;
        let saved = owner
            .checkpoint(fixture()?, Instant::now() + Duration::from_secs(2))
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(saved.generation, 1);
        drop(saved);
        let failed = SessionStore::open(&root.0, Some(2))
            .err()
            .ok_or("expected epoch mismatch")?;
        assert_eq!(failed.error, CustodyStoreError::Load);
        assert!(failed.owner.is_some());
        drop(failed);
        let restored =
            SessionStore::open(&root.0, Some(1)).map_err(|error| format!("{error:?}"))?;
        let custody = restored.resumed().ok_or("missing stored player")?;
        assert_eq!(custody.cursor().cursor().map(Stack::count), Some(4));
        assert_eq!(
            custody.actor().inventory.slots()[0].map(Stack::count),
            Some(4)
        );
        assert!(custody.matches_identity(&[7; 16]));
        Ok(())
    }

    fn motion_fixture() -> Result<SessionCustody, String> {
        use ironleaf_sim::{ground_locomotion::GroundControls, player_motion::MotionSnapshot};
        let mut record = auxiliary_fixture()?
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|error| format!("{error:?}"))?;
        let actor = &record.actors.entries[0];
        let snapshot = MotionSnapshot {
            position: [
                f64::from(actor.position.x) + 0.5,
                f64::from(actor.position.y) + 0.875,
                f64::from(actor.position.z) + 0.25,
            ],
            vertical_velocity: -0.25,
            grounded: false,
            jump_held: true,
            jump_delay: 0,
            controls: GroundControls {
                crouching: true,
                sprinting: true,
                jump_requested: false,
            },
        };
        record
            .motions
            .push(ironleaf_host::motion_checkpoint::capture_snapshot(
                0, 0, snapshot,
            ));
        SessionCustody::from_record(&record, 1).map_err(|error| format!("{error:?}"))
    }

    #[test]
    fn borrowed_motion_projection_refuses_without_changing_world_roles_cursor_or_bits()
    -> Result<(), String> {
        let custody = motion_fixture()?;
        let before = custody
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(before.motions.len(), 1);
        assert!(
            crate::assembly::bootstrap_from_session(
                &custody,
                ironleaf_session_policy::SessionPolicy::Diagnostic
            )
            .is_err()
        );
        assert_eq!(
            custody
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        assert_eq!(custody.item_count(), 8);
        assert_eq!(custody.cursor().cursor().map(Stack::count), Some(2));
        assert!(custody.matches_identity(&[7; 16]));
        for (slot, count) in [(0, 2), (36, 1), (39, 1), (40, 2)] {
            assert_eq!(
                custody.actor().inventory.slots()[slot].map(Stack::count),
                Some(count)
            );
        }
        let snapshot = custody.motion_snapshot().ok_or("retained motion")?;
        assert_eq!(
            ironleaf_host::motion_checkpoint::capture_snapshot(0, 0, snapshot),
            before.motions[0]
        );
        Ok(())
    }

    #[test]
    fn failed_motion_checkpoint_retains_exact_custody_sentinel_and_fence_after_drop()
    -> Result<(), String> {
        for sentinel in [false, true] {
            let root = Root::new()?;
            let owner = SessionStore::open(&root.0, None).map_err(|e| format!("{e:?}"))?;
            if sentinel {
                fs::write(root.0.join("playable.ilpf.tmp"), b"owned motion sentinel")
                    .map_err(|e| e.to_string())?;
            }
            let custody = motion_fixture()?;
            let before = custody
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?;
            let deadline = if sentinel {
                Instant::now() + Duration::from_secs(2)
            } else {
                Instant::now()
            };
            let failed = owner
                .checkpoint(custody, deadline)
                .err()
                .ok_or("expected motion save refusal")?;
            assert_eq!(
                failed.error,
                if sentinel {
                    CustodyStoreError::Save
                } else {
                    CustodyStoreError::Deadline
                }
            );
            assert!(failed.owner.as_ref().ok_or("retained store")?.frozen);
            let retained = failed.custody.as_ref().ok_or("retained motion custody")?;
            assert_eq!(
                retained
                    .record(crate::config::WORLD_NAMESPACE)
                    .map_err(|e| format!("{e:?}"))?,
                before
            );
            assert_eq!(retained.item_count(), 8);
            assert_eq!(retained.cursor().cursor().map(Stack::count), Some(2));
            assert!(root.0.join(".ironleaf-writer.lock").is_file());
            assert!(SessionStore::open(&root.0, None).is_err());
            assert!(!root.0.join("playable.ilpf").exists());
            if sentinel {
                assert_eq!(
                    fs::read(root.0.join("playable.ilpf.tmp")).map_err(|e| e.to_string())?,
                    b"owned motion sentinel"
                );
            } else {
                assert!(!root.0.join("playable.ilpf.tmp").exists());
            }
            // Explicitly recover private state before discarding the failure's
            // store owner. Its already-owned reconciliation marker must remain.
            let retained = failed.custody.ok_or("recoverable motion custody")?;
            drop(failed.owner);
            assert_eq!(
                retained
                    .record(crate::config::WORLD_NAMESPACE)
                    .map_err(|e| format!("{e:?}"))?,
                before
            );
            assert!(root.0.join(".ironleaf-writer.lock").is_file());
            assert!(SessionStore::open(&root.0, None).is_err());
            if sentinel {
                assert_eq!(
                    fs::read(root.0.join("playable.ilpf.tmp")).map_err(|e| e.to_string())?,
                    b"owned motion sentinel"
                );
            }
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn durable_v2_motion_reload_and_projection_failure_preserve_exact_record_and_fence()
    -> Result<(), String> {
        let root = Root::new()?;
        let store = SessionStore::open(&root.0, None).map_err(|e| format!("{e:?}"))?;
        let custody = motion_fixture()?;
        let before = custody
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|e| format!("{e:?}"))?;
        let saved = store
            .checkpoint(custody, Instant::now() + Duration::from_secs(2))
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(saved.generation, 1);
        assert_eq!(
            saved
                .custody
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        drop(saved);
        let bytes = fs::read(root.0.join("playable.ilpf")).map_err(|e| e.to_string())?;
        assert_eq!(bytes.get(13..18), Some(b"ILPR\x04".as_slice()));
        let restored = SessionStore::open(&root.0, Some(1)).map_err(|e| format!("{e:?}"))?;
        let decoded = restored.resumed().ok_or("decoded saved motion")?;
        assert_eq!(
            decoded
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        assert_eq!(decoded.item_count(), 8);
        assert_eq!(decoded.cursor().cursor().map(Stack::count), Some(2));
        assert!(decoded.matches_identity(&[7; 16]));
        let mut failed = restored
            .prepare_reservation(ironleaf_session_policy::SessionPolicy::Diagnostic)
            .err()
            .ok_or("expected unsupported motion projection")?;
        assert_eq!(failed.error, CustodyStoreError::Projection);
        let store = failed.owner.as_mut().ok_or("retained saved store")?;
        assert!(store.frozen);
        let retained = store.resumed.take().ok_or("recoverable decoded motion")?;
        assert_eq!(
            retained
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        assert_eq!(
            fs::read(root.0.join("playable.ilpf")).map_err(|e| e.to_string())?,
            bytes
        );
        assert!(!root.0.join("playable.ilpf.tmp").exists());
        drop(failed);
        assert!(root.0.join(".ironleaf-writer.lock").is_file());
        assert!(SessionStore::open(&root.0, Some(1)).is_err());
        assert_eq!(
            retained
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        assert_eq!(
            fs::read(root.0.join("playable.ilpf")).map_err(|e| e.to_string())?,
            bytes
        );
        Ok(())
    }

    #[test]
    fn injected_replay_allocation_projection_error_retains_resumed_owner_and_writer_fence()
    -> Result<(), String> {
        // The decoded fixture is an explicit private in-memory lineage, not a
        // successful Windows directory checkpoint or authenticated identity.
        let root = Root::new()?;
        let mut store = SessionStore::open(&root.0, None).map_err(|e| format!("{e:?}"))?;
        let saved = motion_fixture()?;
        let before = saved
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|e| format!("{e:?}"))?;
        let count = saved.item_count();
        store.resumed = Some(saved);
        let reached = std::cell::Cell::new(false);
        let failure = store
            .prepare_projection(|borrowed| {
                assert_eq!(
                    borrowed
                        .record(crate::config::WORLD_NAMESPACE)
                        .map_err(|e| format!("{e:?}"))?,
                    before
                );
                reached.set(true);
                // Same new constructor error and existing bootstrap/String boundary
                // as a failed disposable projection. The host unit test separately
                // exercises a real safe try_reserve capacity-overflow error.
                Err(format!(
                    "{:?}",
                    ironleaf_host::candidate_bootstrap::BootstrapError::Gameplay(
                        ironleaf_host::gameplay_slice::GameplaySliceError::AllocationCapacity
                    )
                ))
            })
            .err()
            .ok_or("injected allocation projection accepted")?;
        assert!(reached.get());
        assert_eq!(failure.error, CustodyStoreError::Projection);
        assert!(failure.custody.is_none());
        let owner = failure.owner.as_ref().ok_or("writer owner lost")?;
        assert!(owner.frozen);
        let retained = owner.resumed().ok_or("resumed authority lost")?;
        assert_eq!(
            retained
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        assert_eq!(retained.item_count(), count);
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(!root.0.join("playable.ilpf.tmp").exists());
        drop(failure);
        assert!(root.0.join(".ironleaf-writer.lock").is_file());
        assert!(SessionStore::open(&root.0, None).is_err());
        Ok(())
    }
}
