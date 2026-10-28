//! Bounded consistency checks for caller-supplied finite binding evidence.
//!
//! Every context, locator and association in this module is a caller claim.
//! Success does not authenticate an observer, initialize a registry, establish
//! freshness, prove configuration delivery, or authorize a native factory.
//! Nonzero source and present resident generations, and the locator byte cap,
//! are provisional structural limits, not observed rules or proof of freshness.

use crate::finite_native_bindings::{
    BindingContext, BindingDomain, BindingError, FiniteBindingCandidate, FiniteBindingInput,
    ItemRole, PacketRole, ProposedId, StateRole, validate_finite_bindings,
};

/// Seven item rows, two rows per state, one menu and three packet rows.
pub const EVIDENCE_COUNT: usize = 25;
pub const MAX_LOCATOR_BYTES: usize = 256;

/// Claimed context copied from the producer and compared with the consumer's
/// independently supplied expected context. Equality does not prove provenance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvidenceContext {
    pub binding: BindingContext,
    pub source_generation: u64,
    pub profile: [u8; 32],
    /// A caller claim: `None` denotes no confirmed checkpoint generation.
    /// Neither variant proves freshness, durability, or authentication.
    pub resident_generation: Option<u64>,
}

/// The finite roles already modeled by `FiniteBindingCandidate`.
/// Components are deliberately absent: no component mapping is established by
/// that candidate, so this module cannot claim component coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceRole {
    Item(ItemRole),
    RawBlock(StateRole),
    GlobalState(StateRole),
    CraftingMenu,
    Packet(PacketRole),
}

/// A caller's claimed forward and reverse association and bounded locator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvidenceRow<'a> {
    pub context: EvidenceContext,
    pub role: EvidenceRole,
    pub forward: ProposedId,
    pub reverse: EvidenceRole,
    pub locator: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceError {
    Structural(BindingError),
    MissingGeneration,
    MissingProfile,
    Count,
    ContextMismatch,
    DuplicateRole,
    WrongDomain,
    WrongValue,
    ReverseMismatch,
    InvalidLocator,
}

/// A checked packet remains unqualified regardless of its contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceStatus {
    StructurallyConsistentUnqualified,
}

/// Borrows the original immutable rows so their locators remain available.
/// This is not an activation token and has no conversion to a qualified type.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct EvidenceCandidate<'a> {
    candidate: FiniteBindingCandidate,
    context: EvidenceContext,
    rows: &'a [EvidenceRow<'a>],
}
impl<'a> EvidenceCandidate<'a> {
    pub fn status(&self) -> EvidenceStatus {
        EvidenceStatus::StructurallyConsistentUnqualified
    }
    pub fn bindings(&self) -> &FiniteBindingCandidate {
        &self.candidate
    }
    pub fn context(&self) -> EvidenceContext {
        self.context
    }
    pub fn rows(&self) -> &[EvidenceRow<'a>] {
        self.rows
    }
}

fn expected_word(candidate: &FiniteBindingCandidate, role: EvidenceRole) -> ProposedId {
    match role {
        EvidenceRole::Item(item) => ProposedId {
            domain: BindingDomain::Item,
            value: candidate.item(item).id().value(),
        },
        EvidenceRole::RawBlock(state) => ProposedId {
            domain: BindingDomain::RawBlock,
            value: candidate.state(state).raw_block().value(),
        },
        EvidenceRole::GlobalState(state) => ProposedId {
            domain: BindingDomain::GlobalState,
            value: candidate.state(state).global_state().value(),
        },
        EvidenceRole::CraftingMenu => ProposedId {
            domain: BindingDomain::MenuType,
            value: candidate.crafting_menu().value(),
        },
        EvidenceRole::Packet(packet) => ProposedId {
            domain: packet.domain(),
            value: match packet {
                PacketRole::OpenScreen => candidate.open_screen().value(),
                PacketRole::CloseClientbound => candidate.close_clientbound().value(),
                PacketRole::CloseServerbound => candidate.close_serverbound().value(),
            },
        },
    }
}

/// Check structural finite input plus exactly one claimed association per role.
/// The input and evidence are not mutated; an error yields no partial result.
/// There are exactly 25 possible roles, so cardinality and uniqueness imply the
/// complete set without accepting unspecified roles. Validation is bounded to
/// 25 rows and a maximum 256-byte locator per row, with no allocation.
pub fn validate_binding_evidence<'a>(
    expected: EvidenceContext,
    input: FiniteBindingInput<'_>,
    rows: &'a [EvidenceRow<'a>],
) -> Result<EvidenceCandidate<'a>, EvidenceError> {
    if expected.source_generation == 0 || expected.resident_generation == Some(0) {
        return Err(EvidenceError::MissingGeneration);
    }
    if expected.profile == [0; 32] {
        return Err(EvidenceError::MissingProfile);
    }
    let candidate =
        validate_finite_bindings(expected.binding, input).map_err(EvidenceError::Structural)?;
    if rows.len() != EVIDENCE_COUNT {
        return Err(EvidenceError::Count);
    }
    for (index, row) in rows.iter().enumerate() {
        if row.context != expected {
            return Err(EvidenceError::ContextMismatch);
        }
        if rows[..index].iter().any(|prior| prior.role == row.role) {
            return Err(EvidenceError::DuplicateRole);
        }
        if row.locator.is_empty()
            || row.locator.len() > MAX_LOCATOR_BYTES
            || row.locator.bytes().any(|b| b.is_ascii_control())
        {
            return Err(EvidenceError::InvalidLocator);
        }
        let expected_word = expected_word(&candidate, row.role);
        if row.forward.domain != expected_word.domain {
            return Err(EvidenceError::WrongDomain);
        }
        if row.forward.value != expected_word.value {
            return Err(EvidenceError::WrongValue);
        }
        if row.reverse != row.role {
            return Err(EvidenceError::ReverseMismatch);
        }
    }
    Ok(EvidenceCandidate {
        candidate,
        context: expected,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finite_native_bindings::{
        BindingContext, ItemBindingInput, PacketBindingInput, StateBindingInput,
    };

    // All IDs and fingerprints are invented test inputs, not Minecraft data.
    struct Fixture {
        context: EvidenceContext,
        items: [ItemBindingInput<'static>; 7],
        states: [StateBindingInput<'static>; 6],
        protected: [StateBindingInput<'static>; 1],
        menu: [ProposedId; 1],
        packets: [PacketBindingInput; 3],
    }
    fn word(domain: BindingDomain, value: i32) -> ProposedId {
        ProposedId { domain, value }
    }
    fn state(role: StateRole, value: i32) -> StateBindingInput<'static> {
        StateBindingInput {
            role,
            key: role.key(),
            properties: role.properties(),
            raw_block: word(BindingDomain::RawBlock, value),
            global_state: word(BindingDomain::GlobalState, value + 10),
        }
    }
    impl Fixture {
        fn new() -> Self {
            let binding = BindingContext {
                protocol: 777,
                world_data_version: 5023,
                source: Some([1; 32]),
                resources: Some([2; 32]),
                outgoing_configuration: Some([3; 32]),
            };
            Self {
                context: EvidenceContext {
                    binding,
                    source_generation: 1,
                    profile: [4; 32],
                    resident_generation: Some(2),
                },
                items: std::array::from_fn(|i| ItemBindingInput {
                    role: ItemRole::ALL[i],
                    key: ItemRole::ALL[i].key(),
                    id: word(BindingDomain::Item, i as i32 + 1),
                }),
                states: std::array::from_fn(|i| state(StateRole::BASE[i], i as i32 + 1)),
                protected: [state(StateRole::ProtectedBedrock, 7)],
                menu: [word(BindingDomain::MenuType, 30)],
                packets: std::array::from_fn(|i| PacketBindingInput {
                    role: PacketRole::ALL[i],
                    id: word(PacketRole::ALL[i].domain(), i as i32 + 40),
                }),
            }
        }
        fn input(&self) -> FiniteBindingInput<'_> {
            FiniteBindingInput {
                context: self.context.binding,
                items: &self.items,
                states: &self.states,
                protected: &self.protected,
                crafting_menu: &self.menu,
                packets: &self.packets,
            }
        }
        fn rows(&self) -> Vec<EvidenceRow<'static>> {
            let mut rows = Vec::new();
            let mut add = |role, forward| {
                rows.push(EvidenceRow {
                    context: self.context,
                    role,
                    forward,
                    reverse: role,
                    locator: "synthetic:fixture",
                })
            };
            for item in self.items {
                add(EvidenceRole::Item(item.role), item.id);
            }
            for state in self.states.into_iter().chain(self.protected) {
                add(EvidenceRole::RawBlock(state.role), state.raw_block);
                add(EvidenceRole::GlobalState(state.role), state.global_state);
            }
            add(EvidenceRole::CraftingMenu, self.menu[0]);
            for packet in self.packets {
                add(EvidenceRole::Packet(packet.role), packet.id);
            }
            rows
        }
    }

    #[test]
    fn complete_synthetic_claim_remains_unqualified() -> Result<(), EvidenceError> {
        let fixture = Fixture::new();
        let rows = fixture.rows();
        let output = validate_binding_evidence(fixture.context, fixture.input(), &rows)?;
        assert_eq!(
            output.status(),
            EvidenceStatus::StructurallyConsistentUnqualified
        );
        assert_eq!(output.context(), fixture.context);
        assert_eq!(output.rows(), rows.as_slice());
        assert_eq!(
            output.bindings().status(),
            crate::finite_native_bindings::CandidateStatus::StructurallyValidatedUnobserved
        );
        Ok(())
    }

    #[test]
    fn missing_extra_and_duplicate_claims_refuse() {
        let fixture = Fixture::new();
        let mut rows = fixture.rows();
        assert_eq!(
            validate_binding_evidence(fixture.context, fixture.input(), &rows[..24]).err(),
            Some(EvidenceError::Count)
        );
        rows.push(rows[0]);
        assert_eq!(
            validate_binding_evidence(fixture.context, fixture.input(), &rows).err(),
            Some(EvidenceError::Count)
        );
        let _ = rows.pop();
        rows[1] = rows[0];
        assert_eq!(
            validate_binding_evidence(fixture.context, fixture.input(), &rows).err(),
            Some(EvidenceError::DuplicateRole)
        );
    }

    #[test]
    fn context_mismatch_and_stale_generations_refuse() {
        let fixture = Fixture::new();
        let mut rows = fixture.rows();
        for changed in [
            EvidenceContext {
                source_generation: 2,
                ..fixture.context
            },
            EvidenceContext {
                resident_generation: Some(3),
                ..fixture.context
            },
            EvidenceContext {
                resident_generation: None,
                ..fixture.context
            },
            EvidenceContext {
                profile: [5; 32],
                ..fixture.context
            },
            EvidenceContext {
                binding: BindingContext {
                    outgoing_configuration: Some([8; 32]),
                    ..fixture.context.binding
                },
                ..fixture.context
            },
            EvidenceContext {
                binding: BindingContext {
                    source: Some([8; 32]),
                    ..fixture.context.binding
                },
                ..fixture.context
            },
            EvidenceContext {
                binding: BindingContext {
                    resources: Some([8; 32]),
                    ..fixture.context.binding
                },
                ..fixture.context
            },
        ] {
            rows[0].context = changed;
            assert_eq!(
                validate_binding_evidence(fixture.context, fixture.input(), &rows).err(),
                Some(EvidenceError::ContextMismatch)
            );
        }
        rows[0].context = fixture.context;
        let zero = EvidenceContext {
            resident_generation: Some(0),
            ..fixture.context
        };
        assert_eq!(
            validate_binding_evidence(zero, fixture.input(), &rows).err(),
            Some(EvidenceError::MissingGeneration)
        );
        let zero = EvidenceContext {
            source_generation: 0,
            ..fixture.context
        };
        assert_eq!(
            validate_binding_evidence(zero, fixture.input(), &rows).err(),
            Some(EvidenceError::MissingGeneration)
        );
        let zero = EvidenceContext {
            profile: [0; 32],
            ..fixture.context
        };
        assert_eq!(
            validate_binding_evidence(zero, fixture.input(), &rows).err(),
            Some(EvidenceError::MissingProfile)
        );
    }

    #[test]
    fn uncheckpointed_resident_is_a_structural_claim_only() -> Result<(), EvidenceError> {
        let fixture = Fixture::new();
        let expected = EvidenceContext {
            resident_generation: None,
            ..fixture.context
        };
        let mut rows = fixture.rows();
        for row in &mut rows {
            row.context = expected;
        }
        let output = validate_binding_evidence(expected, fixture.input(), &rows)?;
        assert_eq!(
            output.status(),
            EvidenceStatus::StructurallyConsistentUnqualified
        );
        assert_eq!(output.context().resident_generation, None);
        rows[0].context.resident_generation = Some(2);
        assert_eq!(
            validate_binding_evidence(expected, fixture.input(), &rows).err(),
            Some(EvidenceError::ContextMismatch)
        );
        Ok(())
    }

    #[test]
    fn locator_cap_is_an_inclusive_byte_bound() {
        let boundary = "x".repeat(MAX_LOCATOR_BYTES);
        let too_long = "x".repeat(MAX_LOCATOR_BYTES + 1);
        let fixture = Fixture::new();
        let mut rows: Vec<EvidenceRow<'_>> = fixture.rows();
        rows[0].locator = boundary.as_str();
        assert!(validate_binding_evidence(fixture.context, fixture.input(), &rows).is_ok());
        rows[0].locator = too_long.as_str();
        assert_eq!(
            validate_binding_evidence(fixture.context, fixture.input(), &rows).err(),
            Some(EvidenceError::InvalidLocator)
        );
    }

    #[test]
    fn domain_value_reverse_and_locator_refuse_without_mutation() {
        let fixture = Fixture::new();
        let original = fixture.rows();
        let mut rows = original.clone();
        rows[0].forward.domain = BindingDomain::GlobalState;
        assert_eq!(
            validate_binding_evidence(fixture.context, fixture.input(), &rows).err(),
            Some(EvidenceError::WrongDomain)
        );
        rows = original.clone();
        rows[0].forward.value += 1;
        assert_eq!(
            validate_binding_evidence(fixture.context, fixture.input(), &rows).err(),
            Some(EvidenceError::WrongValue)
        );
        rows = original.clone();
        rows[0].reverse = rows[1].role;
        assert_eq!(
            validate_binding_evidence(fixture.context, fixture.input(), &rows).err(),
            Some(EvidenceError::ReverseMismatch)
        );
        for locator in ["", "bad\nlocator"] {
            rows = original.clone();
            rows[0].locator = locator;
            let before = rows.clone();
            assert_eq!(
                validate_binding_evidence(fixture.context, fixture.input(), &rows).err(),
                Some(EvidenceError::InvalidLocator)
            );
            assert_eq!(rows, before);
        }
    }
}
