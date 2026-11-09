//! Original socket-free KEY-frame cipher cutover candidate. Admission is closed.
#![forbid(unsafe_code)]
#[cfg(any(test, feature = "native"))]
mod owned;
#[cfg(feature = "native")]
pub use owned::{CipherBufferReservation, CutoverError, CutoverStep, NativeCutover};

#[cfg(any(test, feature = "native"))]
mod policy;
#[cfg(feature = "native")]
pub use policy::{CompressionPolicy, SessionPlan, StageSegments};

#[cfg(feature = "bounded-session")]
pub use owned::NativeSessionCutover;
