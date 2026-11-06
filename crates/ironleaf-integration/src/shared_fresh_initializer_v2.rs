//! Inactive V2 fixed-yard initializer. Caller declares policy and every tick.
//! This does not authenticate, qualify IDs, migrate V1, or activate runtime.
//! Allocation failure may abort and is not represented as a returned failure.
use crate::{
    shared_alpha_owner::{SharedAlphaOwner, SharedResumeV2Failure},
    shared_fresh_initializer::{self, FreshError},
};
use ironleaf_storage::{
    host::shared_alpha::shared_alpha_v2::{FreshSharedV2, SharedV2FreshFailure},
    shared_alpha_record::SurvivalProfile,
    shared_alpha_v2::{AlphaWorldPolicyV2, ResidentTickV2, SharedAlphaRecordV2, validate_v2},
};

#[derive(Debug)]
pub enum FreshV2Error {
    Yard(FreshError),
    Provenance,
}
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
/// Constructs and validates one record before consuming the creation-only store.
/// Storage and projection failures retain their respective actual record and store.
pub fn initialize(
    fresh: FreshSharedV2,
    input: FreshV2Input,
) -> Result<SharedAlphaOwner, FreshV2Failure> {
    let record = match make_record(&input) {
        Ok(record) => record,
        Err(error) => {
            return Err(FreshV2Failure::Preflight(Box::new(
                FreshV2PreflightFailure {
                    fresh,
                    input,
                    error,
                },
            )));
        }
    };
    let bundle = match fresh.initialize(record) {
        Ok(bundle) => bundle,
        Err(failure) => {
            return Err(FreshV2Failure::Storage(Box::new(FreshV2StorageFailure {
                input,
                failure,
            })));
        }
    };
    match SharedAlphaOwner::resume_v2(bundle) {
        Ok(owner) => Ok(owner),
        Err(failure) => Err(FreshV2Failure::Projection(Box::new(
            FreshV2ProjectionFailure { input, failure },
        ))),
    }
}

fn make_record(input: &FreshV2Input) -> Result<SharedAlphaRecordV2, FreshV2Error> {
    let mut record = shared_fresh_initializer::record(
        input.policy.world_id,
        input.identities,
        input.profile.clone(),
    )
    .map_err(FreshV2Error::Yard)?;
    record.ground.tick = input.ground_tick;
    let value = SharedAlphaRecordV2 {
        policy: input.policy.clone(),
        resident_ticks: input.resident_ticks.to_vec(),
        record,
    };
    validate_v2(&value, shared_fresh_initializer::limits())
        .map_err(|_| FreshV2Error::Provenance)?;
    Ok(value)
}

#[cfg(test)]
#[path = "shared_fresh_initializer_v2_tests.rs"]
mod tests;
