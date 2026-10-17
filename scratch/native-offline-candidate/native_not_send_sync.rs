//! Compile-fail metadata fixture against the feature-native crate metadata.
use ironleaf_native_offline_candidate::{NativeDuplex, NativeLogin};
fn require_send<T: Send>() {}
fn require_sync<T: Sync>() {}
pub fn unapproved_cross_thread_transfer() {
    require_send::<NativeLogin>();
    require_sync::<NativeDuplex>();
}
