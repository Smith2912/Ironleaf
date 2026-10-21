//! Inactive connection-owned publication METADATA, not custody or send authority.
//! Construct once per trusted connection, never per packet/retry. The existing
//! gameplay click-history owner still decides client replay/prediction admission.
//! These stamps compare publication expectations only; no click log is stored.
use crate::survival_projection::ControlledMenuKind;
use std::sync::atomic::{AtomicU64, Ordering};

// Fences independent connection instances/reconnects, not gameplay/account IDs.
static NEXT_BINDING: AtomicU64 = AtomicU64::new(1);
fn allocate_binding(counter: &AtomicU64) -> Result<u64, MenuBindingError> {
    let mut current = counter.load(Ordering::Relaxed);
    loop {
        let next = current
            .checked_add(1)
            .ok_or(MenuBindingError::IdentityOverflow)?;
        match counter.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Ok(current),
            Err(actual) => current = actual,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuBindingError {
    InvalidLimits,
    IdentityOverflow,
    Closed,
    WrongConnection,
    StaleIdentity,
    StalePublication,
    MenuKind,
    ContainerOverflow,
    LifecycleOverflow,
    StateOverflow,
}
/// Original fail-before-wrap bounds. Native incrementStateId wraps at32767;
/// this inactive policy refuses exhaustion instead. Native reuse is unintegrated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuBindingLimits {
    pub maximum_table_id: i32,
    pub maximum_state_id: i32,
    pub maximum_lifecycle: u64,
}
impl Default for MenuBindingLimits {
    fn default() -> Self {
        Self {
            maximum_table_id: i32::MAX,
            maximum_state_id: 32767,
            maximum_lifecycle: u64::MAX,
        }
    }
}
/// Private identity fields cannot be constructed from client container numbers.
/// Copying observation metadata grants no recipe, replay, authentication or send
/// permission; closed/previous/foreign identities fail against the owning binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlledContainerIdentity {
    binding: u64,
    lifecycle: u64,
    container_id: i32,
    kind: ControlledMenuKind,
}
impl ControlledContainerIdentity {
    pub fn container_id(self) -> i32 {
        self.container_id
    }
    pub fn kind(self) -> ControlledMenuKind {
        self.kind
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlledMenuPublication {
    identity: ControlledContainerIdentity,
    state_id: i32,
}
impl ControlledMenuPublication {
    pub fn identity(self) -> ControlledContainerIdentity {
        self.identity
    }
    pub fn container_id(self) -> i32 {
        self.identity.container_id
    }
    pub fn kind(self) -> ControlledMenuKind {
        self.identity.kind
    }
    pub fn state_id(self) -> i32 {
        self.state_id
    }
}
#[derive(Debug, Clone, Copy)]
struct BindingState {
    active: Option<ControlledMenuPublication>,
    last_table_id: i32,
    last_lifecycle: u64,
}
/// No Clone/restore/reset API: one metadata owner for one connection lifetime.
/// Contains no inventory, recipe, action sequence, click history or clock.
#[derive(Debug)]
pub struct ControlledMenuBinding {
    binding: u64,
    limits: MenuBindingLimits,
    state: BindingState,
}
#[must_use = "stage all required output/history before commit, or discard unchanged"]
pub struct PreparedMenuPublication<'a> {
    owner: &'a mut ControlledMenuBinding,
    candidate: BindingState,
    publication: ControlledMenuPublication,
}
impl PreparedMenuPublication<'_> {
    /// Candidate codec metadata only. It does not validate as published until
    /// commit; future callers must still bind actual semantic menu context.
    pub fn publication(&self) -> ControlledMenuPublication {
        self.publication
    }
    /// Consuming commit updates only this metadata owner. No send, model commit,
    /// replay-history publication or complete output reservation is implied.
    pub fn commit(self) -> ControlledMenuPublication {
        self.owner.state = self.candidate;
        self.publication
    }
}
impl ControlledMenuBinding {
    pub fn new(limits: MenuBindingLimits) -> Result<Self, MenuBindingError> {
        if limits.maximum_table_id < 0 || !(0..=32767).contains(&limits.maximum_state_id) {
            return Err(MenuBindingError::InvalidLimits);
        }
        let binding = allocate_binding(&NEXT_BINDING)?;
        let publication = ControlledMenuPublication {
            identity: ControlledContainerIdentity {
                binding,
                lifecycle: 0,
                container_id: 0,
                kind: ControlledMenuKind::Player,
            },
            state_id: 0,
        };
        Ok(Self {
            binding,
            limits,
            state: BindingState {
                active: Some(publication),
                last_table_id: 0,
                last_lifecycle: 0,
            },
        })
    }
    pub fn current(&self) -> Result<ControlledMenuPublication, MenuBindingError> {
        self.state.active.ok_or(MenuBindingError::Closed)
    }
    /// Exact compare-and-publish expectation, NOT client click-state/replay
    /// policy. Existing replay admission must supply a fresh publication stamp.
    pub fn check_publication(
        &self,
        expected: ControlledMenuPublication,
    ) -> Result<(), MenuBindingError> {
        if expected.identity.binding != self.binding {
            return Err(MenuBindingError::WrongConnection);
        }
        let current = self.current()?;
        if expected.identity != current.identity {
            return Err(MenuBindingError::StaleIdentity);
        }
        if expected.state_id != current.state_id {
            return Err(MenuBindingError::StalePublication);
        }
        Ok(())
    }
    fn next_state(&self, current: i32) -> Result<i32, MenuBindingError> {
        current
            .checked_add(1)
            .filter(|next| *next <= self.limits.maximum_state_id)
            .ok_or(MenuBindingError::StateOverflow)
    }
    fn next_lifecycle(&self) -> Result<u64, MenuBindingError> {
        self.state
            .last_lifecycle
            .checked_add(1)
            .filter(|next| *next <= self.limits.maximum_lifecycle)
            .ok_or(MenuBindingError::LifecycleOverflow)
    }
    pub fn prepare_publication(
        &mut self,
        expected: ControlledMenuPublication,
    ) -> Result<PreparedMenuPublication<'_>, MenuBindingError> {
        self.check_publication(expected)?;
        let publication = ControlledMenuPublication {
            state_id: self.next_state(expected.state_id)?,
            ..expected
        };
        let candidate = BindingState {
            active: Some(publication),
            ..self.state
        };
        Ok(PreparedMenuPublication {
            owner: self,
            candidate,
            publication,
        })
    }
    pub fn prepare_open_table(
        &mut self,
        expected: ControlledMenuPublication,
    ) -> Result<PreparedMenuPublication<'_>, MenuBindingError> {
        self.prepare_open_kind(expected, ControlledMenuKind::Table)
    }
    /// A retained table uses its own identity and an empty result slot. This
    /// publication grants no insertion or recipe permission to the model.
    pub fn prepare_open_recovery(
        &mut self,
        expected: ControlledMenuPublication,
    ) -> Result<PreparedMenuPublication<'_>, MenuBindingError> {
        self.prepare_open_kind(expected, ControlledMenuKind::Recovery)
    }
    fn prepare_open_kind(
        &mut self,
        expected: ControlledMenuPublication,
        kind: ControlledMenuKind,
    ) -> Result<PreparedMenuPublication<'_>, MenuBindingError> {
        self.check_publication(expected)?;
        if expected.kind() != ControlledMenuKind::Player {
            return Err(MenuBindingError::MenuKind);
        }
        let lifecycle = self.next_lifecycle()?;
        let container_id = self
            .state
            .last_table_id
            .checked_add(1)
            .filter(|next| *next <= self.limits.maximum_table_id)
            .ok_or(MenuBindingError::ContainerOverflow)?;
        let publication = ControlledMenuPublication {
            identity: ControlledContainerIdentity {
                binding: self.binding,
                lifecycle,
                container_id,
                kind,
            },
            state_id: self.next_state(expected.state_id)?,
        };
        let candidate = BindingState {
            active: Some(publication),
            last_table_id: container_id,
            last_lifecycle: lifecycle,
        };
        Ok(PreparedMenuPublication {
            owner: self,
            candidate,
            publication,
        })
    }
    pub fn prepare_close_table(
        &mut self,
        expected: ControlledMenuPublication,
    ) -> Result<PreparedMenuPublication<'_>, MenuBindingError> {
        self.prepare_close_kind(expected, ControlledMenuKind::Table)
    }
    /// The connection must separately prove retained inputs have drained before
    /// committing this close; metadata alone cannot discard item custody.
    pub fn prepare_close_recovery(
        &mut self,
        expected: ControlledMenuPublication,
    ) -> Result<PreparedMenuPublication<'_>, MenuBindingError> {
        self.prepare_close_kind(expected, ControlledMenuKind::Recovery)
    }
    fn prepare_close_kind(
        &mut self,
        expected: ControlledMenuPublication,
        kind: ControlledMenuKind,
    ) -> Result<PreparedMenuPublication<'_>, MenuBindingError> {
        self.check_publication(expected)?;
        if expected.kind() != kind {
            return Err(MenuBindingError::MenuKind);
        }
        let lifecycle = self.next_lifecycle()?;
        let publication = ControlledMenuPublication {
            identity: ControlledContainerIdentity {
                binding: self.binding,
                lifecycle,
                container_id: 0,
                kind: ControlledMenuKind::Player,
            },
            state_id: self.next_state(expected.state_id)?,
        };
        let candidate = BindingState {
            active: Some(publication),
            last_lifecycle: lifecycle,
            ..self.state
        };
        Ok(PreparedMenuPublication {
            owner: self,
            candidate,
            publication,
        })
    }
    /// Terminal teardown always remains possible, including after exhaustion.
    /// Closing this metadata does not discard/close actual model custody.
    pub fn close_connection(&mut self) {
        self.state.active = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_allocator_and_lifecycle_arithmetic_refuse_without_wrap()
    -> Result<(), MenuBindingError> {
        let counter = AtomicU64::new(u64::MAX - 1);
        assert_eq!(allocate_binding(&counter)?, u64::MAX - 1);
        assert_eq!(
            allocate_binding(&counter),
            Err(MenuBindingError::IdentityOverflow)
        );
        assert_eq!(counter.load(Ordering::Relaxed), u64::MAX);
        let mut binding = ControlledMenuBinding::new(MenuBindingLimits::default())?;
        binding.state.last_lifecycle = u64::MAX;
        let before = binding.current()?;
        assert!(matches!(
            binding.prepare_open_table(before),
            Err(MenuBindingError::LifecycleOverflow)
        ));
        assert_eq!(binding.current()?, before);
        binding.state.last_lifecycle = 0;
        binding.state.last_table_id = i32::MAX;
        assert!(matches!(
            binding.prepare_open_table(before),
            Err(MenuBindingError::ContainerOverflow)
        ));
        assert_eq!(binding.current()?, before);
        Ok(())
    }
}
