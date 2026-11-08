//! Original one-time candidate state display values; no survival simulation.
use ironleaf_java::bootstrap_state::{
    BootstrapState, BootstrapStateError, BootstrapStateLimits, BootstrapStatePayload, encode_state,
};

pub struct CandidateState {
    pub abilities: BootstrapStatePayload,
    pub cache: BootstrapStatePayload,
    pub health: BootstrapStatePayload,
}

pub fn encode_candidate_state(
    center_x: i32,
    center_z: i32,
    limits: BootstrapStateLimits,
) -> Result<CandidateState, BootstrapStateError> {
    let abilities = encode_state(
        &BootstrapState::Abilities {
            flags: 0,
            fly_speed: 0.05,
            walk_speed: 0.1,
        },
        limits,
    )?;
    let cache = encode_state(
        &BootstrapState::CacheCenter {
            x: center_x,
            z: center_z,
        },
        limits,
    )?;
    let health = encode_state(
        &BootstrapState::Health {
            health: 20.0,
            food: 20,
            saturation: 5.0,
        },
        limits,
    )?;
    Ok(CandidateState {
        abilities,
        cache,
        health,
    })
}
