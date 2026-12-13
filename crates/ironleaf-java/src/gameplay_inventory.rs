//! Inventory and bounded data-component codecs for Java 26.3.
use crate::multiplayer_packets::{
    MultiplayerPacketError, NbtTextComponent, TextComponentNode, TextComponentRef,
    decode_component_root, encode_component_ref,
};
use ironleaf_nbt::{NbtLimits, RootMode, parse_exact, parse_prefix};
use ironleaf_wire::{
    WireError,
    primitive::{Reader, StringLimits, decode_varint, encode_varint},
};

/// Finite plain-stack wire cap; item-specific authority stays with the owner.
/// The controlled cobblestone default is64; worn tool stacks remain singular.
pub const MAXIMUM_STACK_COUNT: u8 = 64;
pub const VANILLA_MAXIMUM_STACK_COUNT: u8 = 99;
pub const VANILLA_EXTENDED_PAYLOAD_BYTES: usize = 65_536;
pub const MENU_SLOTS: usize = 46;
pub const HOTBAR_START: usize = 36;

/// Pinned MC 26.3 `minecraft:data_component_type` registry IDs (`DataComponents.java` / `data_component.json`, IDs `0..=121`).
pub const DATA_COMPONENT_CUSTOM_DATA: i32 = 0;
pub const DATA_COMPONENT_MAX_STACK_SIZE: i32 = 1;
pub const DATA_COMPONENT_MAX_DAMAGE: i32 = 2;
pub const DATA_COMPONENT_DAMAGE: i32 = 3;
pub const DATA_COMPONENT_UNBREAKABLE: i32 = 4;
pub const DATA_COMPONENT_USE_EFFECTS: i32 = 5;
pub const DATA_COMPONENT_CUSTOM_NAME: i32 = 6;
pub const DATA_COMPONENT_MINIMUM_ATTACK_CHARGE: i32 = 7;
pub const DATA_COMPONENT_DAMAGE_TYPE: i32 = 8;
pub const DATA_COMPONENT_ITEM_NAME: i32 = 9;
pub const DATA_COMPONENT_ITEM_MODEL: i32 = 10;
pub const DATA_COMPONENT_LORE: i32 = 11;
pub const DATA_COMPONENT_RARITY: i32 = 12;
pub const DATA_COMPONENT_ENCHANTMENTS: i32 = 13;
pub const DATA_COMPONENT_CAN_PLACE_ON: i32 = 14;
pub const DATA_COMPONENT_CAN_BREAK: i32 = 15;
pub const DATA_COMPONENT_ATTRIBUTE_MODIFIERS: i32 = 16;
pub const DATA_COMPONENT_CUSTOM_MODEL_DATA: i32 = 17;
pub const DATA_COMPONENT_TOOLTIP_DISPLAY: i32 = 18;
pub const DATA_COMPONENT_REPAIR_COST: i32 = 19;
pub const DATA_COMPONENT_CREATIVE_SLOT_LOCK: i32 = 20;
pub const DATA_COMPONENT_ENCHANTMENT_GLINT_OVERRIDE: i32 = 21;
pub const DATA_COMPONENT_INTANGIBLE_PROJECTILE: i32 = 22;
pub const DATA_COMPONENT_FOOD: i32 = 23;
pub const DATA_COMPONENT_CONSUMABLE: i32 = 24;
pub const DATA_COMPONENT_USE_REMAINDER: i32 = 25;
pub const DATA_COMPONENT_USE_COOLDOWN: i32 = 26;
pub const DATA_COMPONENT_DAMAGE_RESISTANT: i32 = 27;
pub const DATA_COMPONENT_TOOL: i32 = 28;
pub const DATA_COMPONENT_WEAPON: i32 = 29;
pub const DATA_COMPONENT_ATTACK_RANGE: i32 = 30;
pub const DATA_COMPONENT_ENCHANTABLE: i32 = 31;
pub const DATA_COMPONENT_EQUIPPABLE: i32 = 32;
pub const DATA_COMPONENT_REPAIRABLE: i32 = 33;
pub const DATA_COMPONENT_GLIDER: i32 = 34;
pub const DATA_COMPONENT_TOOLTIP_STYLE: i32 = 35;
pub const DATA_COMPONENT_DEATH_PROTECTION: i32 = 36;
pub const DATA_COMPONENT_BLOCKS_ATTACKS: i32 = 37;
pub const DATA_COMPONENT_PIERCING_WEAPON: i32 = 38;
pub const DATA_COMPONENT_KINETIC_WEAPON: i32 = 39;
pub const DATA_COMPONENT_ATTACK_ANIMATION: i32 = 40;
pub const DATA_COMPONENT_INTERACT_ANIMATION: i32 = 41;
pub const DATA_COMPONENT_ADDITIONAL_TRADE_COST: i32 = 42;
pub const DATA_COMPONENT_BLOCK_TRANSFORMER: i32 = 43;
pub const DATA_COMPONENT_VILLAGER_FOOD: i32 = 44;
pub const DATA_COMPONENT_STORED_ENCHANTMENTS: i32 = 45;
pub const DATA_COMPONENT_DYE: i32 = 46;
pub const DATA_COMPONENT_DYED_COLOR: i32 = 47;
pub const DATA_COMPONENT_MAP_ID: i32 = 48;
pub const DATA_COMPONENT_MAP_DECORATIONS: i32 = 49;
pub const DATA_COMPONENT_MAP_POST_PROCESSING: i32 = 50;
pub const DATA_COMPONENT_CHARGED_PROJECTILES: i32 = 51;
pub const DATA_COMPONENT_BUNDLE_CONTENTS: i32 = 52;
pub const DATA_COMPONENT_POTION_CONTENTS: i32 = 53;
pub const DATA_COMPONENT_POTION_DURATION_SCALE: i32 = 54;
pub const DATA_COMPONENT_SUSPICIOUS_STEW_EFFECTS: i32 = 55;
pub const DATA_COMPONENT_WRITABLE_BOOK_CONTENT: i32 = 56;
pub const DATA_COMPONENT_WRITTEN_BOOK_CONTENT: i32 = 57;
pub const DATA_COMPONENT_TRIM: i32 = 58;
pub const DATA_COMPONENT_DEBUG_STICK_STATE: i32 = 59;
pub const DATA_COMPONENT_ENTITY_DATA: i32 = 60;
pub const DATA_COMPONENT_BUCKET_ENTITY_DATA: i32 = 61;
pub const DATA_COMPONENT_BLOCK_ENTITY_DATA: i32 = 62;
pub const DATA_COMPONENT_INSTRUMENT: i32 = 63;
pub const DATA_COMPONENT_PROVIDES_TRIM_MATERIAL: i32 = 64;
pub const DATA_COMPONENT_OMINOUS_BOTTLE_AMPLIFIER: i32 = 65;
pub const DATA_COMPONENT_JUKEBOX_PLAYABLE: i32 = 66;
pub const DATA_COMPONENT_PROVIDES_BANNER_PATTERNS: i32 = 67;
pub const DATA_COMPONENT_RECIPES: i32 = 68;
pub const DATA_COMPONENT_LODESTONE_TRACKER: i32 = 69;
pub const DATA_COMPONENT_FIREWORK_EXPLOSION: i32 = 70;
pub const DATA_COMPONENT_FIREWORKS: i32 = 71;
pub const DATA_COMPONENT_PROFILE: i32 = 72;
pub const DATA_COMPONENT_NOTE_BLOCK_SOUND: i32 = 73;
pub const DATA_COMPONENT_BANNER_PATTERNS: i32 = 74;
pub const DATA_COMPONENT_BASE_COLOR: i32 = 75;
pub const DATA_COMPONENT_POT_DECORATIONS: i32 = 76;
pub const DATA_COMPONENT_CONTAINER: i32 = 77;
pub const DATA_COMPONENT_BLOCK_STATE: i32 = 78;
pub const DATA_COMPONENT_BEES: i32 = 79;
pub const DATA_COMPONENT_SULFUR_CUBE_CONTENT: i32 = 80;
pub const DATA_COMPONENT_LOCK: i32 = 81;
pub const DATA_COMPONENT_CONTAINER_LOOT: i32 = 82;
pub const DATA_COMPONENT_BREAK_SOUND: i32 = 83;
pub const DATA_COMPONENT_COMPOSTABLE: i32 = 84;
pub const DATA_COMPONENT_COOKING_FUEL: i32 = 85;
pub const DATA_COMPONENT_BREWING_FUEL: i32 = 86;
pub const DATA_COMPONENT_MOB_VISIBILITY: i32 = 87;
pub const DATA_COMPONENT_VILLAGER_VARIANT: i32 = 88;
pub const DATA_COMPONENT_WOLF_VARIANT: i32 = 89;
pub const DATA_COMPONENT_WOLF_SOUND_VARIANT: i32 = 90;
pub const DATA_COMPONENT_WOLF_COLLAR: i32 = 91;
pub const DATA_COMPONENT_FOX_VARIANT: i32 = 92;
pub const DATA_COMPONENT_SALMON_SIZE: i32 = 93;
pub const DATA_COMPONENT_PARROT_VARIANT: i32 = 94;
pub const DATA_COMPONENT_TROPICAL_FISH_PATTERN: i32 = 95;
pub const DATA_COMPONENT_TROPICAL_FISH_BASE_COLOR: i32 = 96;
pub const DATA_COMPONENT_TROPICAL_FISH_PATTERN_COLOR: i32 = 97;
pub const DATA_COMPONENT_MOOSHROOM_VARIANT: i32 = 98;
pub const DATA_COMPONENT_RABBIT_VARIANT: i32 = 99;
pub const DATA_COMPONENT_PIG_VARIANT: i32 = 100;
pub const DATA_COMPONENT_PIG_SOUND_VARIANT: i32 = 101;
pub const DATA_COMPONENT_COW_VARIANT: i32 = 102;
pub const DATA_COMPONENT_COW_SOUND_VARIANT: i32 = 103;
pub const DATA_COMPONENT_CHICKEN_VARIANT: i32 = 104;
pub const DATA_COMPONENT_CHICKEN_SOUND_VARIANT: i32 = 105;
pub const DATA_COMPONENT_ZOMBIE_NAUTILUS_VARIANT: i32 = 106;
pub const DATA_COMPONENT_FROG_VARIANT: i32 = 107;
pub const DATA_COMPONENT_HORSE_VARIANT: i32 = 108;
pub const DATA_COMPONENT_PAINTING_VARIANT: i32 = 109;
pub const DATA_COMPONENT_LLAMA_VARIANT: i32 = 110;
pub const DATA_COMPONENT_AXOLOTL_VARIANT: i32 = 111;
pub const DATA_COMPONENT_CAT_VARIANT: i32 = 112;
pub const DATA_COMPONENT_CAT_SOUND_VARIANT: i32 = 113;
pub const DATA_COMPONENT_CAT_COLLAR: i32 = 114;
pub const DATA_COMPONENT_SHEEP_COLOR: i32 = 115;
pub const DATA_COMPONENT_SHULKER_COLOR: i32 = 116;
pub const DATA_COMPONENT_PROVIDES_POTTERY_PATTERN: i32 = 117;
pub const DATA_COMPONENT_SIGN_TEXT_FRONT: i32 = 118;
pub const DATA_COMPONENT_SIGN_TEXT_BACK: i32 = 119;
pub const DATA_COMPONENT_WAXED: i32 = 120;
pub const DATA_COMPONENT_CUSHION_COLOR: i32 = 121;
pub const VANILLA_DATA_COMPONENT_COUNT: i32 = 122;

const MAX_NESTED_STACK_DEPTH: usize = 4;
const MAX_EFFECT_HIDE_DEPTH: usize = 4;
const MAX_COMPONENT_ENTRIES: usize = 256;
const MAX_CHARGED_PROJECTILES: usize = 1024;
const MAX_TEXT_BYTES: usize = 32_767;
const MAX_RAW_COMPONENT_BYTES: usize = VANILLA_EXTENDED_PAYLOAD_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryStack {
    pub count: u8,
    pub item_id: i32,
    /// A single damage addition; None retains the item's default patch.
    pub damage: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerContent {
    pub state_id: i32,
    pub slots: [Option<InventoryStack>; MENU_SLOTS],
    pub carried: Option<InventoryStack>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerSlot {
    pub state_id: i32,
    pub slot: i16,
    pub stack: Option<InventoryStack>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
// Fixed 46-slot inline custody keeps decoding allocation-free. The selected
// variant intentionally shares this bounded representation rather than boxing.
#[allow(clippy::large_enum_variant)]
pub enum InventoryPayload {
    Content(ContainerContent),
    Slot(ContainerSlot),
    Selected(u8),
}
const _: () = assert!(core::mem::size_of::<InventoryPayload>() <= 1024);
impl InventoryPayload {
    pub fn id(&self) -> i32 {
        match self {
            Self::Content(_) => 0x12,
            Self::Slot(_) => 0x14,
            Self::Selected(_) => 0x6b,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryLimits {
    pub maximum_payload_bytes: usize,
}
impl InventoryLimits {
    pub const fn finite_default() -> Self {
        Self {
            maximum_payload_bytes: 512,
        }
    }

    pub const fn vanilla_extended() -> Self {
        Self {
            maximum_payload_bytes: VANILLA_EXTENDED_PAYLOAD_BYTES,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryCodecError {
    InvalidLimits,
    PayloadLimit,
    UnknownPacketId(i32),
    NonCanonical,
    Container,
    State,
    SlotCount,
    Slot,
    StackCount,
    ItemId,
    ComponentPatch,
    Carried,
    Selected,
    TrailingPayload,
    AllocationCapacity,
    Wire(WireError),
}
fn policy(limits: InventoryLimits) -> Result<(), InventoryCodecError> {
    if limits.maximum_payload_bytes > 512 {
        return Err(InventoryCodecError::InvalidLimits);
    }
    Ok(())
}
fn canonical(input: &mut &[u8]) -> Result<i32, InventoryCodecError> {
    let (value, count) = decode_varint(input).map_err(InventoryCodecError::Wire)?;
    let (encoded, size) = encode_varint(value);
    if size != count || input[..count] != encoded[..size] {
        return Err(InventoryCodecError::NonCanonical);
    }
    *input = &input[count..];
    Ok(value)
}
pub(crate) fn stack(input: &mut &[u8]) -> Result<Option<InventoryStack>, InventoryCodecError> {
    let count = canonical(input)?;
    if count == 0 {
        return Ok(None);
    }
    if !(1..=i32::from(MAXIMUM_STACK_COUNT)).contains(&count) {
        return Err(InventoryCodecError::StackCount);
    }
    let item_id = canonical(input)?;
    if item_id < 0 {
        return Err(InventoryCodecError::ItemId);
    }
    let additions = canonical(input)?;
    if !(0..=1).contains(&additions) || canonical(input)? != 0 {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let damage = if additions == 1 {
        if count != 1 || canonical(input)? != 3 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        let damage = canonical(input)?;
        if damage < 0 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        Some(damage as u32)
    } else {
        None
    };
    Ok(Some(InventoryStack {
        count: count as u8,
        item_id,
        damage,
    }))
}
/// Allocation-free full decoding: container0, exact46-slot content with its
/// carried cursor, or one signed BE menu slot0..45.
/// Canonical encoding and count1..64 are finite admission bounds. Item defaults
/// and any stricter inventory/profile limit remain caller-owned authority.
pub fn decode_inventory_payload(
    id: i32,
    payload: &[u8],
    limits: InventoryLimits,
) -> Result<InventoryPayload, InventoryCodecError> {
    policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut input = payload;
    let value = match id {
        0x12 => {
            if canonical(&mut input)? != 0 {
                return Err(InventoryCodecError::Container);
            }
            let state_id = canonical(&mut input)?;
            if state_id < 0 {
                return Err(InventoryCodecError::State);
            }
            if canonical(&mut input)? != MENU_SLOTS as i32 {
                return Err(InventoryCodecError::SlotCount);
            }
            let mut slots = [None; MENU_SLOTS];
            for slot in &mut slots {
                *slot = stack(&mut input)?;
            }
            let carried = stack(&mut input)?;
            InventoryPayload::Content(ContainerContent {
                state_id,
                slots,
                carried,
            })
        }
        0x6b => {
            let index = canonical(&mut input)?;
            if !(0..=8).contains(&index) {
                return Err(InventoryCodecError::Selected);
            }
            InventoryPayload::Selected(index as u8)
        }
        0x14 => {
            if canonical(&mut input)? != 0 {
                return Err(InventoryCodecError::Container);
            }
            let state_id = canonical(&mut input)?;
            if state_id < 0 {
                return Err(InventoryCodecError::State);
            }
            let bytes = input
                .get(..2)
                .ok_or(InventoryCodecError::Wire(WireError::Incomplete))?;
            let slot = i16::from_be_bytes([bytes[0], bytes[1]]);
            input = &input[2..];
            if !(0..MENU_SLOTS as i16).contains(&slot) {
                return Err(InventoryCodecError::Slot);
            }
            InventoryPayload::Slot(ContainerSlot {
                state_id,
                slot,
                stack: stack(&mut input)?,
            })
        }
        _ => return Err(InventoryCodecError::UnknownPacketId(id)),
    };
    if !input.is_empty() {
        return Err(InventoryCodecError::TrailingPayload);
    }
    Ok(value)
}
fn append(output: &mut Vec<u8>, value: i32) {
    let (bytes, size) = encode_varint(value);
    output.extend_from_slice(&bytes[..size]);
}
pub(crate) fn stack_size(value: Option<InventoryStack>) -> Result<usize, InventoryCodecError> {
    match value {
        None => Ok(1),
        Some(stack) => {
            if !(1..=MAXIMUM_STACK_COUNT).contains(&stack.count) {
                return Err(InventoryCodecError::StackCount);
            }
            if stack.item_id < 0 {
                return Err(InventoryCodecError::ItemId);
            }
            let damage_size = match stack.damage {
                Some(damage) if stack.count == 1 && damage <= i32::MAX as u32 => {
                    1 + encode_varint(damage as i32).1
                }
                Some(_) => return Err(InventoryCodecError::ComponentPatch),
                None => 0,
            };
            Ok(3 + encode_varint(stack.item_id).1 + damage_size)
        }
    }
}
pub(crate) fn append_stack(output: &mut Vec<u8>, value: Option<InventoryStack>) {
    match value {
        None => append(output, 0),
        Some(stack) => {
            append(output, i32::from(stack.count));
            append(output, stack.item_id);
            append(output, i32::from(stack.damage.is_some()));
            append(output, 0);
            if let Some(damage) = stack.damage {
                append(output, 3);
                append(output, damage as i32);
            }
        }
    }
}
/// Full scalar/size preflight before one fallible reservation. Packet/framing ID
/// is excluded. Plain/default stacks retain empty patches; an explicit damage
/// addition uses the sole supported schema. Item defaults are caller-qualified.
pub fn encode_inventory_payload(
    value: &InventoryPayload,
    limits: InventoryLimits,
) -> Result<Vec<u8>, InventoryCodecError> {
    policy(limits)?;
    let size = match value {
        InventoryPayload::Selected(index) => {
            if *index > 8 {
                return Err(InventoryCodecError::Selected);
            }
            1
        }
        InventoryPayload::Slot(value) => {
            if value.state_id < 0 {
                return Err(InventoryCodecError::State);
            }
            if !(0..MENU_SLOTS as i16).contains(&value.slot) {
                return Err(InventoryCodecError::Slot);
            }
            3 + encode_varint(value.state_id).1 + stack_size(value.stack)?
        }
        InventoryPayload::Content(content) => {
            if content.state_id < 0 {
                return Err(InventoryCodecError::State);
            }
            let mut size = 2 + encode_varint(content.state_id).1 + stack_size(content.carried)?;
            for slot in content.slots {
                size += stack_size(slot)?;
            }
            size
        }
    };
    if size > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| InventoryCodecError::AllocationCapacity)?;
    match value {
        InventoryPayload::Selected(index) => append(&mut output, i32::from(*index)),
        InventoryPayload::Slot(value) => {
            append(&mut output, 0);
            append(&mut output, value.state_id);
            output.extend_from_slice(&value.slot.to_be_bytes());
            append_stack(&mut output, value.stack);
        }
        InventoryPayload::Content(content) => {
            append(&mut output, 0);
            append(&mut output, content.state_id);
            append(&mut output, MENU_SLOTS as i32);
            for slot in content.slots {
                append_stack(&mut output, slot);
            }
            append_stack(&mut output, content.carried);
        }
    }
    Ok(output)
}

/// Separate bounded content body for a caller-bound container identity.
/// This is neither an OpenScreen/menu binding nor connection/send authority.
/// Exactly46 positions cover the finite player/table projections; the caller
/// retains menu-specific roles. Negative/special container sentinels are outside
/// this narrow admission policy, even though the underlying primitive is signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerContentEnvelope {
    pub container_id: i32,
    pub content: ContainerContent,
}

/// Canonical container-ID VarInt, state-ID VarInt, exact46 optional stacks and
/// separate optional cursor, excluding packet ID/framing. Stack/component and
/// payload policies are identical to the existing finite inventory codec.
pub fn decode_container_content(
    payload: &[u8],
    limits: InventoryLimits,
) -> Result<ContainerContentEnvelope, InventoryCodecError> {
    policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut input = payload;
    let container_id = canonical(&mut input)?;
    if container_id < 0 {
        return Err(InventoryCodecError::Container);
    }
    let state_id = canonical(&mut input)?;
    if state_id < 0 {
        return Err(InventoryCodecError::State);
    }
    if canonical(&mut input)? != MENU_SLOTS as i32 {
        return Err(InventoryCodecError::SlotCount);
    }
    let mut slots = [None; MENU_SLOTS];
    for slot in &mut slots {
        *slot = stack(&mut input)?;
    }
    let carried = stack(&mut input)?;
    if !input.is_empty() {
        return Err(InventoryCodecError::TrailingPayload);
    }
    Ok(ContainerContentEnvelope {
        container_id,
        content: ContainerContent {
            state_id,
            slots,
            carried,
        },
    })
}

/// Validate every scalar/stack and complete size before one bounded reservation.
/// Container0 is byte-identical to the unchanged legacy Content encoding.
/// The envelope supplies no native packet ID, active-menu or replay permission.
pub fn encode_container_content(
    value: &ContainerContentEnvelope,
    limits: InventoryLimits,
) -> Result<Vec<u8>, InventoryCodecError> {
    policy(limits)?;
    if value.container_id < 0 {
        return Err(InventoryCodecError::Container);
    }
    let content = &value.content;
    if content.state_id < 0 {
        return Err(InventoryCodecError::State);
    }
    let mut size = encode_varint(value.container_id).1
        + encode_varint(content.state_id).1
        + encode_varint(MENU_SLOTS as i32).1
        + stack_size(content.carried)?;
    // Fixed46 slots and finite stack/VarInt sizes bound this sum independently
    // of attacker-controlled lengths; no unbounded list allocation is involved.
    for slot in content.slots {
        size += stack_size(slot)?;
    }
    if size > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| InventoryCodecError::AllocationCapacity)?;
    append(&mut output, value.container_id);
    append(&mut output, content.state_id);
    append(&mut output, MENU_SLOTS as i32);
    for slot in content.slots {
        append_stack(&mut output, slot);
    }
    append_stack(&mut output, content.carried);
    Ok(output)
}

fn vanilla_policy(limits: InventoryLimits) -> Result<(), InventoryCodecError> {
    if limits.maximum_payload_bytes == 0
        || limits.maximum_payload_bytes > VANILLA_EXTENDED_PAYLOAD_BYTES
    {
        return Err(InventoryCodecError::InvalidLimits);
    }
    Ok(())
}

/// Network NBT text component used by `minecraft:custom_name` (`6`), `minecraft:lore` (`11`),
/// and inline trim descriptions (`58`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextComponentNbt {
    Plain(String),
    Compound {
        text: String,
        color: Option<String>,
        bold: Option<bool>,
    },
    Rich(Box<TextComponentNode>),
    /// Structurally valid text roots with unsupported content or events.
    RawTag(Vec<u8>),
}

/// Either a registry reference (`VarInt(id + 1)`) or an inline direct value (`VarInt(0)` + payload).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryOrDirect<T> {
    Reference(i32),
    Direct(T),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrimMaterialDirect {
    pub palette_id: String,
    pub description: TextComponentNbt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrimPatternDirect {
    pub asset_id: String,
    pub description: TextComponentNbt,
    pub decal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmorTrimData {
    pub material: RegistryOrDirect<TrimMaterialDirect>,
    pub pattern: RegistryOrDirect<TrimPatternDirect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannerPatternDirect {
    pub asset_id: String,
    pub translation_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannerPatternLayerData {
    pub pattern: RegistryOrDirect<BannerPatternDirect>,
    pub color: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobEffectDetails {
    pub amplifier: i32,
    pub duration: i32,
    pub ambient: bool,
    pub show_particles: bool,
    pub show_icon: bool,
    pub hidden_effect: Option<Box<MobEffectDetails>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobEffectInstanceWire {
    pub effect_id: i32,
    pub details: MobEffectDetails,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PotionContentsData {
    pub potion_id: Option<i32>,
    pub custom_color: Option<i32>,
    pub custom_effects: Vec<MobEffectInstanceWire>,
    pub custom_name: Option<String>,
}

/// Supported MC 26.3 item data components (`assets/data_component.json` & `DataComponents.java`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemDataComponent {
    /// ID `3`: `minecraft:damage` (`VarInt >= 0`)
    Damage(u32),
    /// ID `6`: `minecraft:custom_name` (network NBT `Component`)
    CustomName(TextComponentNbt),
    /// ID `11`: `minecraft:lore` (`VarInt len <= 256` + network NBT `Component`s)
    Lore(Vec<TextComponentNbt>),
    /// ID `13`: `minecraft:enchantments` (`VarInt len` + `(enchantment_id, level)`)
    Enchantments(Vec<(i32, i32)>),
    /// ID `19`: `minecraft:repair_cost` (`VarInt >= 0`)
    RepairCost(u32),
    /// ID `45`: `minecraft:stored_enchantments` (`VarInt len` + `(enchantment_id, level)`)
    StoredEnchantments(Vec<(i32, i32)>),
    /// ID `47`: `minecraft:dyed_color` (`i32` BE RGB)
    DyedColor(i32),
    /// ID `51`: `minecraft:charged_projectiles` (`VarInt len <= 1024` + `ItemStackTemplate`s)
    ChargedProjectiles(Vec<VanillaItemStack>),
    /// ID `53`: `minecraft:potion_contents` (`PotionContents.STREAM_CODEC`)
    PotionContents(PotionContentsData),
    /// ID `58`: `minecraft:trim` (`ArmorTrim.STREAM_CODEC`)
    Trim(ArmorTrimData),
    /// ID `74`: `minecraft:banner_patterns` (`BannerPatternLayers.STREAM_CODEC`)
    BannerPatterns(Vec<BannerPatternLayerData>),
    /// ID `77`: `minecraft:container` (`VarInt len <= 256` + `Option<ItemStackTemplate>`s)
    Container(Vec<Option<VanillaItemStack>>),
    /// Structured-wire opaque round-trip for any of the remaining `110/122` MC 26.3
    /// `DataComponents` IDs (`0..=121`) using exact MC 26.3 `STREAM_CODEC` framing.
    Raw { component_id: i32, data: Vec<u8> },
}

impl ItemDataComponent {
    pub const fn component_id(&self) -> i32 {
        match self {
            Self::Damage(_) => DATA_COMPONENT_DAMAGE,
            Self::CustomName(_) => DATA_COMPONENT_CUSTOM_NAME,
            Self::Lore(_) => DATA_COMPONENT_LORE,
            Self::Enchantments(_) => DATA_COMPONENT_ENCHANTMENTS,
            Self::RepairCost(_) => DATA_COMPONENT_REPAIR_COST,
            Self::StoredEnchantments(_) => DATA_COMPONENT_STORED_ENCHANTMENTS,
            Self::DyedColor(_) => DATA_COMPONENT_DYED_COLOR,
            Self::ChargedProjectiles(_) => DATA_COMPONENT_CHARGED_PROJECTILES,
            Self::PotionContents(_) => DATA_COMPONENT_POTION_CONTENTS,
            Self::Trim(_) => DATA_COMPONENT_TRIM,
            Self::BannerPatterns(_) => DATA_COMPONENT_BANNER_PATTERNS,
            Self::Container(_) => DATA_COMPONENT_CONTAINER,
            Self::Raw { component_id, .. } => *component_id,
        }
    }

    pub const fn is_raw(&self) -> bool {
        matches!(self, Self::Raw { .. })
    }

    pub fn raw_varint(component_id: i32, value: i32) -> Result<Self, InventoryCodecError> {
        if !(0..VANILLA_DATA_COMPONENT_COUNT).contains(&component_id) || value < 0 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        let mut data = Vec::new();
        append(&mut data, value);
        Ok(Self::Raw { component_id, data })
    }

    pub fn max_stack_size(size: u8) -> Result<Self, InventoryCodecError> {
        if !(1..=VANILLA_MAXIMUM_STACK_COUNT).contains(&size) {
            return Err(InventoryCodecError::ComponentPatch);
        }
        Self::raw_varint(DATA_COMPONENT_MAX_STACK_SIZE, i32::from(size))
    }

    pub fn max_damage(max_damage: u32) -> Result<Self, InventoryCodecError> {
        let val = i32::try_from(max_damage).map_err(|_| InventoryCodecError::ComponentPatch)?;
        if val <= 0 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        Self::raw_varint(DATA_COMPONENT_MAX_DAMAGE, val)
    }

    pub const fn unbreakable() -> Self {
        Self::Raw {
            component_id: DATA_COMPONENT_UNBREAKABLE,
            data: Vec::new(),
        }
    }

    pub const fn glider() -> Self {
        Self::Raw {
            component_id: DATA_COMPONENT_GLIDER,
            data: Vec::new(),
        }
    }

    pub fn item_name(name: &TextComponentNbt) -> Result<Self, InventoryCodecError> {
        let mut data = Vec::new();
        append_text_nbt(&mut data, name)?;
        Ok(Self::Raw {
            component_id: DATA_COMPONENT_ITEM_NAME,
            data,
        })
    }

    pub fn enchantment_glint_override(glint: bool) -> Self {
        Self::Raw {
            component_id: DATA_COMPONENT_ENCHANTMENT_GLINT_OVERRIDE,
            data: vec![u8::from(glint)],
        }
    }

    pub fn food(
        nutrition: i32,
        saturation: f32,
        can_always_eat: bool,
    ) -> Result<Self, InventoryCodecError> {
        if nutrition < 0 || !saturation.is_finite() {
            return Err(InventoryCodecError::ComponentPatch);
        }
        let mut data = Vec::new();
        append(&mut data, nutrition);
        data.extend_from_slice(&saturation.to_be_bytes());
        data.push(u8::from(can_always_eat));
        Ok(Self::Raw {
            component_id: DATA_COMPONENT_FOOD,
            data,
        })
    }
}

/// Full MC 26.3 `ItemStack` (`ItemStack.OPTIONAL_STREAM_CODEC` / `ItemStackTemplate.STREAM_CODEC`)
/// supporting all 12 core survival data components.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanillaItemStack {
    pub count: u8,
    pub item_id: i32,
    pub added_components: Vec<ItemDataComponent>,
    pub removed_components: Vec<i32>,
}

impl From<InventoryStack> for VanillaItemStack {
    fn from(value: InventoryStack) -> Self {
        let mut added_components = Vec::new();
        if let Some(damage) = value.damage {
            added_components.push(ItemDataComponent::Damage(damage));
        }
        Self {
            count: value.count,
            item_id: value.item_id,
            added_components,
            removed_components: Vec::new(),
        }
    }
}

/// MC 26.3 `HashedStack` (`HashedStack.STREAM_CODEC`) used in `ServerboundContainerClickPacket`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedItemStack {
    pub item_id: i32,
    pub count: i32,
    pub added_components: Vec<(i32, u32)>,
    pub removed_components: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanillaContainerContent {
    pub container_id: i32,
    pub state_id: i32,
    pub slots: Vec<Option<VanillaItemStack>>,
    pub carried: Option<VanillaItemStack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanillaContainerSlot {
    pub container_id: i32,
    pub state_id: i32,
    pub slot: i16,
    pub stack: Option<VanillaItemStack>,
}

fn take_exact<'a>(input: &mut &'a [u8], count: usize) -> Result<&'a [u8], InventoryCodecError> {
    let bytes = input
        .get(..count)
        .ok_or(InventoryCodecError::Wire(WireError::Incomplete))?;
    *input = &input[count..];
    Ok(bytes)
}

fn read_bool(input: &mut &[u8]) -> Result<bool, InventoryCodecError> {
    match take_exact(input, 1)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(InventoryCodecError::ComponentPatch),
    }
}

fn read_i32_be(input: &mut &[u8]) -> Result<i32, InventoryCodecError> {
    let b = take_exact(input, 4)?;
    Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_u32_be(input: &mut &[u8]) -> Result<u32, InventoryCodecError> {
    let b = take_exact(input, 4)?;
    Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_utf8(input: &mut &[u8], max_bytes: usize) -> Result<String, InventoryCodecError> {
    let mut r = Reader::new(input);
    let s = r
        .string_utf8(StringLimits {
            maximum_bytes: max_bytes,
            maximum_utf16_units: max_bytes,
        })
        .map_err(InventoryCodecError::Wire)?;
    let out = s.to_owned();
    *input = r.remaining();
    Ok(out)
}

fn append_utf8(
    out: &mut Vec<u8>,
    value: &str,
    max_bytes: usize,
) -> Result<(), InventoryCodecError> {
    if value.len() > max_bytes {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let len = i32::try_from(value.len()).map_err(|_| InventoryCodecError::ComponentPatch)?;
    append(out, len);
    out.extend_from_slice(value.as_bytes());
    Ok(())
}

fn nbt_text_limits() -> NbtLimits {
    NbtLimits {
        maximum_bytes: VANILLA_EXTENDED_PAYLOAD_BYTES,
        maximum_depth: 16,
        maximum_tags: 1024,
        maximum_collection_length: 256,
        maximum_string_bytes: MAX_TEXT_BYTES,
    }
}

fn nbt_general_limits() -> NbtLimits {
    NbtLimits {
        maximum_bytes: VANILLA_EXTENDED_PAYLOAD_BYTES,
        maximum_depth: 32,
        maximum_tags: 4096,
        maximum_collection_length: 1024,
        maximum_string_bytes: MAX_TEXT_BYTES,
    }
}

fn append_text_nbt(out: &mut Vec<u8>, comp: &TextComponentNbt) -> Result<(), InventoryCodecError> {
    let component = match comp {
        TextComponentNbt::Plain(text) => TextComponentRef::Plain(text),
        TextComponentNbt::Compound { text, color, bold } => TextComponentRef::Compound {
            text,
            color: color.as_deref(),
            bold: *bold,
        },
        TextComponentNbt::Rich(node) => TextComponentRef::Rich(node),
        TextComponentNbt::RawTag(bytes) => return append_text_root(out, bytes),
    };
    let mut encoded = Vec::new();
    encode_component_ref(&mut encoded, component, 0)
        .map_err(|_| InventoryCodecError::ComponentPatch)?;
    append_text_root(out, &encoded)
}

fn append_text_root(out: &mut Vec<u8>, raw: &[u8]) -> Result<(), InventoryCodecError> {
    // Apply the same aggregate depth, tag and byte budgets in both directions.
    let parsed = parse_exact(raw, RootMode::UnnamedNetwork, nbt_text_limits())
        .map_err(|_| InventoryCodecError::ComponentPatch)?;
    if !matches!(parsed.tag_id, 0x08..=0x0a)
        || out.len().saturating_add(raw.len()) > VANILLA_EXTENDED_PAYLOAD_BYTES
    {
        return Err(InventoryCodecError::ComponentPatch);
    }
    out.extend_from_slice(raw);
    Ok(())
}

fn read_text_nbt(input: &mut &[u8]) -> Result<TextComponentNbt, InventoryCodecError> {
    let parsed = parse_prefix(input, RootMode::UnnamedNetwork, nbt_text_limits())
        .map_err(|_| InventoryCodecError::ComponentPatch)?;
    let component = match decode_component_root(parsed) {
        Ok(NbtTextComponent::Plain(text)) => TextComponentNbt::Plain(text),
        Ok(NbtTextComponent::Compound { text, color, bold }) => {
            TextComponentNbt::Compound { text, color, bold }
        }
        Ok(NbtTextComponent::Rich(node)) => TextComponentNbt::Rich(node),
        Err(MultiplayerPacketError::InvalidUtf8) => {
            return Err(InventoryCodecError::ComponentPatch);
        }
        Err(_) if matches!(parsed.tag_id, 0x09 | 0x0a) => {
            TextComponentNbt::RawTag(input[..parsed.consumed].to_vec())
        }
        Err(_) => return Err(InventoryCodecError::ComponentPatch),
    };
    *input = &input[parsed.consumed..];
    Ok(component)
}

fn append_enchantments(
    out: &mut Vec<u8>,
    entries: &[(i32, i32)],
) -> Result<(), InventoryCodecError> {
    if entries.len() > MAX_COMPONENT_ENTRIES {
        return Err(InventoryCodecError::ComponentPatch);
    }
    append(out, entries.len() as i32);
    for &(ench_id, level) in entries {
        if ench_id < 0 || !(0..=255).contains(&level) {
            return Err(InventoryCodecError::ComponentPatch);
        }
        append(out, ench_id);
        append(out, level);
    }
    Ok(())
}

fn read_enchantments(input: &mut &[u8]) -> Result<Vec<(i32, i32)>, InventoryCodecError> {
    let len =
        usize::try_from(canonical(input)?).map_err(|_| InventoryCodecError::ComponentPatch)?;
    if len > MAX_COMPONENT_ENTRIES {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let mut entries = Vec::with_capacity(len);
    for _ in 0..len {
        let ench_id = canonical(input)?;
        let level = canonical(input)?;
        if ench_id < 0 || !(0..=255).contains(&level) {
            return Err(InventoryCodecError::ComponentPatch);
        }
        entries.push((ench_id, level));
    }
    Ok(entries)
}

fn append_effect_details(
    out: &mut Vec<u8>,
    details: &MobEffectDetails,
    depth: usize,
) -> Result<(), InventoryCodecError> {
    if depth > MAX_EFFECT_HIDE_DEPTH || details.amplifier < 0 || details.amplifier > 255 {
        return Err(InventoryCodecError::ComponentPatch);
    }
    append(out, details.amplifier);
    append(out, details.duration);
    out.push(u8::from(details.ambient));
    out.push(u8::from(details.show_particles));
    out.push(u8::from(details.show_icon));
    match &details.hidden_effect {
        None => out.push(0),
        Some(hidden) => {
            out.push(1);
            append_effect_details(out, hidden, depth + 1)?;
        }
    }
    Ok(())
}

fn read_effect_details(
    input: &mut &[u8],
    depth: usize,
) -> Result<MobEffectDetails, InventoryCodecError> {
    if depth > MAX_EFFECT_HIDE_DEPTH {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let amplifier = canonical(input)?;
    if !(0..=255).contains(&amplifier) {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let duration = canonical(input)?;
    let ambient = read_bool(input)?;
    let show_particles = read_bool(input)?;
    let show_icon = read_bool(input)?;
    let hidden_effect = if read_bool(input)? {
        Some(Box::new(read_effect_details(input, depth + 1)?))
    } else {
        None
    };
    Ok(MobEffectDetails {
        amplifier,
        duration,
        ambient,
        show_particles,
        show_icon,
        hidden_effect,
    })
}

fn append_component(
    out: &mut Vec<u8>,
    component: &ItemDataComponent,
    depth: usize,
) -> Result<(), InventoryCodecError> {
    append(out, component.component_id());
    match component {
        ItemDataComponent::Damage(d) => {
            if *d > i32::MAX as u32 {
                return Err(InventoryCodecError::ComponentPatch);
            }
            append(out, *d as i32);
        }
        ItemDataComponent::CustomName(comp) => append_text_nbt(out, comp)?,
        ItemDataComponent::Lore(lines) => {
            if lines.len() > MAX_COMPONENT_ENTRIES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            append(out, lines.len() as i32);
            for line in lines {
                append_text_nbt(out, line)?;
            }
        }
        ItemDataComponent::Enchantments(entries)
        | ItemDataComponent::StoredEnchantments(entries) => {
            append_enchantments(out, entries)?;
        }
        ItemDataComponent::RepairCost(cost) => {
            if *cost > i32::MAX as u32 {
                return Err(InventoryCodecError::ComponentPatch);
            }
            append(out, *cost as i32);
        }
        ItemDataComponent::DyedColor(rgb) => {
            out.extend_from_slice(&rgb.to_be_bytes());
        }
        ItemDataComponent::ChargedProjectiles(items) => {
            if depth >= MAX_NESTED_STACK_DEPTH || items.len() > MAX_CHARGED_PROJECTILES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            append(out, items.len() as i32);
            for item in items {
                append_vanilla_template_inner(out, item, depth + 1)?;
            }
        }
        ItemDataComponent::PotionContents(potion) => {
            match potion.potion_id {
                None => out.push(0),
                Some(id) => {
                    if id < 0 {
                        return Err(InventoryCodecError::ComponentPatch);
                    }
                    out.push(1);
                    append(out, id);
                }
            }
            match potion.custom_color {
                None => out.push(0),
                Some(rgb) => {
                    out.push(1);
                    out.extend_from_slice(&rgb.to_be_bytes());
                }
            }
            if potion.custom_effects.len() > MAX_COMPONENT_ENTRIES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            append(out, potion.custom_effects.len() as i32);
            for eff in &potion.custom_effects {
                if eff.effect_id < 0 {
                    return Err(InventoryCodecError::ComponentPatch);
                }
                append(out, eff.effect_id);
                append_effect_details(out, &eff.details, 0)?;
            }
            match &potion.custom_name {
                None => out.push(0),
                Some(name) => {
                    out.push(1);
                    append_utf8(out, name, 256)?;
                }
            }
        }
        ItemDataComponent::Trim(trim) => {
            match &trim.material {
                RegistryOrDirect::Reference(id) => {
                    if *id < 0 {
                        return Err(InventoryCodecError::ComponentPatch);
                    }
                    append(out, id + 1);
                }
                RegistryOrDirect::Direct(mat) => {
                    append(out, 0);
                    append_utf8(out, &mat.palette_id, 256)?;
                    append_text_nbt(out, &mat.description)?;
                }
            }
            match &trim.pattern {
                RegistryOrDirect::Reference(id) => {
                    if *id < 0 {
                        return Err(InventoryCodecError::ComponentPatch);
                    }
                    append(out, id + 1);
                }
                RegistryOrDirect::Direct(pat) => {
                    append(out, 0);
                    append_utf8(out, &pat.asset_id, 256)?;
                    append_text_nbt(out, &pat.description)?;
                    out.push(u8::from(pat.decal));
                }
            }
        }
        ItemDataComponent::BannerPatterns(layers) => {
            if layers.len() > MAX_COMPONENT_ENTRIES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            append(out, layers.len() as i32);
            for layer in layers {
                match &layer.pattern {
                    RegistryOrDirect::Reference(id) => {
                        if *id < 0 {
                            return Err(InventoryCodecError::ComponentPatch);
                        }
                        append(out, id + 1);
                    }
                    RegistryOrDirect::Direct(pat) => {
                        append(out, 0);
                        append_utf8(out, &pat.asset_id, 256)?;
                        append_utf8(out, &pat.translation_key, 256)?;
                    }
                }
                if layer.color > 15 {
                    return Err(InventoryCodecError::ComponentPatch);
                }
                append(out, i32::from(layer.color));
            }
        }
        ItemDataComponent::Container(items) => {
            if depth >= MAX_NESTED_STACK_DEPTH || items.len() > MAX_COMPONENT_ENTRIES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            append(out, items.len() as i32);
            for slot in items {
                match slot {
                    None => out.push(0),
                    Some(item) => {
                        out.push(1);
                        append_vanilla_template_inner(out, item, depth + 1)?;
                    }
                }
            }
        }
        ItemDataComponent::Raw { component_id, data } => {
            if !(0..VANILLA_DATA_COMPONENT_COUNT).contains(component_id)
                || data.len() > MAX_RAW_COMPONENT_BYTES
            {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let mut cursor = data.as_slice();
            skip_component_payload(*component_id, &mut cursor, depth)?;
            if !cursor.is_empty() {
                return Err(InventoryCodecError::ComponentPatch);
            }
            out.extend_from_slice(data);
        }
    }
    Ok(())
}

fn skip_f32_be(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    let bits = read_u32_be(input)?;
    if !f32::from_bits(bits).is_finite() {
        return Err(InventoryCodecError::ComponentPatch);
    }
    Ok(())
}

fn skip_f64_be(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    let b = take_exact(input, 8)?;
    let val = f64::from_bits(u64::from_be_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]));
    if !val.is_finite() {
        return Err(InventoryCodecError::ComponentPatch);
    }
    Ok(())
}

fn skip_nonneg_varint(input: &mut &[u8]) -> Result<i32, InventoryCodecError> {
    let val = canonical(input)?;
    if val < 0 {
        return Err(InventoryCodecError::ComponentPatch);
    }
    Ok(val)
}

fn skip_list_len(input: &mut &[u8], max_entries: usize) -> Result<usize, InventoryCodecError> {
    let len =
        usize::try_from(canonical(input)?).map_err(|_| InventoryCodecError::ComponentPatch)?;
    if len > max_entries {
        return Err(InventoryCodecError::ComponentPatch);
    }
    Ok(len)
}

fn skip_utf8(input: &mut &[u8], max_bytes: usize) -> Result<(), InventoryCodecError> {
    let _ = read_utf8(input, max_bytes)?;
    Ok(())
}

fn skip_nbt_tag(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    let parsed = parse_prefix(input, RootMode::UnnamedNetwork, nbt_general_limits())
        .map_err(|_| InventoryCodecError::ComponentPatch)?;
    let _ = take_exact(input, parsed.consumed)?;
    Ok(())
}

fn skip_compound_tag(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    let parsed = parse_prefix(input, RootMode::UnnamedNetwork, nbt_general_limits())
        .map_err(|_| InventoryCodecError::ComponentPatch)?;
    if parsed.tag_id != 0x0a {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let _ = take_exact(input, parsed.consumed)?;
    Ok(())
}

fn skip_holder_set(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    let raw = skip_nonneg_varint(input)?;
    if raw == 0 {
        skip_utf8(input, MAX_TEXT_BYTES)?;
    } else {
        let count = usize::try_from(raw - 1).map_err(|_| InventoryCodecError::ComponentPatch)?;
        if count > 4096 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        for _ in 0..count {
            let _ = skip_nonneg_varint(input)?;
        }
    }
    Ok(())
}

fn skip_sound_event_holder(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    let raw = skip_nonneg_varint(input)?;
    if raw == 0 {
        skip_utf8(input, 256)?;
        if read_bool(input)? {
            skip_f32_be(input)?;
        }
    }
    Ok(())
}

fn skip_consume_effect(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    match canonical(input)? {
        0 => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                let _ = skip_nonneg_varint(input)?;
                let _ = read_effect_details(input, 0)?;
            }
            skip_f32_be(input)?;
        }
        1 => skip_holder_set(input)?,
        2 => {}
        3 => {
            skip_f32_be(input)?;
            let _ = read_bool(input)?;
        }
        4 => skip_sound_event_holder(input)?,
        _ => return Err(InventoryCodecError::ComponentPatch),
    }
    Ok(())
}

fn skip_block_predicate(input: &mut &[u8], depth: usize) -> Result<(), InventoryCodecError> {
    if read_bool(input)? {
        skip_holder_set(input)?;
    }
    if read_bool(input)? {
        let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
        for _ in 0..len {
            skip_utf8(input, MAX_TEXT_BYTES)?;
            if read_bool(input)? {
                skip_utf8(input, MAX_TEXT_BYTES)?;
            } else {
                if read_bool(input)? {
                    skip_utf8(input, MAX_TEXT_BYTES)?;
                }
                if read_bool(input)? {
                    skip_utf8(input, MAX_TEXT_BYTES)?;
                }
            }
        }
    }
    if read_bool(input)? {
        skip_compound_tag(input)?;
    }
    // DataComponentMatchers: exact + partial
    if depth >= MAX_NESTED_STACK_DEPTH {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let exact_len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
    for _ in 0..exact_len {
        let _ = read_component(input, depth + 1)?;
    }
    let partial_len = skip_list_len(input, 64)?;
    for _ in 0..partial_len {
        let _is_predicate_type = read_bool(input)?;
        let _ = skip_nonneg_varint(input)?;
        skip_nbt_tag(input)?;
    }
    Ok(())
}

fn skip_firework_explosion(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    let _ = skip_nonneg_varint(input)?;
    for _ in 0..2 {
        let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
        for _ in 0..len {
            let _ = read_i32_be(input)?;
        }
    }
    let _ = read_bool(input)?;
    let _ = read_bool(input)?;
    Ok(())
}

fn skip_resolvable_int(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    if read_bool(input)? {
        let _ = read_i32_be(input)?;
    } else {
        skip_utf8(input, 256)?;
    }
    Ok(())
}

fn skip_resolvable_float(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    if read_bool(input)? {
        skip_f32_be(input)?;
    } else {
        skip_utf8(input, 256)?;
    }
    Ok(())
}

fn skip_game_profile_properties(input: &mut &[u8]) -> Result<(), InventoryCodecError> {
    let count = skip_list_len(input, 16)?;
    for _ in 0..count {
        skip_utf8(input, 64)?;
        skip_utf8(input, MAX_TEXT_BYTES)?;
        if read_bool(input)? {
            skip_utf8(input, 1024)?;
        }
    }
    Ok(())
}

fn skip_component_payload(
    comp_id: i32,
    input: &mut &[u8],
    depth: usize,
) -> Result<(), InventoryCodecError> {
    match comp_id {
        // Fallback `ByteBufCodecs.fromCodecWithRegistries` components (no `.networkSynchronized`).
        DATA_COMPONENT_CUSTOM_DATA
        | DATA_COMPONENT_INTANGIBLE_PROJECTILE
        | DATA_COMPONENT_MAP_DECORATIONS
        | DATA_COMPONENT_DEBUG_STICK_STATE
        | DATA_COMPONENT_RECIPES
        | DATA_COMPONENT_LOCK
        | DATA_COMPONENT_CONTAINER_LOOT => skip_nbt_tag(input)?,

        // Single non-negative VarInt (scalars, enum ordinals, holderRegistry IDs).
        DATA_COMPONENT_MAX_STACK_SIZE
        | DATA_COMPONENT_MAX_DAMAGE
        | DATA_COMPONENT_DAMAGE
        | DATA_COMPONENT_DAMAGE_TYPE
        | DATA_COMPONENT_RARITY
        | DATA_COMPONENT_REPAIR_COST
        | DATA_COMPONENT_ENCHANTABLE
        | DATA_COMPONENT_ADDITIONAL_TRADE_COST
        | DATA_COMPONENT_BLOCK_TRANSFORMER
        | DATA_COMPONENT_VILLAGER_FOOD
        | DATA_COMPONENT_DYE
        | DATA_COMPONENT_MAP_ID
        | DATA_COMPONENT_MAP_POST_PROCESSING
        | DATA_COMPONENT_OMINOUS_BOTTLE_AMPLIFIER
        | DATA_COMPONENT_BASE_COLOR
        | DATA_COMPONENT_VILLAGER_VARIANT..=DATA_COMPONENT_HORSE_VARIANT
        | DATA_COMPONENT_LLAMA_VARIANT..=DATA_COMPONENT_PROVIDES_POTTERY_PATTERN
        | DATA_COMPONENT_CUSHION_COLOR => {
            let _ = skip_nonneg_varint(input)?;
        }

        // Unit components (0 bytes).
        DATA_COMPONENT_UNBREAKABLE
        | DATA_COMPONENT_CREATIVE_SLOT_LOCK
        | DATA_COMPONENT_GLIDER
        | DATA_COMPONENT_WAXED => {}

        DATA_COMPONENT_USE_EFFECTS => {
            let _ = read_bool(input)?;
            let _ = read_bool(input)?;
            skip_f32_be(input)?;
        }
        DATA_COMPONENT_CUSTOM_NAME | DATA_COMPONENT_ITEM_NAME => {
            let _ = read_text_nbt(input)?;
        }
        DATA_COMPONENT_MINIMUM_ATTACK_CHARGE | DATA_COMPONENT_POTION_DURATION_SCALE => {
            skip_f32_be(input)?;
        }
        DATA_COMPONENT_ITEM_MODEL
        | DATA_COMPONENT_TOOLTIP_STYLE
        | DATA_COMPONENT_NOTE_BLOCK_SOUND => skip_utf8(input, MAX_TEXT_BYTES)?,
        DATA_COMPONENT_LORE => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                let _ = read_text_nbt(input)?;
            }
        }
        DATA_COMPONENT_ENCHANTMENTS | DATA_COMPONENT_STORED_ENCHANTMENTS => {
            let _ = read_enchantments(input)?;
        }
        DATA_COMPONENT_CAN_PLACE_ON | DATA_COMPONENT_CAN_BREAK => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                skip_block_predicate(input, depth)?;
            }
        }
        DATA_COMPONENT_ATTRIBUTE_MODIFIERS => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                let _ = skip_nonneg_varint(input)?;
                skip_utf8(input, MAX_TEXT_BYTES)?;
                skip_f64_be(input)?;
                let _ = skip_nonneg_varint(input)?;
                let _ = skip_nonneg_varint(input)?;
                if skip_nonneg_varint(input)? == 2 {
                    let _ = read_text_nbt(input)?;
                }
            }
        }
        DATA_COMPONENT_CUSTOM_MODEL_DATA => {
            let flen = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..flen {
                skip_f32_be(input)?;
            }
            let blen = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..blen {
                let _ = read_bool(input)?;
            }
            let slen = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..slen {
                skip_utf8(input, MAX_TEXT_BYTES)?;
            }
            let ilen = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..ilen {
                let _ = read_i32_be(input)?;
            }
        }
        DATA_COMPONENT_TOOLTIP_DISPLAY => {
            let _ = read_bool(input)?;
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                let _ = skip_nonneg_varint(input)?;
            }
        }
        DATA_COMPONENT_ENCHANTMENT_GLINT_OVERRIDE => {
            let _ = read_bool(input)?;
        }
        DATA_COMPONENT_FOOD => {
            let _ = skip_nonneg_varint(input)?;
            skip_f32_be(input)?;
            let _ = read_bool(input)?;
        }
        DATA_COMPONENT_CONSUMABLE => {
            skip_f32_be(input)?;
            let _ = skip_nonneg_varint(input)?;
            skip_sound_event_holder(input)?;
            let _ = read_bool(input)?;
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                skip_consume_effect(input)?;
            }
        }
        DATA_COMPONENT_USE_REMAINDER | DATA_COMPONENT_SULFUR_CUBE_CONTENT => {
            if depth >= MAX_NESTED_STACK_DEPTH {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let _ = read_vanilla_template_inner(input, depth + 1)?;
        }
        DATA_COMPONENT_USE_COOLDOWN => {
            skip_f32_be(input)?;
            if read_bool(input)? {
                skip_utf8(input, MAX_TEXT_BYTES)?;
            }
        }
        DATA_COMPONENT_DAMAGE_RESISTANT
        | DATA_COMPONENT_REPAIRABLE
        | DATA_COMPONENT_PROVIDES_BANNER_PATTERNS => skip_holder_set(input)?,
        DATA_COMPONENT_TOOL => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                skip_holder_set(input)?;
                if read_bool(input)? {
                    skip_f32_be(input)?;
                }
                if read_bool(input)? {
                    let _ = read_bool(input)?;
                }
            }
            skip_f32_be(input)?;
            let _ = skip_nonneg_varint(input)?;
            let _ = read_bool(input)?;
        }
        DATA_COMPONENT_WEAPON => {
            let _ = skip_nonneg_varint(input)?;
            skip_f32_be(input)?;
        }
        DATA_COMPONENT_ATTACK_RANGE => {
            for _ in 0..6 {
                skip_f32_be(input)?;
            }
        }
        DATA_COMPONENT_EQUIPPABLE => {
            let _ = skip_nonneg_varint(input)?;
            skip_sound_event_holder(input)?;
            if read_bool(input)? {
                skip_utf8(input, MAX_TEXT_BYTES)?;
            }
            if read_bool(input)? {
                skip_utf8(input, MAX_TEXT_BYTES)?;
            }
            if read_bool(input)? {
                skip_holder_set(input)?;
            }
            for _ in 0..5 {
                let _ = read_bool(input)?;
            }
            skip_sound_event_holder(input)?;
        }
        DATA_COMPONENT_DEATH_PROTECTION => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                skip_consume_effect(input)?;
            }
        }
        DATA_COMPONENT_BLOCKS_ATTACKS => {
            skip_f32_be(input)?;
            skip_f32_be(input)?;
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                skip_f32_be(input)?;
                if read_bool(input)? {
                    skip_holder_set(input)?;
                }
                skip_f32_be(input)?;
                skip_f32_be(input)?;
            }
            for _ in 0..3 {
                skip_f32_be(input)?;
            }
            if read_bool(input)? {
                skip_holder_set(input)?;
            }
            if read_bool(input)? {
                skip_sound_event_holder(input)?;
            }
            if read_bool(input)? {
                skip_sound_event_holder(input)?;
            }
        }
        DATA_COMPONENT_PIERCING_WEAPON => {
            let _ = read_bool(input)?;
            let _ = read_bool(input)?;
            if read_bool(input)? {
                skip_sound_event_holder(input)?;
            }
            if read_bool(input)? {
                skip_sound_event_holder(input)?;
            }
        }
        DATA_COMPONENT_KINETIC_WEAPON => {
            let _ = skip_nonneg_varint(input)?;
            let _ = skip_nonneg_varint(input)?;
            for _ in 0..3 {
                if read_bool(input)? {
                    let _ = skip_nonneg_varint(input)?;
                    skip_f32_be(input)?;
                    skip_f32_be(input)?;
                }
            }
            skip_f32_be(input)?;
            skip_f32_be(input)?;
            if read_bool(input)? {
                skip_sound_event_holder(input)?;
            }
            if read_bool(input)? {
                skip_sound_event_holder(input)?;
            }
        }
        DATA_COMPONENT_ATTACK_ANIMATION | DATA_COMPONENT_INTERACT_ANIMATION => {
            let _ = skip_nonneg_varint(input)?;
            let _ = skip_nonneg_varint(input)?;
        }
        DATA_COMPONENT_DYED_COLOR => {
            let _ = read_i32_be(input)?;
        }
        DATA_COMPONENT_CHARGED_PROJECTILES | DATA_COMPONENT_BUNDLE_CONTENTS => {
            if depth >= MAX_NESTED_STACK_DEPTH {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let len = skip_list_len(input, MAX_CHARGED_PROJECTILES)?;
            for _ in 0..len {
                let _ = read_vanilla_template_inner(input, depth + 1)?;
            }
        }
        DATA_COMPONENT_POTION_CONTENTS => {
            if read_bool(input)? {
                let _ = skip_nonneg_varint(input)?;
            }
            if read_bool(input)? {
                let _ = read_i32_be(input)?;
            }
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                let _ = skip_nonneg_varint(input)?;
                let _ = read_effect_details(input, 0)?;
            }
            if read_bool(input)? {
                skip_utf8(input, 256)?;
            }
        }
        DATA_COMPONENT_SUSPICIOUS_STEW_EFFECTS => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                let _ = skip_nonneg_varint(input)?;
                let _ = canonical(input)?;
            }
        }
        DATA_COMPONENT_WRITABLE_BOOK_CONTENT => {
            let len = skip_list_len(input, 100)?;
            for _ in 0..len {
                skip_utf8(input, 1024)?;
                if read_bool(input)? {
                    skip_utf8(input, 1024)?;
                }
            }
        }
        DATA_COMPONENT_WRITTEN_BOOK_CONTENT => {
            skip_utf8(input, 32)?;
            if read_bool(input)? {
                skip_utf8(input, 32)?;
            }
            skip_utf8(input, MAX_TEXT_BYTES)?;
            let _ = skip_nonneg_varint(input)?;
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                let _ = read_text_nbt(input)?;
                if read_bool(input)? {
                    let _ = read_text_nbt(input)?;
                }
            }
            let _ = read_bool(input)?;
        }
        DATA_COMPONENT_TRIM => {
            if skip_nonneg_varint(input)? == 0 {
                skip_utf8(input, 256)?;
                let _ = read_text_nbt(input)?;
            }
            if skip_nonneg_varint(input)? == 0 {
                skip_utf8(input, 256)?;
                let _ = read_text_nbt(input)?;
                let _ = read_bool(input)?;
            }
        }
        DATA_COMPONENT_ENTITY_DATA | DATA_COMPONENT_BLOCK_ENTITY_DATA => {
            let _ = skip_nonneg_varint(input)?;
            skip_compound_tag(input)?;
        }
        DATA_COMPONENT_BUCKET_ENTITY_DATA => {
            skip_compound_tag(input)?;
        }
        DATA_COMPONENT_INSTRUMENT => {
            if skip_nonneg_varint(input)? == 0 {
                skip_sound_event_holder(input)?;
                skip_f32_be(input)?;
                skip_f32_be(input)?;
                let _ = skip_nonneg_varint(input)?;
                let _ = read_text_nbt(input)?;
            }
        }
        DATA_COMPONENT_PROVIDES_TRIM_MATERIAL => {
            if skip_nonneg_varint(input)? == 0 {
                skip_utf8(input, 256)?;
                let _ = read_text_nbt(input)?;
            }
        }
        DATA_COMPONENT_JUKEBOX_PLAYABLE => {
            if skip_nonneg_varint(input)? == 0 {
                skip_sound_event_holder(input)?;
                let _ = read_text_nbt(input)?;
                skip_f32_be(input)?;
                let _ = skip_nonneg_varint(input)?;
            }
        }
        DATA_COMPONENT_LODESTONE_TRACKER => {
            if read_bool(input)? {
                skip_utf8(input, MAX_TEXT_BYTES)?;
                let _ = take_exact(input, 8)?;
            }
            let _ = read_bool(input)?;
        }
        DATA_COMPONENT_FIREWORK_EXPLOSION => skip_firework_explosion(input)?,
        DATA_COMPONENT_FIREWORKS => {
            let _ = skip_nonneg_varint(input)?;
            let len = skip_list_len(input, 256)?;
            for _ in 0..len {
                skip_firework_explosion(input)?;
            }
        }
        DATA_COMPONENT_PROFILE => {
            if read_bool(input)? {
                let _ = take_exact(input, 16)?;
                skip_utf8(input, 16)?;
                skip_game_profile_properties(input)?;
            } else {
                if read_bool(input)? {
                    skip_utf8(input, 16)?;
                }
                if read_bool(input)? {
                    let _ = take_exact(input, 16)?;
                }
                skip_game_profile_properties(input)?;
            }
            for _ in 0..3 {
                if read_bool(input)? {
                    skip_utf8(input, MAX_TEXT_BYTES)?;
                }
            }
            if read_bool(input)? {
                let _ = read_bool(input)?;
            }
        }
        DATA_COMPONENT_BANNER_PATTERNS => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                if skip_nonneg_varint(input)? == 0 {
                    skip_utf8(input, 256)?;
                    skip_utf8(input, 256)?;
                }
                let color = canonical(input)?;
                if !(0..=15).contains(&color) {
                    return Err(InventoryCodecError::ComponentPatch);
                }
            }
        }
        DATA_COMPONENT_POT_DECORATIONS => {
            if depth >= MAX_NESTED_STACK_DEPTH {
                return Err(InventoryCodecError::ComponentPatch);
            }
            for _ in 0..4 {
                if read_bool(input)? {
                    let _ = read_vanilla_template_inner(input, depth + 1)?;
                }
            }
        }
        DATA_COMPONENT_CONTAINER => {
            if depth >= MAX_NESTED_STACK_DEPTH {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                if read_bool(input)? {
                    let _ = read_vanilla_template_inner(input, depth + 1)?;
                }
            }
        }
        DATA_COMPONENT_BLOCK_STATE => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                skip_utf8(input, MAX_TEXT_BYTES)?;
                skip_utf8(input, MAX_TEXT_BYTES)?;
            }
        }
        DATA_COMPONENT_BEES => {
            let len = skip_list_len(input, MAX_COMPONENT_ENTRIES)?;
            for _ in 0..len {
                let _ = skip_nonneg_varint(input)?;
                skip_compound_tag(input)?;
                let _ = skip_nonneg_varint(input)?;
                let _ = skip_nonneg_varint(input)?;
            }
        }
        DATA_COMPONENT_BREAK_SOUND => skip_sound_event_holder(input)?,
        DATA_COMPONENT_COMPOSTABLE => skip_resolvable_int(input)?,
        DATA_COMPONENT_COOKING_FUEL | DATA_COMPONENT_BREWING_FUEL => {
            skip_resolvable_int(input)?;
            skip_resolvable_float(input)?;
        }
        DATA_COMPONENT_MOB_VISIBILITY => {
            skip_holder_set(input)?;
            skip_f32_be(input)?;
        }
        DATA_COMPONENT_PAINTING_VARIANT => {
            if skip_nonneg_varint(input)? == 0 {
                let _ = skip_nonneg_varint(input)?;
                let _ = skip_nonneg_varint(input)?;
                skip_utf8(input, MAX_TEXT_BYTES)?;
                if read_bool(input)? {
                    let _ = read_text_nbt(input)?;
                }
                if read_bool(input)? {
                    let _ = read_text_nbt(input)?;
                }
            }
        }
        DATA_COMPONENT_SIGN_TEXT_FRONT | DATA_COMPONENT_SIGN_TEXT_BACK => {
            for _ in 0..4 {
                let _ = read_text_nbt(input)?;
            }
            if read_bool(input)? {
                for _ in 0..4 {
                    let _ = read_text_nbt(input)?;
                }
            }
            let _ = skip_nonneg_varint(input)?;
            let _ = read_bool(input)?;
        }
        _ => return Err(InventoryCodecError::ComponentPatch),
    }
    Ok(())
}

fn read_component(
    input: &mut &[u8],
    depth: usize,
) -> Result<ItemDataComponent, InventoryCodecError> {
    let comp_id = canonical(input)?;
    match comp_id {
        DATA_COMPONENT_DAMAGE => {
            let val = canonical(input)?;
            if val < 0 {
                return Err(InventoryCodecError::ComponentPatch);
            }
            Ok(ItemDataComponent::Damage(val as u32))
        }
        DATA_COMPONENT_CUSTOM_NAME => Ok(ItemDataComponent::CustomName(read_text_nbt(input)?)),
        DATA_COMPONENT_LORE => {
            let len = usize::try_from(canonical(input)?)
                .map_err(|_| InventoryCodecError::ComponentPatch)?;
            if len > MAX_COMPONENT_ENTRIES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let mut lines = Vec::with_capacity(len);
            for _ in 0..len {
                lines.push(read_text_nbt(input)?);
            }
            Ok(ItemDataComponent::Lore(lines))
        }
        DATA_COMPONENT_ENCHANTMENTS => {
            Ok(ItemDataComponent::Enchantments(read_enchantments(input)?))
        }
        DATA_COMPONENT_REPAIR_COST => {
            let val = canonical(input)?;
            if val < 0 {
                return Err(InventoryCodecError::ComponentPatch);
            }
            Ok(ItemDataComponent::RepairCost(val as u32))
        }
        DATA_COMPONENT_STORED_ENCHANTMENTS => Ok(ItemDataComponent::StoredEnchantments(
            read_enchantments(input)?,
        )),
        DATA_COMPONENT_DYED_COLOR => Ok(ItemDataComponent::DyedColor(read_i32_be(input)?)),
        DATA_COMPONENT_CHARGED_PROJECTILES => {
            if depth >= MAX_NESTED_STACK_DEPTH {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let len = usize::try_from(canonical(input)?)
                .map_err(|_| InventoryCodecError::ComponentPatch)?;
            if len > MAX_CHARGED_PROJECTILES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let mut items = Vec::with_capacity(len);
            for _ in 0..len {
                items.push(read_vanilla_template_inner(input, depth + 1)?);
            }
            Ok(ItemDataComponent::ChargedProjectiles(items))
        }
        DATA_COMPONENT_POTION_CONTENTS => {
            let potion_id = if read_bool(input)? {
                let id = canonical(input)?;
                if id < 0 {
                    return Err(InventoryCodecError::ComponentPatch);
                }
                Some(id)
            } else {
                None
            };
            let custom_color = if read_bool(input)? {
                Some(read_i32_be(input)?)
            } else {
                None
            };
            let eff_len = usize::try_from(canonical(input)?)
                .map_err(|_| InventoryCodecError::ComponentPatch)?;
            if eff_len > MAX_COMPONENT_ENTRIES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let mut custom_effects = Vec::with_capacity(eff_len);
            for _ in 0..eff_len {
                let effect_id = canonical(input)?;
                if effect_id < 0 {
                    return Err(InventoryCodecError::ComponentPatch);
                }
                let details = read_effect_details(input, 0)?;
                custom_effects.push(MobEffectInstanceWire { effect_id, details });
            }
            let custom_name = if read_bool(input)? {
                Some(read_utf8(input, 256)?)
            } else {
                None
            };
            Ok(ItemDataComponent::PotionContents(PotionContentsData {
                potion_id,
                custom_color,
                custom_effects,
                custom_name,
            }))
        }
        DATA_COMPONENT_TRIM => {
            let mat_raw = canonical(input)?;
            let material = if mat_raw == 0 {
                let palette_id = read_utf8(input, 256)?;
                let description = read_text_nbt(input)?;
                RegistryOrDirect::Direct(TrimMaterialDirect {
                    palette_id,
                    description,
                })
            } else if mat_raw > 0 {
                RegistryOrDirect::Reference(mat_raw - 1)
            } else {
                return Err(InventoryCodecError::ComponentPatch);
            };
            let pat_raw = canonical(input)?;
            let pattern = if pat_raw == 0 {
                let asset_id = read_utf8(input, 256)?;
                let description = read_text_nbt(input)?;
                let decal = read_bool(input)?;
                RegistryOrDirect::Direct(TrimPatternDirect {
                    asset_id,
                    description,
                    decal,
                })
            } else if pat_raw > 0 {
                RegistryOrDirect::Reference(pat_raw - 1)
            } else {
                return Err(InventoryCodecError::ComponentPatch);
            };
            Ok(ItemDataComponent::Trim(ArmorTrimData { material, pattern }))
        }
        DATA_COMPONENT_BANNER_PATTERNS => {
            let len = usize::try_from(canonical(input)?)
                .map_err(|_| InventoryCodecError::ComponentPatch)?;
            if len > MAX_COMPONENT_ENTRIES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let mut layers = Vec::with_capacity(len);
            for _ in 0..len {
                let pat_raw = canonical(input)?;
                let pattern = if pat_raw == 0 {
                    let asset_id = read_utf8(input, 256)?;
                    let translation_key = read_utf8(input, 256)?;
                    RegistryOrDirect::Direct(BannerPatternDirect {
                        asset_id,
                        translation_key,
                    })
                } else if pat_raw > 0 {
                    RegistryOrDirect::Reference(pat_raw - 1)
                } else {
                    return Err(InventoryCodecError::ComponentPatch);
                };
                let color_raw = canonical(input)?;
                if !(0..=15).contains(&color_raw) {
                    return Err(InventoryCodecError::ComponentPatch);
                }
                layers.push(BannerPatternLayerData {
                    pattern,
                    color: color_raw as u8,
                });
            }
            Ok(ItemDataComponent::BannerPatterns(layers))
        }
        DATA_COMPONENT_CONTAINER => {
            if depth >= MAX_NESTED_STACK_DEPTH {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let len = usize::try_from(canonical(input)?)
                .map_err(|_| InventoryCodecError::ComponentPatch)?;
            if len > MAX_COMPONENT_ENTRIES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let mut items = Vec::with_capacity(len);
            for _ in 0..len {
                if read_bool(input)? {
                    items.push(Some(read_vanilla_template_inner(input, depth + 1)?));
                } else {
                    items.push(None);
                }
            }
            Ok(ItemDataComponent::Container(items))
        }
        _ => {
            if !(0..VANILLA_DATA_COMPONENT_COUNT).contains(&comp_id) {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let start = *input;
            skip_component_payload(comp_id, input, depth)?;
            let consumed = start.len() - input.len();
            if consumed > MAX_RAW_COMPONENT_BYTES {
                return Err(InventoryCodecError::ComponentPatch);
            }
            Ok(ItemDataComponent::Raw {
                component_id: comp_id,
                data: start[..consumed].to_vec(),
            })
        }
    }
}

fn append_patch(
    out: &mut Vec<u8>,
    added: &[ItemDataComponent],
    removed: &[i32],
    depth: usize,
) -> Result<(), InventoryCodecError> {
    if added.len() > MAX_COMPONENT_ENTRIES || removed.len() > MAX_COMPONENT_ENTRIES {
        return Err(InventoryCodecError::ComponentPatch);
    }
    append(out, added.len() as i32);
    append(out, removed.len() as i32);
    for comp in added {
        append_component(out, comp, depth)?;
    }
    for &id in removed {
        if id < 0 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        append(out, id);
    }
    Ok(())
}

fn read_patch(
    input: &mut &[u8],
    depth: usize,
) -> Result<(Vec<ItemDataComponent>, Vec<i32>), InventoryCodecError> {
    let added_len =
        usize::try_from(canonical(input)?).map_err(|_| InventoryCodecError::ComponentPatch)?;
    let removed_len =
        usize::try_from(canonical(input)?).map_err(|_| InventoryCodecError::ComponentPatch)?;
    if added_len > MAX_COMPONENT_ENTRIES || removed_len > MAX_COMPONENT_ENTRIES {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let mut added = Vec::with_capacity(added_len);
    for _ in 0..added_len {
        added.push(read_component(input, depth)?);
    }
    let mut removed = Vec::with_capacity(removed_len);
    for _ in 0..removed_len {
        let id = canonical(input)?;
        if id < 0 {
            return Err(InventoryCodecError::ComponentPatch);
        }
        removed.push(id);
    }
    Ok((added, removed))
}

fn append_vanilla_template_inner(
    out: &mut Vec<u8>,
    stack: &VanillaItemStack,
    depth: usize,
) -> Result<(), InventoryCodecError> {
    if !(1..=VANILLA_MAXIMUM_STACK_COUNT).contains(&stack.count) {
        return Err(InventoryCodecError::StackCount);
    }
    if stack.item_id < 0 {
        return Err(InventoryCodecError::ItemId);
    }
    append(out, stack.item_id);
    append(out, i32::from(stack.count));
    append_patch(
        out,
        &stack.added_components,
        &stack.removed_components,
        depth,
    )
}

fn read_vanilla_template_inner(
    input: &mut &[u8],
    depth: usize,
) -> Result<VanillaItemStack, InventoryCodecError> {
    let item_id = canonical(input)?;
    if item_id < 0 {
        return Err(InventoryCodecError::ItemId);
    }
    let count = canonical(input)?;
    if !(1..=i32::from(VANILLA_MAXIMUM_STACK_COUNT)).contains(&count) {
        return Err(InventoryCodecError::StackCount);
    }
    let (added_components, removed_components) = read_patch(input, depth)?;
    Ok(VanillaItemStack {
        count: count as u8,
        item_id,
        added_components,
        removed_components,
    })
}

pub(crate) fn append_vanilla_optional_stack_to(
    out: &mut Vec<u8>,
    stack: Option<&VanillaItemStack>,
) -> Result<(), InventoryCodecError> {
    match stack {
        None => append(out, 0),
        Some(s) => {
            if !(1..=VANILLA_MAXIMUM_STACK_COUNT).contains(&s.count) {
                return Err(InventoryCodecError::StackCount);
            }
            if s.item_id < 0 {
                return Err(InventoryCodecError::ItemId);
            }
            append(out, i32::from(s.count));
            append(out, s.item_id);
            append_patch(out, &s.added_components, &s.removed_components, 0)?;
        }
    }
    Ok(())
}

pub(crate) fn read_vanilla_optional_stack_from(
    input: &mut &[u8],
) -> Result<Option<VanillaItemStack>, InventoryCodecError> {
    let count = canonical(input)?;
    if count == 0 {
        return Ok(None);
    }
    if !(1..=i32::from(VANILLA_MAXIMUM_STACK_COUNT)).contains(&count) {
        return Err(InventoryCodecError::StackCount);
    }
    let item_id = canonical(input)?;
    if item_id < 0 {
        return Err(InventoryCodecError::ItemId);
    }
    let (added_components, removed_components) = read_patch(input, 0)?;
    Ok(Some(VanillaItemStack {
        count: count as u8,
        item_id,
        added_components,
        removed_components,
    }))
}

pub(crate) fn append_vanilla_template_to(
    out: &mut Vec<u8>,
    stack: &VanillaItemStack,
) -> Result<(), InventoryCodecError> {
    append_vanilla_template_inner(out, stack, 0)
}

pub(crate) fn read_vanilla_template_from(
    input: &mut &[u8],
) -> Result<VanillaItemStack, InventoryCodecError> {
    read_vanilla_template_inner(input, 0)
}

pub(crate) fn append_vanilla_exact_predicate_to(
    out: &mut Vec<u8>,
    expected: &[ItemDataComponent],
) -> Result<(), InventoryCodecError> {
    if expected.len() > MAX_COMPONENT_ENTRIES {
        return Err(InventoryCodecError::ComponentPatch);
    }
    append(out, expected.len() as i32);
    for component in expected {
        append_component(out, component, 0)?;
    }
    Ok(())
}

pub(crate) fn read_vanilla_exact_predicate_from(
    input: &mut &[u8],
) -> Result<Vec<ItemDataComponent>, InventoryCodecError> {
    let len =
        usize::try_from(canonical(input)?).map_err(|_| InventoryCodecError::ComponentPatch)?;
    if len > MAX_COMPONENT_ENTRIES {
        return Err(InventoryCodecError::ComponentPatch);
    }
    let mut expected = Vec::with_capacity(len);
    for _ in 0..len {
        expected.push(read_component(input, 0)?);
    }
    Ok(expected)
}

/// Encodes an `ItemStack.OPTIONAL_STREAM_CODEC` payload with full MC 26.3 data components.
pub fn encode_vanilla_optional_stack(
    stack: Option<&VanillaItemStack>,
    limits: InventoryLimits,
) -> Result<Vec<u8>, InventoryCodecError> {
    vanilla_policy(limits)?;
    let mut out = Vec::new();
    append_vanilla_optional_stack_to(&mut out, stack)?;
    if out.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    Ok(out)
}

/// Decodes an `ItemStack.OPTIONAL_STREAM_CODEC` payload with full MC 26.3 data components.
pub fn decode_vanilla_optional_stack(
    payload: &[u8],
    limits: InventoryLimits,
) -> Result<Option<VanillaItemStack>, InventoryCodecError> {
    vanilla_policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut input = payload;
    let stack = read_vanilla_optional_stack_from(&mut input)?;
    if !input.is_empty() {
        return Err(InventoryCodecError::TrailingPayload);
    }
    Ok(stack)
}

pub fn encode_vanilla_container_content(
    value: &VanillaContainerContent,
    limits: InventoryLimits,
) -> Result<Vec<u8>, InventoryCodecError> {
    vanilla_policy(limits)?;
    if value.container_id < 0 {
        return Err(InventoryCodecError::Container);
    }
    if value.state_id < 0 {
        return Err(InventoryCodecError::State);
    }
    if value.slots.len() > 256 {
        return Err(InventoryCodecError::SlotCount);
    }
    let mut out = Vec::new();
    append(&mut out, value.container_id);
    append(&mut out, value.state_id);
    append(&mut out, value.slots.len() as i32);
    for slot in &value.slots {
        append_vanilla_optional_stack_to(&mut out, slot.as_ref())?;
    }
    append_vanilla_optional_stack_to(&mut out, value.carried.as_ref())?;
    if out.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    Ok(out)
}

pub fn decode_vanilla_container_content(
    payload: &[u8],
    limits: InventoryLimits,
) -> Result<VanillaContainerContent, InventoryCodecError> {
    vanilla_policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut input = payload;
    let container_id = canonical(&mut input)?;
    if container_id < 0 {
        return Err(InventoryCodecError::Container);
    }
    let state_id = canonical(&mut input)?;
    if state_id < 0 {
        return Err(InventoryCodecError::State);
    }
    let slot_count =
        usize::try_from(canonical(&mut input)?).map_err(|_| InventoryCodecError::SlotCount)?;
    if slot_count > 256 {
        return Err(InventoryCodecError::SlotCount);
    }
    let mut slots = Vec::with_capacity(slot_count);
    for _ in 0..slot_count {
        slots.push(read_vanilla_optional_stack_from(&mut input)?);
    }
    let carried = read_vanilla_optional_stack_from(&mut input)?;
    if !input.is_empty() {
        return Err(InventoryCodecError::TrailingPayload);
    }
    Ok(VanillaContainerContent {
        container_id,
        state_id,
        slots,
        carried,
    })
}

pub fn encode_vanilla_container_slot(
    value: &VanillaContainerSlot,
    limits: InventoryLimits,
) -> Result<Vec<u8>, InventoryCodecError> {
    vanilla_policy(limits)?;
    if value.state_id < 0 {
        return Err(InventoryCodecError::State);
    }
    if value.slot < -1 || value.slot > 255 {
        return Err(InventoryCodecError::Slot);
    }
    let mut out = Vec::new();
    append(&mut out, value.container_id);
    append(&mut out, value.state_id);
    out.extend_from_slice(&value.slot.to_be_bytes());
    append_vanilla_optional_stack_to(&mut out, value.stack.as_ref())?;
    if out.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    Ok(out)
}

pub fn decode_vanilla_container_slot(
    payload: &[u8],
    limits: InventoryLimits,
) -> Result<VanillaContainerSlot, InventoryCodecError> {
    vanilla_policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut input = payload;
    let container_id = canonical(&mut input)?;
    let state_id = canonical(&mut input)?;
    if state_id < 0 {
        return Err(InventoryCodecError::State);
    }
    let slot_bytes = take_exact(&mut input, 2)?;
    let slot = i16::from_be_bytes([slot_bytes[0], slot_bytes[1]]);
    if !(-1..=255).contains(&slot) {
        return Err(InventoryCodecError::Slot);
    }
    let stack = read_vanilla_optional_stack_from(&mut input)?;
    if !input.is_empty() {
        return Err(InventoryCodecError::TrailingPayload);
    }
    Ok(VanillaContainerSlot {
        container_id,
        state_id,
        slot,
        stack,
    })
}

/// Encodes `HashedStack.STREAM_CODEC` (`Optional<ActualItem>` with `HashedPatchMap`).
pub fn encode_hashed_stack(
    value: Option<&HashedItemStack>,
    limits: InventoryLimits,
) -> Result<Vec<u8>, InventoryCodecError> {
    vanilla_policy(limits)?;
    let mut out = Vec::new();
    match value {
        None => out.push(0),
        Some(item) => {
            if item.item_id < 0 {
                return Err(InventoryCodecError::ItemId);
            }
            if !(1..=i32::from(VANILLA_MAXIMUM_STACK_COUNT)).contains(&item.count) {
                return Err(InventoryCodecError::StackCount);
            }
            if item.added_components.len() > MAX_COMPONENT_ENTRIES
                || item.removed_components.len() > MAX_COMPONENT_ENTRIES
            {
                return Err(InventoryCodecError::ComponentPatch);
            }
            out.push(1);
            append(&mut out, item.item_id);
            append(&mut out, item.count);
            append(&mut out, item.added_components.len() as i32);
            for &(comp_id, hash) in &item.added_components {
                if comp_id < 0 {
                    return Err(InventoryCodecError::ComponentPatch);
                }
                append(&mut out, comp_id);
                out.extend_from_slice(&hash.to_be_bytes());
            }
            append(&mut out, item.removed_components.len() as i32);
            for &comp_id in &item.removed_components {
                if comp_id < 0 {
                    return Err(InventoryCodecError::ComponentPatch);
                }
                append(&mut out, comp_id);
            }
        }
    }
    if out.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    Ok(out)
}

/// Decodes `HashedStack.STREAM_CODEC` (`Optional<ActualItem>` with `HashedPatchMap`).
pub fn decode_hashed_stack(
    payload: &[u8],
    limits: InventoryLimits,
) -> Result<Option<HashedItemStack>, InventoryCodecError> {
    vanilla_policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(InventoryCodecError::PayloadLimit);
    }
    let mut input = payload;
    let present = read_bool(&mut input)?;
    let result = if !present {
        None
    } else {
        let item_id = canonical(&mut input)?;
        if item_id < 0 {
            return Err(InventoryCodecError::ItemId);
        }
        let count = canonical(&mut input)?;
        if !(1..=i32::from(VANILLA_MAXIMUM_STACK_COUNT)).contains(&count) {
            return Err(InventoryCodecError::StackCount);
        }
        let added_len = usize::try_from(canonical(&mut input)?)
            .map_err(|_| InventoryCodecError::ComponentPatch)?;
        if added_len > MAX_COMPONENT_ENTRIES {
            return Err(InventoryCodecError::ComponentPatch);
        }
        let mut added_components = Vec::with_capacity(added_len);
        for _ in 0..added_len {
            let comp_id = canonical(&mut input)?;
            if comp_id < 0 {
                return Err(InventoryCodecError::ComponentPatch);
            }
            let hash = read_u32_be(&mut input)?;
            added_components.push((comp_id, hash));
        }
        let removed_len = usize::try_from(canonical(&mut input)?)
            .map_err(|_| InventoryCodecError::ComponentPatch)?;
        if removed_len > MAX_COMPONENT_ENTRIES {
            return Err(InventoryCodecError::ComponentPatch);
        }
        let mut removed_components = Vec::with_capacity(removed_len);
        for _ in 0..removed_len {
            let comp_id = canonical(&mut input)?;
            if comp_id < 0 {
                return Err(InventoryCodecError::ComponentPatch);
            }
            removed_components.push(comp_id);
        }
        Some(HashedItemStack {
            item_id,
            count,
            added_components,
            removed_components,
        })
    };
    if !input.is_empty() {
        return Err(InventoryCodecError::TrailingPayload);
    }
    Ok(result)
}

#[cfg(test)]
mod vanilla_component_tests {
    use super::*;

    #[test]
    fn rich_names_lore_and_trim_roundtrip() -> Result<(), InventoryCodecError> {
        use crate::multiplayer_packets::{TextClickEvent, TextHoverEvent, TextTranslationArg};

        let name = TextComponentNbt::Rich(Box::new(TextComponentNode {
            translate: Some("item.ironleaf.test".into()),
            fallback: Some("%s × %s".into()),
            with: vec![
                TextTranslationArg::String("A\0🌱".into()),
                TextTranslationArg::Int(3),
            ],
            extra: vec![
                NbtTextComponent::literal(" "),
                NbtTextComponent::keybind("key.jump"),
            ],
            color: Some("#55ffaa".into()),
            shadow_color: Some(-123),
            bold: Some(false),
            italic: Some(true),
            underlined: Some(true),
            strikethrough: Some(false),
            obfuscated: Some(false),
            insertion: Some("insert".into()),
            font: Some("minecraft:default".into()),
            click_event: Some(TextClickEvent::SuggestCommand("/help".into())),
            hover_event: Some(TextHoverEvent::ShowText(Box::new(
                NbtTextComponent::translate("tooltip.ironleaf.test"),
            ))),
            ..Default::default()
        }));
        let line = TextComponentNbt::Rich(Box::new(TextComponentNode {
            text: Some("Details".into()),
            click_event: Some(TextClickEvent::Custom {
                id: "ironleaf:test".into(),
                payload: Some(vec![3, 0, 0, 0, 7]),
            }),
            hover_event: Some(TextHoverEvent::ShowItem {
                id: "minecraft:stone".into(),
                count: Some(2),
                components: Some(vec![10, 0]),
            }),
            ..Default::default()
        }));
        let stack = VanillaItemStack {
            count: 1,
            item_id: 100,
            added_components: vec![
                ItemDataComponent::CustomName(name.clone()),
                ItemDataComponent::Lore(vec![line, TextComponentNbt::Plain("tail".into())]),
                ItemDataComponent::Trim(ArmorTrimData {
                    material: RegistryOrDirect::Direct(TrimMaterialDirect {
                        palette_id: "iron".into(),
                        description: name,
                    }),
                    pattern: RegistryOrDirect::Reference(0),
                }),
            ],
            removed_components: vec![],
        };
        let limits = InventoryLimits::vanilla_extended();
        let bytes = encode_vanilla_optional_stack(Some(&stack), limits)?;
        assert_eq!(decode_vanilla_optional_stack(&bytes, limits)?, Some(stack));
        Ok(())
    }

    #[test]
    fn externally_ordered_style_and_events_decode() -> Result<(), InventoryCodecError> {
        use crate::multiplayer_packets::{TextClickEvent, TextHoverEvent};
        let mut raw = b"\x0a\x01\0\x06italic\x00\
            \x0a\0\x0bclick_event\x03\0\x04page\0\0\0\x02\
            \x08\0\x06action\0\x0bchange_page\0\
            \x0a\0\x0bhover_event\x08\0\x06action\0\x09show_text\
            \x08\0\x05value\0\x03tip\0\
            \x08\0\x04text\0\x04book\0"
            .as_slice();
        let expected = TextComponentNode {
            text: Some("book".into()),
            italic: Some(false),
            click_event: Some(TextClickEvent::ChangePage(2)),
            hover_event: Some(TextHoverEvent::ShowText(Box::new(
                NbtTextComponent::literal("tip"),
            ))),
            ..Default::default()
        };
        assert_eq!(
            read_text_nbt(&mut raw)?,
            TextComponentNbt::Rich(Box::new(expected))
        );
        assert!(raw.is_empty());
        Ok(())
    }

    #[test]
    fn text_root_boundaries_and_unknown_fields() -> Result<(), InventoryCodecError> {
        let mut list = b"\x09\x08\0\0\0\x02\0\x01a\0\x01b\xff".as_slice();
        let expected = TextComponentNode {
            text: Some("a".into()),
            extra: vec![NbtTextComponent::literal("b")],
            ..Default::default()
        };
        assert_eq!(
            read_text_nbt(&mut list)?,
            TextComponentNbt::Rich(Box::new(expected))
        );
        assert_eq!(list, &[0xff]);

        for raw in [
            b"\x0a\x08\0\x04text\0\x01a\x01\0\x03new\x01\0".as_slice(),
            b"\x0a\x08\0\x04text\0\x01a\x08\0\x04text\0\x01b\0",
            b"\x0a\x08\0\x04text\0\x01a\x0a\0\x0bclick_event\x08\0\x06action\0\x03new\0\0",
        ] {
            let mut input = raw;
            let component = read_text_nbt(&mut input)?;
            assert!(input.is_empty());
            assert_eq!(component, TextComponentNbt::RawTag(raw.to_vec()));
            let mut out = Vec::new();
            append_text_nbt(&mut out, &component)?;
            assert_eq!(out, raw);
        }
        for raw in [
            b"\x0a\x08\0\x04text\0\x01a".as_slice(),
            b"\x09\x08\0\0\x01\x01",
            b"\x08\0\x01\xff",
            b"\x0a\x08\0\x04text\0\x01\xff\0",
            b"\x03\0\0\0\0",
        ] {
            let mut input = raw;
            assert!(read_text_nbt(&mut input).is_err());
            assert_eq!(input, raw);
        }
        Ok(())
    }

    // Two components in list form. The first already has its own extra list.
    fn component_list_with_extras(count: i32) -> Vec<u8> {
        let mut raw = b"\x09\x0a\0\0\0\x02\x08\0\x04text\0\x01a\x09\0\x05extra\x08".to_vec();
        raw.extend_from_slice(&count.to_be_bytes());
        for _ in 0..count {
            raw.extend_from_slice(b"\0\x01x");
        }
        raw.extend_from_slice(b"\0\x08\0\x04text\0\x01b\0");
        raw
    }

    #[test]
    fn component_list_at_flattened_limit_stays_rich() -> Result<(), InventoryCodecError> {
        let raw = component_list_with_extras(255);
        let component = read_text_nbt(&mut raw.as_slice())?;
        let TextComponentNbt::Rich(node) = &component else {
            return Err(InventoryCodecError::ComponentPatch);
        };
        assert_eq!(node.extra.len(), 256);
        assert_eq!(node.extra[0].text(), "x");
        assert_eq!(node.extra[255].text(), "b");
        let mut encoded = Vec::new();
        append_text_nbt(&mut encoded, &component)?;
        assert_eq!(read_text_nbt(&mut encoded.as_slice())?, component);
        Ok(())
    }

    #[test]
    fn flattened_extra_overflow_preserves_entire_custom_name() -> Result<(), InventoryCodecError> {
        let list = component_list_with_extras(256);
        let mut nested = b"\x0a\x08\0\x04text\0\x04book\x0a\0\x0bhover_event\
            \x08\0\x06action\0\x09show_text\x09\0\x05value"
            .to_vec();
        nested.extend_from_slice(&list[1..]);
        nested.extend_from_slice(&[0, 0]);

        let limits = InventoryLimits::vanilla_extended();
        for root in [list, nested] {
            let stack = VanillaItemStack {
                count: 1,
                item_id: 100,
                added_components: vec![
                    ItemDataComponent::CustomName(TextComponentNbt::RawTag(root)),
                    ItemDataComponent::RepairCost(3),
                ],
                removed_components: vec![],
            };
            let wire = encode_vanilla_optional_stack(Some(&stack), limits)?;
            let decoded = decode_vanilla_optional_stack(&wire, limits)?;
            assert_eq!(
                encode_vanilla_optional_stack(decoded.as_ref(), limits)?,
                wire
            );
            assert_eq!(decoded, Some(stack));
        }
        Ok(())
    }

    #[test]
    fn reject_oversized_or_invalid_rich_text_before_append() {
        for node in [
            TextComponentNode {
                text: Some("a".into()),
                translate: Some("b".into()),
                ..Default::default()
            },
            TextComponentNode {
                text: Some("a".into()),
                extra: vec![NbtTextComponent::literal("b"); 257],
                ..Default::default()
            },
            TextComponentNode {
                text: Some("a".into()),
                extra: vec![NbtTextComponent::literal("b".repeat(24_000)); 3],
                ..Default::default()
            },
        ] {
            let mut out = vec![1];
            assert!(append_text_nbt(&mut out, &TextComponentNbt::Rich(Box::new(node))).is_err());
            assert_eq!(out, [1]);
        }
    }

    #[test]
    fn vanilla_stack_with_all_12_components_roundtrips() -> Result<(), InventoryCodecError> {
        let limits = InventoryLimits::vanilla_extended();
        let stack = VanillaItemStack {
            count: 1,
            item_id: 1037,
            added_components: vec![
                ItemDataComponent::Damage(17),
                ItemDataComponent::CustomName(TextComponentNbt::Compound {
                    text: "Excalibur".to_owned(),
                    color: Some("aqua".to_owned()),
                    bold: Some(true),
                }),
                ItemDataComponent::Lore(vec![
                    TextComponentNbt::Plain("Line 1".to_owned()),
                    TextComponentNbt::Plain("Line 2".to_owned()),
                ]),
                ItemDataComponent::Enchantments(vec![(16, 5), (20, 2)]),
                ItemDataComponent::RepairCost(3),
                ItemDataComponent::StoredEnchantments(vec![(33, 1)]),
                ItemDataComponent::DyedColor(0x3F_76_E4),
                ItemDataComponent::ChargedProjectiles(vec![VanillaItemStack {
                    count: 1,
                    item_id: 900,
                    added_components: Vec::new(),
                    removed_components: Vec::new(),
                }]),
                ItemDataComponent::PotionContents(PotionContentsData {
                    potion_id: Some(34),
                    custom_color: Some(0xFF00AA),
                    custom_effects: vec![MobEffectInstanceWire {
                        effect_id: 4,
                        details: MobEffectDetails {
                            amplifier: 1,
                            duration: 600,
                            ambient: false,
                            show_particles: true,
                            show_icon: true,
                            hidden_effect: None,
                        },
                    }],
                    custom_name: Some("elixir".to_owned()),
                }),
                ItemDataComponent::Trim(ArmorTrimData {
                    material: RegistryOrDirect::Reference(2),
                    pattern: RegistryOrDirect::Reference(10),
                }),
                ItemDataComponent::BannerPatterns(vec![BannerPatternLayerData {
                    pattern: RegistryOrDirect::Reference(5),
                    color: 14,
                }]),
                ItemDataComponent::Container(vec![
                    None,
                    Some(VanillaItemStack {
                        count: 16,
                        item_id: 14,
                        added_components: Vec::new(),
                        removed_components: Vec::new(),
                    }),
                ]),
            ],
            removed_components: vec![DATA_COMPONENT_ENCHANTMENTS],
        };

        let bytes = encode_vanilla_optional_stack(Some(&stack), limits)?;
        let decoded = decode_vanilla_optional_stack(&bytes, limits)?;
        assert_eq!(decoded, Some(stack.clone()));

        let content = VanillaContainerContent {
            container_id: 2,
            state_id: 9,
            slots: vec![
                Some(stack.clone()),
                None,
                Some(
                    InventoryStack {
                        count: 64,
                        item_id: 14,
                        damage: None,
                    }
                    .into(),
                ),
            ],
            carried: None,
        };
        let cbytes = encode_vanilla_container_content(&content, limits)?;
        assert_eq!(decode_vanilla_container_content(&cbytes, limits)?, content);

        let hashed = HashedItemStack {
            item_id: 1037,
            count: 1,
            added_components: vec![
                (DATA_COMPONENT_DAMAGE, 0xDEAD_BEEF),
                (DATA_COMPONENT_TRIM, 42),
            ],
            removed_components: vec![DATA_COMPONENT_REPAIR_COST],
        };
        let hbytes = encode_hashed_stack(Some(&hashed), limits)?;
        assert_eq!(decode_hashed_stack(&hbytes, limits)?, Some(hashed));
        Ok(())
    }

    #[test]
    fn nbt_text_component_mutf8_roundtrips_nul_and_astral_emoji() -> Result<(), InventoryCodecError>
    {
        let sample = "\u{0000}\u{1f600}";
        let mut raw = Vec::new();
        append_text_nbt(&mut raw, &TextComponentNbt::Plain(sample.to_owned()))?;
        assert_eq!(
            raw,
            [
                0x08, 0x00, 0x08, 0xc0, 0x80, 0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80
            ]
        );
        let mut cursor = raw.as_slice();
        assert_eq!(
            read_text_nbt(&mut cursor)?,
            TextComponentNbt::Plain(sample.to_owned())
        );
        assert!(cursor.is_empty());

        let limits = InventoryLimits::vanilla_extended();
        let stack = VanillaItemStack {
            count: 1,
            item_id: 1037,
            added_components: vec![
                ItemDataComponent::CustomName(TextComponentNbt::Compound {
                    text: sample.to_owned(),
                    color: Some("gold".to_owned()),
                    bold: Some(true),
                }),
                ItemDataComponent::Lore(vec![TextComponentNbt::Plain(sample.to_owned())]),
            ],
            removed_components: Vec::new(),
        };
        let encoded = encode_vanilla_optional_stack(Some(&stack), limits)?;
        assert_eq!(
            decode_vanilla_optional_stack(&encoded, limits)?,
            Some(stack)
        );
        Ok(())
    }
}
