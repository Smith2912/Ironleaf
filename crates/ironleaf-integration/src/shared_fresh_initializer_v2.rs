//! Inactive V2 fixed-yard initializer. Caller declares policy and every tick.
//! This does not authenticate, qualify IDs, migrate V1, or activate runtime.
//! Allocation failure may abort and is not represented as a returned failure.
use crate::{
    shared_alpha_owner::{SharedAlphaOwner, SharedResumeV2Failure},
    shared_fresh_yard::{SPAWNS, YardStates, fresh_layout},
};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor},
    host::shared_alpha_v2::{FreshSharedV2, SharedV2FreshFailure},
    playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
    resources::StoredGroundState,
    shared_alpha_record::{MaterialUnits, SharedAlphaRecord, SurvivalLedger, SurvivalLimits,
        SurvivalProfile, ToolBudget, validate_shared_alpha_record},
    shared_alpha_v2::{AlphaWorldPolicyV2, ResidentTickV2, SharedAlphaRecordV2, validate_v2},
};
use ironleaf_world::snapshot::SnapshotLimits;

#[derive(Debug)]
pub enum FreshV2Error { InvalidInput, Layout, Arithmetic, Record, Provenance }
#[must_use]
pub enum FreshV2Failure {
    Preflight(Box<FreshV2PreflightFailure>),
    Storage(Box<FreshV2StorageFailure>),
    Projection(Box<FreshV2ProjectionFailure>),
}
/// Exact operator inputs, retained with the unused fresh store on preflight refusal.
pub struct FreshV2Input {
    pub policy: AlphaWorldPolicyV2,
    pub identities: [[u8; 16]; 2],
    pub profile: SurvivalProfile,
    pub ground_tick: u64,
    pub resident_ticks: [ResidentTickV2; 2],
}
pub struct FreshV2StorageFailure {
    pub input: FreshV2Input,
    pub failure: Box<SharedV2FreshFailure>,
}
pub struct FreshV2ProjectionFailure {
    pub input: FreshV2Input,
    pub failure: Box<SharedResumeV2Failure>,
}
pub struct FreshV2PreflightFailure {
    pub fresh: FreshSharedV2,
    pub input: FreshV2Input,
    pub error: FreshV2Error,
}
fn limits() -> SurvivalLimits {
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

fn yard_record(
    world_id: [u8; 16],
    identities: [[u8; 16]; 2],
    profile: SurvivalProfile,
) -> Result<SharedAlphaRecord, FreshV2Error> {
    if world_id == [0; 16]
        || identities.contains(&[0; 16])
        || identities[0] >= identities[1]
        || profile.protected.len() != 1
    {
        return Err(FreshV2Error::InvalidInput);
    }
    let world = fresh_layout(YardStates {
        air: profile.states[0],
        protected: profile.protected[0],
        log: profile.states[1],
        stone: profile.states[2],
        table: profile.states[5],
    })
    .ok_or(FreshV2Error::Layout)?;
    let mut source = MaterialUnits::default();
    for (_, state) in &world.entries {
        if *state == profile.states[1] {
            source.wood = source.wood.checked_add(8).ok_or(FreshV2Error::Arithmetic)?;
        } else if *state == profile.states[2] {
            source.stone = source.stone.checked_add(1).ok_or(FreshV2Error::Arithmetic)?;
        } else if *state != profile.protected[0] {
            return Err(FreshV2Error::Layout);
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
    validate_shared_alpha_record(&record, limits()).map_err(|_| FreshV2Error::Record)?;
    Ok(record)
}

/// Constructs and validates one record before consuming the creation-only store.
/// Storage and projection failures retain their respective actual record and store.
pub fn initialize(fresh: FreshSharedV2, input: FreshV2Input) -> Result<SharedAlphaOwner, FreshV2Failure> {
    let record = match make_record(&input) {
        Ok(record) => record,
        Err(error) => return Err(FreshV2Failure::Preflight(Box::new(FreshV2PreflightFailure { fresh, input, error }))),
    };
    let bundle = match fresh.initialize(record) {
        Ok(bundle) => bundle,
        Err(failure) => return Err(FreshV2Failure::Storage(Box::new(FreshV2StorageFailure { input, failure }))),
    };
    match SharedAlphaOwner::resume_v2(bundle) {
        Ok(owner) => Ok(owner),
        Err(failure) => Err(FreshV2Failure::Projection(Box::new(FreshV2ProjectionFailure { input, failure }))),
    }
}

fn make_record(input: &FreshV2Input) -> Result<SharedAlphaRecordV2, FreshV2Error> {
    let mut record = yard_record(input.policy.world_id, input.identities, input.profile.clone())?;
    record.ground.tick = input.ground_tick;
    let value = SharedAlphaRecordV2 {
        policy: input.policy.clone(),
        resident_ticks: input.resident_ticks.to_vec(),
        record,
    };
    validate_v2(&value, limits()).map_err(|_| FreshV2Error::Provenance)?;
    Ok(value)
}

#[cfg(test)]
#[path = "shared_fresh_initializer_v2_tests.rs"]
mod tests;
