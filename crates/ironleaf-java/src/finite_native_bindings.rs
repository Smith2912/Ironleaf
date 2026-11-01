//! Original structural validation for one prospective finite survival selection.
//!
//! Keys/properties follow the owner's retained seven-item/six-state/bedrock
//! selector. Numeric words and context fingerprints are caller proposals, even
//! after validation. No initialized registry, effective resource, authenticated
//! identity, observed configuration, freshness or runtime authority is proved.
//! No reference implementation, registry dataset, file parser or fallback is used.

pub const ITEM_COUNT: usize = 7;
pub mod synthetic_adapter;
pub mod synthetic_baseline_descriptor;
pub mod synthetic_component_manifest;
pub mod synthetic_tool_rule_descriptor;
pub mod synthetic_tool_rule_v2;
pub const BASE_STATE_COUNT: usize = 6;
pub const PROTECTED_STATE_COUNT: usize = 1;
pub const PACKET_COUNT: usize = 3;
pub const MAXIMUM_KEY_BYTES: usize = 64;
pub const MAXIMUM_PROPERTY_BYTES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextField {
    Source,
    Resources,
    OutgoingConfiguration,
}

/// Nonzero fingerprints are required for comparison, not verified or interpreted.
/// The caller must independently establish origins, effective context and custody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindingContext {
    pub protocol: i32,
    pub world_data_version: i32,
    pub source: Option<[u8; 32]>,
    pub resources: Option<[u8; 32]>,
    pub outgoing_configuration: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingDomain {
    Item,
    RawBlock,
    GlobalState,
    MenuType,
    ClientboundPacket,
    ServerboundPacket,
}

/// Explicitly domain-labelled caller input. This type provides no provenance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProposedId {
    pub domain: BindingDomain,
    pub value: i32,
}

macro_rules! candidate_id {
    ($name:ident) => {
        /// Structurally checked caller word; not an initialized registry identity.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct $name(i32);
        impl $name {
            pub fn value(self) -> i32 {
                self.0
            }
        }
    };
}
candidate_id!(ItemId);
candidate_id!(RawBlockId);
candidate_id!(GlobalStateId);
candidate_id!(MenuTypeId);
candidate_id!(ClientboundPacketId);
candidate_id!(ServerboundPacketId);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemRole {
    Log,
    Planks,
    Stick,
    CraftingTable,
    Cobblestone,
    WoodenPickaxe,
    StonePickaxe,
}
impl ItemRole {
    pub const ALL: [Self; ITEM_COUNT] = [
        Self::Log,
        Self::Planks,
        Self::Stick,
        Self::CraftingTable,
        Self::Cobblestone,
        Self::WoodenPickaxe,
        Self::StonePickaxe,
    ];

    fn index(self) -> usize {
        match self {
            Self::Log => 0,
            Self::Planks => 1,
            Self::Stick => 2,
            Self::CraftingTable => 3,
            Self::Cobblestone => 4,
            Self::WoodenPickaxe => 5,
            Self::StonePickaxe => 6,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Log => "minecraft:oak_log",
            Self::Planks => "minecraft:oak_planks",
            Self::Stick => "minecraft:stick",
            Self::CraftingTable => "minecraft:crafting_table",
            Self::Cobblestone => "minecraft:cobblestone",
            Self::WoodenPickaxe => "minecraft:wooden_pickaxe",
            Self::StonePickaxe => "minecraft:stone_pickaxe",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateProperty<'a> {
    pub name: &'a str,
    pub value: &'a str,
}
const LOG_PROPERTIES: [StateProperty<'static>; 1] = [StateProperty {
    name: "axis",
    value: "y",
}];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateRole {
    Air,
    Log,
    Stone,
    Cobblestone,
    Planks,
    CraftingTable,
    ProtectedBedrock,
}
impl StateRole {
    pub const BASE: [Self; BASE_STATE_COUNT] = [
        Self::Air,
        Self::Log,
        Self::Stone,
        Self::Cobblestone,
        Self::Planks,
        Self::CraftingTable,
    ];
    pub const ALL: [Self; BASE_STATE_COUNT + PROTECTED_STATE_COUNT] = [
        Self::Air,
        Self::Log,
        Self::Stone,
        Self::Cobblestone,
        Self::Planks,
        Self::CraftingTable,
        Self::ProtectedBedrock,
    ];

    fn index(self) -> usize {
        match self {
            Self::Air => 0,
            Self::Log => 1,
            Self::Stone => 2,
            Self::Cobblestone => 3,
            Self::Planks => 4,
            Self::CraftingTable => 5,
            Self::ProtectedBedrock => 6,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Air => "minecraft:air",
            Self::Log => "minecraft:oak_log",
            Self::Stone => "minecraft:stone",
            Self::Cobblestone => "minecraft:cobblestone",
            Self::Planks => "minecraft:oak_planks",
            Self::CraftingTable => "minecraft:crafting_table",
            Self::ProtectedBedrock => "minecraft:bedrock",
        }
    }

    pub fn properties(self) -> &'static [StateProperty<'static>] {
        match self {
            Self::Log => &LOG_PROPERTIES,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketRole {
    OpenScreen,
    CloseClientbound,
    CloseServerbound,
}
impl PacketRole {
    pub const ALL: [Self; PACKET_COUNT] = [
        Self::OpenScreen,
        Self::CloseClientbound,
        Self::CloseServerbound,
    ];

    fn index(self) -> usize {
        match self {
            Self::OpenScreen => 0,
            Self::CloseClientbound => 1,
            Self::CloseServerbound => 2,
        }
    }

    pub fn domain(self) -> BindingDomain {
        match self {
            Self::OpenScreen | Self::CloseClientbound => BindingDomain::ClientboundPacket,
            Self::CloseServerbound => BindingDomain::ServerboundPacket,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemBindingInput<'a> {
    pub role: ItemRole,
    pub key: &'a str,
    pub id: ProposedId,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateBindingInput<'a> {
    pub role: StateRole,
    pub key: &'a str,
    pub properties: &'a [StateProperty<'a>],
    pub raw_block: ProposedId,
    pub global_state: ProposedId,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketBindingInput {
    pub role: PacketRole,
    pub id: ProposedId,
}

/// The single menu word proposes the crafting menu role only. No menu key/value
/// association is observed here. A slice permits explicit missing/extra refusal.
#[derive(Debug, Clone, Copy)]
pub struct FiniteBindingInput<'a> {
    pub context: BindingContext,
    pub items: &'a [ItemBindingInput<'a>],
    pub states: &'a [StateBindingInput<'a>],
    pub protected: &'a [StateBindingInput<'a>],
    pub crafting_menu: &'a [ProposedId],
    pub packets: &'a [PacketBindingInput],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingSection {
    Items,
    States,
    Protected,
    CraftingMenu,
    Packets,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingError {
    Target,
    MissingContext(ContextField),
    ZeroContext(ContextField),
    ContextMismatch(ContextField),
    Limit(BindingSection),
    Count(BindingSection),
    Key(BindingSection),
    Properties(BindingSection),
    Role(BindingSection),
    DuplicateRole(BindingSection),
    WrongDomain(BindingDomain),
    NegativeId(BindingDomain),
    Alias(BindingDomain),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemBinding {
    role: ItemRole,
    id: ItemId,
}
impl ItemBinding {
    pub fn role(self) -> ItemRole {
        self.role
    }
    pub fn key(self) -> &'static str {
        self.role.key()
    }
    pub fn id(self) -> ItemId {
        self.id
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateBinding {
    role: StateRole,
    raw_block: RawBlockId,
    global_state: GlobalStateId,
}
impl StateBinding {
    pub fn role(self) -> StateRole {
        self.role
    }
    pub fn key(self) -> &'static str {
        self.role.key()
    }
    pub fn properties(self) -> &'static [StateProperty<'static>] {
        self.role.properties()
    }
    pub fn raw_block(self) -> RawBlockId {
        self.raw_block
    }
    pub fn global_state(self) -> GlobalStateId {
        self.global_state
    }
}

/// Constant status: structural success never upgrades caller proposals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateStatus {
    StructurallyValidatedUnobserved,
}

/// Owned immutable finite candidate, with no borrow of mutable caller storage.
/// Values are not authenticated, initialized, effective, fresh or activation-safe.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct FiniteBindingCandidate {
    context: BindingContext,
    items: [ItemBinding; ITEM_COUNT],
    states: [StateBinding; BASE_STATE_COUNT + PROTECTED_STATE_COUNT],
    crafting_menu: MenuTypeId,
    open_screen: ClientboundPacketId,
    close_clientbound: ClientboundPacketId,
    close_serverbound: ServerboundPacketId,
}
impl FiniteBindingCandidate {
    pub fn status(&self) -> CandidateStatus {
        CandidateStatus::StructurallyValidatedUnobserved
    }
    pub fn context(&self) -> BindingContext {
        self.context
    }
    pub fn items(&self) -> &[ItemBinding; ITEM_COUNT] {
        &self.items
    }
    pub fn item(&self, role: ItemRole) -> ItemBinding {
        self.items[role.index()]
    }
    /// Canonical base roles followed by the one protected bedrock role.
    pub fn states(&self) -> &[StateBinding; BASE_STATE_COUNT + PROTECTED_STATE_COUNT] {
        &self.states
    }
    pub fn state(&self, role: StateRole) -> StateBinding {
        self.states[role.index()]
    }
    pub fn crafting_menu(&self) -> MenuTypeId {
        self.crafting_menu
    }
    pub fn open_screen(&self) -> ClientboundPacketId {
        self.open_screen
    }
    pub fn close_clientbound(&self) -> ClientboundPacketId {
        self.close_clientbound
    }
    pub fn close_serverbound(&self) -> ServerboundPacketId {
        self.close_serverbound
    }
}

fn context_fields(context: BindingContext) -> [(ContextField, Option<[u8; 32]>); 3] {
    [
        (ContextField::Source, context.source),
        (ContextField::Resources, context.resources),
        (
            ContextField::OutgoingConfiguration,
            context.outgoing_configuration,
        ),
    ]
}
fn validate_context(context: BindingContext) -> Result<(), BindingError> {
    if context.protocol != 777 || context.world_data_version != 5023 {
        return Err(BindingError::Target);
    }
    for (field, proposed) in context_fields(context) {
        let digest = proposed.ok_or(BindingError::MissingContext(field))?;
        if digest == [0; 32] {
            return Err(BindingError::ZeroContext(field));
        }
    }
    Ok(())
}
fn count(actual: usize, maximum: usize, section: BindingSection) -> Result<(), BindingError> {
    if actual > maximum {
        return Err(BindingError::Limit(section));
    }
    if actual != maximum {
        return Err(BindingError::Count(section));
    }
    Ok(())
}
fn word(id: ProposedId, domain: BindingDomain) -> Result<i32, BindingError> {
    if id.domain != domain {
        return Err(BindingError::WrongDomain(domain));
    }
    if id.value < 0 {
        return Err(BindingError::NegativeId(domain));
    }
    Ok(id.value)
}
fn key(proposed: &str, expected: &str, section: BindingSection) -> Result<(), BindingError> {
    if proposed.len() > MAXIMUM_KEY_BYTES {
        return Err(BindingError::Limit(section));
    }
    if proposed != expected {
        return Err(BindingError::Key(section));
    }
    Ok(())
}
fn properties(state: StateBindingInput<'_>, section: BindingSection) -> Result<(), BindingError> {
    // One log property is the entire permitted property domain. Check the slice
    // cap before reading its members; each string has an independent byte cap.
    if state.properties.len() > 1 {
        return Err(BindingError::Limit(section));
    }
    for property in state.properties {
        if property.name.len() > MAXIMUM_PROPERTY_BYTES
            || property.value.len() > MAXIMUM_PROPERTY_BYTES
        {
            return Err(BindingError::Limit(section));
        }
    }
    if state.properties != state.role.properties() {
        return Err(BindingError::Properties(section));
    }
    Ok(())
}

/// Validate exact finite proposals in bounded stack storage without allocation.
/// Input is read-only; failures return no candidate and expose no partial output.
/// Rows may be unordered; role-set cardinality, uniqueness and exact keys are
/// required. Aliases are refused within each domain, including protected states;
/// identical numeric words in different registries or packet directions are legal.
///
/// Zero numeric words remain structurally possible, including air: this validator
/// does not infer initialized IDs or a namespace's value range from numeric size.
/// Only absent/all-zero context fingerprints and negative numeric words refuse.
pub fn validate_finite_bindings(
    expected: BindingContext,
    input: FiniteBindingInput<'_>,
) -> Result<FiniteBindingCandidate, BindingError> {
    validate_context(expected)?;
    validate_context(input.context)?;
    for ((field, wanted), (_, supplied)) in context_fields(expected)
        .into_iter()
        .zip(context_fields(input.context))
    {
        if wanted != supplied {
            return Err(BindingError::ContextMismatch(field));
        }
    }

    count(input.items.len(), ITEM_COUNT, BindingSection::Items)?;
    count(input.states.len(), BASE_STATE_COUNT, BindingSection::States)?;
    count(
        input.protected.len(),
        PROTECTED_STATE_COUNT,
        BindingSection::Protected,
    )?;
    count(input.crafting_menu.len(), 1, BindingSection::CraftingMenu)?;
    count(input.packets.len(), PACKET_COUNT, BindingSection::Packets)?;

    let mut item_ids = [0; ITEM_COUNT];
    let mut item_seen = [false; ITEM_COUNT];
    for row in input.items {
        key(row.key, row.role.key(), BindingSection::Items)?;
        let index = row.role.index();
        if item_seen[index] {
            return Err(BindingError::DuplicateRole(BindingSection::Items));
        }
        let id = word(row.id, BindingDomain::Item)?;
        for (previous, seen) in item_ids.iter().zip(item_seen) {
            if seen && *previous == id {
                return Err(BindingError::Alias(BindingDomain::Item));
            }
        }
        item_ids[index] = id;
        item_seen[index] = true;
    }

    let mut raw_blocks = [0; BASE_STATE_COUNT + PROTECTED_STATE_COUNT];
    let mut global_states = [0; BASE_STATE_COUNT + PROTECTED_STATE_COUNT];
    let mut state_seen = [false; BASE_STATE_COUNT + PROTECTED_STATE_COUNT];
    for (rows, section, protected) in [
        (input.states, BindingSection::States, false),
        (input.protected, BindingSection::Protected, true),
    ] {
        for row in rows {
            if (row.role == StateRole::ProtectedBedrock) != protected {
                return Err(BindingError::Role(section));
            }
            key(row.key, row.role.key(), section)?;
            properties(*row, section)?;
            let index = row.role.index();
            if state_seen[index] {
                return Err(BindingError::DuplicateRole(section));
            }
            let raw = word(row.raw_block, BindingDomain::RawBlock)?;
            let global = word(row.global_state, BindingDomain::GlobalState)?;
            for (i, seen) in state_seen.iter().enumerate() {
                if *seen && raw_blocks[i] == raw {
                    return Err(BindingError::Alias(BindingDomain::RawBlock));
                }
                if *seen && global_states[i] == global {
                    return Err(BindingError::Alias(BindingDomain::GlobalState));
                }
            }
            raw_blocks[index] = raw;
            global_states[index] = global;
            state_seen[index] = true;
        }
    }

    let menu = word(input.crafting_menu[0], BindingDomain::MenuType)?;
    let mut packet_ids = [0; PACKET_COUNT];
    let mut packet_seen = [false; PACKET_COUNT];
    for row in input.packets {
        let index = row.role.index();
        if packet_seen[index] {
            return Err(BindingError::DuplicateRole(BindingSection::Packets));
        }
        let id = word(row.id, row.role.domain())?;
        for previous in PacketRole::ALL {
            let i = previous.index();
            if packet_seen[i] && previous.domain() == row.role.domain() && packet_ids[i] == id {
                return Err(BindingError::Alias(row.role.domain()));
            }
        }
        packet_ids[index] = id;
        packet_seen[index] = true;
    }

    // Exact lengths plus distinct roles from the closed finite enums establish
    // complete sets. No scratch zero is used unless that role was supplied.
    if item_seen.contains(&false) {
        return Err(BindingError::Role(BindingSection::Items));
    }
    if state_seen[..BASE_STATE_COUNT].contains(&false) {
        return Err(BindingError::Role(BindingSection::States));
    }
    if !state_seen[BASE_STATE_COUNT] {
        return Err(BindingError::Role(BindingSection::Protected));
    }
    if packet_seen.contains(&false) {
        return Err(BindingError::Role(BindingSection::Packets));
    }
    Ok(FiniteBindingCandidate {
        context: expected,
        items: ItemRole::ALL.map(|role| ItemBinding {
            role,
            id: ItemId(item_ids[role.index()]),
        }),
        states: StateRole::ALL.map(|role| StateBinding {
            role,
            raw_block: RawBlockId(raw_blocks[role.index()]),
            global_state: GlobalStateId(global_states[role.index()]),
        }),
        crafting_menu: MenuTypeId(menu),
        open_screen: ClientboundPacketId(packet_ids[0]),
        close_clientbound: ClientboundPacketId(packet_ids[1]),
        close_serverbound: ServerboundPacketId(packet_ids[2]),
    })
}
