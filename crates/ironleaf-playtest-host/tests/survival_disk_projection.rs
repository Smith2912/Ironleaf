//! Actual original acquired-survival -> shared bridge -> file -> projection paths.
//! Windows explicitly refuses unconfirmed durable load. No native/session claim.
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledError, ControlledMiningRules, ControlledSnapshot,
        ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::{MiningProgress, MiningTiming},
    survival_resources::{MaterialUnits, SurvivalResourceProfile},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_playtest_host::survival_bridge::{
    BridgeError, BridgeLimits, BridgePolicy, CaptureFence, ExternalGeneration, TrustedBridgeInput,
    capture_encoded, restore_record,
};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::{ClickButton, Inventory, InventoryAction, ItemId, Stack},
    player_motion::MotionProfile,
};
use ironleaf_storage::{
    actors::ActorRecordLimits,
    playable::PlayableLimits,
    survival_record::{
        SurvivalLimits, SurvivalRecord, decode_survival_record_for, encode_survival_record,
    },
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};

use ironleaf_host::{
    candidate_chunk::{
        CandidateChunkContext, FINITE_CHUNK_COMPARISONS, FiniteCandidateChunkLimits,
        render_candidate_chunk_with_catalogue,
    },
    slice::SliceHost,
    survival_projection::FiniteSurvivalBindings,
};
use ironleaf_integration::section_projection::{ProjectionCredits, StateMapping};
use ironleaf_java::{
    chunk_semantics::{ChunkGeometry, SemanticLimits, decode_heightmaps, decode_light},
    core_profile::CandidateCoreProfile,
    gameplay::{self, ClientboundGameplay, GameplayLimits},
    gameplay_inventory::{self, InventoryLimits, InventoryPayload},
    section_wire::{self, SectionLimits},
};
use ironleaf_storage::{
    RecordLimits,
    host::{
        Durability, HostError, HostStore,
        survival::{LoadedSurvival, SurvivalHostError, SurvivalStoreBinding},
    },
};
use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
const WORLD: [u8; 16] = [1; 16];
const IDENTITY: [u8; 16] = [2; 16];
const RULES: [u8; 16] = [3; 16];
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos {
        x: x - 16,
        y,
        z: z - 16,
    }
}
fn items() -> SurvivalItems {
    SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    }
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 15,
    }
}
fn config() -> Result<ControlledSurvivalConfig, String> {
    Ok(ControlledSurvivalConfig::new(
        SurvivalResourceProfile::new(
            items(),
            [
                BlockState(0),
                BlockState(10),
                BlockState(11),
                BlockState(12),
                BlockState(13),
                BlockState(14),
            ],
            RecipeRules::new(11, 19, 23).map_err(show)?,
            64,
        )
        .map_err(show)?
        .with_protected_solid(BlockState(99))
        .map_err(show)?,
    )
    .with_mining(ControlledMiningRules {
        log: MiningTiming::new(2, 2).map_err(show)?,
        wooden_stone: MiningTiming::new(9, 3).map_err(show)?,
        stone_stone: MiningTiming::new(9, 2).map_err(show)?,
        pickup_delay: 3,
    }))
}
fn protected() -> Vec<(LocalBlockPos, BlockState)> {
    let mut cells = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            cells.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    cells
}
fn policy() -> Result<BridgePolicy, String> {
    BridgePolicy::new(
        TrustedBridgeInput {
            world_id: WORLD,
            identity: IDENTITY,
            rule_binding: RULES,
            config: config()?,
            context: context(),
            chunk: ChunkPos { x: -1, z: -1 },
            source_budget: MaterialUnits { wood: 24, stone: 4 },
        },
        &protected(),
    )
    .map_err(show)
}
fn limits() -> BridgeLimits {
    BridgeLimits {
        record: SurvivalLimits {
            maximum_bytes: 1_048_576,
            maximum_ground_items: 256,
            maximum_tool_durability: 23,
            playable: PlayableLimits {
                maximum_bytes: 1_048_576,
                maximum_identities: 1,
                world: SnapshotLimits {
                    maximum_bytes: 1_048_576,
                    maximum_entries: 4096,
                },
                actors: ActorRecordLimits {
                    maximum_bytes: 1_048_576,
                    maximum_actors: 1,
                    maximum_slots_per_actor: 42,
                    maximum_total_slots: 42,
                },
            },
        },
        capture_entries: 4096,
    }
}

fn fresh() -> Result<FractionalSurvival, String> {
    let mut entries = protected();
    for (x, z, state) in [
        (7, 8, 10),
        (8, 7, 10),
        (9, 8, 10),
        (7, 7, 11),
        (9, 7, 11),
        (7, 9, 11),
        (9, 9, 11),
    ] {
        entries.push((LocalBlockPos { x, y: 1, z }, BlockState(state)));
    }
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: -1, z: -1 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: pos(8, 1, 8),
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context(),
        config()?,
    )
    .map_err(show)
}
fn action(owner: &mut FractionalSurvival, action: ControlledAction) -> Result<(), String> {
    owner
        .prepare_controlled_inventory(owner.controlled_request().map_err(show)?, action)
        .map_err(show)?
        .commit();
    Ok(())
}
fn click(owner: &mut FractionalSurvival, slot: usize, right: bool) -> Result<(), String> {
    action(
        owner,
        ControlledAction::Inventory(InventoryAction::Click {
            slot,
            button: if right {
                ClickButton::Right
            } else {
                ClickButton::Left
            },
        }),
    )
}
fn harvest(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    target: BlockPos,
    duration: u64,
) -> Result<(), String> {
    *sequence += 1;
    owner
        .prepare_controlled_start(progress, *sequence, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    for _ in 0..duration {
        advance_clock(owner)?;
    }
    *sequence += 1;
    owner
        .prepare_controlled_harvest(
            progress,
            owner.controlled_request().map_err(show)?,
            Some(*sequence),
            target,
        )
        .map_err(show)?
        .commit();
    let id = owner
        .controlled_ground()
        .map_err(show)?
        .last()
        .ok_or("drop")?
        .id;
    for _ in 0..3 {
        advance_clock(owner)?;
    }
    owner
        .prepare_controlled_pickup(progress, owner.controlled_request().map_err(show)?, id)
        .map_err(show)?
        .commit();
    Ok(())
}
fn place(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    support: BlockPos,
) -> Result<(), String> {
    *sequence += 1;
    owner
        .prepare_controlled_placement(
            progress,
            owner.controlled_request().map_err(show)?,
            *sequence,
            support,
            1,
            false,
        )
        .map_err(show)?
        .commit();
    Ok(())
}

// Expectations below are literal original quantities; no production balance or
// recipe routine supplies expected counts or material weights.
fn count(owner: &FractionalSurvival, item: ItemId) -> Result<u32, String> {
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    Ok(view
        .actor()
        .inventory
        .slots()
        .iter()
        .flatten()
        .chain(view.menu().cursor().iter())
        .filter(|s| s.item() == item)
        .map(|s| s.count())
        .sum())
}
fn progression() -> Result<FractionalSurvival, String> {
    progression_from(fresh()?)
}
fn progression_from(mut owner: FractionalSurvival) -> Result<FractionalSurvival, String> {
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut seq = 0;
    for (x, z) in [(7, 8), (8, 7), (9, 8)] {
        harvest(&mut owner, &mut progress, &mut seq, pos(x, 1, z), 2)?;
    }
    assert_eq!(count(&owner, items().log)?, 3);
    click(&mut owner, 0, false)?;
    click(&mut owner, 36, false)?;
    for _ in 0..3 {
        action(&mut owner, ControlledAction::TakeRecipe)?;
    }
    click(&mut owner, 0, false)?;
    assert_eq!(count(&owner, items().planks)?, 12);
    click(&mut owner, 0, false)?;
    for cell in 36..40 {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 1, false)?;
    progress.select_slot(1).map_err(show)?;
    place(&mut owner, &mut progress, &mut seq, pos(8, 0, 9))?;
    assert_eq!(count(&owner, items().planks)?, 8);
    assert_eq!(
        owner.editor().block(pos(8, 1, 9)).map_err(show)?,
        BlockState(14)
    );
    click(&mut owner, 0, false)?;
    for cell in [36, 38] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 2, false)?;
    assert_eq!(
        (
            count(&owner, items().planks)?,
            count(&owner, items().stick)?
        ),
        (6, 4)
    );
    action(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, false)?;
    for cell in [41, 42, 43] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    click(&mut owner, 2, false)?;
    for cell in [45, 48] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 2, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 1, false)?;
    action(&mut owner, ControlledAction::Close)?;
    assert_eq!(
        (
            count(&owner, items().planks)?,
            count(&owner, items().stick)?,
            count(&owner, items().wooden_pickaxe)?
        ),
        (3, 2, 1)
    );
    for (x, z) in [(7, 7), (9, 7), (7, 9), (9, 9)] {
        harvest(&mut owner, &mut progress, &mut seq, pos(x, 1, z), 3)?;
    }
    assert_eq!(count(&owner, items().cobblestone)?, 4);
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(4)
    );
    action(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 3, false)?;
    for cell in [41, 42, 43] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 3, false)?;
    click(&mut owner, 2, false)?;
    for cell in [45, 48] {
        click(&mut owner, cell, true)?;
    }
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 4, false)?;
    action(&mut owner, ControlledAction::Close)?;
    assert_eq!(
        (
            count(&owner, items().planks)?,
            count(&owner, items().stick)?,
            count(&owner, items().cobblestone)?,
            count(&owner, items().stone_pickaxe)?
        ),
        (3, 0, 1, 1)
    );
    progress.select_slot(3).map_err(show)?;
    place(&mut owner, &mut progress, &mut seq, pos(8, 0, 7))?;
    assert_eq!(count(&owner, items().cobblestone)?, 0);
    assert_eq!(owner.controlled_tick().map_err(show)?, 39); // 3*(2+3)+4*(3+3)
    assert_eq!(
        owner
            .borrow_controlled_snapshot()
            .map_err(show)?
            .ground()
            .next_id(),
        8
    );
    Ok(owner)
}
fn adopt(owner: FractionalSurvival) -> Result<SliceHost, String> {
    SliceHost::from_controlled_owner(owner).map_err(|_| "adoption".into())
}
fn capture(
    view: &ControlledSnapshot<'_>,
    p: &BridgePolicy,
) -> Result<(Vec<u8>, SurvivalRecord), String> {
    let bytes = capture_encoded(view, p, CaptureFence::observe(view), limits()).map_err(show)?;
    let record = decode_survival_record_for(&bytes, limits().record, WORLD, p.stored_profile())
        .map_err(show)?;
    Ok((bytes, record))
}
fn snapshot(host: &SliceHost, p: &BridgePolicy) -> Result<(Vec<u8>, CaptureFence), String> {
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    Ok((capture(&view, p)?.0, CaptureFence::observe(&view)))
}
fn binding(p: &BridgePolicy) -> SurvivalStoreBinding {
    SurvivalStoreBinding {
        world_id: WORLD,
        identity_key: IDENTITY,
        chunk: ChunkPos { x: -1, z: -1 },
        profile: p.stored_profile().clone(),
        source: ironleaf_storage::survival_record::MaterialUnits { wood: 24, stone: 4 },
        protected_positions: protected(),
    }
}
fn bindings() -> Result<FiniteSurvivalBindings, String> {
    let maps = core::array::from_fn::<_, 7, _>(|i| StateMapping {
        state: BlockState([0, 10, 11, 12, 13, 14, 99][i]),
        external_id: [0, 701, 702, 703, 704, 705, 706][i],
    });
    FiniteSurvivalBindings::new(
        config()?.profile(),
        [501, 502, 503, 504, 505, 506, 507],
        &maps,
    )
    .map_err(show)
}
fn inventory_bytes(host: &SliceHost, maximum_payload_bytes: usize) -> Result<Vec<u8>, String> {
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    bindings()?
        .encode_player_content(
            view.actor().inventory,
            view.menu().cursor(),
            7,
            InventoryLimits {
                maximum_payload_bytes,
            },
        )
        .map_err(show)
}
fn chunk_context() -> Result<CandidateChunkContext, String> {
    let p = CandidateCoreProfile::new().map_err(show)?;
    Ok(CandidateChunkContext {
        minimum_y: -64,
        height: 384,
        dimension: p
            .id("minecraft:dimension_type", "minecraft:overworld")
            .map_err(show)?,
        biome: p
            .id("minecraft:worldgen/biome", "minecraft:plains")
            .map_err(show)?,
        fill_state: BlockState(11),
    })
}
fn chunk_limits() -> FiniteCandidateChunkLimits {
    FiniteCandidateChunkLimits {
        maximum_output_bytes: 131072,
        maximum_cells: 98304,
        maximum_comparisons: FINITE_CHUNK_COMPARISONS,
    }
}
fn credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: 98304,
        comparisons: 688128,
    }
}
fn chunk_bytes(host: &SliceHost) -> Result<Vec<u8>, String> {
    let mut c = credits();
    let output = render_candidate_chunk_with_catalogue(
        host.editor(),
        chunk_context()?,
        &bindings()?,
        chunk_limits(),
        &mut c,
    )
    .map_err(show)?;
    assert_eq!(
        c,
        ProjectionCredits {
            cells: 0,
            comparisons: 0
        }
    );
    Ok(output.into_payload())
}
fn integer(bytes: &[u8], offset: &mut usize) -> Result<usize, String> {
    let mut value = 0;
    for shift in (0..35).step_by(7) {
        let b = *bytes.get(*offset).ok_or("prefix")?;
        *offset += 1;
        value |= usize::from(b & 127) << shift;
        if b & 128 == 0 {
            return Ok(value);
        }
    }
    Err("length".into())
}
fn section_end(bytes: &[u8], start: usize) -> Result<usize, String> {
    let mut offset = start + 4;
    for cells in [4096usize, 64] {
        let bits = usize::from(*bytes.get(offset).ok_or("bits")?);
        offset += 1;
        if bits == 0 {
            integer(bytes, &mut offset)?;
        } else {
            if bits > 8 {
                return Err("bits".into());
            }
            let count = integer(bytes, &mut offset)?;
            for _ in 0..count {
                integer(bytes, &mut offset)?;
            }
            offset += cells.div_ceil(64 / bits) * 8;
        }
    }
    if offset > bytes.len() {
        return Err("extent".into());
    }
    Ok(offset)
}
fn assert_projected_world(host: &SliceHost, cobble: bool) -> Result<Vec<u8>, String> {
    let bytes = chunk_bytes(host)?;
    assert_eq!(&bytes[..8], &[255; 8]);
    let mut offset = 903;
    let len = integer(&bytes, &mut offset)?;
    let end = offset + len;
    let sections = bytes.get(offset..end).ok_or("sections")?;
    let b = bindings()?;
    let mut cursor = 0;
    for section in 0..24 {
        let next = section_end(sections, cursor)?;
        let decoded = section_wire::decode_section_with_catalogue(
            &sections[cursor..next],
            b.section_catalogue(),
            SectionLimits {
                maximum_bytes: 2198,
                maximum_cells: 4160,
                maximum_comparisons: 1049088,
            },
        )
        .map_err(show)?;
        let mut expected = [0; 4096];
        if section == 4 {
            expected[..256].fill(706);
            expected[256 + 9 * 16 + 8] = 705;
            if cobble {
                expected[256 + 7 * 16 + 8] = 703;
            }
        }
        assert_eq!(decoded.blocks, expected);
        assert_eq!(
            decoded.nonair_count,
            if section == 4 {
                257 + u16::from(cobble)
            } else {
                0
            }
        );
        assert_eq!(decoded.fluid_count, 0);
        cursor = next;
    }
    assert_eq!(cursor, sections.len());
    assert_eq!(bytes[end], 0);
    let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
    let mut heights = [65; 256];
    heights[9 * 16 + 8] = 66;
    if cobble {
        heights[7 * 16 + 8] = 66;
    }
    for map in decode_heightmaps(
        &bytes[8..903],
        geometry,
        SemanticLimits { maximum_bytes: 895 },
    )
    .map_err(show)?
    .maps()
    {
        assert_eq!(map.values(geometry).map_err(show)?, heights);
    }
    decode_light(
        &bytes[end + 1..],
        geometry,
        SemanticLimits {
            maximum_bytes: 131072,
        },
    )
    .map_err(show)?;
    Ok(bytes)
}
fn assert_end_custody(host: &SliceHost, stone_wear: u32) -> Result<(), String> {
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    let inv = view.actor().inventory;
    assert_eq!(
        inv.slots()[0].map(|s| (s.item(), s.count())),
        Some((ItemId(102), 3))
    );
    assert_eq!(
        inv.slots()[1]
            .and_then(Stack::wear)
            .map(|w| (w.damage(), w.maximum())),
        Some((4, 11))
    );
    assert_eq!(
        inv.slots()[4]
            .and_then(Stack::wear)
            .map(|w| (w.damage(), w.maximum())),
        Some((stone_wear, 19))
    );
    assert!(
        inv.slots()
            .iter()
            .enumerate()
            .filter(|(i, _)| ![0, 1, 4].contains(i))
            .all(|(_, s)| s.is_none())
    );
    assert!(
        view.menu().cursor().is_none()
            && view.table().is_empty()
            && view.ground().items().is_empty()
    );
    let resources = view.resources();
    assert_eq!(resources.source, MaterialUnits { wood: 24, stone: 4 });
    assert_eq!(resources.destroyed, MaterialUnits { wood: 0, stone: 0 });
    assert_eq!(
        (
            resources.tools[0].issued,
            resources.tools[0].broken,
            resources.tools[0].issued_wear,
            resources.tools[0].spent_wear
        ),
        (1, 0, 11, 4)
    );
    assert_eq!(
        (
            resources.tools[1].issued,
            resources.tools[1].broken,
            resources.tools[1].issued_wear,
            resources.tools[1].spent_wear
        ),
        (1, 0, 19, u64::from(stone_wear))
    );
    // Independent physical balance: table8 + plank3*2 + woodpick8 + stonepick2;
    // stonepick3 + exactly one placed cobble1. Support is enumerated separately.
    assert_balance(&view)?;
    let bytes = inventory_bytes(host, 512)?;
    let InventoryPayload::Content(content) = gameplay_inventory::decode_inventory_payload(
        0x12,
        &bytes,
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?
    else {
        return Err("content".into());
    };
    assert_eq!(content.state_id, 7);
    assert!(content.carried.is_none());
    for (slot, expected) in [
        (36, (502, 3, None)),
        (37, (506, 1, Some(4))),
        (40, (507, 1, (stone_wear != 0).then_some(stone_wear))),
    ] {
        assert_eq!(
            content.slots[slot].map(|s| (s.item_id, s.count, s.damage)),
            Some(expected)
        );
    }
    assert!(
        content
            .slots
            .iter()
            .enumerate()
            .filter(|(i, _)| ![36, 37, 40].contains(i))
            .all(|(_, s)| s.is_none())
    );
    Ok(())
}
static SERIAL: AtomicU64 = AtomicU64::new(1);
struct Root(PathBuf);
impl Root {
    fn new() -> Result<Self, String> {
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..32 {
            let id = SERIAL.fetch_add(1, Ordering::Relaxed);
            let p = parent.join(format!("ironleaf-C4-{}-{id}", std::process::id()));
            match fs::create_dir(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(show(e)),
            }
        }
        Err("fixture bound".into())
    }
    fn store(&self) -> Result<HostStore, String> {
        HostStore::open(
            &self.0,
            RecordLimits {
                maximum_bytes: 1048576,
                maximum_entries: 4096,
            },
        )
        .map_err(show)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn confirmed_or_platform_refusal(
    store: &HostStore,
    b: &SurvivalStoreBinding,
    generation: u64,
) -> Result<Option<LoadedSurvival>, String> {
    match store.load_survival(b, generation, limits().record) {
        Ok(loaded) if cfg!(unix) => {
            assert_eq!(
                loaded.receipt().durability(),
                Durability::FileAndDirectorySynced
            );
            Ok(Some(loaded))
        }
        Ok(_) => Err("unexpected confirmed load on unsupported platform".into()),
        Err(SurvivalHostError::DirectoryUnconfirmed) if cfg!(windows) => Ok(None),
        Err(e) => Err(show(e)),
    }
}

fn assert_balance(view: &ControlledSnapshot<'_>) -> Result<(), String> {
    let mut wood = 0u64;
    let mut stone = 0u64;
    // Explicit literal weights independent of SurvivalResources and ILSR validator.
    for (_, state) in view
        .world()
        .capture_projection_source(4096)
        .map_err(show)?
        .entries
    {
        match state.0 {
            0 | 99 => {}
            10 => wood += 8,
            11 | 12 => stone += 1,
            13 => wood += 2,
            14 => wood += 8,
            _ => return Err("unexpected state".into()),
        }
    }
    let cursor = view.menu().cursor();
    for stack in view
        .actor()
        .inventory
        .slots()
        .iter()
        .flatten()
        .chain(cursor.iter())
        .chain(view.table().cells().iter().flatten())
        .chain(view.ground().items().iter().map(|g| &g.stack))
    {
        let (w, s) = match stack.item().0 {
            101 => (8, 0),
            102 => (2, 0),
            103 => (1, 0),
            104 => (8, 0),
            105 => (0, 1),
            106 => (8, 0),
            107 => (2, 3),
            _ => return Err("unexpected item".into()),
        };
        wood += w * u64::from(stack.count());
        stone += s * u64::from(stack.count());
    }
    assert_eq!((wood, stone), (24, 4));
    Ok(())
}
fn advance_clock(owner: &mut FractionalSurvival) -> Result<(), String> {
    let tick = owner.controlled_tick().map_err(show)? + 1;
    if owner.motion_profile().is_some() {
        owner
            .prepare_motion_step(
                owner.actor().map_err(show)?.revision,
                owner.editor().revision(),
                tick,
                [0.0, 0.0],
                256,
            )
            .map_err(show)?
            .commit();
    } else {
        owner.prepare_controlled_tick(tick).map_err(show)?.commit();
    }
    Ok(())
}
fn mine_drop(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    target: BlockPos,
    duration: u64,
) -> Result<u64, String> {
    *sequence += 1;
    owner
        .prepare_controlled_start(progress, *sequence, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    for _ in 0..duration {
        advance_clock(owner)?;
    }
    *sequence += 1;
    owner
        .prepare_controlled_harvest(
            progress,
            owner.controlled_request().map_err(show)?,
            Some(*sequence),
            target,
        )
        .map_err(show)?
        .commit();
    Ok(owner
        .controlled_ground()
        .map_err(show)?
        .last()
        .ok_or("drop")?
        .id)
}
fn wire_update(host: &SliceHost) -> Result<(), String> {
    let packet = bindings()?
        .block_update(
            pos(8, 1, 7),
            BlockState(12),
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
    // Independent packed26/26/12 literal for (-8,1,-9), not production pack().
    let expected = i64::from_be_bytes([0xff, 0xff, 0xfe, 0x3f, 0xff, 0xff, 0x70, 0x01]);
    assert_eq!(&packet.as_bytes()[..8], &expected.to_be_bytes());
    assert_eq!(
        gameplay::decode_clientbound(
            0x08,
            packet.as_bytes(),
            GameplayLimits {
                maximum_payload_bytes: 64
            }
        )
        .map_err(show)?,
        ClientboundGameplay::BlockUpdate {
            packed_position: expected,
            state_id: 703
        }
    );
    assert_eq!(
        host.editor().block(pos(8, 1, 7)).map_err(show)?,
        BlockState(12)
    );
    Ok(())
}

#[test]
fn acquired_loop_shared_capture_real_file_and_platform_qualified_reconnect() -> Result<(), String> {
    let host = adopt(progression()?)?;
    let p = policy()?;
    let b = binding(&p);
    let root = Root::new()?;
    let mut store = root.store()?;
    assert_end_custody(&host, 0)?;
    wire_update(&host)?;
    let projected = assert_projected_world(&host, true)?;
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    let fence = CaptureFence::observe(&view);
    let (bytes, record) = capture(&view, &p)?;
    assert_balance(&view)?;
    let receipt = store
        .commit_survival(&record, &b, None, limits().record)
        .map_err(show)?;
    assert_eq!(receipt.generation(), 1);
    assert_eq!(CaptureFence::observe(&view), fence);
    assert_eq!(
        receipt.durability(),
        if cfg!(unix) {
            Durability::FileAndDirectorySynced
        } else {
            Durability::DirectoryUnconfirmed
        }
    );
    let file = fs::read(root.0.join("survival.ilpf")).map_err(show)?;
    assert_eq!(&file[..13], b"ILSF\x01\0\0\0\0\0\0\0\x01");
    assert_eq!(&file[13..], bytes.as_slice());
    drop(view);
    assert_eq!(snapshot(&host, &p)?.0, bytes);
    drop(store);
    let mut store = root.store()?;
    assert_eq!(
        store
            .probe_survival(&b, limits().record)
            .map_err(show)?
            .ok_or("missing")?
            .generation(),
        1
    );
    let Some(loaded) = confirmed_or_platform_refusal(&store, &b, 1)? else {
        // This branch is an honest Windows load refusal, not a restore from file bytes.
        assert_eq!(snapshot(&host, &p)?.0, bytes);
        assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, file);
        return Ok(());
    };
    let old_request = host.controlled_request().map_err(show)?;
    let mut restored = restore_record(
        loaded.record(),
        &p,
        ExternalGeneration::new(1, loaded.receipt().generation()).map_err(show)?,
        limits(),
        None,
    )
    .map_err(show)?;
    assert_eq!(
        encode_survival_record(loaded.record(), limits().record).map_err(show)?,
        bytes
    );
    assert_ne!(restored.controlled_request().map_err(show)?, old_request);
    let resumed = adopt(restored)?;
    assert_eq!(snapshot(&resumed, &p)?.0, bytes);
    assert_end_custody(&resumed, 0)?;
    assert_eq!(assert_projected_world(&resumed, true)?, projected);
    // Return the same complete custody, then continue with a new legitimate mining
    // handle. Neither an old connection token nor a captured snapshot grants this.
    let parts = resumed.into_controlled_parts().map_err(|_| "handback")?;
    restored = FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    assert!(matches!(
        restored.prepare_controlled_inventory(old_request, ControlledAction::Close),
        Err(ControlledError::Stale)
    ));
    let mut progress = restored.controlled_mining_progress().map_err(show)?;
    progress.select_slot(4).map_err(show)?;
    let mut seq = 0;
    harvest(&mut restored, &mut progress, &mut seq, pos(8, 1, 7), 2)?;
    assert_eq!(
        restored.actor().map_err(show)?.inventory.slots()[4]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(1)
    );
    action(
        &mut restored,
        ControlledAction::Inventory(InventoryAction::SwapOffhand { slot: 2 }),
    )?;
    let before = adopt(restored)?;
    let before_capture = snapshot(&before, &p)?;
    let parts = before.into_controlled_parts().map_err(|_| "handback")?;
    restored = FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    progress = restored.controlled_mining_progress().map_err(show)?;
    // West neighbor is unavailable; no debit/source change can occur.
    assert!(
        restored
            .prepare_controlled_placement(
                &mut progress,
                restored.controlled_request().map_err(show)?,
                1,
                pos(0, 0, 8),
                4,
                true
            )
            .is_err()
    );
    let host_after_refusal = adopt(restored)?;
    assert_eq!(snapshot(&host_after_refusal, &p)?.0, before_capture.0);
    let parts = host_after_refusal
        .into_controlled_parts()
        .map_err(|_| "handback")?;
    restored = FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    progress = restored.controlled_mining_progress().map_err(show)?;
    restored
        .prepare_controlled_placement(
            &mut progress,
            restored.controlled_request().map_err(show)?,
            1,
            pos(8, 0, 7),
            1,
            true,
        )
        .map_err(show)?
        .commit();
    let resumed = adopt(restored)?;
    assert_end_custody(&resumed, 1)?;
    assert_projected_world(&resumed, true)?;
    let view = resumed.borrow_controlled_snapshot().map_err(show)?;
    assert_eq!(view.ground().next_id(), 9);
    assert_eq!(view.ground().tick(), 44);
    let (next_bytes, next_record) = capture(&view, &p)?;
    let next = store
        .commit_survival(&next_record, &b, Some(1), limits().record)
        .map_err(show)?;
    assert_eq!(next.generation(), 2);
    let loaded = store.load_survival(&b, 2, limits().record).map_err(show)?;
    assert_eq!(
        encode_survival_record(loaded.record(), limits().record).map_err(show)?,
        next_bytes
    );
    assert_eq!(snapshot(&host, &p)?.0, bytes); // Original borrowed source was never retired.
    Ok(())
}

#[test]
fn actual_retained_inputs_delayed_drop_and_airborne_clock_survive_qualified_file_load()
-> Result<(), String> {
    // The existing enable gate is fresh-owner only. Select the explicit physics
    // policy before any acquisition; every interval then uses the coupled owner.
    let motion = MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?;
    let mut owner = fresh()?;
    owner.enable_motion(motion).map_err(show)?;
    let mut owner = progression_from(owner)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    progress.select_slot(4).map_err(show)?;
    let id = mine_drop(&mut owner, &mut progress, &mut 0, pos(8, 1, 7), 2)?;
    assert_eq!(id, 8);
    action(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, false)?;
    click(&mut owner, 41, true)?;
    owner
        .prepare_motion_controls(ironleaf_sim::ground_locomotion::GroundControls {
            jump_requested: true,
            ..Default::default()
        })
        .map_err(show)?
        .commit();
    owner
        .prepare_motion_step(
            owner.actor().map_err(show)?.revision,
            owner.editor().revision(),
            42,
            [0.0, 0.0],
            256,
        )
        .map_err(show)?
        .commit();
    let host = adopt(owner)?;
    let p = policy()?;
    let b = binding(&p);
    let root = Root::new()?;
    let mut store = root.store()?;
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    assert_balance(&view)?;
    assert_eq!(view.ground().next_id(), 9);
    assert_eq!(view.ground().tick(), 42);
    assert_eq!(view.ground().items()[0].available_at, 44);
    assert!(!view.motion().ok_or("motion")?.grounded);
    assert_eq!(
        view.menu().cursor().map(|s| (s.item(), s.count())),
        Some((ItemId(102), 2))
    );
    assert_eq!(view.table().cells()[0].map(Stack::count), Some(1));
    let (bytes, record) = capture(&view, &p)?;
    store
        .commit_survival(&record, &b, None, limits().record)
        .map_err(show)?;
    drop(view);
    drop(store);
    let store = root.store()?;
    let Some(loaded) = confirmed_or_platform_refusal(&store, &b, 1)? else {
        assert_eq!(
            &fs::read(root.0.join("survival.ilpf")).map_err(show)?[13..],
            bytes.as_slice()
        );
        return Ok(());
    };
    let mut restored = restore_record(
        loaded.record(),
        &p,
        ExternalGeneration::new(1, loaded.receipt().generation()).map_err(show)?,
        limits(),
        Some(motion),
    )
    .map_err(show)?;
    assert_eq!(
        restored.controlled_context().map_err(show)?,
        ironleaf_integration::fractional_survival::ControlledMenuContext::RetainedTable
    );
    let host_restored = adopt(restored)?;
    assert_eq!(snapshot(&host_restored, &p)?.0, bytes);
    assert_projected_world(&host_restored, false)?;
    let parts = host_restored.into_controlled_parts().map_err(|_| "parts")?;
    restored =
        FractionalSurvival::restore_controlled_with_motion(parts, context(), config()?, motion)
            .map_err(show)?;
    assert!(
        restored
            .prepare_controlled_inventory(
                restored.controlled_request().map_err(show)?,
                ControlledAction::TakeRecipe
            )
            .is_err()
    );
    action(&mut restored, ControlledAction::Close)?;
    let mut progress = restored.controlled_mining_progress().map_err(show)?;
    assert!(
        restored
            .prepare_controlled_pickup(
                &mut progress,
                restored.controlled_request().map_err(show)?,
                id
            )
            .is_err()
    );
    for tick in [43, 44] {
        restored
            .prepare_motion_step(
                restored.actor().map_err(show)?.revision,
                restored.editor().revision(),
                tick,
                [0.0, 0.0],
                256,
            )
            .map_err(show)?
            .commit();
    }
    restored
        .prepare_controlled_pickup(
            &mut progress,
            restored.controlled_request().map_err(show)?,
            id,
        )
        .map_err(show)?
        .commit();
    let host = adopt(restored)?;
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    assert_balance(&view)?;
    assert!(
        view.ground().items().is_empty()
            && view.table().is_empty()
            && view.menu().cursor().is_none()
    );
    assert_eq!(view.ground().next_id(), 9);
    assert_eq!(view.ground().tick(), 44);
    assert_eq!(view.resources().tools[0].spent_wear, 4);
    assert_eq!(view.resources().tools[1].spent_wear, 1);
    assert!(inventory_bytes(&host, 512)?.len() > 46);
    Ok(())
}

#[test]
fn live_capture_fence_projection_quotas_and_prepared_output_refusal_keep_source()
-> Result<(), String> {
    let mut host = adopt(progression()?)?;
    let p = policy()?;
    let before = snapshot(&host, &p)?;
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    let mut low = limits();
    low.capture_entries = 0;
    assert!(capture_encoded(&view, &p, CaptureFence::observe(&view), low).is_err());
    assert!(
        bindings()?
            .encode_player_content(
                view.actor().inventory,
                view.menu().cursor(),
                7,
                InventoryLimits {
                    maximum_payload_bytes: 1
                }
            )
            .is_err()
    );
    let b = bindings()?;
    let mut c = credits();
    let mut l = chunk_limits();
    l.maximum_output_bytes = 1;
    assert!(
        render_candidate_chunk_with_catalogue(view.world(), chunk_context()?, &b, l, &mut c)
            .is_err()
    );
    assert_eq!(c, credits());
    let mut l = chunk_limits();
    l.maximum_comparisons = 688127;
    assert!(
        render_candidate_chunk_with_catalogue(view.world(), chunk_context()?, &b, l, &mut c)
            .is_err()
    );
    assert_eq!(c, credits());
    let incomplete = [StateMapping {
        state: BlockState(0),
        external_id: 0,
    }];
    assert!(
        FiniteSurvivalBindings::new(
            config()?.profile(),
            [501, 502, 503, 504, 505, 506, 507],
            &incomplete
        )
        .is_err()
    );
    drop(view);
    assert_eq!(snapshot(&host, &p)?, before);
    // These recipe inputs are acquired planks from the complete progression.
    // Exercise real crafting output admission through the host's original guard.
    for (slot, button) in [
        (0, ClickButton::Left),
        (36, ClickButton::Right),
        (38, ClickButton::Right),
        (0, ClickButton::Left),
    ] {
        host.prepare_controlled_inventory(
            host.controlled_request().map_err(show)?,
            ControlledAction::Inventory(InventoryAction::Click { slot, button }),
        )
        .map_err(show)?
        .commit();
    }
    let recipe_before = snapshot(&host, &p)?;
    assert_eq!(
        host.controlled_recipe_preview()
            .map_err(show)?
            .map(|v| (v.output.item(), v.output.count())),
        Some((ItemId(103), 4))
    );
    let prepared = host
        .prepare_controlled_inventory(
            host.controlled_request().map_err(show)?,
            ControlledAction::TakeRecipe,
        )
        .map_err(show)?;
    assert!(
        b.encode_player_content(
            prepared.inventory(),
            prepared.cursor(),
            7,
            InventoryLimits {
                maximum_payload_bytes: 1
            }
        )
        .is_err()
    );
    drop(prepared);
    assert_eq!(snapshot(&host, &p)?, recipe_before);
    let prepared = host
        .prepare_controlled_inventory(
            host.controlled_request().map_err(show)?,
            ControlledAction::TakeRecipe,
        )
        .map_err(show)?;
    let bytes = b
        .encode_player_content(
            prepared.inventory(),
            prepared.cursor(),
            7,
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(show)?;
    let InventoryPayload::Content(content) = gameplay_inventory::decode_inventory_payload(
        0x12,
        &bytes,
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?
    else {
        return Err("content".into());
    };
    assert_eq!(
        content.carried.map(|s| (s.item_id, s.count)),
        Some((503, 4))
    );
    assert_eq!(
        content.slots[36].map(|s| (s.item_id, s.count)),
        Some((502, 1))
    );
    assert!(content.slots[1].is_none() && content.slots[3].is_none());
    prepared.commit();
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    let now = CaptureFence::observe(&view);
    assert_ne!(now, recipe_before.1);
    assert!(matches!(
        capture_encoded(&view, &p, recipe_before.1, limits()),
        Err(BridgeError::Fence)
    ));
    assert_balance(&view)?;
    drop(view);
    host.prepare_controlled_inventory(
        host.controlled_request().map_err(show)?,
        ControlledAction::Inventory(InventoryAction::Click {
            slot: 2,
            button: ClickButton::Left,
        }),
    )
    .map_err(show)?
    .commit();
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    assert_eq!(
        view.actor().inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((ItemId(102), 1))
    );
    assert_eq!(
        view.actor().inventory.slots()[2].map(|s| (s.item(), s.count())),
        Some((ItemId(103), 4))
    );
    assert!(view.menu().cursor().is_none());
    assert_balance(&view)?;
    assert_projected_world(&host, true)?;
    Ok(())
}

#[test]
fn actual_store_policy_generation_and_partial_evidence_refusals_preserve_live_owner()
-> Result<(), String> {
    let host = adopt(progression()?)?;
    let p = policy()?;
    let before = snapshot(&host, &p)?;
    let b = binding(&p);
    let root = Root::new()?;
    let mut store = root.store()?;
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    let (_, record) = capture(&view, &p)?;
    store
        .commit_survival(&record, &b, None, limits().record)
        .map_err(show)?;
    let file = fs::read(root.0.join("survival.ilpf")).map_err(show)?;
    for mutation in 0..7 {
        let mut wrong = b.clone();
        match mutation {
            0 => wrong.world_id = [9; 16],
            1 => wrong.identity_key = [9; 16],
            2 => wrong.profile.binding = [9; 16],
            3 => wrong.source.wood = 25,
            4 => {
                wrong.protected_positions.remove(0);
            }
            5 => wrong.protected_positions[0].0.y = -1,
            _ => wrong.profile.tool_durability[0] = 12,
        };
        assert!(store.probe_survival(&wrong, limits().record).is_err());
        assert!(store.load_survival(&wrong, 1, limits().record).is_err());
        assert!(
            store
                .commit_survival(&record, &wrong, Some(1), limits().record)
                .is_err()
        );
        assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, file);
        assert!(!root.0.join("survival.ilpf.tmp").exists());
        assert_eq!(CaptureFence::observe(&view), before.1);
    }
    // Same public profile and opaque rule ID do not excuse a different live
    // pickup policy. Repaired C2 must refuse before even a zero capture quota,
    // leaving the real existing checkpoint and shared source unchanged.
    let wrong_config = config()?.with_mining(ControlledMiningRules {
        log: MiningTiming::new(2, 2).map_err(show)?,
        wooden_stone: MiningTiming::new(9, 3).map_err(show)?,
        stone_stone: MiningTiming::new(9, 2).map_err(show)?,
        pickup_delay: 2,
    });
    let wrong_policy = BridgePolicy::new(
        TrustedBridgeInput {
            world_id: WORLD,
            identity: IDENTITY,
            rule_binding: RULES,
            config: wrong_config,
            context: context(),
            chunk: ChunkPos { x: -1, z: -1 },
            source_budget: MaterialUnits { wood: 24, stone: 4 },
        },
        &protected(),
    )
    .map_err(show)?;
    let mut low = limits();
    low.capture_entries = 0;
    assert!(matches!(
        capture_encoded(&view, &wrong_policy, before.1, low),
        Err(BridgeError::Profile)
    ));
    assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, file);
    assert_eq!(capture(&view, &p)?.0, before.0);
    assert!(matches!(
        store.commit_survival(&record, &b, None, limits().record),
        Err(SurvivalHostError::Host(HostError::GenerationConflict {
            expected: None,
            actual: Some(1)
        }))
    ));
    fs::write(
        root.0.join("survival.ilpf.tmp"),
        b"retained partial evidence",
    )
    .map_err(show)?;
    assert!(matches!(
        store.probe_survival(&b, limits().record),
        Err(SurvivalHostError::Host(HostError::TempExists))
    ));
    assert!(
        store
            .commit_survival(&record, &b, Some(1), limits().record)
            .is_err()
    );
    assert_eq!(
        fs::read(root.0.join("survival.ilpf.tmp")).map_err(show)?,
        b"retained partial evidence"
    );
    assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, file);
    drop(view);
    assert_eq!(snapshot(&host, &p)?, before);
    assert_end_custody(&host, 0)?;
    Ok(())
}
