//! Inactive operator-trusted creation path; supplies no authentication or native binding proof.
//! Two fixed identities are selected at creation, not dynamically enrolled.
//! Bounded allocations may panic; a panic does not return `FreshFailure`.
use crate::{
    shared_alpha_owner::{SharedAlphaOwner, SharedResumeFailure},
    shared_fresh_yard::{SPAWNS, YardStates, fresh_layout},
};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor},
    host::shared_alpha::{FailedFresh, FreshShared},
    playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
    resources::StoredGroundState,
    shared_alpha_record::{
        MaterialUnits, SharedAlphaRecord, SurvivalLedger, SurvivalLimits, SurvivalProfile,
        ToolBudget, validate_shared_alpha_record,
    },
};
use ironleaf_world::snapshot::SnapshotLimits;

#[derive(Debug)]
pub enum FreshError {
    InvalidInput,
    Layout,
    Arithmetic,
    Record,
}
#[must_use]
pub enum FreshFailure {
    Preflight(Box<FreshPreflightFailure>),
    Storage(Box<FailedFresh>),
    Projection(Box<SharedResumeFailure>),
}
/// Exact incoming custody on preflight refusal. Boxing may abort on OOM.
pub struct FreshPreflightFailure {
    pub fresh: FreshShared,
    pub world_id: [u8; 16],
    pub identities: [[u8; 16]; 2],
    pub profile: SurvivalProfile,
    pub error: FreshError,
}

pub(crate) fn limits() -> SurvivalLimits {
    SurvivalLimits {
        maximum_bytes: 1_048_576,
        maximum_ground_items: 256,
        maximum_tool_durability: u32::MAX,
        playable: PlayableLimits {
            maximum_bytes: 1_048_576,
            maximum_identities: 2,
            world: SnapshotLimits {
                maximum_bytes: 1_048_576,
                maximum_entries: 4096,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 1_048_576,
                maximum_actors: 2,
                maximum_slots_per_actor: 42,
                maximum_total_slots: 84,
            },
        },
    }
}

pub(crate) fn record(
    world_id: [u8; 16],
    identities: [[u8; 16]; 2],
    profile: SurvivalProfile,
) -> Result<SharedAlphaRecord, FreshError> {
    if world_id == [0; 16]
        || identities.contains(&[0; 16])
        || identities[0] >= identities[1]
        || profile.protected.len() != 1
    {
        return Err(FreshError::InvalidInput);
    }
    let world = fresh_layout(YardStates {
        air: profile.states[0],
        protected: profile.protected[0],
        log: profile.states[1],
        stone: profile.states[2],
        table: profile.states[5],
    })
    .ok_or(FreshError::Layout)?;
    let mut source = MaterialUnits::default();
    for (_, state) in &world.entries {
        if *state == profile.states[1] {
            source.wood = source.wood.checked_add(8).ok_or(FreshError::Arithmetic)?;
        } else if *state == profile.states[2] {
            source.stone = source.stone.checked_add(1).ok_or(FreshError::Arithmetic)?;
        } else if *state != profile.protected[0] {
            return Err(FreshError::Layout);
        }
    }
    let mut actors = Vec::with_capacity(2);
    let mut ids = Vec::with_capacity(2);
    let mut motions = Vec::with_capacity(2);
    for (index, spawn) in SPAWNS.into_iter().enumerate() {
        let slot = index as u32;
        actors.push(StoredActor {
            slot,
            revision: 0,
            position: spawn,
            maximum_stack_count: profile.stack_limit,
            inventory: vec![None; 42],
        });
        ids.push(IdentityEntry {
            key: identities[index],
            slot,
            revision: 0,
        });
        motions.push(MotionEntry {
            slot,
            revision: 0,
            position_bits: [
                (f64::from(spawn.x) + 0.5).to_bits(),
                1.0f64.to_bits(),
                (f64::from(spawn.z) + 0.5).to_bits(),
            ],
            vertical_velocity_bits: 0.0f64.to_bits(),
            flags: 1,
            jump_delay: 0,
        });
    }
    let record = SharedAlphaRecord {
        playable: PlayableRecord {
            world_id,
            world,
            actors: ActorRecord { entries: actors },
            identities: ids,
            motions,
            resources: None,
        },
        profile,
        ledger: SurvivalLedger {
            revision: 0,
            source,
            destroyed: MaterialUnits::default(),
            tools: [ToolBudget::default(); 2],
        },
        table: [None; 9],
        table_owner: None,
        ground: StoredGroundState {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: Vec::new(),
        },
    };
    validate_shared_alpha_record(&record, limits()).map_err(|_| FreshError::Record)?;
    Ok(record)
}

/// Consumes the exact creation-only store; no resume/fresh fallback or automatic retry.
/// Inputs are trusted operator choices, not evidence of authentication or native IDs.
pub fn initialize(
    fresh: FreshShared,
    world_id: [u8; 16],
    identities: [[u8; 16]; 2],
    profile: SurvivalProfile,
) -> Result<SharedAlphaOwner, FreshFailure> {
    let initial = match record(world_id, identities, profile.clone()) {
        Ok(initial) => initial,
        Err(error) => {
            return Err(FreshFailure::Preflight(Box::new(FreshPreflightFailure {
                fresh,
                world_id,
                identities,
                profile,
                error,
            })));
        }
    };
    let bundle = fresh.initialize(initial).map_err(FreshFailure::Storage)?;
    SharedAlphaOwner::resume(bundle).map_err(FreshFailure::Projection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::BlockState;
    fn profile() -> SurvivalProfile {
        SurvivalProfile {
            binding: [1; 16],
            items: [1, 2, 3, 4, 5, 6, 7],
            states: [0, 1, 2, 3, 4, 5].map(BlockState),
            tool_durability: [59, 131],
            stack_limit: 64,
            protected: vec![BlockState(6)],
        }
    }
    #[test]
    fn fresh_record_derives_world_custody_and_empty_actors() -> Result<(), String> {
        let r = record([1; 16], [[1; 16], [2; 16]], profile()).map_err(|e| format!("{e:?}"))?;
        assert_eq!(r.ledger.source, MaterialUnits { wood: 32, stone: 6 });
        assert_eq!(r.playable.world.entries.len(), 266);
        assert!(
            r.playable
                .actors
                .entries
                .iter()
                .all(|a| a.inventory.len() == 42 && a.inventory.iter().all(Option::is_none))
        );
        assert!(r.table.iter().all(Option::is_none));
        assert!(r.ground.entries.is_empty());
        assert!(validate_shared_alpha_record(&r, limits()).is_ok());
        Ok(())
    }
    #[test]
    fn invalid_identity_and_profile_refuse_before_store_use() {
        assert!(record([1; 16], [[1; 16], [1; 16]], profile()).is_err());
        assert!(record([1; 16], [[2; 16], [1; 16]], profile()).is_err());
        let mut p = profile();
        p.items[1] = p.items[0];
        assert!(record([1; 16], [[1; 16], [2; 16]], p).is_err());
    }
    #[cfg(unix)]
    mod store_tests {
        use super::*;
        use ironleaf_storage::{
            RecordLimits,
            host::shared_alpha::{SharedBinding, SharedError, SharedOpenInputs, SharedStore},
        };
        use std::{
            fs,
            path::{Path, PathBuf},
            sync::atomic::{AtomicU64, Ordering},
        };
        static NEXT: AtomicU64 = AtomicU64::new(1);
        fn root() -> Result<PathBuf, String> {
            let path = std::env::temp_dir().join(format!(
                "ironleaf-fresh-init-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).map_err(|e| e.to_string())?;
            Ok(path)
        }
        fn inputs(path: PathBuf) -> Result<SharedOpenInputs, String> {
            let r = record([1; 16], [[1; 16], [2; 16]], profile()).map_err(|e| format!("{e:?}"))?;
            let protected_positions = r
                .playable
                .world
                .entries
                .iter()
                .copied()
                .filter(|(_, s)| r.profile.protected.contains(s))
                .collect();
            Ok(SharedOpenInputs {
                root: path,
                protected_roots: vec![],
                host_limits: RecordLimits {
                    maximum_bytes: 1_048_576,
                    maximum_entries: 4096,
                },
                record_limits: limits(),
                binding: SharedBinding {
                    world_id: r.playable.world_id,
                    identities: vec![[1; 16], [2; 16]],
                    chunk: r.playable.world.position,
                    profile: r.profile,
                    source: r.ledger.source,
                    protected_positions,
                },
            })
        }
        fn cleanup(path: &Path, target: bool) -> Result<(), String> {
            fs::remove_file(path.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
            if target {
                fs::remove_file(path.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
            }
            fs::remove_dir(path).map_err(|e| e.to_string())
        }
        #[test]
        fn preflight_returns_fresh_and_exact_input_then_creation_and_resume_no_refill()
        -> Result<(), String> {
            let path = root()?;
            let fresh =
                SharedStore::open_fresh(inputs(path.clone())?).map_err(|e| format!("{e:?}"))?;
            let supplied = profile();
            let bad = [[1; 16], [1; 16]];
            let fresh = match initialize(fresh, [1; 16], bad, supplied.clone()) {
                Err(FreshFailure::Preflight(failure)) => {
                    let FreshPreflightFailure {
                        fresh,
                        world_id,
                        identities,
                        profile: returned,
                        ..
                    } = *failure;
                    assert_eq!(world_id, [1; 16]);
                    assert_eq!(identities, bad);
                    assert_eq!(returned, supplied);
                    fresh
                }
                _ => return Err("expected preflight return".into()),
            };
            assert!(path.join(".ironleaf-writer.lock").is_file());
            let owner = match initialize(fresh, [1; 16], [[1; 16], [2; 16]], supplied) {
                Ok(owner) => owner,
                Err(_) => return Err("creation failed".into()),
            };
            assert_eq!(owner.generation(), 1);
            assert_eq!(owner.player_count(), 2);
            assert!(owner.is_unactivated());
            drop(owner);
            assert!(path.join(".ironleaf-writer.lock").is_file());
            // Only this synthetic fixture's retained marker is manually reconciled.
            fs::remove_file(path.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
            let bundle =
                SharedStore::open_resume(inputs(path.clone())?, 1).map_err(|e| format!("{e:?}"))?;
            let expected =
                record([1; 16], [[1; 16], [2; 16]], profile()).map_err(|e| format!("{e:?}"))?;
            assert_eq!(bundle.record(), &expected);
            assert!(
                bundle
                    .record()
                    .playable
                    .actors
                    .entries
                    .iter()
                    .all(|a| a.inventory.iter().all(Option::is_none))
            );
            drop(bundle);
            assert!(path.join(".ironleaf-writer.lock").is_file());
            cleanup(&path, true)
        }
        #[test]
        fn wrong_binding_retains_proposed_record_and_marker_without_fallback() -> Result<(), String>
        {
            let path = root()?;
            let fresh =
                SharedStore::open_fresh(inputs(path.clone())?).map_err(|e| format!("{e:?}"))?;
            let failure = match initialize(fresh, [2; 16], [[1; 16], [2; 16]], profile()) {
                Err(FreshFailure::Storage(failure)) => failure,
                _ => return Err("expected storage binding failure".into()),
            };
            assert!(matches!(failure.error(), SharedError::BindingMismatch));
            assert_eq!(
                failure.initial(),
                &record([2; 16], [[1; 16], [2; 16]], profile()).map_err(|e| format!("{e:?}"))?
            );
            drop(failure);
            assert!(path.join(".ironleaf-writer.lock").is_file());
            assert!(!path.join("shared-alpha.ilxf").exists());
            cleanup(&path, false)
        }
    }
}
