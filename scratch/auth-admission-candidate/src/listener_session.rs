//! Original listener-local session metadata custody, never identity or admission.
//! Acquire does not generate randomness. Demand must precede KEY's backend drop.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
const CAPACITY: usize = 4;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListenerError {
    Capacity,
    Exhausted,
    Stale,
    Busy,
    Poisoned,
    Source,
    NotReady,
}
pub(crate) trait NonceMetadata {
    fn metadata(&self) -> [u8; 16];
}
#[cfg(feature = "native-http")]
impl NonceMetadata for ironleaf_native_offline_candidate::NativeSessionNonce {
    fn metadata(&self) -> [u8; 16] {
        *self.as_bytes()
    }
}
// Only private code can supply a source. The actual public listener facade must
// derive its closure from the live NativeLogin, never accept caller randomness.
trait NonceSource<N> {
    fn generate(self) -> Result<N, ListenerError>;
}
struct Source<F>(F);
impl<N, F: FnOnce() -> Result<N, ListenerError>> NonceSource<N> for Source<F> {
    fn generate(self) -> Result<N, ListenerError> {
        (self.0)()
    }
}
struct State<N> {
    slots: [Option<u64>; CAPACITY],
    active: usize,
    highwater: u64,
    cached: Option<N>,
}
struct Shared<N> {
    state: RefCell<State<N>>,
    poisoned: Cell<bool>,
}
pub(crate) struct ListenerSession<N: NonceMetadata> {
    shared: Rc<Shared<N>>,
}
pub(crate) struct SessionLease<N: NonceMetadata> {
    shared: Rc<Shared<N>>,
    index: usize,
    generation: u64,
    retired: bool,
    retirement_failed: bool,
}
pub(crate) struct SessionIdentity<N> {
    shared: Rc<Shared<N>>,
    index: usize,
    generation: u64,
}
impl<N> Clone for SessionIdentity<N> {
    fn clone(&self) -> Self {
        Self {
            shared: self.shared.clone(),
            index: self.index,
            generation: self.generation,
        }
    }
}
impl<N> SessionIdentity<N> {
    pub(crate) fn matches(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.shared, &other.shared)
            && self.index == other.index
            && self.generation == other.generation
    }
    pub(crate) fn quarantine(&self) {
        self.shared.poisoned.set(true);
    }
}
pub(crate) struct SessionRetirement<N> {
    identity: SessionIdentity<N>,
}
impl<N> SessionRetirement<N> {
    pub(crate) fn matches(&self, identity: &SessionIdentity<N>) -> bool {
        self.identity.matches(identity)
    }
}
impl<N: NonceMetadata> ListenerSession<N> {
    pub(crate) fn new() -> Self {
        Self {
            shared: Rc::new(Shared {
                state: RefCell::new(State {
                    slots: [None; CAPACITY],
                    active: 0,
                    highwater: 0,
                    cached: None,
                }),
                poisoned: Cell::new(false),
            }),
        }
    }
    pub(crate) fn acquire(&self) -> Result<SessionLease<N>, ListenerError> {
        if self.shared.poisoned.get() {
            return Err(ListenerError::Poisoned);
        }
        let mut state = self
            .shared
            .state
            .try_borrow_mut()
            .map_err(|_| ListenerError::Busy)?;
        if state.active >= CAPACITY {
            return Err(ListenerError::Capacity);
        }
        let generation = state
            .highwater
            .checked_add(1)
            .ok_or(ListenerError::Exhausted)?;
        let index = state
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or(ListenerError::Stale)?;
        state.slots[index] = Some(generation);
        state.active += 1;
        state.highwater = generation;
        Ok(SessionLease {
            shared: self.shared.clone(),
            index,
            generation,
            retired: false,
            retirement_failed: false,
        })
    }
}
impl<N: NonceMetadata> SessionLease<N> {
    pub(crate) fn quarantine_retirement(&mut self) {
        self.retirement_failed = true;
        self.shared.poisoned.set(true);
    }
    fn current(&self, state: &State<N>) -> Result<(), ListenerError> {
        if self.retired
            || self.retirement_failed
            || self.index >= CAPACITY
            || state.slots[self.index] != Some(self.generation)
            || state.active == 0
        {
            return Err(ListenerError::Stale);
        }
        Ok(())
    }
    pub(crate) fn identity(&self) -> Result<SessionIdentity<N>, ListenerError> {
        self.check()?;
        Ok(SessionIdentity {
            shared: self.shared.clone(),
            index: self.index,
            generation: self.generation,
        })
    }
    /// Explicit one-shot exact-slot retirement. A busy/poisoned/obsolete lease
    /// returns no receipt and cannot later free capacity through Drop.
    pub(crate) fn retire_checked(&mut self) -> Result<SessionRetirement<N>, ListenerError> {
        if self.shared.poisoned.get() {
            self.retirement_failed = true;
            return Err(ListenerError::Poisoned);
        }
        let mut state = match self.shared.state.try_borrow_mut() {
            Ok(state) => state,
            Err(_) => {
                self.retirement_failed = true;
                self.shared.poisoned.set(true);
                return Err(ListenerError::Busy);
            }
        };
        if let Err(error) = self.current(&state) {
            self.retirement_failed = true;
            return Err(error);
        }
        let identity = SessionIdentity {
            shared: self.shared.clone(),
            index: self.index,
            generation: self.generation,
        };
        state.slots[self.index] = None;
        state.active -= 1;
        if state.active == 0 {
            state.cached = None;
        }
        self.retired = true;
        Ok(SessionRetirement { identity })
    }
    pub(crate) fn check(&self) -> Result<(), ListenerError> {
        if self.shared.poisoned.get() {
            return Err(ListenerError::Poisoned);
        }
        let state = self
            .shared
            .state
            .try_borrow()
            .map_err(|_| ListenerError::Busy)?;
        self.current(&state)
    }
    pub(crate) fn cached_nonce(&self) -> Result<[u8; 16], ListenerError> {
        if self.shared.poisoned.get() {
            return Err(ListenerError::Poisoned);
        }
        let state = self
            .shared
            .state
            .try_borrow()
            .map_err(|_| ListenerError::Busy)?;
        self.current(&state)?;
        state
            .cached
            .as_ref()
            .map(NonceMetadata::metadata)
            .ok_or(ListenerError::NotReady)
    }
    pub(crate) fn nonce(
        &self,
        generate: impl FnOnce() -> Result<N, ListenerError>,
    ) -> Result<[u8; 16], ListenerError> {
        self.nonce_from(Source(generate))
    }
    fn nonce_from(&self, source: impl NonceSource<N>) -> Result<[u8; 16], ListenerError> {
        if self.shared.poisoned.get() {
            return Err(ListenerError::Poisoned);
        }
        let mut state = self
            .shared
            .state
            .try_borrow_mut()
            .map_err(|_| ListenerError::Busy)?;
        self.current(&state)?;
        if let Some(nonce) = &state.cached {
            return Ok(nonce.metadata());
        }
        let nonce = source.generate()?;
        // A private reentrant callback could lose lease-drop custody while the
        // borrow is held. Do not publish metadata after that uncertainty latch.
        if self.shared.poisoned.get() {
            return Err(ListenerError::Poisoned);
        }
        self.current(&state)?;
        let metadata = nonce.metadata();
        state.cached = Some(nonce);
        Ok(metadata)
    }
}
impl<N: NonceMetadata> Drop for SessionLease<N> {
    fn drop(&mut self) {
        if self.retired || self.retirement_failed {
            return;
        }
        let Ok(mut state) = self.shared.state.try_borrow_mut() else {
            // Never panic/recover through an uncertain drop. Permanently retain
            // capacity and refuse future work if exclusive cleanup is unavailable.
            self.shared.poisoned.set(true);
            return;
        };
        if self.index >= CAPACITY || state.slots[self.index] != Some(self.generation) {
            return;
        }
        if state.active == 0 {
            self.shared.poisoned.set(true);
            return;
        }
        state.slots[self.index] = None;
        state.active -= 1;
        if state.active == 0 {
            state.cached = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct MockNonce([u8; 16]);
    impl NonceMetadata for MockNonce {
        fn metadata(&self) -> [u8; 16] {
            self.0
        }
    }
    fn owner() -> ListenerSession<MockNonce> {
        ListenerSession::new()
    }
    fn snapshot(
        owner: &ListenerSession<MockNonce>,
    ) -> (usize, u64, [Option<u64>; 4], Option<[u8; 16]>) {
        let state = owner.shared.state.borrow();
        (
            state.active,
            state.highwater,
            state.slots,
            state.cached.as_ref().map(NonceMetadata::metadata),
        )
    }
    #[test]
    fn acquire_is_lazy_and_first_demand_reuses_one_nonce_for_all_live_leases()
    -> Result<(), ListenerError> {
        let owner = owner();
        let a = owner.acquire()?;
        let b = owner.acquire()?;
        let calls = Cell::new(0);
        assert_eq!(a.cached_nonce(), Err(ListenerError::NotReady));
        assert_eq!(calls.get(), 0);
        assert!(snapshot(&owner).3.is_none());
        assert_eq!(
            a.nonce(|| {
                calls.set(calls.get() + 1);
                Ok(MockNonce([7; 16]))
            })?,
            [7; 16]
        );
        assert_eq!(
            b.nonce(|| {
                calls.set(calls.get() + 1);
                Ok(MockNonce([9; 16]))
            })?,
            [7; 16]
        );
        assert_eq!(a.cached_nonce()?, [7; 16]);
        assert_eq!(calls.get(), 1);
        a.check()?;
        b.check()?;
        Ok(())
    }
    #[test]
    fn last_drop_resets_cache_and_next_listener_lifetime_demands_new_rng()
    -> Result<(), ListenerError> {
        let owner = owner();
        let a = owner.acquire()?;
        let b = owner.acquire()?;
        assert_eq!(b.nonce(|| Ok(MockNonce([1; 16])))?, [1; 16]);
        drop(b);
        let c = owner.acquire()?;
        assert_eq!(c.cached_nonce()?, [1; 16]);
        drop(a);
        assert_eq!(c.cached_nonce()?, [1; 16]);
        drop(c);
        assert_eq!(snapshot(&owner).0, 0);
        assert!(snapshot(&owner).3.is_none());
        let next = owner.acquire()?;
        assert_eq!(next.cached_nonce(), Err(ListenerError::NotReady));
        assert_eq!(next.nonce(|| Ok(MockNonce([2; 16])))?, [2; 16]);
        assert_eq!(snapshot(&owner).1, 4);
        Ok(())
    }
    #[test]
    fn four_slots_refuse_fifth_without_source_or_counter_mutation() -> Result<(), ListenerError> {
        let owner = owner();
        let mut leases = Vec::new();
        for _ in 0..4 {
            leases.push(owner.acquire()?);
        }
        let before = snapshot(&owner);
        assert_eq!(owner.acquire().err(), Some(ListenerError::Capacity));
        assert_eq!(snapshot(&owner), before);
        let retired = leases.remove(1);
        let index = retired.index;
        let generation = retired.generation;
        drop(retired);
        let replacement = owner.acquire()?;
        assert_eq!(replacement.index, index);
        assert!(replacement.generation > generation);
        assert_eq!(snapshot(&owner).0, 4);
        Ok(())
    }
    #[test]
    fn source_failure_publishes_no_nonce_and_does_not_change_physical_leases()
    -> Result<(), ListenerError> {
        let owner = owner();
        let lease = owner.acquire()?;
        let before = snapshot(&owner);
        let calls = Cell::new(0);
        assert_eq!(
            lease.nonce(|| {
                calls.set(calls.get() + 1);
                Err(ListenerError::Source)
            }),
            Err(ListenerError::Source)
        );
        assert_eq!(calls.get(), 1);
        assert_eq!(snapshot(&owner), before);
        assert_eq!(lease.cached_nonce(), Err(ListenerError::NotReady));
        // Core stores no failed/partial source output. Actual socket constructor
        // closes on RNG refusal; this private retry is metadata-state inspection.
        assert_eq!(lease.nonce(|| Ok(MockNonce([3; 16])))?, [3; 16]);
        Ok(())
    }
    #[test]
    fn stale_generation_cannot_read_generate_or_release_reused_slot() -> Result<(), ListenerError> {
        let owner = owner();
        let old = owner.acquire()?;
        let index = old.index;
        let generation = old.generation;
        drop(old);
        let current = owner.acquire()?;
        current.nonce(|| Ok(MockNonce([4; 16])))?;
        // Inject an obsolete private custodian, never a public lease factory.
        let stale = SessionLease {
            shared: owner.shared.clone(),
            index,
            generation,
            retired: false,
            retirement_failed: false,
        };
        let before = snapshot(&owner);
        let calls = Cell::new(0);
        assert_eq!(stale.check(), Err(ListenerError::Stale));
        assert_eq!(stale.cached_nonce(), Err(ListenerError::Stale));
        assert_eq!(
            stale.nonce(|| {
                calls.set(calls.get() + 1);
                Ok(MockNonce([5; 16]))
            }),
            Err(ListenerError::Stale)
        );
        assert_eq!(calls.get(), 0);
        drop(stale);
        assert_eq!(snapshot(&owner), before);
        assert_eq!(current.cached_nonce()?, [4; 16]);
        Ok(())
    }
    #[test]
    fn last_generation_remains_readable_but_never_wraps() -> Result<(), ListenerError> {
        let owner = owner();
        owner.shared.state.borrow_mut().highwater = u64::MAX - 1;
        let final_lease = owner.acquire()?;
        assert_eq!(final_lease.generation, u64::MAX);
        assert_eq!(final_lease.nonce(|| Ok(MockNonce([6; 16])))?, [6; 16]);
        let before = snapshot(&owner);
        assert_eq!(owner.acquire().err(), Some(ListenerError::Exhausted));
        assert_eq!(snapshot(&owner), before);
        assert_eq!(final_lease.cached_nonce()?, [6; 16]);
        drop(final_lease);
        let before = snapshot(&owner);
        assert_eq!(owner.acquire().err(), Some(ListenerError::Exhausted));
        assert_eq!(snapshot(&owner), before);
        Ok(())
    }
    #[test]
    fn uncertain_drop_quarantines_domain_instead_of_releasing_capacity() -> Result<(), ListenerError>
    {
        let owner = owner();
        let a = owner.acquire()?;
        let b = owner.acquire()?;
        a.nonce(|| Ok(MockNonce([8; 16])))?;
        {
            let state = owner.shared.state.borrow_mut();
            drop(a);
            assert_eq!(state.active, 2);
        }
        assert!(owner.shared.poisoned.get());
        assert_eq!(b.check(), Err(ListenerError::Poisoned));
        assert_eq!(b.cached_nonce(), Err(ListenerError::Poisoned));
        assert_eq!(owner.acquire().err(), Some(ListenerError::Poisoned));
        assert_eq!(snapshot(&owner).0, 2);
        Ok(())
    }
    #[test]
    fn reentrant_source_drop_cannot_publish_after_custody_is_poisoned() -> Result<(), ListenerError>
    {
        let owner = owner();
        let a = owner.acquire()?;
        let b = owner.acquire()?;
        let calls = Cell::new(0);
        assert_eq!(
            a.nonce(|| {
                calls.set(calls.get() + 1);
                drop(b);
                Ok(MockNonce([9; 16]))
            }),
            Err(ListenerError::Poisoned)
        );
        assert_eq!(calls.get(), 1);
        assert!(snapshot(&owner).3.is_none());
        assert_eq!(snapshot(&owner).0, 2);
        assert_eq!(a.cached_nonce(), Err(ListenerError::Poisoned));
        Ok(())
    }

    #[test]
    fn explicit_retirement_is_exact_one_shot_and_drop_cannot_retire_reused_slot()
    -> Result<(), ListenerError> {
        let owner = owner();
        let mut lease = owner.acquire()?;
        let identity = lease.identity()?;
        lease.nonce(|| Ok(MockNonce([3; 16])))?;
        let retired = lease.retire_checked()?;
        assert!(retired.matches(&identity));
        assert_eq!(snapshot(&owner).0, 0);
        assert!(snapshot(&owner).3.is_none());
        assert_eq!(lease.check(), Err(ListenerError::Stale));
        assert_eq!(lease.retire_checked().err(), Some(ListenerError::Stale));
        let replacement = owner.acquire()?;
        let replacement_identity = replacement.identity()?;
        assert!(!retired.matches(&replacement_identity));
        assert!(!identity.matches(&replacement_identity));
        let before = snapshot(&owner);
        drop(lease);
        assert_eq!(snapshot(&owner), before);
        replacement.check()?;
        Ok(())
    }

    #[test]
    fn checked_retirement_borrow_failure_keeps_capacity_and_poison_is_sticky()
    -> Result<(), ListenerError> {
        let owner = owner();
        let mut first = owner.acquire()?;
        let second = owner.acquire()?;
        let before = snapshot(&owner);
        {
            let state = owner.shared.state.borrow_mut();
            assert_eq!(first.retire_checked().err(), Some(ListenerError::Busy));
            assert_eq!(state.active, before.0);
            assert_eq!(state.slots, before.2);
        }
        assert!(owner.shared.poisoned.get());
        assert_eq!(first.retire_checked().err(), Some(ListenerError::Poisoned));
        drop(first);
        assert_eq!(snapshot(&owner), before);
        assert_eq!(second.check(), Err(ListenerError::Poisoned));
        assert_eq!(owner.acquire().err(), Some(ListenerError::Poisoned));
        Ok(())
    }

    #[test]
    fn checked_stale_retirement_never_changes_current_slot_or_nonce() -> Result<(), ListenerError> {
        let owner = owner();
        let old = owner.acquire()?;
        let index = old.index;
        let generation = old.generation;
        drop(old);
        let current = owner.acquire()?;
        current.nonce(|| Ok(MockNonce([4; 16])))?;
        let mut stale = SessionLease {
            shared: owner.shared.clone(),
            index,
            generation,
            retired: false,
            retirement_failed: false,
        };
        let before = snapshot(&owner);
        assert_eq!(stale.retire_checked().err(), Some(ListenerError::Stale));
        drop(stale);
        assert_eq!(snapshot(&owner), before);
        current.check()?;
        assert_eq!(current.cached_nonce()?, [4; 16]);
        Ok(())
    }

    #[test]
    fn retirement_identity_distinguishes_listener_domains_with_same_counters()
    -> Result<(), ListenerError> {
        let first = owner();
        let second = owner();
        let mut a = first.acquire()?;
        let b = second.acquire()?;
        let first_identity = a.identity()?;
        let second_identity = b.identity()?;
        assert_eq!(a.generation, b.generation);
        assert_eq!(a.index, b.index);
        assert!(!first_identity.matches(&second_identity));
        let receipt = a.retire_checked()?;
        assert!(receipt.matches(&first_identity));
        assert!(!receipt.matches(&second_identity));
        b.check()?;
        Ok(())
    }

    #[test]
    fn explicit_close_failure_quarantine_survives_outer_lease_drop() -> Result<(), ListenerError> {
        let owner = owner();
        let mut lease = owner.acquire()?;
        lease.nonce(|| Ok(MockNonce([7; 16])))?;
        let identity = lease.identity()?;
        let before = snapshot(&owner);
        // Actual close invokes these same two quarantine operations on every
        // failure, including refusals before the shutdown syscall is attempted.
        identity.quarantine();
        lease.quarantine_retirement();
        drop(lease);
        drop(identity);
        assert_eq!(snapshot(&owner), before);
        assert_eq!(owner.acquire().err(), Some(ListenerError::Poisoned));
        Ok(())
    }
}
