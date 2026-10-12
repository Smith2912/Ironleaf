//! Original production packaging entrypoint and normal bounded-session components.
//! Gameplay admission remains closed pending runtime/cleanup qualification.
pub mod assembly;
pub mod config;
#[cfg(feature = "guarded-launch")]
mod guarded_startup;
#[cfg(any(feature = "native-http", test))]
mod handshake_pump;
pub mod launch;
#[cfg(feature = "native-http")]
mod runtime;
#[cfg(feature = "native-http")]
pub mod session_pipeline;
pub mod world_session;

pub const NATIVE_HTTP_COMPILED: bool = cfg!(feature = "native-http");
pub const GUARDED_LAUNCH_COMPILED: bool = cfg!(feature = "guarded-launch");
