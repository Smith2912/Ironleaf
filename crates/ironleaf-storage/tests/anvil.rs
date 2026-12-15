//! Synthetic 26.3 fixtures, independent of installed game files.
use ironleaf_model::{BiomeId, BlockPos, ChunkPos, MAX_VANILLA_BLOCK_STATE, VanillaBlockState};
use ironleaf_nbt::RootMode::NamedFile;
use ironleaf_sim::entities::entity_from_name;
use ironleaf_storage::{
    actors::StoredToolWear,
    anvil::{chunk::*, *},
    region_checkpoint::*,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Result<Self> {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "ironleaf-anvil-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const DIM: &str = "minecraft:overworld";
const NEG: ChunkPos = ChunkPos { x: -1, z: -33 };
const ID: [u8; 16] = [0xab; 16];

#[test]
fn all_states_and_non_spanning_words() -> Result<()> {
    for id in 0..=MAX_VANILLA_BLOCK_STATE {
        let state = VanillaBlockState(id);
        assert_eq!(parse_state(&block_state(state)?)?, state);
    }
    let mut v = [0; 13];
    v[11] = 31;
    v[12] = 17;
    assert_eq!(pack(&v, 5)?, [31 << 55, 17]);
    assert_eq!(unpack(&[31 << 55, 17], 5, 13)?, v);
    assert!(pack(&[32], 5).is_err());
    assert!(unpack(&[0], 5, 13).is_err());
    Ok(())
}

#[test]
fn level_rotation_lock_data_json_and_paths() -> Result<()> {
    let dir = Temp::new()?;
    let mut store = AnvilStore::open(&dir.0)?;
    assert!(AnvilStore::open(&dir.0).is_err());
    #[cfg(unix)]
    assert_eq!(fs::read(dir.0.join("session.lock"))?, "☃".as_bytes());
    let level = Compound::from([
        ("LevelName".into(), Tag::String("🌱\0世界".into())),
        ("DataVersion".into(), Tag::Int(DATA_VERSION)),
    ]);
    store.write_level(level.clone())?;
    assert_eq!(store.read_level_old()?, None);
    let bytes = fs::read(dir.0.join("level.dat"))?;
    assert_eq!(&bytes[..3], &[31, 139, 8]);
    assert_eq!(&gunzip(&bytes)?[..10], b"\x0a\0\0\x0a\0\x04Data");
    store.write_level(Compound::new())?;
    assert_eq!(fs::read(dir.0.join("level.dat_old"))?, bytes);
    assert_eq!(store.read_level_old()?, Some(level.clone()));
    store.write_saved_data("custom:maps/a", level.clone())?;
    assert!(dir.0.join("data/custom/maps/a.dat").is_file());
    for bad in [
        "../bad",
        "minecraft:..",
        "a:b/../c",
        "a:/b",
        "a:b//c",
        "a:b\\c",
        "A:B",
        "a:",
    ] {
        assert!(store.write_saved_data(bad, Compound::new()).is_err());
        assert!(store.read_region(bad, RegionKind::Poi, NEG).is_err());
    }
    let json = br#"{"stats":{"minecraft:custom":{"minecraft:jump":7}},"DataVersion":5023}"#;
    for kind in [PlayerJson::Advancements, PlayerJson::Stats] {
        store.write_player_json(ID, kind, json)?;
        for bad in [b"[]".as_slice(), b"{", br#"{"x":[1,]}"#, br#"{"x":null}1"#] {
            assert!(store.write_player_json(ID, kind, bad).is_err())
        }
        assert_eq!(
            store.read_player_json(ID, kind)?.as_deref(),
            Some(json.as_slice())
        );
    }
    drop(store);
    let mut store = AnvilStore::open(&dir.0)?;
    assert_eq!(store.read_saved_data("custom:maps/a")?, Some(level));
    let mut broken = bytes;
    broken[10] ^= 1;
    fs::write(dir.0.join("level.dat"), &broken)?;
    assert!(store.write_level(Compound::new()).is_err());
    assert_eq!(fs::read(dir.0.join("level.dat"))?, broken);
    Ok(())
}

#[test]
fn region_header_neighbors_and_negative_coordinates() -> Result<()> {
    let dir = Temp::new()?;
    let mut store = AnvilStore::open(&dir.0)?;
    let mut chunk = SerializableChunkData::new(NEG, -4);
    let mut s = Section::empty(-4);
    s.blocks = Some((0..4096).map(|i| VanillaBlockState(i % 317)).collect());
    s.biomes = Some((0..64).map(|i| BiomeId(i % 5)).collect());
    s.sky_light = Some(vec![0xff; 2048]);
    s.block_light = Some(vec![0x23; 2048]);
    chunk.sections.push(s);
    chunk
        .heightmaps
        .insert("WORLD_SURFACE".into(), Tag::Longs(pack(&[384; 256], 9)?));
    chunk.structures.insert(
        "References".into(),
        Tag::Compound(Compound::from([(
            "minecraft:fortress".into(),
            Tag::Longs(vec![-40, 12]),
        )])),
    );
    chunk.metadata.insert("extra".into(), Tag::Short(9));
    let neighbor = SerializableChunkData::new(ChunkPos { x: -32, z: -64 }, -4);
    store.write_chunk(DIM, chunk.clone())?;
    let path = dir
        .0
        .join("dimensions/minecraft/overworld/region/r.-1.-2.mca");
    let bytes = fs::read(&path)?;
    assert_eq!(bytes.len() % 4096, 0);
    assert_eq!(&bytes[4092..4095], &[0, 0, 2]);
    assert_eq!(bytes[8196], 2);
    assert_ne!(&bytes[8188..8192], &[0; 4]);
    store.write_chunk(DIM, neighbor.clone())?;
    store.write_chunk(DIM, chunk.clone())?;
    assert_eq!(store.read_chunk(DIM, NEG)?, Some(chunk));
    assert_eq!(store.read_chunk(DIM, neighbor.pos)?, Some(neighbor.clone()));
    assert_eq!(store.read_chunk("minecraft:the_end", NEG)?, None);
    let mut bytes = fs::read(&path)?;
    bytes.copy_within(0..4, 4092);
    fs::write(&path, &bytes)?;
    assert!(store.read_chunk(DIM, NEG).is_err());
    assert!(store.write_chunk(DIM, neighbor).is_err());
    assert_eq!(bytes, fs::read(path)?);
    Ok(())
}

#[test]
fn external_poi_is_reclaimed_when_record_shrinks() -> Result<()> {
    let dir = Temp::new()?;
    let mut store = AnvilStore::open(&dir.0)?;
    let mut x = 9u32;
    let noise = (0..1_100_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    let big = Compound::from([
        ("DataVersion".into(), Tag::Int(DATA_VERSION)),
        ("noise".into(), Tag::Bytes(noise)),
    ]);
    let dim = "custom:deep/caves";
    store.write_region(dim, RegionKind::Poi, NEG, big.clone())?;
    let base = dir.0.join("dimensions/custom/deep/caves/poi");
    let mcc = base.join("c.-1.-33.mcc");
    assert!(mcc.is_file());
    assert_eq!(
        &fs::read(base.join("r.-1.-2.mca"))?[8192..8197],
        &[0, 0, 0, 1, 130]
    );
    assert_eq!(store.read_region(dim, RegionKind::Poi, NEG)?, Some(big));
    store.write_region(dim, RegionKind::Poi, NEG, Compound::new())?;
    assert!(!mcc.exists());
    assert!(store.read_region(dim, RegionKind::Poi, NEG)?.is_some());
    store.delete_region_record(dim, RegionKind::Poi, NEG)?;
    assert!(store.read_region(dim, RegionKind::Poi, NEG)?.is_none());
    Ok(())
}

#[test]
fn independently_framed_records_and_checksums() -> Result<()> {
    // Python stdlib gzip and zlib over the manually framed DataVersion compound.
    let raw = &[
        10, 0, 0, 3, 0, 11, 68, 97, 116, 97, 86, 101, 114, 115, 105, 111, 110, 0, 0, 19, 159, 0,
    ];
    let z = &[
        120, 156, 227, 98, 96, 96, 102, 224, 118, 73, 44, 73, 12, 75, 45, 42, 206, 204, 207, 99,
        96, 16, 158, 207, 0, 0, 50, 84, 5, 43,
    ];
    let gz = &[
        31, 139, 8, 0, 0, 0, 0, 0, 2, 3, 227, 98, 96, 96, 102, 224, 118, 73, 44, 73, 12, 75, 45,
        42, 206, 204, 207, 99, 96, 16, 158, 207, 0, 0, 73, 218, 128, 169, 22, 0, 0, 0,
    ];
    let dir = Temp::new()?;
    let store = AnvilStore::open(&dir.0)?;
    let folder = dir.0.join("dimensions/minecraft/the_nether/poi");
    fs::create_dir_all(&folder)?;
    let path = folder.join("r.0.0.mca");
    let mut region = vec![0; 12288];
    region[..4].copy_from_slice(&[0, 0, 2, 1]);
    for (id, data) in [(1, gz.as_slice()), (2, z.as_slice()), (3, raw.as_slice())] {
        region[8192..8196].copy_from_slice(&(data.len() as u32 + 1).to_be_bytes());
        region[8196] = id;
        region[8197..8197 + data.len()].copy_from_slice(data);
        fs::write(&path, &region)?;
        assert_eq!(
            store.read_region(
                "minecraft:the_nether",
                RegionKind::Poi,
                ChunkPos { x: 0, z: 0 }
            )?,
            Some(Compound::from([("DataVersion".into(), Tag::Int(5023))]))
        );
    }
    let mut corrupt = *gz;
    for i in 33..41 {
        corrupt[i] ^= 1;
        assert!(gunzip(&corrupt).is_err());
        corrupt[i] ^= 1
    }
    for n in 0..raw.len() {
        assert!(nbt::decode(&raw[..n], NamedFile).is_err());
    }
    Ok(())
}

#[test]
fn player_and_item_entity_survive_reopen() -> Result<()> {
    let dir = Temp::new()?;
    let mut store = AnvilStore::open(&dir.0)?;
    let mut p = StoredPlayerV3 {
        gameplay: None,
        player_uuid: ID,
        dimension_key: DIM.into(),
        position: [-4.5, 67., 8.],
        velocity: [1., 0., -1.],
        rotation: [40., -6.],
        motion: Some(StoredRegionMotion {
            position: [1., 2., 3.],
            vertical_velocity: 0.5,
            grounded: true,
            jump_held: true,
            jump_delay: 2,
            crouching: true,
            sprinting: false,
            jump_requested: false,
        }),
        health: 16.,
        food: 18,
        saturation: 3.,
        exhaustion: 0.75,
        air_ticks: 120,
        xp_level: 19,
        xp_progress: 0.25,
        xp_total: 420,
        selected_slot: 7,
        respawn: Some((
            "minecraft:the_end".into(),
            BlockPos { x: 42, y: 64, z: 2 },
            true,
        )),
        effects: vec![StoredEffectV3 {
            effect_id: 2,
            amplifier: 1,
            duration_ticks: 360,
            ambient: true,
            show_particles: false,
            show_icon: true,
        }],
        inventory_max_count: 64,
        slots: std::array::from_fn(|_| None),
        ender_chest: std::array::from_fn(|_| None),
        cursor: Some(StoredStackV3::plain(9, 2)),
        ledger: StoredRegionLedger {
            revision: u64::MAX,
            ..Default::default()
        },
    };
    p.slots[4] = Some(StoredStackV3 {
        item: 23,
        count: 1,
        wear: Some(StoredToolWear {
            damage: 4,
            maximum: 56,
        }),
        components_payload: vec![1, 255, 2],
    });
    p.slots[39] = Some(StoredStackV3::plain(5, 1));
    p.slots[40] = Some(StoredStackV3::plain(6, 1));
    p.ender_chest[26] = Some(StoredStackV3::plain(7, 1));
    store.write_player(&p)?;
    let bytes = fs::read(
        dir.0
            .join("players/data/abababab-abab-abab-abab-abababababab.dat"),
    )?;
    let root = nbt::decode(&gunzip(&bytes)?, NamedFile)?;
    assert_eq!(root["UUID"], Tag::Ints(vec![0xababababu32 as i32; 4]));
    assert_eq!(
        root["Inventory"].list()?[0].compound()?["Slot"],
        Tag::Byte(4)
    );
    assert!(root["equipment"].compound()?.contains_key("offhand"));
    let mut extended = root;
    extended.insert("playerGameType".into(), Tag::Int(1));
    store.write_player_data(extended)?;
    store.write_player(&p)?;
    let kept = store.read_player_data(ID)?.ok_or(Error::Actor)?;
    assert_eq!(kept["playerGameType"], Tag::Int(1));
    assert_eq!(actors::parse_player(&kept)?, p);
    p.effects.push(StoredEffectV3 {
        effect_id: ironleaf_sim::combat_effects::EffectId::ABSORPTION.0,
        amplifier: 0,
        duration_ticks: 100,
        ambient: false,
        show_particles: true,
        show_icon: true,
    });
    // A legacy record, a saved zero, and a partial balance are distinct.
    for gameplay in [
        Some(StoredPlayerGameplay {
            mode: 2,
            absorption: 0.,
        }),
        None,
        Some(StoredPlayerGameplay {
            mode: 3,
            absorption: 1.5,
        }),
    ] {
        p.gameplay = gameplay;
        store.write_player(&p)?;
        let raw = store.read_player_data(ID)?.ok_or(Error::Actor)?;
        assert_eq!(raw["playerGameType"], Tag::Int(1));
        assert_eq!(raw.contains_key("ironleaf:gameplay"), gameplay.is_some());
        assert_eq!(actors::parse_player(&raw)?, p);
    }
    let mut bad = actors::player_nbt(&p)?;
    for (mode, amount) in [(4, 0.), (2, 5.), (0, f32::NAN)] {
        bad.insert(
            "ironleaf:gameplay".into(),
            Tag::Compound(Compound::from([
                ("mode".into(), Tag::Byte(mode)),
                ("absorption".into(), Tag::Float(amount)),
            ])),
        );
        assert!(actors::parse_player(&bad).is_err());
    }
    let item = StoredEntityRecord {
        type_id: entity_from_name("item").ok_or(Error::Actor)?.0,
        uuid: ID,
        position: [-10., 64., -520.],
        velocity: [0.1, 0., 0.2],
        rotation: [18., 1.],
        health: 5.,
        payload: vec![0xff, 3],
        instance: None,
        kind: Some(StoredEntityKindV3::Item {
            item: 1,
            count: 24,
            pickup_delay: 5,
        }),
    };
    store.write_entities(DIM, NEG, std::slice::from_ref(&item))?;
    drop(store);
    let store = AnvilStore::open(&dir.0)?;
    assert_eq!(store.read_player(ID)?, Some(p));
    let mut raw = actors::entity_nbt(&item)?;
    raw.remove("ironleaf:kind");
    assert_eq!(actors::parse_entity(&raw)?, item);
    raw.insert("OnGround".into(), Tag::Byte(1));
    raw.insert("Fire".into(), Tag::Short(22));
    let inst = actors::parse_entity(&raw)?.instance.ok_or(Error::Actor)?;
    assert!(inst.on_ground);
    assert_eq!(inst.fire_ticks, 22);
    assert_eq!(store.read_entities(DIM, NEG)?, Some(vec![item]));
    Ok(())
}

#[cfg(unix)]
#[test]
fn reject_symlinked_dimension() -> Result<()> {
    let dir = Temp::new()?;
    let mut store = AnvilStore::open(&dir.0)?;
    std::os::unix::fs::symlink(&dir.0, dir.0.join("dimensions"))?;
    assert!(
        store
            .write_region(DIM, RegionKind::Poi, NEG, Compound::new())
            .is_err()
    );
    assert!(!dir.0.join("minecraft").exists());
    Ok(())
}

#[test]
fn generator_columns_light_and_biomes_roundtrip() -> Result<()> {
    use ironleaf_model::DimensionId;
    use ironleaf_world::vanilla_generator::VanillaChunkGenerator;
    let generated = VanillaChunkGenerator::new(DimensionId::End, 42)
        .and_then(|mut g| g.generate_chunk(NEG))
        .map_err(|_| Error::Coordinate)?;
    let chunk = SerializableChunkData::from_generated(&generated)?;
    assert_eq!(chunk.heightmaps.len(), 4);
    let dir = Temp::new()?;
    let mut store = AnvilStore::open(&dir.0)?;
    store.write_chunk("minecraft:the_end", chunk.clone())?;
    let saved = store
        .read_chunk("minecraft:the_end", NEG)?
        .ok_or(Error::Region)?;
    assert_eq!(saved, chunk);
    drop(store);
    let region = dir.0.join("dimensions/minecraft/the_end/region");
    let file = region.join("r.-1.-2.mca");
    let bytes = fs::read(&file)?;
    fs::remove_file(dir.0.join("session.lock"))?;
    assert_eq!(read_terrain_snapshot(&region, NEG)?, Some(chunk));
    assert_eq!(
        read_terrain_snapshot(&region, ChunkPos { x: -2, z: -33 })?,
        None
    );
    assert_eq!(fs::read(&file)?, bytes);
    assert!(!dir.0.join("session.lock").exists());
    assert_eq!(fs::read_dir(&region)?.count(), 1);
    let mut total = 0;
    for section in saved.sections {
        if let Some(blocks) = section.blocks {
            for (i, block) in blocks.iter().enumerate() {
                let col = i % 256;
                let y = section.y as usize * 16 + i / 256;
                assert_eq!(*block, generated.blocks_y_fast[col * 256 + y]);
                total += 1;
            }
        }
    }
    assert_eq!(total, generated.blocks_y_fast.len());
    Ok(())
}

#[test]
fn upgrades_legacy_furnace_and_preserves_recipe_counts() -> Result<()> {
    use ironleaf_nbt::RootMode::UnnamedNetwork;
    let recipes = Tag::Compound(Compound::from([("minecraft:glass".into(), Tag::Int(8))]));
    let legacy = Compound::from([
        ("BurnTime".into(), Tag::Short(312)),
        ("CookTimeTotal".into(), Tag::Short(200)),
        ("cooking_time_spent".into(), Tag::Int(80)),
        ("CookTime".into(), Tag::Short(72)),
        ("speed_multiplier".into(), Tag::Float(1.5)),
        ("RecipesUsed".into(), recipes.clone()),
    ]);
    let bytes = nbt::encode(&legacy, UnnamedNetwork)?;
    let updated = furnace::network(&bytes, None)?;
    let fields = nbt::decode(&updated, UnnamedNetwork)?;
    assert_eq!(fields["cooking_time_spent"], Tag::Int(80));
    assert!(!fields.contains_key("BurnTime"));
    assert_eq!(fields["lit_total_time"], Tag::Int(312));
    let active = StoredFurnaceV3 {
        burn_time: 30,
        burn_duration: 48000,
        cook_progress: 5,
        cook_total: 90,
        blast_or_smoker: 1,
        fuel: Some(StoredStackV3::plain(9, 3)),
        ..Default::default()
    };
    let updated = furnace::network(&updated, Some(&active))?;
    let fields = nbt::decode(&updated, UnnamedNetwork)?;
    assert_eq!(fields["id"], Tag::String("minecraft:blast_furnace".into()));
    assert_eq!(fields["lit_total_time"], Tag::Int(48000));
    assert_eq!(fields["lit_time_remaining"], Tag::Int(30));
    assert_eq!(fields["cooking_total_time"], Tag::Int(90));
    assert_eq!(fields["cooking_time_spent"], Tag::Int(5));
    assert_eq!(fields["speed_multiplier"], Tag::Float(1.5));
    assert_eq!(fields["RecipesUsed"], recipes);
    assert_eq!(fields["Items"].list()?[0].compound()?["Slot"], Tag::Byte(1));
    Ok(())
}

#[test]
fn refuses_inconsistent_coordinates_wrong_versions_and_damaged_records() -> Result<()> {
    let dir = Temp::new()?;
    let mut store = AnvilStore::open(&dir.0)?;
    let chunk = SerializableChunkData::new(NEG, -4);
    let mut root = chunk.clone().into_nbt()?;
    root.insert("xPos".into(), Tag::Int(1));
    assert!(matches!(
        store.write_region(DIM, RegionKind::Terrain, NEG, root),
        Err(Error::Coordinate)
    ));
    let mut root = chunk.clone().into_nbt()?;
    root.insert("DataVersion".into(), Tag::Int(1));
    assert!(matches!(
        store.write_region(DIM, RegionKind::Terrain, NEG, root),
        Err(Error::Version)
    ));
    store.write_chunk(DIM, chunk.clone())?;
    let path = dir
        .0
        .join("dimensions/minecraft/overworld/region/r.-1.-2.mca");
    let mut damaged = fs::read(&path)?;
    damaged[8197] ^= 1;
    fs::write(&path, &damaged)?;
    assert!(store.write_chunk(DIM, chunk).is_err());
    assert!(
        store
            .delete_region_record(DIM, RegionKind::Terrain, NEG)
            .is_err()
    );
    assert_eq!(fs::read(&path)?, damaged);
    Ok(())
}

#[test]
fn invalid_nbt_and_palettes_fail_closed() -> Result<()> {
    let dup = b"\x0a\0\0\x01\0\x01a\0\x01\0\x01a\x01\0";
    assert!(nbt::decode(dup, NamedFile).is_err());
    let mixed = Compound::from([("items".into(), Tag::List(3, vec![Tag::Short(5)]))]);
    assert!(nbt::encode(&mixed, NamedFile).is_err());
    let mut nested = Compound::new();
    for _ in 0..50 {
        nested = Compound::from([("k".into(), Tag::Compound(nested))]);
    }
    assert!(nbt::encode(&nested, NamedFile).is_err());
    let mut chunk = SerializableChunkData::new(NEG, -4);
    let mut s = Section::empty(0);
    s.sky_light = Some(vec![0; 2047]);
    chunk.sections.push(s);
    assert!(chunk.into_nbt().is_err());
    let mut root = SerializableChunkData::new(NEG, -4).into_nbt()?;
    let states = Compound::from([
        (
            "palette".into(),
            Tag::List(
                10,
                vec![
                    block_state(VanillaBlockState(0))?,
                    block_state(VanillaBlockState(1))?,
                ],
            ),
        ),
        ("data".into(), Tag::Longs(vec![2; 256])),
    ]);
    let section = Compound::from([
        ("Y".into(), Tag::Byte(0)),
        ("block_states".into(), Tag::Compound(states)),
    ]);
    root.insert(
        "sections".into(),
        Tag::List(10, vec![Tag::Compound(section)]),
    );
    assert!(matches!(
        SerializableChunkData::from_nbt(root),
        Err(Error::Palette)
    ));
    Ok(())
}

#[test]
fn compact_and_mixed_disk_palettes_resolve_default_states() -> Result<()> {
    use ironleaf_model::blocks;

    let stone = Tag::String("minecraft:stone".into());
    let wrapped = Tag::Compound(Compound::from([("".into(), stone.clone())]));
    let expected = blocks::default_state_by_name("stone").ok_or(Error::Palette)?;
    assert_eq!(parse_state(&stone)?, expected);
    assert_eq!(parse_state(&wrapped)?, expected);
    assert!(
        parse_state(&Tag::Compound(Compound::from([
            ("".into(), stone.clone()),
            ("id".into(), Tag::String("minecraft:air".into()))
        ])))
        .is_err()
    );
    assert!(parse_state(&Tag::String("minecraft:unknown_block".into())).is_err());

    let mut root = SerializableChunkData::new(NEG, -4).into_nbt()?;
    let mut indices = vec![0; 4096];
    indices[4095] = 1;
    let log = blocks::default_state_by_name("oak_log").ok_or(Error::Palette)?;
    let sideways = blocks::with_property(log, "axis", "x").ok_or(Error::Palette)?;
    let section = |y, palette| {
        Tag::Compound(Compound::from([
            ("Y".into(), Tag::Byte(y)),
            ("block_states".into(), Tag::Compound(palette)),
        ]))
    };
    root.insert(
        "sections".into(),
        Tag::List(
            10,
            vec![
                section(
                    -4,
                    Compound::from([("palette".into(), Tag::List(8, vec![stone]))]),
                ),
                section(
                    -3,
                    Compound::from([
                        (
                            "palette".into(),
                            Tag::List(10, vec![wrapped, block_state(sideways)?]),
                        ),
                        ("data".into(), Tag::Longs(pack(&indices, 4)?)),
                    ]),
                ),
            ],
        ),
    );
    let nbt = nbt::decode(&nbt::encode(&root, NamedFile)?, NamedFile)?;
    let chunk = SerializableChunkData::from_nbt(nbt)?;
    for section in chunk.sections {
        let states = section.blocks.ok_or(Error::Palette)?;
        assert_eq!(states[0], expected);
        assert_eq!(
            states[4095],
            if section.y == -4 { expected } else { sideways }
        );
    }
    Ok(())
}
