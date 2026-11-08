//! Model-side identity and receipt for a guarded initial loading transfer.
//! This is not authentication, transport completion, or client delivery.

/// Opaque structural identity derived by the actual guarded model owner.
/// Fields and construction remain inside the integration crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadingTransferIdentity {
    owner: u64,
    association: u64,
    epoch: u64,
    segment: u64,
}
impl LoadingTransferIdentity {
    pub(crate) fn owner(self) -> u64 {
        self.owner
    }
    pub(crate) fn epoch(self) -> u64 {
        self.epoch
    }
    pub(crate) fn segment(self) -> u64 {
        self.segment
    }
    #[cfg(any(test, feature = "shared-snapshot-renderer"))]
    pub(crate) fn new(owner: u64, association: u64, epoch: u64, segment: u64) -> Self {
        Self {
            owner,
            association,
            epoch,
            segment,
        }
    }
}

/// Model publication evidence for the exact guarded batch. Moving or dropping
/// this receipt does not settle the owner's output fence or prove any write.
#[must_use = "dropping a model receipt does not settle output custody"]
pub struct LoadingModelReceipt {
    identity: LoadingTransferIdentity,
    frames: Vec<Vec<u8>>,
}
impl LoadingModelReceipt {
    /// Only the model owner can create this after committing the matching
    /// guarded heads and correction into an already reserved host segment.
    #[cfg(any(test, feature = "shared-snapshot-renderer"))]
    pub(crate) fn committed(identity: LoadingTransferIdentity, frames: Vec<Vec<u8>>) -> Self {
        Self { identity, frames }
    }
    pub fn identity(&self) -> LoadingTransferIdentity {
        self.identity
    }
    pub fn frames(&self) -> &[Vec<u8>] {
        &self.frames
    }
    /// Move the owner-derived frames once into the same-session host segment.
    /// The retained receipt is still required for model fence settlement.
    pub fn take_frames(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.frames)
    }
}

#[cfg(test)]
#[path = "shared_loading_transfer_tests.rs"]
mod tests;
