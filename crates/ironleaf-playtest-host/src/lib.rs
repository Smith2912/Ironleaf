//! Original production packaging entrypoint and normal bounded-session components.
//! Gameplay admission remains closed pending runtime/cleanup qualification.
pub mod assembly;
pub mod config;
#[cfg(feature = "native-http")]
mod controlled_resident_loop;
pub mod gameplay_mode;
#[cfg(test)]
mod gameplay_selection_tests;
#[cfg(feature = "guarded-launch")]
mod guarded_startup;
#[cfg(any(feature = "native-http", test))]
mod handshake_pump;
pub mod launch;
#[cfg(feature = "native-http")]
mod runtime;
pub mod session_custody;
pub mod session_lifecycle;
#[cfg(feature = "native-http")]
pub mod session_pipeline;
pub mod survival_bridge;
pub mod survival_session;
pub mod world_session;
pub mod yard_policy;

pub const NATIVE_HTTP_COMPILED: bool = cfg!(feature = "native-http");
pub const GUARDED_LAUNCH_COMPILED: bool = cfg!(feature = "guarded-launch");

pub mod dev_config;
#[cfg(feature = "dev-host")]
pub mod development;
#[cfg(any(feature = "native-http", test))]
mod session_diagnostics;
#[cfg(feature = "native-http")]
mod session_loop;
#[cfg(any(feature = "native-http", test))]
mod session_window;
#[cfg(feature = "native-http")]
mod shared_alpha_worker;
#[cfg(feature = "native-http")]
mod shared_frontend;

pub mod multiplayer_host;
#[cfg(any(feature = "railway-playtest", test))]
pub(crate) mod multiplayer_server;
pub mod railway_config;
#[cfg(feature = "railway-playtest")]
pub mod railway_playtest;
#[cfg(any(feature = "railway-playtest", test))]
mod railway_status;
