//! Synthetic-only canonical encoding and role conversion. All inputs are caller
//! claims. Success never establishes provenance, effective components, resident
//! coherence or configuration delivery, and cannot activate a native factory.
use super::*;

pub const MAX_CANONICAL_BYTES: usize = 2048;

#[derive(Debug, Clone, Copy)]
pub struct SyntheticProfileInput<'a> {
    pub bindings: FiniteBindingInput<'a>,
    /// In ItemRole::ALL order; independent of wire identities.
    pub internal_items: &'a [u32],
    /// In StateRole::ALL order, including exactly one protected bedrock.
    pub internal_states: &'a [u32],
    pub stack_limit: u32,
    pub wooden_durability: u32,
    pub stone_durability: u32,
    /// Opaque synthetic claim, not a qualified component manifest.
    pub component_manifest: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterError {
    Binding(BindingError),
    InternalCount,
    InternalAlias,
    Air,
    Rules,
    MissingComponentClaim,
    Capacity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterStatus {
    SyntheticUnqualified,
}

/// No conversion into native qualification or session authority exists.
#[derive(Debug)]
pub struct SyntheticDeclaration {
    bytes: [u8; MAX_CANONICAL_BYTES],
    length: usize,
    items: [(u32, ItemId); ITEM_COUNT],
    states: [(u32, RawBlockId, GlobalStateId); 7],
    wire: [i32; 4],
}
impl SyntheticDeclaration {
    pub fn status(&self) -> AdapterStatus {
        AdapterStatus::SyntheticUnqualified
    }
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    pub fn items(&self) -> &[(u32, ItemId); ITEM_COUNT] {
        &self.items
    }
    pub fn states(&self) -> &[(u32, RawBlockId, GlobalStateId); 7] {
        &self.states
    }
    /// Crafting menu, clientbound open, clientbound close, serverbound close.
    pub fn wire_words(&self) -> [i32; 4] {
        self.wire
    }
    fn append(&mut self, bytes: &[u8]) -> Result<(), AdapterError> {
        let end = self
            .length
            .checked_add(bytes.len())
            .ok_or(AdapterError::Capacity)?;
        let target = self
            .bytes
            .get_mut(self.length..end)
            .ok_or(AdapterError::Capacity)?;
        target.copy_from_slice(bytes);
        self.length = end;
        Ok(())
    }
    fn unsigned(&mut self, value: u32) -> Result<(), AdapterError> {
        self.append(&value.to_be_bytes())
    }
    fn signed(&mut self, value: i32) -> Result<(), AdapterError> {
        self.append(&value.to_be_bytes())
    }
    fn string(&mut self, value: &str) -> Result<(), AdapterError> {
        self.unsigned(u32::try_from(value.len()).map_err(|_| AdapterError::Capacity)?)?;
        self.append(value.as_bytes())
    }
}

fn internal<const N: usize>(values: &[u32]) -> Result<[u32; N], AdapterError> {
    let array: [u32; N] = values.try_into().map_err(|_| AdapterError::InternalCount)?;
    if array
        .iter()
        .enumerate()
        .any(|(i, v)| array[..i].contains(v))
    {
        return Err(AdapterError::InternalAlias);
    }
    Ok(array)
}

/// Validate before constructing any result. Encodes the closed seven-state v1
/// selection, never a subset of additional supplied states. Hashing and all
/// effective-context/manifest qualification remain outside this synthetic leaf.
pub fn adapt_synthetic(
    expected: BindingContext,
    input: SyntheticProfileInput<'_>,
) -> Result<SyntheticDeclaration, AdapterError> {
    let candidate =
        validate_finite_bindings(expected, input.bindings).map_err(AdapterError::Binding)?;
    let items = internal::<7>(input.internal_items)?;
    let states = internal::<7>(input.internal_states)?;
    if candidate.state(StateRole::Air).global_state().value() != 0 {
        return Err(AdapterError::Air);
    }
    if !(4..=64).contains(&input.stack_limit)
        || [input.wooden_durability, input.stone_durability]
            .iter()
            .any(|&v| v == 0 || v > i32::MAX as u32 + 1)
    {
        return Err(AdapterError::Rules);
    }
    if input.component_manifest == [0; 32] {
        return Err(AdapterError::MissingComponentClaim);
    }
    let wire = [
        candidate.crafting_menu().value(),
        candidate.open_screen().value(),
        candidate.close_clientbound().value(),
        candidate.close_serverbound().value(),
    ];
    let mut output = SyntheticDeclaration {
        bytes: [0; MAX_CANONICAL_BYTES],
        length: 0,
        items: core::array::from_fn(|i| (items[i], candidate.item(ItemRole::ALL[i]).id())),
        states: core::array::from_fn(|i| {
            let state = candidate.state(StateRole::ALL[i]);
            (states[i], state.raw_block(), state.global_state())
        }),
        wire,
    };
    output.append(b"Ironleaf/controlled-profile/v1\0")?;
    output.signed(expected.protocol)?;
    output.signed(expected.world_data_version)?;
    for (i, role) in ItemRole::ALL.into_iter().enumerate() {
        output.string(role.key())?;
        output.unsigned(items[i])?;
        output.signed(candidate.item(role).id().value())?;
    }
    for (i, role) in StateRole::ALL.into_iter().enumerate() {
        output.string(role.key())?;
        // The closed selector has zero properties, or exactly axis=y for oak
        // log. Thus there is no ambiguous sort or duplicate-property case;
        // the existing validator rejects any supplied deviation before here.
        output.unsigned(role.properties().len() as u32)?;
        for property in role.properties() {
            output.string(property.name)?;
            output.string(property.value)?;
        }
        output.unsigned(states[i])?;
        output.signed(candidate.state(role).raw_block().value())?;
        output.signed(candidate.state(role).global_state().value())?;
    }
    for word in wire {
        output.signed(word)?;
    }
    for rule in [
        input.stack_limit,
        input.wooden_durability,
        input.stone_durability,
    ] {
        output.unsigned(rule)?;
    }
    output.append(&input.component_manifest)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    // Entirely invented identities and manifest claim, not Minecraft data.
    struct Fixture {
        context: BindingContext,
        items: [ItemBindingInput<'static>; 7],
        states: [StateBindingInput<'static>; 6],
        protected: [StateBindingInput<'static>; 1],
        menu: [ProposedId; 1],
        packets: [PacketBindingInput; 3],
    }
    fn word(domain: BindingDomain, value: i32) -> ProposedId {
        ProposedId { domain, value }
    }
    fn state(role: StateRole, index: usize) -> StateBindingInput<'static> {
        StateBindingInput {
            role,
            key: role.key(),
            properties: role.properties(),
            raw_block: word(BindingDomain::RawBlock, 200 + index as i32),
            global_state: word(
                BindingDomain::GlobalState,
                if index == 0 { 0 } else { 300 + index as i32 },
            ),
        }
    }
    impl Fixture {
        fn new() -> Self {
            Self {
                context: BindingContext {
                    protocol: 777,
                    world_data_version: 5023,
                    source: Some([1; 32]),
                    resources: Some([2; 32]),
                    outgoing_configuration: Some([3; 32]),
                },
                items: core::array::from_fn(|i| ItemBindingInput {
                    role: ItemRole::ALL[i],
                    key: ItemRole::ALL[i].key(),
                    id: word(BindingDomain::Item, 101 + i as i32),
                }),
                states: core::array::from_fn(|i| state(StateRole::BASE[i], i)),
                protected: [state(StateRole::ProtectedBedrock, 6)],
                menu: [word(BindingDomain::MenuType, 1000)],
                packets: core::array::from_fn(|i| PacketBindingInput {
                    role: PacketRole::ALL[i],
                    id: word(PacketRole::ALL[i].domain(), 1001 + i as i32),
                }),
            }
        }
        fn input(&self) -> SyntheticProfileInput<'_> {
            SyntheticProfileInput {
                bindings: FiniteBindingInput {
                    context: self.context,
                    items: &self.items,
                    states: &self.states,
                    protected: &self.protected,
                    crafting_menu: &self.menu,
                    packets: &self.packets,
                },
                internal_items: &[1, 2, 3, 4, 5, 6, 7],
                internal_states: &[0, 1, 2, 3, 4, 5, 6],
                stack_limit: 64,
                wooden_durability: 59,
                stone_durability: 131,
                component_manifest: MANIFEST,
            }
        }
    }
    const MANIFEST: [u8; 32] = [
        40, 77, 168, 133, 49, 10, 191, 183, 8, 189, 115, 69, 98, 155, 95, 253, 68, 109, 206, 151,
        89, 33, 7, 140, 99, 77, 172, 166, 120, 57, 251, 231,
    ];
    const GOLDEN_HEX: &str = "49726f6e6c6561662f636f6e74726f6c6c65642d70726f66696c652f763100000003090000139f000000116d696e6563726166743a6f616b5f6c6f670000000100000065000000146d696e6563726166743a6f616b5f706c616e6b7300000002000000660000000f6d696e6563726166743a737469636b0000000300000067000000186d696e6563726166743a6372616674696e675f7461626c650000000400000068000000156d696e6563726166743a636f62626c6573746f6e650000000500000069000000186d696e6563726166743a776f6f64656e5f7069636b617865000000060000006a000000176d696e6563726166743a73746f6e655f7069636b617865000000070000006b0000000d6d696e6563726166743a6169720000000000000000000000c800000000000000116d696e6563726166743a6f616b5f6c6f67000000010000000461786973000000017900000001000000c90000012d0000000f6d696e6563726166743a73746f6e650000000000000002000000ca0000012e000000156d696e6563726166743a636f62626c6573746f6e650000000000000003000000cb0000012f000000146d696e6563726166743a6f616b5f706c616e6b730000000000000004000000cc00000130000000186d696e6563726166743a6372616674696e675f7461626c650000000000000005000000cd00000131000000116d696e6563726166743a626564726f636b0000000000000006000000ce00000132000003e8000003e9000003ea000003eb000000400000003b00000083284da885310abfb708bd7345629b5ffd446dce975921078c634daca67839fbe7";
    #[test]
    fn complete_vector_and_role_conversion_remain_unqualified() -> Result<(), AdapterError> {
        let f = Fixture::new();
        let output = adapt_synthetic(f.context, f.input())?;
        let expected: Vec<u8> = GOLDEN_HEX
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                let digit = |v: u8| if v <= b'9' { v - b'0' } else { v - b'a' + 10 };
                digit(pair[0]) * 16 + digit(pair[1])
            })
            .collect();
        assert_eq!(output.canonical_bytes(), expected);
        assert_eq!(output.canonical_bytes().len(), 607);
        assert_eq!(output.status(), AdapterStatus::SyntheticUnqualified);
        assert_eq!(
            output
                .items()
                .map(|(internal, wire)| (internal, wire.value())),
            [
                (1, 101),
                (2, 102),
                (3, 103),
                (4, 104),
                (5, 105),
                (6, 106),
                (7, 107)
            ]
        );
        assert_eq!(
            output
                .states()
                .map(|(internal, raw, global)| (internal, raw.value(), global.value())),
            [
                (0, 200, 0),
                (1, 201, 301),
                (2, 202, 302),
                (3, 203, 303),
                (4, 204, 304),
                (5, 205, 305),
                (6, 206, 306)
            ]
        );
        assert_eq!(output.wire_words(), [1000, 1001, 1002, 1003]);
        Ok(())
    }
    #[test]
    fn input_row_order_does_not_change_role_encoding() -> Result<(), AdapterError> {
        let mut f = Fixture::new();
        let before = adapt_synthetic(f.context, f.input())?;
        f.items.reverse();
        f.states.reverse();
        f.packets.reverse();
        let after = adapt_synthetic(f.context, f.input())?;
        assert_eq!(before.canonical_bytes(), after.canonical_bytes());
        Ok(())
    }
    #[test]
    fn missing_extra_and_alias_internal_roles_refuse() {
        let f = Fixture::new();
        for values in [&[1, 2, 3][..], &[1, 2, 3, 4, 5, 6, 7, 8][..]] {
            let mut input = f.input();
            input.internal_items = values;
            assert_eq!(
                adapt_synthetic(f.context, input).err(),
                Some(AdapterError::InternalCount)
            );
            let mut input = f.input();
            input.internal_states = values;
            assert_eq!(
                adapt_synthetic(f.context, input).err(),
                Some(AdapterError::InternalCount)
            );
        }
        let mut input = f.input();
        input.internal_items = &[1, 2, 3, 4, 5, 6, 6];
        assert_eq!(
            adapt_synthetic(f.context, input).err(),
            Some(AdapterError::InternalAlias)
        );
        let mut input = f.input();
        input.internal_states = &[0, 1, 2, 3, 4, 5, 5];
        assert_eq!(
            adapt_synthetic(f.context, input).err(),
            Some(AdapterError::InternalAlias)
        );
    }
    #[test]
    fn unknown_extra_protected_state_and_properties_refuse() {
        let f = Fixture::new();
        let extra = [f.protected[0], f.protected[0]];
        let mut input = f.input();
        input.bindings.protected = &extra;
        assert!(matches!(
            adapt_synthetic(f.context, input),
            Err(AdapterError::Binding(BindingError::Limit(
                BindingSection::Protected
            )))
        ));
        let mut f = Fixture::new();
        f.states[1].properties = &[];
        assert!(matches!(
            adapt_synthetic(f.context, f.input()),
            Err(AdapterError::Binding(_))
        ));
    }
    #[test]
    fn wrong_domain_context_and_duplicate_role_refuse() {
        let mut f = Fixture::new();
        f.packets[0].id.domain = BindingDomain::ServerboundPacket;
        assert!(matches!(
            adapt_synthetic(f.context, f.input()),
            Err(AdapterError::Binding(BindingError::WrongDomain(_)))
        ));
        let f = Fixture::new();
        let mut expected = f.context;
        expected.resources = Some([9; 32]);
        assert!(matches!(
            adapt_synthetic(expected, f.input()),
            Err(AdapterError::Binding(BindingError::ContextMismatch(_)))
        ));
        let mut f = Fixture::new();
        f.items[1] = f.items[0];
        assert!(matches!(
            adapt_synthetic(f.context, f.input()),
            Err(AdapterError::Binding(BindingError::DuplicateRole(_)))
        ));
    }
    #[test]
    fn invalid_rules_empty_component_claim_and_nonzero_air_refuse() {
        let f = Fixture::new();
        for limit in [0, 3, 65, u32::MAX] {
            let mut input = f.input();
            input.stack_limit = limit;
            assert_eq!(
                adapt_synthetic(f.context, input).err(),
                Some(AdapterError::Rules)
            );
        }
        for wear in [0, u32::MAX] {
            let mut input = f.input();
            input.wooden_durability = wear;
            assert_eq!(
                adapt_synthetic(f.context, input).err(),
                Some(AdapterError::Rules)
            );
        }
        let mut input = f.input();
        input.component_manifest = [0; 32];
        assert_eq!(
            adapt_synthetic(f.context, input).err(),
            Some(AdapterError::MissingComponentClaim)
        );
        let mut f = Fixture::new();
        f.states[0].global_state.value = 999;
        assert_eq!(
            adapt_synthetic(f.context, f.input()).err(),
            Some(AdapterError::Air)
        );
    }
    #[test]
    fn semantics_change_bytes_but_never_qualification() -> Result<(), AdapterError> {
        let f = Fixture::new();
        let original = adapt_synthetic(f.context, f.input())?;
        let mut input = f.input();
        input.component_manifest[0] ^= 1;
        let changed = adapt_synthetic(f.context, input)?;
        assert_ne!(original.canonical_bytes(), changed.canonical_bytes());
        let mut input = f.input();
        input.stone_durability += 1;
        let changed = adapt_synthetic(f.context, input)?;
        assert_ne!(original.canonical_bytes(), changed.canonical_bytes());
        assert_eq!(changed.status(), AdapterStatus::SyntheticUnqualified);
        Ok(())
    }
}
