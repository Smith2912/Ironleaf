//! Synthetic structural fixtures only. These numeric words/fingerprints are
//! deliberately invented and are not initialized Minecraft IDs or observations.
use ironleaf_java::finite_native_bindings::*;

const AXIS_Y: [StateProperty<'static>; 1] = [StateProperty {
    name: "axis",
    value: "y",
}];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SyntheticFixture {
    context: BindingContext,
    items: [ItemBindingInput<'static>; 7],
    states: [StateBindingInput<'static>; 6],
    protected: [StateBindingInput<'static>; 1],
    menu: [ProposedId; 1],
    packets: [PacketBindingInput; 3],
}
fn proposed(domain: BindingDomain, value: i32) -> ProposedId {
    ProposedId { domain, value }
}
fn item(role: ItemRole, key: &'static str, value: i32) -> ItemBindingInput<'static> {
    ItemBindingInput {
        role,
        key,
        id: proposed(BindingDomain::Item, value),
    }
}
fn state(
    role: StateRole,
    key: &'static str,
    properties: &'static [StateProperty<'static>],
    raw: i32,
    global: i32,
) -> StateBindingInput<'static> {
    StateBindingInput {
        role,
        key,
        properties,
        raw_block: proposed(BindingDomain::RawBlock, raw),
        global_state: proposed(BindingDomain::GlobalState, global),
    }
}
impl SyntheticFixture {
    fn new() -> Self {
        Self {
            context: BindingContext {
                protocol: 777,
                world_data_version: 5023,
                source: Some([11; 32]),
                resources: Some([22; 32]),
                outgoing_configuration: Some([33; 32]),
            },
            items: [
                item(ItemRole::Log, "minecraft:oak_log", 101),
                item(ItemRole::Planks, "minecraft:oak_planks", 102),
                item(ItemRole::Stick, "minecraft:stick", 103),
                item(ItemRole::CraftingTable, "minecraft:crafting_table", 104),
                item(ItemRole::Cobblestone, "minecraft:cobblestone", 105),
                item(ItemRole::WoodenPickaxe, "minecraft:wooden_pickaxe", 106),
                item(ItemRole::StonePickaxe, "minecraft:stone_pickaxe", 107),
            ],
            states: [
                state(StateRole::Air, "minecraft:air", &[], 201, 301),
                state(StateRole::Log, "minecraft:oak_log", &AXIS_Y, 202, 302),
                state(StateRole::Stone, "minecraft:stone", &[], 203, 303),
                state(
                    StateRole::Cobblestone,
                    "minecraft:cobblestone",
                    &[],
                    204,
                    304,
                ),
                state(StateRole::Planks, "minecraft:oak_planks", &[], 205, 305),
                state(
                    StateRole::CraftingTable,
                    "minecraft:crafting_table",
                    &[],
                    206,
                    306,
                ),
            ],
            protected: [state(
                StateRole::ProtectedBedrock,
                "minecraft:bedrock",
                &[],
                207,
                307,
            )],
            menu: [proposed(BindingDomain::MenuType, 401)],
            packets: [
                PacketBindingInput {
                    role: PacketRole::OpenScreen,
                    id: proposed(BindingDomain::ClientboundPacket, 501),
                },
                PacketBindingInput {
                    role: PacketRole::CloseClientbound,
                    id: proposed(BindingDomain::ClientboundPacket, 502),
                },
                PacketBindingInput {
                    role: PacketRole::CloseServerbound,
                    id: proposed(BindingDomain::ServerboundPacket, 503),
                },
            ],
        }
    }

    fn input(&self) -> FiniteBindingInput<'_> {
        FiniteBindingInput {
            context: self.context,
            items: &self.items,
            states: &self.states,
            protected: &self.protected,
            crafting_menu: &self.menu,
            packets: &self.packets,
        }
    }
}

fn reject(fixture: &SyntheticFixture, error: BindingError) {
    let before = *fixture;
    assert_eq!(
        validate_finite_bindings(fixture.context, fixture.input()),
        Err(error)
    );
    assert_eq!(*fixture, before);
}
fn set_context(context: &mut BindingContext, field: ContextField, value: Option<[u8; 32]>) {
    match field {
        ContextField::Source => context.source = value,
        ContextField::Resources => context.resources = value,
        ContextField::OutgoingConfiguration => context.outgoing_configuration = value,
    }
}
const CONTEXT_FIELDS: [ContextField; 3] = [
    ContextField::Source,
    ContextField::Resources,
    ContextField::OutgoingConfiguration,
];

#[test]
fn complete_synthetic_candidate_preserves_roles_words_properties_and_unobserved_status()
-> Result<(), BindingError> {
    let f = SyntheticFixture::new();
    let candidate = validate_finite_bindings(f.context, f.input())?;
    assert_eq!(
        candidate.status(),
        CandidateStatus::StructurallyValidatedUnobserved
    );
    assert_eq!(candidate.context(), f.context);
    assert_eq!(candidate.items().len(), 7);
    assert_eq!(candidate.states().len(), 7);
    for (binding, input) in candidate.items().iter().zip(f.items) {
        assert_eq!(binding.role(), input.role);
        assert_eq!(binding.key(), input.key);
        assert_eq!(binding.id().value(), input.id.value);
        assert_eq!(candidate.item(input.role), *binding);
    }
    for (binding, input) in candidate
        .states()
        .iter()
        .zip(f.states.iter().chain(f.protected.iter()))
    {
        assert_eq!(binding.role(), input.role);
        assert_eq!(binding.key(), input.key);
        assert_eq!(binding.properties(), input.properties);
        assert_eq!(binding.raw_block().value(), input.raw_block.value);
        assert_eq!(binding.global_state().value(), input.global_state.value);
        assert_eq!(candidate.state(input.role), *binding);
    }
    assert_eq!(candidate.crafting_menu().value(), 401);
    assert_eq!(candidate.open_screen().value(), 501);
    assert_eq!(candidate.close_clientbound().value(), 502);
    assert_eq!(candidate.close_serverbound().value(), 503);
    Ok(())
}

#[test]
fn unordered_exact_sets_return_the_same_canonical_candidate() -> Result<(), BindingError> {
    let original = SyntheticFixture::new();
    let expected = validate_finite_bindings(original.context, original.input())?;
    let mut shuffled = original;
    shuffled.items.reverse();
    shuffled.states.reverse();
    shuffled.packets.reverse();
    assert_eq!(
        validate_finite_bindings(shuffled.context, shuffled.input())?,
        expected
    );
    Ok(())
}

#[test]
fn equal_numbers_across_domains_and_packet_directions_are_not_aliases() -> Result<(), BindingError>
{
    let mut f = SyntheticFixture::new();
    f.items[0].id.value = 201;
    f.states[0].global_state.value = 201;
    f.menu[0].value = 201;
    f.packets[0].id.value = 201;
    f.packets[2].id.value = 201;
    let c = validate_finite_bindings(f.context, f.input())?;
    let item_id: ItemId = c.item(ItemRole::Log).id();
    let raw_id: RawBlockId = c.state(StateRole::Air).raw_block();
    let state_id: GlobalStateId = c.state(StateRole::Air).global_state();
    let menu_id: MenuTypeId = c.crafting_menu();
    let outgoing_id: ClientboundPacketId = c.open_screen();
    let incoming_id: ServerboundPacketId = c.close_serverbound();
    for value in [
        item_id.value(),
        raw_id.value(),
        state_id.value(),
        menu_id.value(),
        outgoing_id.value(),
        incoming_id.value(),
    ] {
        assert_eq!(value, 201);
    }
    // The synthetic air value201 was retained, not replaced with a guessed0.
    Ok(())
}

#[test]
fn absent_context_is_rejected_in_expected_and_proposed_inputs() {
    for field in CONTEXT_FIELDS {
        let mut f = SyntheticFixture::new();
        let valid = f.context;
        let mut expected = f.context;
        set_context(&mut expected, field, None);
        assert_eq!(
            validate_finite_bindings(expected, f.input()),
            Err(BindingError::MissingContext(field))
        );
        set_context(&mut f.context, field, None);
        assert_eq!(
            validate_finite_bindings(valid, f.input()),
            Err(BindingError::MissingContext(field))
        );
    }
}

#[test]
fn zero_context_is_rejected_in_expected_and_proposed_inputs() {
    for field in CONTEXT_FIELDS {
        let mut f = SyntheticFixture::new();
        let valid = f.context;
        let mut expected = f.context;
        set_context(&mut expected, field, Some([0; 32]));
        assert_eq!(
            validate_finite_bindings(expected, f.input()),
            Err(BindingError::ZeroContext(field))
        );
        set_context(&mut f.context, field, Some([0; 32]));
        assert_eq!(
            validate_finite_bindings(valid, f.input()),
            Err(BindingError::ZeroContext(field))
        );
    }
}

#[test]
fn every_context_mismatch_refuses_even_when_both_fingerprints_are_nonzero() {
    for field in CONTEXT_FIELDS {
        let f = SyntheticFixture::new();
        let mut input = f.input();
        set_context(&mut input.context, field, Some([99; 32]));
        assert_eq!(
            validate_finite_bindings(f.context, input),
            Err(BindingError::ContextMismatch(field))
        );
        let mut expected = f.context;
        set_context(&mut expected, field, Some([99; 32]));
        assert_eq!(
            validate_finite_bindings(expected, f.input()),
            Err(BindingError::ContextMismatch(field))
        );
    }
}

#[test]
fn incorrect_or_unspecified_target_never_accepts_matching_contexts() {
    for protocol in [i32::MIN, -1, 0, 776, 778, i32::MAX] {
        let mut f = SyntheticFixture::new();
        f.context.protocol = protocol;
        reject(&f, BindingError::Target);
    }
    for version in [i32::MIN, -1, 0, 5022, 5024, i32::MAX] {
        let mut f = SyntheticFixture::new();
        f.context.world_data_version = version;
        reject(&f, BindingError::Target);
    }
    let f = SyntheticFixture::new();
    let mut input = f.input();
    input.context.protocol = 776;
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Target)
    );
    input = f.input();
    input.context.world_data_version = 5022;
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Target)
    );
}

#[test]
fn each_collection_rejects_partial_or_absent_proposals() {
    let f = SyntheticFixture::new();
    for length in [0, 6] {
        let mut input = f.input();
        input.items = &f.items[..length];
        assert_eq!(
            validate_finite_bindings(f.context, input),
            Err(BindingError::Count(BindingSection::Items))
        );
    }
    for length in [0, 5] {
        let mut input = f.input();
        input.states = &f.states[..length];
        assert_eq!(
            validate_finite_bindings(f.context, input),
            Err(BindingError::Count(BindingSection::States))
        );
    }
    let mut input = f.input();
    input.protected = &[];
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Count(BindingSection::Protected))
    );
    input = f.input();
    input.crafting_menu = &[];
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Count(BindingSection::CraftingMenu))
    );
    for length in [0, 2] {
        let mut input = f.input();
        input.packets = &f.packets[..length];
        assert_eq!(
            validate_finite_bindings(f.context, input),
            Err(BindingError::Count(BindingSection::Packets))
        );
    }
}

#[test]
fn independent_collection_caps_refuse_before_traversing_extra_rows() {
    let f = SyntheticFixture::new();
    let items = [f.items[0]; 8];
    let states = [f.states[0]; 7];
    let protected = [f.protected[0]; 2];
    let menus = [f.menu[0]; 2];
    let packets = [f.packets[0]; 4];
    let mut input = f.input();
    input.items = &items;
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Limit(BindingSection::Items))
    );
    input = f.input();
    input.states = &states;
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Limit(BindingSection::States))
    );
    input = f.input();
    input.protected = &protected;
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Limit(BindingSection::Protected))
    );
    input = f.input();
    input.crafting_menu = &menus;
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Limit(BindingSection::CraftingMenu))
    );
    input = f.input();
    input.packets = &packets;
    assert_eq!(
        validate_finite_bindings(f.context, input),
        Err(BindingError::Limit(BindingSection::Packets))
    );
}

#[test]
fn duplicates_cannot_hide_missing_item_state_or_packet_roles() {
    let mut f = SyntheticFixture::new();
    f.items[1] = f.items[0];
    reject(&f, BindingError::DuplicateRole(BindingSection::Items));
    f = SyntheticFixture::new();
    f.states[1] = f.states[0];
    reject(&f, BindingError::DuplicateRole(BindingSection::States));
    f = SyntheticFixture::new();
    f.packets[2] = f.packets[0];
    reject(&f, BindingError::DuplicateRole(BindingSection::Packets));
}

#[test]
fn protected_roles_cannot_replace_base_roles_or_the_reverse() {
    for index in 0..6 {
        let mut f = SyntheticFixture::new();
        f.states[index] = f.protected[0];
        reject(&f, BindingError::Role(BindingSection::States));
        f = SyntheticFixture::new();
        f.protected[0] = f.states[index];
        reject(&f, BindingError::Role(BindingSection::Protected));
    }
}

#[test]
fn every_fixed_item_and_state_key_is_required_without_fallback() {
    for index in 0..7 {
        let mut f = SyntheticFixture::new();
        f.items[index].key = "minecraft:unknown";
        reject(&f, BindingError::Key(BindingSection::Items));
    }
    for index in 0..6 {
        let mut f = SyntheticFixture::new();
        f.states[index].key = "minecraft:unknown";
        reject(&f, BindingError::Key(BindingSection::States));
    }
    let mut f = SyntheticFixture::new();
    f.protected[0].key = "minecraft:barrier";
    reject(&f, BindingError::Key(BindingSection::Protected));
    f = SyntheticFixture::new();
    f.items[0].key = "Minecraft:oak_log";
    reject(&f, BindingError::Key(BindingSection::Items));
    f.items[0].key = "minecraft:oak_log\0";
    reject(&f, BindingError::Key(BindingSection::Items));
}

#[test]
fn exact_log_axis_and_empty_other_property_sets_are_required() {
    const WRONG_AXIS: [StateProperty<'static>; 1] = [StateProperty {
        name: "axis",
        value: "x",
    }];
    const UNKNOWN: [StateProperty<'static>; 1] = [StateProperty {
        name: "unknown",
        value: "y",
    }];
    for properties in [&[][..], &WRONG_AXIS[..], &UNKNOWN[..]] {
        let mut f = SyntheticFixture::new();
        f.states[1].properties = properties;
        reject(&f, BindingError::Properties(BindingSection::States));
    }
    for index in [0, 2, 3, 4, 5] {
        let mut f = SyntheticFixture::new();
        f.states[index].properties = &AXIS_Y;
        reject(&f, BindingError::Properties(BindingSection::States));
    }
    let mut f = SyntheticFixture::new();
    f.protected[0].properties = &AXIS_Y;
    reject(&f, BindingError::Properties(BindingSection::Protected));
}

#[test]
fn property_count_and_individual_string_caps_are_independent() {
    const DUPLICATE: [StateProperty<'static>; 2] = [AXIS_Y[0], AXIS_Y[0]];
    const NAME_16: [StateProperty<'static>; 1] = [StateProperty {
        name: "1234567890123456",
        value: "y",
    }];
    const NAME_17: [StateProperty<'static>; 1] = [StateProperty {
        name: "12345678901234567",
        value: "y",
    }];
    const VALUE_16: [StateProperty<'static>; 1] = [StateProperty {
        name: "axis",
        value: "1234567890123456",
    }];
    const VALUE_17: [StateProperty<'static>; 1] = [StateProperty {
        name: "axis",
        value: "12345678901234567",
    }];
    for properties in [&DUPLICATE[..], &NAME_17[..], &VALUE_17[..]] {
        let mut f = SyntheticFixture::new();
        f.states[1].properties = properties;
        reject(&f, BindingError::Limit(BindingSection::States));
    }
    for properties in [&NAME_16[..], &VALUE_16[..]] {
        let mut f = SyntheticFixture::new();
        f.states[1].properties = properties;
        reject(&f, BindingError::Properties(BindingSection::States));
    }
    let mut f = SyntheticFixture::new();
    f.protected[0].properties = &DUPLICATE;
    reject(&f, BindingError::Limit(BindingSection::Protected));
}

#[test]
fn key_byte_caps_precede_semantic_comparison_for_each_section() {
    const KEY_64: &str = concat!(
        "1234567890123456",
        "1234567890123456",
        "1234567890123456",
        "1234567890123456"
    );
    const KEY_65: &str = concat!(
        "1234567890123456",
        "1234567890123456",
        "1234567890123456",
        "12345678901234567"
    );
    assert_eq!(KEY_64.len(), MAXIMUM_KEY_BYTES);
    assert_eq!(KEY_65.len(), MAXIMUM_KEY_BYTES + 1);
    let mut f = SyntheticFixture::new();
    f.items[0].key = KEY_64;
    reject(&f, BindingError::Key(BindingSection::Items));
    f.items[0].key = KEY_65;
    reject(&f, BindingError::Limit(BindingSection::Items));
    f = SyntheticFixture::new();
    f.states[0].key = KEY_64;
    reject(&f, BindingError::Key(BindingSection::States));
    f.states[0].key = KEY_65;
    reject(&f, BindingError::Limit(BindingSection::States));
    f = SyntheticFixture::new();
    f.protected[0].key = KEY_64;
    reject(&f, BindingError::Key(BindingSection::Protected));
    f.protected[0].key = KEY_65;
    reject(&f, BindingError::Limit(BindingSection::Protected));
}

#[derive(Debug, Clone, Copy)]
enum WordSlot {
    Item,
    Raw,
    Global,
    ProtectedRaw,
    ProtectedGlobal,
    Menu,
    Open,
    CloseClientbound,
    CloseServerbound,
}
const WORD_SLOTS: [WordSlot; 9] = [
    WordSlot::Item,
    WordSlot::Raw,
    WordSlot::Global,
    WordSlot::ProtectedRaw,
    WordSlot::ProtectedGlobal,
    WordSlot::Menu,
    WordSlot::Open,
    WordSlot::CloseClientbound,
    WordSlot::CloseServerbound,
];
fn word_mut(f: &mut SyntheticFixture, slot: WordSlot) -> &mut ProposedId {
    match slot {
        WordSlot::Item => &mut f.items[0].id,
        WordSlot::Raw => &mut f.states[0].raw_block,
        WordSlot::Global => &mut f.states[0].global_state,
        WordSlot::ProtectedRaw => &mut f.protected[0].raw_block,
        WordSlot::ProtectedGlobal => &mut f.protected[0].global_state,
        WordSlot::Menu => &mut f.menu[0],
        WordSlot::Open => &mut f.packets[0].id,
        WordSlot::CloseClientbound => &mut f.packets[1].id,
        WordSlot::CloseServerbound => &mut f.packets[2].id,
    }
}

fn candidate_word(candidate: &FiniteBindingCandidate, slot: WordSlot) -> i32 {
    match slot {
        WordSlot::Item => candidate.item(ItemRole::Log).id().value(),
        WordSlot::Raw => candidate.state(StateRole::Air).raw_block().value(),
        WordSlot::Global => candidate.state(StateRole::Air).global_state().value(),
        WordSlot::ProtectedRaw => candidate
            .state(StateRole::ProtectedBedrock)
            .raw_block()
            .value(),
        WordSlot::ProtectedGlobal => candidate
            .state(StateRole::ProtectedBedrock)
            .global_state()
            .value(),
        WordSlot::Menu => candidate.crafting_menu().value(),
        WordSlot::Open => candidate.open_screen().value(),
        WordSlot::CloseClientbound => candidate.close_clientbound().value(),
        WordSlot::CloseServerbound => candidate.close_serverbound().value(),
    }
}

#[test]
fn every_word_position_refuses_all_wrong_registry_or_packet_domains() {
    for slot in WORD_SLOTS {
        let mut f = SyntheticFixture::new();
        let expected = word_mut(&mut f, slot).domain;
        for wrong in [
            BindingDomain::Item,
            BindingDomain::RawBlock,
            BindingDomain::GlobalState,
            BindingDomain::MenuType,
            BindingDomain::ClientboundPacket,
            BindingDomain::ServerboundPacket,
        ] {
            if wrong != expected {
                f = SyntheticFixture::new();
                word_mut(&mut f, slot).domain = wrong;
                reject(&f, BindingError::WrongDomain(expected));
            }
        }
    }
}

#[test]
fn negative_words_refuse_at_every_domain_including_protected_and_both_directions() {
    for slot in WORD_SLOTS {
        for negative in [-1, i32::MIN] {
            let mut f = SyntheticFixture::new();
            let domain = word_mut(&mut f, slot).domain;
            word_mut(&mut f, slot).value = negative;
            reject(&f, BindingError::NegativeId(domain));
        }
    }
}

#[test]
fn zero_and_maximum_numeric_words_are_only_structural_values() -> Result<(), BindingError> {
    for slot in WORD_SLOTS {
        for value in [0, i32::MAX] {
            let mut f = SyntheticFixture::new();
            word_mut(&mut f, slot).value = value;
            let c = validate_finite_bindings(f.context, f.input())?;
            assert_eq!(candidate_word(&c, slot), value);
            assert_eq!(c.status(), CandidateStatus::StructurallyValidatedUnobserved);
        }
    }
    Ok(())
}

#[test]
fn aliases_refuse_within_each_namespace_and_across_base_and_protected_states() {
    let mut f = SyntheticFixture::new();
    f.items[6].id.value = f.items[0].id.value;
    reject(&f, BindingError::Alias(BindingDomain::Item));
    f = SyntheticFixture::new();
    f.states[5].raw_block.value = f.states[0].raw_block.value;
    reject(&f, BindingError::Alias(BindingDomain::RawBlock));
    f = SyntheticFixture::new();
    f.states[5].global_state.value = f.states[0].global_state.value;
    reject(&f, BindingError::Alias(BindingDomain::GlobalState));
    f = SyntheticFixture::new();
    f.protected[0].raw_block.value = f.states[0].raw_block.value;
    reject(&f, BindingError::Alias(BindingDomain::RawBlock));
    f = SyntheticFixture::new();
    f.protected[0].global_state.value = f.states[0].global_state.value;
    reject(&f, BindingError::Alias(BindingDomain::GlobalState));
    f = SyntheticFixture::new();
    f.packets[1].id.value = f.packets[0].id.value;
    reject(&f, BindingError::Alias(BindingDomain::ClientboundPacket));
}

#[test]
fn candidate_owns_values_and_failed_validation_cannot_change_prior_output()
-> Result<(), BindingError> {
    let mut f = SyntheticFixture::new();
    let c = validate_finite_bindings(f.context, f.input())?;
    f.items[0].id.value = 999;
    f.context.source = Some([44; 32]);
    assert_eq!(c.item(ItemRole::Log).id().value(), 101);
    assert_eq!(c.context().source, Some([11; 32]));
    let mut context_copy = c.context();
    context_copy.resources = None;
    assert_ne!(c.context(), context_copy);
    f.states[1].properties = &[];
    reject(&f, BindingError::Properties(BindingSection::States));
    assert_eq!(c.item(ItemRole::Log).id().value(), 101);
    assert_eq!(c.state(StateRole::Log).properties(), &AXIS_Y);
    f = SyntheticFixture::new();
    assert_eq!(validate_finite_bindings(f.context, f.input())?, c);
    Ok(())
}
