//! Isolated original offline custody candidate; no service or authentication.
#![deny(unsafe_code)]
#[cfg(all(
    feature = "native",
    not(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_pointer_width = "64",
        target_env = "gnu"
    ))
))]
compile_error!("manual native ABI is scoped to qualified Linux x86_64 only");
#[cfg(any(test, feature = "native"))]
mod custody;
#[cfg(feature = "native")]
mod ffi;
#[cfg(any(test, feature = "native"))]
mod public_key_der;
#[cfg(any(test, feature = "native"))]
mod server_hash;
#[cfg(any(test, feature = "native"))]
pub use custody::{Error, KeyMode};
#[cfg(feature = "native")]
pub use custody::{
    NativeDirectionUsage, NativeDuplex, NativeDuplexUsage, NativeLogin, NativeLoginFactory,
    NativeSessionNonce,
};
#[cfg(feature = "native")]
pub use server_hash::{ServerHash, ServerHashError};
