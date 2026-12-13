//! Disk palettes use local indices, even when the network would use global IDs.
use super::{nbt::Fields, *};
use ironleaf_model::{BiomeId, ChunkPos, VanillaBlockState as State, blocks};
use ironleaf_world::{
    vanilla_biomes::{biome_from_name, biome_name},
    vanilla_generator::{ChunkStatus, GeneratedChunk},
};
use std::collections::{BTreeMap, BTreeSet};

/// SimpleBitStorage packs from the low end, with unused high bits in each word.
pub fn pack(values: &[u32], bits: usize) -> Result<Vec<i64>> {
    if !(1..=32).contains(&bits) || values.len() > 4096 {
        return Err(Error::Palette);
    }
    let per = 64 / bits;
    let mut words = vec![0; values.len().div_ceil(per)];
    for (i, &v) in values.iter().enumerate() {
        if u64::from(v) >= 1u64 << bits {
            return Err(Error::Palette);
        }
        words[i / per] |= i64::from(v) << ((i % per) * bits);
    }
    Ok(words)
}
pub fn unpack(words: &[i64], bits: usize, count: usize) -> Result<Vec<u32>> {
    if !(1..=32).contains(&bits) || count > 4096 {
        return Err(Error::Palette);
    }
    let per = 64 / bits;
    if count.div_ceil(per) != words.len() {
        return Err(Error::Palette);
    }
    Ok((0..count)
        .map(|i| ((words[i / per] as u64 >> ((i % per) * bits)) & ((1u64 << bits) - 1)) as u32)
        .collect())
}
fn width(n: usize, min: usize) -> usize {
    min.max((usize::BITS - (n - 1).leading_zeros()) as usize)
}

pub fn block_state(state: State) -> Result<Tag> {
    let block = blocks::state_to_block(state)
        .and_then(blocks::block_meta)
        .ok_or(Error::Palette)?;
    let mut c = Compound::from([(
        "id".into(),
        Tag::String(format!("minecraft:{}", block.name)),
    )]);
    let props = blocks::unpack_properties(state).ok_or(Error::Palette)?;
    if !props.is_empty() {
        c.insert(
            "properties".into(),
            Tag::Compound(
                props
                    .into_iter()
                    .map(|(k, v)| (k.into(), Tag::String(v.into())))
                    .collect(),
            ),
        );
    }
    Ok(Tag::Compound(c))
}
pub fn parse_state(tag: &Tag) -> Result<State> {
    // 26.3 encodes default states as strings. In mixed NBT lists a
    // singleton compound with the empty key wraps each string.
    let (name, properties) = match tag {
        Tag::String(name) => (name.as_str(), None),
        Tag::Compound(c) if c.contains_key("") => {
            if c.len() != 1 {
                return Err(Error::Palette);
            }
            (c.field("")?.string()?, None)
        }
        Tag::Compound(c) => (c.field("id")?.string()?, c.get("properties")),
        _ => return Err(Error::Palette),
    };
    let block = blocks::block_from_name(name).ok_or(Error::Palette)?;
    let mut state = blocks::default_state(block).ok_or(Error::Palette)?;
    if let Some(props) = properties {
        for (k, v) in props.compound()? {
            state = blocks::with_property(state, k, v.string()?).ok_or(Error::Palette)?
        }
    }
    Ok(state)
}

fn palette<T: Copy + Ord>(
    values: &[T],
    min: usize,
    id: u8,
    entry: impl Fn(T) -> Result<Tag>,
) -> Result<Tag> {
    let mut map = BTreeMap::new();
    let mut palette = Vec::new();
    let mut indices = Vec::with_capacity(values.len());
    for &v in values {
        if let std::collections::btree_map::Entry::Vacant(e) = map.entry(v) {
            e.insert(palette.len() as u32);
            palette.push(entry(v)?);
        }
        indices.push(map[&v]);
    }
    let mut c = Compound::new();
    if palette.len() > 1 {
        c.insert(
            "data".into(),
            Tag::Longs(pack(&indices, width(palette.len(), min))?),
        );
    }
    c.insert("palette".into(), Tag::List(id, palette));
    Ok(Tag::Compound(c))
}
fn cells<T: Copy>(
    tag: &Tag,
    count: usize,
    min: usize,
    entry: impl Fn(&Tag) -> Result<T>,
) -> Result<Vec<T>> {
    let c = tag.compound()?;
    let p = c.field("palette")?.list()?;
    if p.is_empty() || p.len() > count {
        return Err(Error::Palette);
    }
    let values = p.iter().map(entry).collect::<Result<Vec<_>>>()?;
    if values.len() == 1 && !c.contains_key("data") {
        return Ok(vec![values[0]; count]);
    }
    let Tag::Longs(words) = c.field("data")? else {
        return Err(Error::Palette);
    };
    unpack(words, width(values.len(), min), count)?
        .into_iter()
        .map(|i| values.get(i as usize).copied().ok_or(Error::Palette))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub y: i8,
    /// X fastest, then Z, then Y. Light-only boundary sections omit palettes.
    pub blocks: Option<Vec<State>>,
    pub biomes: Option<Vec<BiomeId>>,
    pub sky_light: Option<Vec<u8>>,
    pub block_light: Option<Vec<u8>>,
    pub extra: Compound,
}
impl Section {
    pub fn empty(y: i8) -> Self {
        Self {
            y,
            blocks: None,
            biomes: None,
            sky_light: None,
            block_light: None,
            extra: Compound::new(),
        }
    }
    fn encode(self) -> Result<Tag> {
        let mut c = self.extra;
        c.insert("Y".into(), Tag::Byte(self.y));
        if let Some(v) = self.blocks {
            if v.len() != 4096 {
                return Err(Error::Palette);
            }
            c.insert("block_states".into(), palette(&v, 4, 10, block_state)?);
        }
        if let Some(v) = self.biomes {
            if v.len() != 64 {
                return Err(Error::Palette);
            }
            c.insert(
                "biomes".into(),
                palette(&v, 1, 8, |id| {
                    Ok(Tag::String(biome_name(id).ok_or(Error::Palette)?.into()))
                })?,
            );
        }
        for (k, v) in [
            ("SkyLight", self.sky_light),
            ("BlockLight", self.block_light),
        ] {
            if let Some(b) = v {
                if b.len() != 2048 {
                    return Err(Error::Nbt);
                }
                c.insert(k.into(), Tag::Bytes(b));
            }
        }
        Ok(Tag::Compound(c))
    }
    fn decode(tag: Tag) -> Result<Self> {
        let Tag::Compound(mut c) = tag else {
            return Err(Error::Nbt);
        };
        let Some(Tag::Byte(y)) = c.remove("Y") else {
            return Err(Error::Nbt);
        };
        let blocks = c
            .remove("block_states")
            .map(|t| cells(&t, 4096, 4, parse_state))
            .transpose()?;
        let biomes = c
            .remove("biomes")
            .map(|t| {
                cells(&t, 64, 1, |v| {
                    biome_from_name(v.string()?).ok_or(Error::Palette)
                })
            })
            .transpose()?;
        let mut layer = |k: &str| match c.remove(k) {
            None => Ok(None),
            Some(Tag::Bytes(v)) if v.len() == 2048 => Ok(Some(v)),
            _ => Err(Error::Nbt),
        };
        Ok(Self {
            y,
            blocks,
            biomes,
            sky_light: layer("SkyLight")?,
            block_light: layer("BlockLight")?,
            extra: c,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SerializableChunkData {
    pub pos: ChunkPos,
    pub min_section: i32,
    pub sections: Vec<Section>,
    pub heightmaps: Compound,
    pub structures: Compound,
    /// Includes block_entities, block_ticks, fluid_ticks, Status, LastUpdate,
    /// InhabitedTime, PostProcessing and unknown version-specific fields.
    pub metadata: Compound,
}
impl SerializableChunkData {
    pub fn new(pos: ChunkPos, min_section: i32) -> Self {
        let mut metadata = Compound::from([
            ("Status".into(), Tag::String("minecraft:full".into())),
            ("InhabitedTime".into(), Tag::Long(0)),
            ("LastUpdate".into(), Tag::Long(0)),
            ("isLightOn".into(), Tag::Byte(0)),
        ]);
        for key in ["block_entities", "block_ticks", "fluid_ticks"] {
            metadata.insert(key.into(), Tag::List(10, vec![]));
        }
        metadata.insert("PostProcessing".into(), Tag::List(9, vec![]));
        let structures = ["starts", "References"]
            .map(|k| (k.into(), Tag::Compound(Compound::new())))
            .into();
        Self {
            pos,
            min_section,
            sections: Vec::new(),
            heightmaps: Compound::new(),
            structures,
            metadata,
        }
    }
    fn check(&self) -> Result<()> {
        let mut ys = BTreeSet::new();
        if self.sections.len() > 256 || !self.sections.iter().all(|s| ys.insert(s.y)) {
            return Err(Error::Coordinate);
        }
        if !self
            .heightmaps
            .values()
            .all(|v| matches!(v,Tag::Longs(w) if !w.is_empty()&&w.len()<=256))
        {
            return Err(Error::Nbt);
        }
        for k in ["starts", "References"] {
            if let Some(v) = self.structures.get(k) {
                v.compound()?;
            }
        }
        for k in ["block_entities", "block_ticks", "fluid_ticks"] {
            if let Some(list) = self.metadata.get(k) {
                for t in list.list()? {
                    let c = t.compound()?;
                    if c.field("x")?.int()?.div_euclid(16) != self.pos.x
                        || c.field("z")?.int()?.div_euclid(16) != self.pos.z
                    {
                        return Err(Error::Coordinate);
                    }
                }
            }
        }
        Ok(())
    }
    pub fn into_nbt(self) -> Result<Compound> {
        self.check()?;
        let mut c = self.metadata;
        if let Some(Tag::List(_, entries)) = c.get_mut("block_entities") {
            for entry in entries {
                if let Tag::Compound(be) = entry {
                    if matches!(be.get("id"), Some(Tag::String(id)) if matches!(id.as_str(), "minecraft:furnace" | "minecraft:smoker" | "minecraft:blast_furnace"))
                    {
                        furnace::normalize(be, None)?;
                    }
                }
            }
        }
        version(&mut c)?;
        for (k, v) in [
            ("xPos", self.pos.x),
            ("zPos", self.pos.z),
            ("yPos", self.min_section),
        ] {
            c.insert(k.into(), Tag::Int(v));
        }
        c.insert(
            "sections".into(),
            Tag::List(
                10,
                self.sections
                    .into_iter()
                    .map(Section::encode)
                    .collect::<Result<_>>()?,
            ),
        );
        c.insert("Heightmaps".into(), Tag::Compound(self.heightmaps));
        c.insert("structures".into(), Tag::Compound(self.structures));
        Ok(c)
    }
    pub fn from_nbt(mut c: Compound) -> Result<Self> {
        if c.remove("DataVersion") != Some(Tag::Int(DATA_VERSION)) {
            return Err(Error::Version);
        }
        let mut coord = |k: &str| c.remove(k).ok_or(Error::Coordinate)?.int();
        let pos = ChunkPos {
            x: coord("xPos")?,
            z: coord("zPos")?,
        };
        let min_section = coord("yPos")?;
        let Some(Tag::List(_, sections)) = c.remove("sections") else {
            return Err(Error::Nbt);
        };
        if sections.len() > 256 {
            return Err(Error::Limit);
        }
        let sections = sections
            .into_iter()
            .map(Section::decode)
            .collect::<Result<_>>()?;
        let mut take = |key: &str| match c.remove(key) {
            Some(Tag::Compound(v)) => Ok(v),
            None => Ok(Compound::new()),
            _ => Err(Error::Nbt),
        };
        let out = Self {
            pos,
            min_section,
            sections,
            heightmaps: take("Heightmaps")?,
            structures: take("structures")?,
            metadata: c,
        };
        out.check()?;
        Ok(out)
    }
    /// Convert the generator's Y-fast columns to Anvil YZX sections.
    pub fn from_generated(chunk: &GeneratedChunk) -> Result<Self> {
        let g = chunk.geometry;
        let h = usize::from(g.height);
        if chunk.status != ChunkStatus::Full
            || h == 0
            || h > 4064
            || g.section_count != h / 16
            || h % 16 != 0
            || g.min_y.rem_euclid(16) != 0
            || chunk.blocks_y_fast.len() != h * 256
            || chunk.biome_sections.len() != g.section_count
        {
            return Err(Error::Coordinate);
        }
        let mut out = Self::new(chunk.position, g.min_y.div_euclid(16));
        for layer in 0..g.section_count + 2 {
            let mut s = Section::empty(
                i8::try_from(i64::from(out.min_section) + layer as i64 - 1)
                    .map_err(|_| Error::Coordinate)?,
            );
            if let Some(light) = &chunk.light {
                s.sky_light = light.sky_layer(layer).map(|l| l.to_vec());
                s.block_light = light.block_layer(layer).map(|l| l.to_vec());
            }
            if layer > 0 && layer <= g.section_count {
                s.blocks = Some(
                    (0..4096)
                        .map(|i| chunk.blocks_y_fast[(i % 256) * h + (layer - 1) * 16 + i / 256])
                        .collect(),
                );
                s.biomes = Some(
                    chunk.biome_sections[layer - 1]
                        .iter()
                        .map(|&v| {
                            u16::try_from(v)
                                .ok()
                                .and_then(BiomeId::from_raw)
                                .ok_or(Error::Palette)
                        })
                        .collect::<Result<_>>()?,
                );
            } else if s.sky_light.is_none() && s.block_light.is_none() {
                continue;
            }
            out.sections.push(s);
        }
        out.metadata
            .insert("isLightOn".into(), Tag::Byte(chunk.light.is_some() as i8));
        let mut maps = [[0u32; 256]; 4];
        for (i, column) in chunk.blocks_y_fast.chunks_exact(h).enumerate() {
            for (y, &s) in column.iter().enumerate().rev() {
                if blocks::is_air(s) {
                    continue;
                }
                let solid = blocks::blocks_motion(s);
                let motion = solid || blocks::fluid_at(s).is_some();
                let leaves = blocks::state_to_block(s)
                    .and_then(blocks::block_meta)
                    .is_some_and(|b| b.name.ends_with("_leaves"));
                for (m, hit) in maps
                    .iter_mut()
                    .zip([true, solid, motion, motion && !leaves])
                {
                    if hit && m[i] == 0 {
                        m[i] = y as u32 + 1
                    }
                }
                if maps.iter().all(|m| m[i] != 0) {
                    break;
                }
            }
        }
        for (k, m) in [
            "WORLD_SURFACE",
            "OCEAN_FLOOR",
            "MOTION_BLOCKING",
            "MOTION_BLOCKING_NO_LEAVES",
        ]
        .into_iter()
        .zip(maps)
        {
            out.heightmaps
                .insert(k.into(), Tag::Longs(pack(&m, width(h + 1, 1))?));
        }
        let mut bes = Vec::new();
        for be in &chunk.block_entities {
            let mut c = nbt::decode(&be.nbt_payload, ironleaf_nbt::RootMode::UnnamedNetwork)?;
            let name = blocks::block_entity_type_name(be.be_type).ok_or(Error::Nbt)?;
            c.insert("id".into(), Tag::String(format!("minecraft:{name}")));
            for (k, n) in [("x", be.pos.x), ("y", be.pos.y), ("z", be.pos.z)] {
                c.insert(k.into(), Tag::Int(n));
            }
            bes.push(Tag::Compound(c));
        }
        out.metadata
            .insert("block_entities".into(), Tag::List(10, bes));
        out.check()?;
        Ok(out)
    }
}

impl AnvilStore {
    pub fn write_chunk(&mut self, dim: &str, chunk: SerializableChunkData) -> Result<()> {
        self.write_region(dim, RegionKind::Terrain, chunk.pos, chunk.into_nbt()?)
    }
    pub fn read_chunk(&self, dim: &str, pos: ChunkPos) -> Result<Option<SerializableChunkData>> {
        self.read_region(dim, RegionKind::Terrain, pos)?
            .map(SerializableChunkData::from_nbt)
            .transpose()
    }
}
