//! Original finite Overworld random-state composition, not a density router.
//! Caller-owned definitions are explicit inputs, not an authenticated registry.
//! See WORLD_RANDOM_STATE-20261021.md for reference and qualification boundaries.

use crate::{
    named_octave_seed::digest_one_block,
    positional_random::PositionalXoroshiro,
    unadjusted_normal_construction::{
        self, ConstructionCredits, ConstructionError, NormalConstruction,
    },
    unadjusted_normalization::UnadjustedNormalizationPlan,
    xoroshiro::Xoroshiro128PlusPlus,
};

pub const MAX_RESOURCE_KEY_BYTES: usize = 55;
pub const MAX_NOISE_DEFINITIONS: usize = 32;
pub const MAX_NAMED_FACTORIES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    Length { bytes: usize },
    NonAscii { byte_index: usize },
    MissingNamespace,
    EmptyPart,
    Character { byte_index: usize },
}

/// Exact explicit namespace:path bytes, without defaults or normalization.
/// The finite 55-byte domain reuses the existing single-block MD5 owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceKey {
    bytes: [u8; MAX_RESOURCE_KEY_BYTES],
    length: u8,
}

impl ResourceKey {
    pub fn new(name: &str) -> Result<Self, KeyError> {
        let source = name.as_bytes();
        if source.is_empty() || source.len() > MAX_RESOURCE_KEY_BYTES {
            return Err(KeyError::Length {
                bytes: source.len(),
            });
        }
        if let Some(byte_index) = source.iter().position(|byte| !byte.is_ascii()) {
            return Err(KeyError::NonAscii { byte_index });
        }
        let colon = source
            .iter()
            .position(|byte| *byte == b':')
            .ok_or(KeyError::MissingNamespace)?;
        if colon == 0 || colon + 1 == source.len() {
            return Err(KeyError::EmptyPart);
        }
        for (byte_index, &byte) in source.iter().enumerate() {
            if byte_index != colon
                && !(byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'_' | b'-' | b'.')
                    || (byte_index > colon && byte == b'/'))
            {
                return Err(KeyError::Character { byte_index });
            }
        }
        let mut bytes = [0; MAX_RESOURCE_KEY_BYTES];
        bytes[..source.len()].copy_from_slice(source);
        Ok(Self {
            bytes,
            length: source.len() as u8,
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.length)]
    }

    /// MD5 output bytes are split into two big-endian64 words, after the
    /// existing digest owner's separate little-endian32 serialization.
    pub fn seed_words(&self) -> [u64; 2] {
        let length = usize::from(self.length);
        let mut block = [0_u8; 64];
        block[..length].copy_from_slice(self.as_bytes());
        block[length] = 0x80;
        block[56..].copy_from_slice(&((length as u64) * 8).to_le_bytes());
        let digest = digest_one_block(block);
        [
            u64::from_be_bytes(std::array::from_fn(|i| digest[i])),
            u64::from_be_bytes(std::array::from_fn(|i| digest[i + 8])),
        ]
    }

    fn child(&self, factory: PositionalXoroshiro) -> Xoroshiro128PlusPlus {
        let [name_low, name_high] = self.seed_words();
        let [world_low, world_high] = factory.state();
        Xoroshiro128PlusPlus::from_state(name_low ^ world_low, name_high ^ world_high)
    }

    fn legacy_noise_exception(&self) -> bool {
        matches!(
            self.as_bytes(),
            b"minecraft:nether/temperature" | b"minecraft:nether/vegetation"
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionScope {
    Overworld,
    Nether,
    End,
}

/// An already-admitted supplied normalization plan, owned exactly once by its
/// key. There is no later API to replace parameters behind an existing cache.
#[derive(Debug)]
pub struct NoiseDefinition {
    key: ResourceKey,
    plan: UnadjustedNormalizationPlan,
}

impl NoiseDefinition {
    pub fn new(key: ResourceKey, plan: UnadjustedNormalizationPlan) -> Self {
        Self { key, plan }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkCredits {
    pub resource_hashes: usize,
    /// Parent draws include four normal-construction words or two named-factory
    /// words. named_hashes inside this record count existing octave labels only.
    pub construction: ConstructionCredits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateError {
    UnsupportedDimension(DimensionScope),
    UnsupportedLegacyRandom,
    LegacyNoiseException(ResourceKey),
    DefinitionLimit,
    DuplicateDefinition(ResourceKey),
    FactoryLimit,
    AllocationCapacity,
    MissingDefinition(ResourceKey),
    ResourceHashLimit,
    FactoryDrawLimit,
    Construction(ConstructionError),
    CacheInvariant,
}

#[derive(Debug)]
struct NoiseEntry {
    definition: NoiseDefinition,
    built: Option<NormalConstruction>,
}

#[derive(Debug)]
pub struct WorldRandomState {
    seed: i64,
    world_factory: PositionalXoroshiro,
    noises: Vec<NoiseEntry>,
    factories: Vec<(ResourceKey, PositionalXoroshiro)>,
    factory_limit: usize,
}

impl WorldRandomState {
    /// Admit the finite scope/definitions and reserve both bounded caches, then
    /// use the existing seeded Xoroshiro and exactly one two-word positional fork.
    /// Owned definitions are consumed on error, an original Rust ownership policy.
    pub fn new(
        seed: i64,
        dimension: DimensionScope,
        legacy_random_source: bool,
        definitions: Vec<NoiseDefinition>,
        factory_limit: usize,
    ) -> Result<Self, StateError> {
        if dimension != DimensionScope::Overworld {
            return Err(StateError::UnsupportedDimension(dimension));
        }
        if legacy_random_source {
            return Err(StateError::UnsupportedLegacyRandom);
        }
        if definitions.len() > MAX_NOISE_DEFINITIONS {
            return Err(StateError::DefinitionLimit);
        }
        if factory_limit > MAX_NAMED_FACTORIES {
            return Err(StateError::FactoryLimit);
        }
        for (index, definition) in definitions.iter().enumerate() {
            if definition.key.legacy_noise_exception() {
                return Err(StateError::LegacyNoiseException(definition.key));
            }
            if definitions[..index]
                .iter()
                .any(|old| old.key == definition.key)
            {
                return Err(StateError::DuplicateDefinition(definition.key));
            }
        }
        let mut noises = Vec::new();
        noises
            .try_reserve_exact(definitions.len())
            .map_err(|_| StateError::AllocationCapacity)?;
        let mut factories = Vec::new();
        factories
            .try_reserve_exact(factory_limit)
            .map_err(|_| StateError::AllocationCapacity)?;
        for definition in definitions {
            noises.push(NoiseEntry {
                definition,
                built: None,
            });
        }
        let mut parent = Xoroshiro128PlusPlus::from_seed(seed);
        let world_factory = PositionalXoroshiro::fork_from(&mut parent);
        Ok(Self {
            seed,
            world_factory,
            noises,
            factories,
            factory_limit,
        })
    }

    pub const fn seed(&self) -> i64 {
        self.seed
    }

    pub const fn world_factory(&self) -> PositionalXoroshiro {
        self.world_factory
    }

    pub fn cached_noise_count(&self) -> usize {
        self.noises
            .iter()
            .filter(|entry| entry.built.is_some())
            .count()
    }

    pub fn cached_factory_count(&self) -> usize {
        self.factories.len()
    }

    /// Registry-key child goes directly into existing normal construction.
    /// A miss has one resource hash plus the delegate's original consumption.
    /// Cache hits do no construction and do not inspect or consume credits.
    /// Failure publishes neither a cache entry nor any staged credit change.
    pub fn noise(
        &mut self,
        key: ResourceKey,
        credits: &mut WorkCredits,
    ) -> Result<&NormalConstruction, StateError> {
        let index = self
            .noises
            .iter()
            .position(|entry| entry.definition.key == key)
            .ok_or(StateError::MissingDefinition(key))?;
        if self.noises[index].built.is_none() {
            if credits.resource_hashes == 0 {
                return Err(StateError::ResourceHashLimit);
            }
            let mut staged = *credits;
            let mut child = key.child(self.world_factory);
            let built = unadjusted_normal_construction::from_plan_xoroshiro(
                &self.noises[index].definition.plan,
                &mut child,
                &mut staged.construction,
            )
            .map_err(StateError::Construction)?;
            staged.resource_hashes -= 1;
            self.noises[index].built = Some(built);
            *credits = staged;
        }
        self.noises[index]
            .built
            .as_ref()
            .ok_or(StateError::CacheInvariant)
    }

    /// Named positional cache is separate from the normal-noise cache even for
    /// identical identifier bytes: hash child, then its two-word positional fork.
    pub fn named_factory(
        &mut self,
        key: ResourceKey,
        credits: &mut WorkCredits,
    ) -> Result<PositionalXoroshiro, StateError> {
        if let Some((_, factory)) = self.factories.iter().find(|(old, _)| *old == key) {
            return Ok(*factory);
        }
        if self.factories.len() == self.factory_limit {
            return Err(StateError::FactoryLimit);
        }
        if credits.resource_hashes == 0 {
            return Err(StateError::ResourceHashLimit);
        }
        if credits.construction.parent_draws < 2 {
            return Err(StateError::FactoryDrawLimit);
        }
        let mut child = key.child(self.world_factory);
        let factory = PositionalXoroshiro::fork_from(&mut child);
        self.factories.push((key, factory));
        credits.resource_hashes -= 1;
        credits.construction.parent_draws -= 2;
        Ok(factory)
    }
}

/// Exact private entry layout for closed native-stage residency accounting.
pub(crate) fn noise_entry_storage_bytes() -> usize {
    core::mem::size_of::<NoiseEntry>()
}
