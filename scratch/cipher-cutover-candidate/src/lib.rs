//! Original socket-free KEY-frame cipher cutover candidate. Admission is closed.
#![forbid(unsafe_code)]
#[cfg(any(test, feature = "native"))]
mod owned;
#[cfg(feature = "native")]
pub use owned::{CutoverError, CutoverStep, NativeCutover};
