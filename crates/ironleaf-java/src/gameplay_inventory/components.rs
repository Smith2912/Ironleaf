//! Structured item component payloads for protocol 777. Field order is wire order.
//! The same field definitions drive both directions, including nested predicates.
use super::*;
use crate::multiplayer_packets::{encode_nbt_field_header, encode_nbt_string_field};
use InventoryCodecError::ComponentPatch as INVALID;

type ResultOf<T> = Result<T, InventoryCodecError>;

trait Field: Sized {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self>;
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()>;
}

macro_rules! record {
    ($name:ident { $($field:ident: $ty:ty),+ $(,)? }) => {
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $name { $(pub $field: $ty),+ }
        impl Field for $name {
            fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
                Ok(Self { $($field: <$ty>::read(input, depth)?),+ })
            }
            fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
                $(self.$field.write(out, depth)?;)+
                Ok(())
            }
        }
    };
}

// Floating point components retain the wire bits (including signed zero) for
// stack equality and reject infinities/NaNs before they reach the simulation.
macro_rules! finite {
    ($name:ident, $float:ty, $bits:ty) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct $name($bits);
        impl $name {
            pub fn new(value: $float) -> ResultOf<Self> {
                value
                    .is_finite()
                    .then(|| Self(value.to_bits()))
                    .ok_or(INVALID)
            }
            pub fn get(self) -> $float {
                <$float>::from_bits(self.0)
            }
        }
        impl Field for $name {
            fn read(input: &mut &[u8], _: usize) -> ResultOf<Self> {
                let bytes = take_exact(input, size_of::<$float>())?;
                Self::new(<$float>::from_be_bytes(
                    bytes.try_into().map_err(|_| INVALID)?,
                ))
            }
            fn write(&self, out: &mut Vec<u8>, _: usize) -> ResultOf<()> {
                out.extend_from_slice(&self.0.to_be_bytes());
                Ok(())
            }
        }
    };
}
finite!(FiniteF32, f32, u32);
impl From<u8> for FiniteF32 {
    fn from(n: u8) -> Self {
        Self(f32::from(n).to_bits())
    }
}
finite!(FiniteF64, f64, u64);

impl Field for i32 {
    fn read(input: &mut &[u8], _: usize) -> ResultOf<Self> {
        let n = canonical(input)?;
        (n >= 0).then_some(n).ok_or(INVALID)
    }
    fn write(&self, out: &mut Vec<u8>, _: usize) -> ResultOf<()> {
        if *self < 0 {
            return Err(INVALID);
        }
        append(out, *self);
        Ok(())
    }
}

impl Field for bool {
    fn read(input: &mut &[u8], _: usize) -> ResultOf<Self> {
        read_bool(input)
    }
    fn write(&self, out: &mut Vec<u8>, _: usize) -> ResultOf<()> {
        out.push(u8::from(*self));
        Ok(())
    }
}

impl Field for String {
    fn read(input: &mut &[u8], _: usize) -> ResultOf<Self> {
        read_utf8(input, MAX_TEXT_BYTES)
    }
    fn write(&self, out: &mut Vec<u8>, _: usize) -> ResultOf<()> {
        append_utf8(out, self, MAX_TEXT_BYTES)
    }
}

impl Field for TextComponentNbt {
    fn read(input: &mut &[u8], _: usize) -> ResultOf<Self> {
        read_text_nbt(input)
    }
    fn write(&self, out: &mut Vec<u8>, _: usize) -> ResultOf<()> {
        append_text_nbt(out, self)
    }
}

impl<T: Field> Field for Option<T> {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        read_bool(input)?.then(|| T::read(input, depth)).transpose()
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        self.is_some().write(out, depth)?;
        if let Some(value) = self {
            value.write(out, depth)?;
        }
        Ok(())
    }
}

impl<T: Field> Field for Box<T> {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        Ok(Box::new(T::read(input, depth)?))
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        (**self).write(out, depth)
    }
}

fn read_list<T: Field>(input: &mut &[u8], depth: usize, max: usize) -> ResultOf<Vec<T>> {
    let count = i32::read(input, depth)? as usize;
    if count > max || count > input.len() {
        return Err(INVALID);
    }
    (0..count).map(|_| T::read(input, depth)).collect()
}

fn write_list<T: Field>(values: &[T], out: &mut Vec<u8>, depth: usize, max: usize) -> ResultOf<()> {
    if values.len() > max {
        return Err(INVALID);
    }
    append(out, values.len() as i32);
    let start = out.len();
    for v in values {
        v.write(out, depth)?;
        if out.len() - start > MAX_RAW_COMPONENT_BYTES {
            return Err(INVALID);
        }
    }
    Ok(())
}

impl<T: Field> Field for Vec<T> {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        read_list(input, depth, MAX_COMPONENT_ENTRIES)
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        write_list(self, out, depth, MAX_COMPONENT_ENTRIES)
    }
}

impl<T: Field> Field for [T; 4] {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        Ok([
            T::read(input, depth)?,
            T::read(input, depth)?,
            T::read(input, depth)?,
            T::read(input, depth)?,
        ])
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        for v in self {
            v.write(out, depth)?;
        }
        Ok(())
    }
}
impl<const N: usize> Field for [u8; N] {
    fn read(input: &mut &[u8], _: usize) -> ResultOf<Self> {
        take_exact(input, N)?.try_into().map_err(|_| INVALID)
    }
    fn write(&self, out: &mut Vec<u8>, _: usize) -> ResultOf<()> {
        out.extend_from_slice(self);
        Ok(())
    }
}

impl<T: Field> Field for RegistryOrDirect<T> {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        match i32::read(input, depth)? {
            0 => Ok(Self::Direct(T::read(input, depth)?)),
            id => Ok(Self::Reference(id - 1)),
        }
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        match self {
            Self::Reference(id) if *id >= 0 => id.checked_add(1).ok_or(INVALID)?.write(out, depth),
            Self::Reference(_) => Err(INVALID),
            Self::Direct(value) => {
                out.push(0);
                value.write(out, depth)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComponentHolderSet {
    Tag(String),
    Ids(Vec<i32>),
}

impl ComponentHolderSet {
    pub fn contains(&self, id: i32, in_tag: impl Fn(&str, i32) -> bool) -> bool {
        match self {
            Self::Ids(ids) => ids.contains(&id),
            Self::Tag(tag) => in_tag(tag, id),
        }
    }
}
impl Field for ComponentHolderSet {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        match i32::read(input, depth)? {
            0 => Ok(Self::Tag(String::read(input, depth)?)),
            n if n <= 4097 => Ok(Self::Ids(
                (1..n)
                    .map(|_| i32::read(input, depth))
                    .collect::<ResultOf<_>>()?,
            )),
            _ => Err(INVALID),
        }
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        match self {
            Self::Tag(s) => {
                out.push(0);
                s.write(out, depth)
            }
            Self::Ids(ids) if ids.len() <= 4096 => {
                append(out, ids.len() as i32 + 1);
                for id in ids {
                    id.write(out, depth)?;
                }
                Ok(())
            }
            _ => Err(INVALID),
        }
    }
}

/// Lossless, validated network NBT with a borrowed structural view. Typed
/// entity data requires a compound, while codec-backed values can use any root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentTag<const COMPOUND: bool = false>(Vec<u8>);
impl<const C: bool> ComponentTag<C> {
    pub fn from_bytes(bytes: Vec<u8>) -> ResultOf<Self> {
        let tag = Self(bytes);
        tag.root()?;
        Ok(tag)
    }
    pub fn root(&self) -> ResultOf<ironleaf_nbt::ParsedRoot<'_>> {
        let tag =
            ironleaf_nbt::parse_exact(&self.0, RootMode::UnnamedNetwork, nbt_general_limits())
                .map_err(|_| INVALID)?;
        if C && tag.tag_id != 10 {
            return Err(INVALID);
        }
        Ok(tag)
    }
    pub fn value(&self) -> ResultOf<ironleaf_nbt::views::ValueView<'_>> {
        ironleaf_nbt::views::view_exact(&self.0, RootMode::UnnamedNetwork, nbt_general_limits())
            .map(|v| v.value)
            .map_err(|_| INVALID)
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}
impl<const C: bool> Field for ComponentTag<C> {
    fn read(input: &mut &[u8], _: usize) -> ResultOf<Self> {
        let tag = parse_prefix(
            &input[..input.len().min(MAX_RAW_COMPONENT_BYTES)],
            RootMode::UnnamedNetwork,
            nbt_general_limits(),
        )
        .map_err(|_| INVALID)?;
        if C && tag.tag_id != 10 {
            return Err(INVALID);
        }
        Ok(Self(take_exact(input, tag.consumed)?.to_vec()))
    }
    fn write(&self, out: &mut Vec<u8>, _: usize) -> ResultOf<()> {
        out.extend_from_slice(&self.0);
        Ok(())
    }
}

impl Field for VanillaItemStack {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        if depth >= MAX_NESTED_STACK_DEPTH {
            return Err(INVALID);
        }
        read_vanilla_template_inner(input, depth + 1)
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        if depth >= MAX_NESTED_STACK_DEPTH {
            return Err(INVALID);
        }
        append_vanilla_template_inner(out, self, depth + 1)
    }
}
impl Field for ItemDataComponent {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        if depth >= MAX_NESTED_STACK_DEPTH {
            return Err(INVALID);
        }
        read_component(input, depth + 1)
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        if depth >= MAX_NESTED_STACK_DEPTH {
            return Err(INVALID);
        }
        append_component(out, self, depth + 1)
    }
}
impl Field for MobEffectInstanceWire {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        Ok(Self {
            effect_id: i32::read(input, depth)?,
            details: read_effect_details(input, 0)?,
        })
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        self.effect_id.write(out, depth)?;
        append_effect_details(out, &self.details, 0)
    }
}

/// Fixed-width big-endian integer (as opposed to a registry VarInt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedInt(pub i32);
impl Field for FixedInt {
    fn read(input: &mut &[u8], _: usize) -> ResultOf<Self> {
        Ok(Self(read_i32_be(input)?))
    }
    fn write(&self, out: &mut Vec<u8>, _: usize) -> ResultOf<()> {
        out.extend_from_slice(&self.0.to_be_bytes());
        Ok(())
    }
}

macro_rules! choice {
    ($name:ident, $tag:ty, $($id:literal => $variant:ident($ty:ty)),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum $name { $($variant($ty)),+ }
        impl Field for $name {
            fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
                #[allow(unreachable_patterns)]
                match <$tag>::read(input, depth)? {
                    $($id => Ok(Self::$variant(<$ty>::read(input, depth)?)),)+
                    _ => Err(INVALID)
                }
            }
            fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
                match self {
                    $(Self::$variant(v) => {
                        let tag: $tag = $id;
                        tag.write(out, depth)?;
                        v.write(out, depth)
                    }),+
                }
            }
        }
    };
}
impl Field for () {
    fn read(_: &mut &[u8], _: usize) -> ResultOf<Self> {
        Ok(())
    }
    fn write(&self, _: &mut Vec<u8>, _: usize) -> ResultOf<()> {
        Ok(())
    }
}

record!(UseEffectsData {
    can_sprint: bool,
    interact_vibrations: bool,
    speed_multiplier: FiniteF32,
});
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundEventData {
    pub id: String,
    pub fixed_range: Option<FiniteF32>,
}
impl Field for SoundEventData {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        Ok(Self {
            id: read_utf8(input, 256)?,
            fixed_range: Option::read(input, depth)?,
        })
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        append_utf8(out, &self.id, 256)?;
        self.fixed_range.write(out, depth)
    }
}
pub type ComponentSound = RegistryOrDirect<SoundEventData>;
record!(FoodData {
    nutrition: i32,
    saturation: FiniteF32,
    can_always_eat: bool,
});
record!(ApplyEffects {
    effects: Vec<MobEffectInstanceWire>,
    probability: FiniteF32,
});
record!(TeleportEffect {
    diameter: FiniteF32,
    directional_particles: bool,
});
choice!(
    ConsumeEffect,
    i32,
    0 => Apply(ApplyEffects),
    1 => Remove(ComponentHolderSet),
    2 => Clear(()),
    3 => Teleport(TeleportEffect),
    4 => PlaySound(ComponentSound),
);
record!(ConsumableData {
    seconds: FiniteF32,
    animation: i32,
    sound: ComponentSound,
    has_particles: bool,
    effects: Vec<ConsumeEffect>,
});
record!(UseCooldownData {
    seconds: FiniteF32,
    group: Option<String>,
});
record!(ToolRule {
    blocks: ComponentHolderSet,
    speed: Option<FiniteF32>,
    correct_for_drops: Option<bool>,
});
record!(ToolData {
    rules: Vec<ToolRule>,
    default_mining_speed: FiniteF32,
    damage_per_block: i32,
    can_destroy_in_creative: bool,
});
record!(WeaponData {
    damage_per_attack: i32,
    disable_blocking_seconds: FiniteF32,
});
record!(AttackRangeData {
    min_reach: FiniteF32,
    max_reach: FiniteF32,
    min_creative_reach: FiniteF32,
    max_creative_reach: FiniteF32,
    hitbox_margin: FiniteF32,
    mob_factor: FiniteF32,
});
record!(EquippableData {
    slot: i32,
    equip_sound: ComponentSound,
    asset: Option<String>,
    camera_overlay: Option<String>,
    allowed_entities: Option<ComponentHolderSet>,
    dispensable: bool,
    swappable: bool,
    damage_on_hurt: bool,
    equip_on_interact: bool,
    can_be_sheared: bool,
    shearing_sound: ComponentSound,
});
record!(DamageReduction {
    horizontal_angle: FiniteF32,
    damage_types: Option<ComponentHolderSet>,
    base: FiniteF32,
    factor: FiniteF32,
});
record!(ItemDamageFunction {
    threshold: FiniteF32,
    base: FiniteF32,
    factor: FiniteF32,
});
record!(BlocksAttacksData {
    delay_seconds: FiniteF32,
    disable_cooldown_scale: FiniteF32,
    reductions: Vec<DamageReduction>,
    item_damage: ItemDamageFunction,
    bypassed_by: Option<ComponentHolderSet>,
    block_sound: Option<ComponentSound>,
    disable_sound: Option<ComponentSound>,
});
record!(PiercingWeaponData {
    knockback: bool,
    dismounts: bool,
    sound: Option<ComponentSound>,
    hit_sound: Option<ComponentSound>,
});
record!(KineticCondition {
    max_ticks: i32,
    min_speed: FiniteF32,
    min_relative_speed: FiniteF32,
});
record!(KineticWeaponData {
    contact_cooldown_ticks: i32,
    delay_ticks: i32,
    dismount: Option<KineticCondition>,
    knockback: Option<KineticCondition>,
    damage: Option<KineticCondition>,
    forward_movement: FiniteF32,
    damage_multiplier: FiniteF32,
    sound: Option<ComponentSound>,
    hit_sound: Option<ComponentSound>,
});
record!(AnimationData {
    animation: i32,
    duration: i32,
});
choice!(
    ModifierDisplay,
    i32,
    0 => Default(()),
    1 => Hidden(()),
    2 => Override(TextComponentNbt),
);
record!(AttributeModifierData {
    attribute: i32,
    id: String,
    amount: FiniteF64,
    operation: i32,
    slot_group: i32,
    display: ModifierDisplay,
});
record!(CustomModelData {
    floats: Vec<FiniteF32>,
    flags: Vec<bool>,
    strings: Vec<String>,
    colors: Vec<FixedInt>,
});
record!(TooltipDisplayData {
    hide_tooltip: bool,
    hidden_components: Vec<i32>,
});

record!(PropertyRange {
    min: Option<String>,
    max: Option<String>,
});
choice!(
    PropertyTest,
    bool,
    true => Exact(String),
    false => Range(PropertyRange),
);
record!(PropertyMatcher {
    name: String,
    test: PropertyTest,
});
record!(PartialComponentMatcher {
    predicate_type: bool,
    id: i32,
    tag: ComponentTag,
});
record!(BlockPredicateData {
    blocks: Option<ComponentHolderSet>,
    properties: Option<Vec<PropertyMatcher>>,
    nbt: Option<ComponentTag<true>>,
    exact: Vec<ItemDataComponent>,
    partial: Vec<PartialComponentMatcher>,
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StewEffect {
    pub effect_id: i32,
    pub duration: i32,
}
impl Field for StewEffect {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        Ok(Self {
            effect_id: i32::read(input, depth)?,
            duration: canonical(input)?,
        })
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        self.effect_id.write(out, depth)?;
        append(out, self.duration);
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filterable<T> {
    pub raw: T,
    pub filtered: Option<T>,
}
impl<T> Filterable<T> {
    pub fn plain(raw: T) -> Self {
        Self {
            raw,
            filtered: None,
        }
    }
    pub fn get(&self, filtered: bool) -> &T {
        if filtered {
            self.filtered.as_ref().unwrap_or(&self.raw)
        } else {
            &self.raw
        }
    }
}
impl<T: Field> Field for Filterable<T> {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        Ok(Self {
            raw: T::read(input, depth)?,
            filtered: Option::read(input, depth)?,
        })
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        self.raw.write(out, depth)?;
        self.filtered.write(out, depth)
    }
}
record!(WrittenBookData {
    title: Filterable<String>,
    author: String,
    generation: i32,
    pages: Vec<Filterable<TextComponentNbt>>,
    resolved: bool,
});
record!(TypedEntityData {
    type_id: i32,
    tag: ComponentTag<true>,
});
record!(InstrumentData {
    sound: ComponentSound,
    use_duration: FiniteF32,
    range: FiniteF32,
    durability_damage: i32,
    description: TextComponentNbt,
});
record!(JukeboxSongData {
    sound: ComponentSound,
    description: TextComponentNbt,
    length_seconds: FiniteF32,
    comparator_output: i32,
});
record!(LodestoneTarget {
    dimension: String,
    packed_position: [u8; 8],
});
record!(LodestoneTrackerData {
    target: Option<LodestoneTarget>,
    tracked: bool,
});
record!(FireworkExplosionData {
    shape: i32,
    colors: Vec<FixedInt>,
    fade_colors: Vec<FixedInt>,
    trail: bool,
    twinkle: bool,
});
record!(FireworksData {
    flight_duration: i32,
    explosions: Vec<FireworkExplosionData>,
});
record!(ProfilePropertyData {
    name: String,
    value: String,
    signature: Option<String>,
});
record!(ResolvedProfileData {
    uuid: [u8;16],
    name: String,
    properties: Vec<ProfilePropertyData>,
});
record!(PartialProfileData {
    name: Option<String>,
    uuid: Option<[u8;16]>,
    properties: Vec<ProfilePropertyData>,
});
choice!(
    ComponentProfile,
    bool,
    true => Resolved(ResolvedProfileData),
    false => Partial(PartialProfileData),
);
record!(ProfileData {
    profile: ComponentProfile,
    body: Option<String>,
    cape: Option<String>,
    elytra: Option<String>,
    slim: Option<bool>,
});
record!(BlockStateProperty {
    name: String,
    value: String,
});
record!(BeeData {
    entity: TypedEntityData,
    ticks_in_hive: i32,
    min_ticks_in_hive: i32,
});
choice!(
    ResolvableInt,
    bool,
    true => Constant(FixedInt),
    false => Key(String),
);
choice!(
    ResolvableFloat,
    bool,
    true => Constant(FiniteF32),
    false => Key(String),
);
record!(FuelData {
    amount: ResolvableInt,
    speed_multiplier: ResolvableFloat,
});
record!(MobVisibilityData {
    entities: ComponentHolderSet,
    visibility: FiniteF32,
});
record!(PaintingData {
    width: i32,
    height: i32,
    asset: String,
    title: Option<TextComponentNbt>,
    author: Option<TextComponentNbt>,
});
record!(SignTextData {
    messages: [TextComponentNbt;4],
    filtered: Option<[TextComponentNbt;4]>,
    color: i32,
    glowing: bool,
});

impl Field for TrimMaterialDirect {
    fn read(input: &mut &[u8], depth: usize) -> ResultOf<Self> {
        Ok(Self {
            palette_id: read_utf8(input, 256)?,
            description: TextComponentNbt::read(input, depth)?,
        })
    }
    fn write(&self, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
        append_utf8(out, &self.palette_id, 256)?;
        self.description.write(out, depth)
    }
}

// Central registry for extended component IDs. Core components keep their
// existing specialized codecs (including the 1024-stack projectile limit).
macro_rules! registry {
    ($($id:ident => $variant:ident($ty:ty)),+ $(,)?) => {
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
            BundleContents(Vec<VanillaItemStack>),
            /// ID `53`: `minecraft:potion_contents` (`PotionContents.STREAM_CODEC`)
            PotionContents(PotionContentsData),
            /// ID `58`: `minecraft:trim` (`ArmorTrim.STREAM_CODEC`)
            Trim(ArmorTrimData),
            /// ID `74`: `minecraft:banner_patterns` (`BannerPatternLayers.STREAM_CODEC`)
            BannerPatterns(Vec<BannerPatternLayerData>),
            /// ID `77`: `minecraft:container` (`VarInt len <= 256` + `Option<ItemStackTemplate>`s)
            Container(Vec<Option<VanillaItemStack>>),
            $($variant($ty),)*
            /// Compatibility input for callers holding a wire fixture. Validated
            /// against the same schema on write. Decoding always yields typed values.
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
                    Self::BundleContents(_) => DATA_COMPONENT_BUNDLE_CONTENTS,
                    Self::PotionContents(_) => DATA_COMPONENT_POTION_CONTENTS,
                    Self::Trim(_) => DATA_COMPONENT_TRIM,
                    Self::BannerPatterns(_) => DATA_COMPONENT_BANNER_PATTERNS,
                    Self::Container(_) => DATA_COMPONENT_CONTAINER,
                    $(Self::$variant(_) => $id,)*
                    Self::Raw { component_id, .. } => *component_id,
                }
            }
        }

        pub(super) fn read_extended(id: i32, input: &mut &[u8], depth: usize) -> ResultOf<ItemDataComponent> {
            let value = match id {
                $($id => ItemDataComponent::$variant(<$ty>::read(input, depth)?),)*
                _ => return Err(INVALID),
            };
            value.validate()?;
            Ok(value)
        }
        pub(super) fn write_extended(value: &ItemDataComponent, out: &mut Vec<u8>, depth: usize) -> ResultOf<()> {
            value.validate()?;
            match value {
                $(ItemDataComponent::$variant(field) => field.write(out, depth),)*
                _ => Err(INVALID)
            }
        }
    };
}
registry! {
    DATA_COMPONENT_CUSTOM_DATA => CustomData(ComponentTag),
    DATA_COMPONENT_MAX_STACK_SIZE => MaxStackSize(i32),
    DATA_COMPONENT_MAX_DAMAGE => MaxDamage(i32),
    DATA_COMPONENT_UNBREAKABLE => Unbreakable(()),
    DATA_COMPONENT_USE_EFFECTS => UseEffects(UseEffectsData),
    DATA_COMPONENT_MINIMUM_ATTACK_CHARGE => MinimumAttackCharge(FiniteF32),
    DATA_COMPONENT_DAMAGE_TYPE => DamageType(i32),
    DATA_COMPONENT_ITEM_NAME => ItemName(TextComponentNbt),
    DATA_COMPONENT_ITEM_MODEL => ItemModel(String),
    DATA_COMPONENT_RARITY => Rarity(i32),
    DATA_COMPONENT_CAN_PLACE_ON => CanPlaceOn(Vec<BlockPredicateData>),
    DATA_COMPONENT_CAN_BREAK => CanBreak(Vec<BlockPredicateData>),
    DATA_COMPONENT_ATTRIBUTE_MODIFIERS => AttributeModifiers(Vec<AttributeModifierData>),
    DATA_COMPONENT_CUSTOM_MODEL_DATA => CustomModelData(CustomModelData),
    DATA_COMPONENT_TOOLTIP_DISPLAY => TooltipDisplay(TooltipDisplayData),
    DATA_COMPONENT_CREATIVE_SLOT_LOCK => CreativeSlotLock(()),
    DATA_COMPONENT_ENCHANTMENT_GLINT_OVERRIDE => EnchantmentGlintOverride(bool),
    DATA_COMPONENT_INTANGIBLE_PROJECTILE => IntangibleProjectile(ComponentTag),
    DATA_COMPONENT_FOOD => Food(FoodData),
    DATA_COMPONENT_CONSUMABLE => Consumable(ConsumableData),
    DATA_COMPONENT_USE_REMAINDER => UseRemainder(VanillaItemStack),
    DATA_COMPONENT_USE_COOLDOWN => UseCooldown(UseCooldownData),
    DATA_COMPONENT_DAMAGE_RESISTANT => DamageResistant(ComponentHolderSet),
    DATA_COMPONENT_TOOL => Tool(ToolData),
    DATA_COMPONENT_WEAPON => Weapon(WeaponData),
    DATA_COMPONENT_ATTACK_RANGE => AttackRange(AttackRangeData),
    DATA_COMPONENT_ENCHANTABLE => Enchantable(i32),
    DATA_COMPONENT_EQUIPPABLE => Equippable(Box<EquippableData>),
    DATA_COMPONENT_REPAIRABLE => Repairable(ComponentHolderSet),
    DATA_COMPONENT_GLIDER => Glider(()),
    DATA_COMPONENT_TOOLTIP_STYLE => TooltipStyle(String),
    DATA_COMPONENT_DEATH_PROTECTION => DeathProtection(Vec<ConsumeEffect>),
    DATA_COMPONENT_BLOCKS_ATTACKS => BlocksAttacks(Box<BlocksAttacksData>),
    DATA_COMPONENT_PIERCING_WEAPON => PiercingWeapon(PiercingWeaponData),
    DATA_COMPONENT_KINETIC_WEAPON => KineticWeapon(Box<KineticWeaponData>),
    DATA_COMPONENT_ATTACK_ANIMATION => AttackAnimation(AnimationData),
    DATA_COMPONENT_INTERACT_ANIMATION => InteractAnimation(AnimationData),
    DATA_COMPONENT_ADDITIONAL_TRADE_COST => AdditionalTradeCost(i32),
    DATA_COMPONENT_BLOCK_TRANSFORMER => BlockTransformer(i32),
    DATA_COMPONENT_VILLAGER_FOOD => VillagerFood(i32),
    DATA_COMPONENT_DYE => Dye(i32),
    DATA_COMPONENT_MAP_ID => MapId(i32),
    DATA_COMPONENT_MAP_DECORATIONS => MapDecorations(ComponentTag),
    DATA_COMPONENT_MAP_POST_PROCESSING => MapPostProcessing(i32),
    DATA_COMPONENT_POTION_DURATION_SCALE => PotionDurationScale(FiniteF32),
    DATA_COMPONENT_SUSPICIOUS_STEW_EFFECTS => SuspiciousStewEffects(Vec<StewEffect>),
    DATA_COMPONENT_WRITABLE_BOOK_CONTENT => WritableBookContent(Vec<Filterable<String>>),
    DATA_COMPONENT_WRITTEN_BOOK_CONTENT => WrittenBookContent(Box<WrittenBookData>),
    DATA_COMPONENT_DEBUG_STICK_STATE => DebugStickState(ComponentTag),
    DATA_COMPONENT_ENTITY_DATA => EntityData(TypedEntityData),
    DATA_COMPONENT_BUCKET_ENTITY_DATA => BucketEntityData(ComponentTag<true>),
    DATA_COMPONENT_BLOCK_ENTITY_DATA => BlockEntityData(TypedEntityData),
    DATA_COMPONENT_INSTRUMENT => Instrument(Box<RegistryOrDirect<InstrumentData>>),
    DATA_COMPONENT_PROVIDES_TRIM_MATERIAL => ProvidesTrimMaterial(RegistryOrDirect<TrimMaterialDirect>),
    DATA_COMPONENT_OMINOUS_BOTTLE_AMPLIFIER => OminousBottleAmplifier(i32),
    DATA_COMPONENT_JUKEBOX_PLAYABLE => JukeboxPlayable(Box<RegistryOrDirect<JukeboxSongData>>),
    DATA_COMPONENT_PROVIDES_BANNER_PATTERNS => ProvidesBannerPatterns(ComponentHolderSet),
    DATA_COMPONENT_RECIPES => Recipes(ComponentTag),
    DATA_COMPONENT_LODESTONE_TRACKER => LodestoneTracker(LodestoneTrackerData),
    DATA_COMPONENT_FIREWORK_EXPLOSION => FireworkExplosion(FireworkExplosionData),
    DATA_COMPONENT_FIREWORKS => Fireworks(FireworksData),
    DATA_COMPONENT_PROFILE => Profile(Box<ProfileData>),
    DATA_COMPONENT_NOTE_BLOCK_SOUND => NoteBlockSound(String),
    DATA_COMPONENT_BASE_COLOR => BaseColor(i32),
    DATA_COMPONENT_POT_DECORATIONS => PotDecorations(Box<[Option<VanillaItemStack>;4]>),
    DATA_COMPONENT_BLOCK_STATE => BlockState(Vec<BlockStateProperty>),
    DATA_COMPONENT_BEES => Bees(Vec<BeeData>),
    DATA_COMPONENT_SULFUR_CUBE_CONTENT => SulfurCubeContent(VanillaItemStack),
    DATA_COMPONENT_LOCK => Lock(ComponentTag),
    DATA_COMPONENT_CONTAINER_LOOT => ContainerLoot(ComponentTag),
    DATA_COMPONENT_BREAK_SOUND => BreakSound(ComponentSound),
    DATA_COMPONENT_COMPOSTABLE => Compostable(ResolvableInt),
    DATA_COMPONENT_COOKING_FUEL => CookingFuel(FuelData),
    DATA_COMPONENT_BREWING_FUEL => BrewingFuel(FuelData),
    DATA_COMPONENT_MOB_VISIBILITY => MobVisibility(MobVisibilityData),
    DATA_COMPONENT_VILLAGER_VARIANT => VillagerVariant(i32),
    DATA_COMPONENT_WOLF_VARIANT => WolfVariant(i32),
    DATA_COMPONENT_WOLF_SOUND_VARIANT => WolfSoundVariant(i32),
    DATA_COMPONENT_WOLF_COLLAR => WolfCollar(i32),
    DATA_COMPONENT_FOX_VARIANT => FoxVariant(i32),
    DATA_COMPONENT_SALMON_SIZE => SalmonSize(i32),
    DATA_COMPONENT_PARROT_VARIANT => ParrotVariant(i32),
    DATA_COMPONENT_TROPICAL_FISH_PATTERN => TropicalFishPattern(i32),
    DATA_COMPONENT_TROPICAL_FISH_BASE_COLOR => TropicalFishBaseColor(i32),
    DATA_COMPONENT_TROPICAL_FISH_PATTERN_COLOR => TropicalFishPatternColor(i32),
    DATA_COMPONENT_MOOSHROOM_VARIANT => MooshroomVariant(i32),
    DATA_COMPONENT_RABBIT_VARIANT => RabbitVariant(i32),
    DATA_COMPONENT_PIG_VARIANT => PigVariant(i32),
    DATA_COMPONENT_PIG_SOUND_VARIANT => PigSoundVariant(i32),
    DATA_COMPONENT_COW_VARIANT => CowVariant(i32),
    DATA_COMPONENT_COW_SOUND_VARIANT => CowSoundVariant(i32),
    DATA_COMPONENT_CHICKEN_VARIANT => ChickenVariant(i32),
    DATA_COMPONENT_CHICKEN_SOUND_VARIANT => ChickenSoundVariant(i32),
    DATA_COMPONENT_ZOMBIE_NAUTILUS_VARIANT => ZombieNautilusVariant(i32),
    DATA_COMPONENT_FROG_VARIANT => FrogVariant(i32),
    DATA_COMPONENT_HORSE_VARIANT => HorseVariant(i32),
    DATA_COMPONENT_PAINTING_VARIANT => PaintingVariant(Box<RegistryOrDirect<PaintingData>>),
    DATA_COMPONENT_LLAMA_VARIANT => LlamaVariant(i32),
    DATA_COMPONENT_AXOLOTL_VARIANT => AxolotlVariant(i32),
    DATA_COMPONENT_CAT_VARIANT => CatVariant(i32),
    DATA_COMPONENT_CAT_SOUND_VARIANT => CatSoundVariant(i32),
    DATA_COMPONENT_CAT_COLLAR => CatCollar(i32),
    DATA_COMPONENT_SHEEP_COLOR => SheepColor(i32),
    DATA_COMPONENT_SHULKER_COLOR => ShulkerColor(i32),
    DATA_COMPONENT_PROVIDES_POTTERY_PATTERN => ProvidesPotteryPattern(i32),
    DATA_COMPONENT_SIGN_TEXT_FRONT => SignTextFront(Box<SignTextData>),
    DATA_COMPONENT_SIGN_TEXT_BACK => SignTextBack(Box<SignTextData>),
    DATA_COMPONENT_WAXED => Waxed(()),
    DATA_COMPONENT_CUSHION_COLOR => CushionColor(i32),
}

impl ItemDataComponent {
    fn validate(&self) -> ResultOf<()> {
        fn fits(value: &Filterable<String>, max: usize) -> bool {
            value.raw.encode_utf16().count() <= max
                && value
                    .filtered
                    .as_ref()
                    .is_none_or(|s| s.encode_utf16().count() <= max)
        }
        let valid = match self {
            Self::MaxStackSize(n) => (1..=99).contains(n),
            Self::MaxDamage(n) => *n > 0,
            Self::AttackAnimation(a) | Self::InteractAnimation(a) => (0..=2).contains(&a.animation),
            Self::Equippable(eq) => (0..=7).contains(&eq.slot),
            Self::Compostable(ResolvableInt::Key(s)) => s.len() <= 256,
            Self::CookingFuel(f) | Self::BrewingFuel(f) => {
                !matches!(&f.amount,ResolvableInt::Key(s) if s.len()>256)
                    && !matches!(&f.speed_multiplier,ResolvableFloat::Key(s) if s.len()>256)
            }
            Self::AttributeModifiers(entries) => entries
                .iter()
                .all(|e| (0..=2).contains(&e.operation) && (0..=10).contains(&e.slot_group)),
            Self::CanBreak(entries) | Self::CanPlaceOn(entries) => {
                entries.iter().all(|p| p.partial.len() <= 64)
            }
            Self::WritableBookContent(pages) => {
                pages.len() <= 100 && pages.iter().all(|page| fits(page, 1024))
            }
            Self::WrittenBookContent(book) => fits(&book.title, 32),
            Self::Profile(data) => {
                let (name, props) = match &data.profile {
                    ComponentProfile::Resolved(p) => (Some(&p.name), &p.properties),
                    ComponentProfile::Partial(p) => (p.name.as_ref(), &p.properties),
                };
                name.is_none_or(|s| s.len() <= 16)
                    && props.len() <= 16
                    && props.iter().all(|p| {
                        p.name.len() <= 64 && p.signature.as_ref().is_none_or(|s| s.len() <= 1024)
                    })
            }
            Self::SignTextFront(s) | Self::SignTextBack(s) => (0..16).contains(&s.color),
            Self::Dye(c)
            | Self::BaseColor(c)
            | Self::CushionColor(c)
            | Self::WolfCollar(c)
            | Self::CatCollar(c)
            | Self::SheepColor(c)
            | Self::TropicalFishBaseColor(c)
            | Self::TropicalFishPatternColor(c)
            | Self::ShulkerColor(c) => (0..16).contains(c),
            Self::TooltipDisplay(v) => v
                .hidden_components
                .iter()
                .all(|id| (0..VANILLA_DATA_COMPONENT_COUNT).contains(id)),
            Self::FireworkExplosion(e) => (0..=4).contains(&e.shape),
            Self::Fireworks(f) => f.explosions.iter().all(|e| (0..=4).contains(&e.shape)),
            _ => true,
        };
        valid.then_some(()).ok_or(INVALID)
    }
}

impl VanillaItemStack {
    /// Look up an override after applying this stack's removals.
    pub fn component(&self, id: i32) -> Option<&ItemDataComponent> {
        if self.removed_components.contains(&id) {
            return None;
        }
        self.added_components
            .iter()
            .rev()
            .find(|c| c.component_id() == id)
    }

    /// Apply a patch to an item's registry defaults without mutating them.
    /// This also covers purely client-consumed components such as model and
    /// tooltip overrides. Iteration order is registry order.
    pub fn effective_components<'a>(
        &'a self,
        defaults: &'a [ItemDataComponent],
    ) -> ResultOf<Vec<&'a ItemDataComponent>> {
        let mut values = [None; VANILLA_DATA_COMPONENT_COUNT as usize];
        for c in defaults.iter().chain(&self.added_components) {
            if c.is_raw() {
                return Err(INVALID);
            }
            *values.get_mut(c.component_id() as usize).ok_or(INVALID)? = Some(c);
        }
        for &id in &self.removed_components {
            *values.get_mut(id as usize).ok_or(INVALID)? = None;
        }
        Ok(values.into_iter().flatten().collect())
    }
}

impl ToolData {
    /// Speed and harvestability are independently selected by the first
    /// matching rule specifying each property.
    pub fn evaluate(&self, block: i32, in_tag: impl Fn(&str, i32) -> bool) -> (f32, bool) {
        let mut speed = None;
        let mut drops = None;
        for rule in &self.rules {
            if rule.blocks.contains(block, &in_tag) {
                speed = speed.or(rule.speed);
                drops = drops.or(rule.correct_for_drops);
                if speed.is_some() && drops.is_some() {
                    break;
                }
            }
        }
        (
            speed.unwrap_or(self.default_mining_speed).get(),
            drops.unwrap_or(false),
        )
    }
}

impl PropertyTest {
    pub fn matches(&self, value: &str) -> bool {
        let compare = |bound: &str| match (value.parse::<i32>(), bound.parse::<i32>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            _ => value.cmp(bound),
        };
        match self {
            Self::Exact(expected) => expected == value,
            Self::Range(range) => {
                range.min.as_deref().is_none_or(|min| !compare(min).is_lt())
                    && range.max.as_deref().is_none_or(|max| !compare(max).is_gt())
            }
        }
    }
}

impl AttributeModifierData {
    /// EquipmentSlotGroup IDs and EquipmentSlot IDs have different ordinals.
    pub fn applies_to(&self, slot: i32) -> bool {
        match self.slot_group {
            0 => true,
            1 => slot == 0,
            2 => slot == 1,
            3 => matches!(slot, 0 | 1),
            4..=7 => slot == self.slot_group - 2,
            8 => (2..=5).contains(&slot),
            9 => slot == 6,
            10 => slot == 7,
            _ => false,
        }
    }
}

impl KineticCondition {
    pub fn matches(&self, ticks: i32, speed: f32, relative_speed: f32) -> bool {
        (0..=self.max_ticks).contains(&ticks)
            && speed >= self.min_speed.get()
            && relative_speed >= self.min_relative_speed.get()
    }
}

impl BlocksAttacksData {
    pub fn blocked_damage(
        &self,
        damage: f32,
        angle_degrees: f32,
        damage_type: i32,
        in_tag: impl Fn(&str, i32) -> bool,
    ) -> f32 {
        if damage <= 0.
            || self
                .bypassed_by
                .as_ref()
                .is_some_and(|set| set.contains(damage_type, &in_tag))
        {
            return 0.;
        }
        self.reductions
            .iter()
            .filter(|r| {
                angle_degrees <= r.horizontal_angle.get()
                    && r.damage_types
                        .as_ref()
                        .is_none_or(|set| set.contains(damage_type, &in_tag))
            })
            .map(|r| (r.base.get() + r.factor.get() * damage).clamp(0., damage))
            .sum::<f32>()
            .min(damage)
    }
}
impl FuelData {
    pub fn resolve(
        &self,
        int: impl Fn(&str) -> Option<i32>,
        float: impl Fn(&str) -> Option<f32>,
    ) -> Option<(i32, f32)> {
        let amount = match &self.amount {
            ResolvableInt::Constant(v) => v.0,
            ResolvableInt::Key(k) => int(k)?,
        };
        let speed = match &self.speed_multiplier {
            ResolvableFloat::Constant(v) => v.get(),
            ResolvableFloat::Key(k) => float(k)?,
        };
        (amount > 0 && speed.is_finite() && speed > 0.).then_some((amount, speed))
    }
}

impl VanillaItemStack {
    /// Build a sign block entity from the two independent item sides. Mixed
    /// lists use text compounds so every element has the same NBT type.
    pub fn sign_block_entity(&self) -> ResultOf<Option<ComponentTag<true>>> {
        use ItemDataComponent as C;
        let front = self.component(DATA_COMPONENT_SIGN_TEXT_FRONT);
        let back = self.component(DATA_COMPONENT_SIGN_TEXT_BACK);
        let waxed = self.component(DATA_COMPONENT_WAXED).is_some();
        if front.is_none() && back.is_none() && !waxed {
            return Ok(None);
        }
        let mut out = vec![10];
        encode_nbt_field_header(&mut out, 1, "is_waxed").map_err(|_| INVALID)?;
        out.push(u8::from(waxed));
        for (key, side) in [("front_text", front), ("back_text", back)] {
            if let Some(C::SignTextFront(side) | C::SignTextBack(side)) = side {
                encode_nbt_field_header(&mut out, 10, key).map_err(|_| INVALID)?;
                side.write_nbt(&mut out)?;
                out.push(0);
            }
        }
        out.push(0);
        ComponentTag::from_bytes(out).map(Some)
    }
}

impl SignTextData {
    fn write_nbt(&self, out: &mut Vec<u8>) -> ResultOf<()> {
        const COLORS: [&str; 16] = [
            "white",
            "orange",
            "magenta",
            "light_blue",
            "yellow",
            "lime",
            "pink",
            "gray",
            "light_gray",
            "cyan",
            "purple",
            "blue",
            "brown",
            "green",
            "red",
            "black",
        ];
        let color = COLORS.get(self.color as usize).ok_or(INVALID)?;
        encode_nbt_string_field(out, "color", color).map_err(|_| INVALID)?;
        encode_nbt_field_header(out, 1, "has_glowing_text").map_err(|_| INVALID)?;
        out.push(u8::from(self.glowing));
        for (key, messages) in [
            ("messages", Some(&self.messages)),
            ("filtered_messages", self.filtered.as_ref()),
        ] {
            let Some(lines) = messages else { continue };
            let compounds = lines
                .iter()
                .any(|line| !matches!(line, TextComponentNbt::Plain(_)));
            encode_nbt_field_header(out, 9, key).map_err(|_| INVALID)?;
            out.push(if compounds { 10 } else { 8 });
            out.extend_from_slice(&4_i32.to_be_bytes());
            for line in lines {
                let mut encoded = Vec::new();
                append_text_nbt(&mut encoded, line)?;
                let (&kind, payload) = encoded.split_first().ok_or(INVALID)?;
                if compounds && kind != 10 {
                    // A preserved list root needs an unnamed wrapper inside a compound list.
                    let name = if kind == 8 { "text" } else { "" };
                    encode_nbt_field_header(out, kind, name).map_err(|_| INVALID)?;
                    out.extend_from_slice(payload);
                    out.push(0);
                } else {
                    out.extend_from_slice(payload);
                }
                if out.len() > MAX_RAW_COMPONENT_BYTES {
                    return Err(INVALID);
                }
            }
        }
        Ok(())
    }
}

impl ComponentTag<true> {
    /// Partial NBT matching for adventure predicates. Compounds may omit
    /// unrelated keys and nonempty lists match without regard to order.
    pub fn matches_compound(&self, bytes: &[u8]) -> bool {
        use ironleaf_nbt::views::{ValueView, view_exact};
        fn matches_value(
            expected: ValueView<'_>,
            actual: ValueView<'_>,
            budget: &mut usize,
        ) -> bool {
            if *budget == 0 {
                return false;
            }
            *budget -= 1;
            match (expected, actual) {
                (ValueView::Compound(wanted), ValueView::Compound(found)) => {
                    wanted.entries().all(|entry| {
                        let Ok(entry) = entry else { return false };
                        found
                            .find_unique(entry.name)
                            .is_ok_and(|v| v.is_some_and(|v| matches_value(entry.value, v, budget)))
                    })
                }
                (ValueView::List(wanted), ValueView::List(found)) => {
                    if wanted.is_empty() {
                        return found.is_empty();
                    }
                    for expected_element in wanted.iter() {
                        let Ok(expected_element) = expected_element else {
                            return false;
                        };
                        let mut matched = false;
                        for actual_element in found.iter() {
                            if *budget == 0 {
                                return false;
                            }
                            if actual_element
                                .is_ok_and(|v| matches_value(expected_element, v, budget))
                            {
                                matched = true;
                                break;
                            }
                        }
                        if !matched {
                            return false;
                        }
                    }
                    true
                }
                _ => expected == actual,
            }
        }
        let Ok(actual) = view_exact(bytes, RootMode::UnnamedNetwork, nbt_general_limits()) else {
            return false;
        };
        let Ok(expected) = self.value() else {
            return false;
        };
        let mut budget = MAX_RAW_COMPONENT_BYTES;
        matches_value(expected, actual.value, &mut budget)
    }
}
