#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ironleaf_integration::edit_owner::{
    ChunkEditor, MAX_CHUNK_BLOCK_ENTITIES, affected_light_chunks_for_edit,
};
use ironleaf_integration::loading_chunk::{
    MAX_VANILLA_CHUNK_BLOCK_ENTITIES, MAXIMUM_VANILLA_CHUNK_BYTES, build_vanilla_block_entity_nbt,
    decode_vanilla_chunk_sections, stage_vanilla_chunk_compressed,
};
use ironleaf_integration::normal_region::{legacy_to_vanilla_block, legacy_to_vanilla_item};
use ironleaf_integration::world_runtime::{
    RuntimeEvent, RuntimeItemStack, WorldRuntime, WorldRuntimeConfig,
};
use ironleaf_java::chunk_semantics::{
    ChunkGeometry, MAXIMUM_SEMANTIC_BYTES, SemanticLimits, decode_light,
};
use ironleaf_java::configuration_exchange::vanilla_dimension_type_wire_id;
use ironleaf_java::gameplay_inventory::{
    ArmorTrimData, BannerPatternLayerData, DATA_COMPONENT_ENCHANTMENTS, InventoryLimits,
    ItemDataComponent, MobEffectDetails, MobEffectInstanceWire, PotionContentsData,
    RegistryOrDirect, TextComponentNbt, VanillaItemStack,
};
use ironleaf_java::multiplayer_packets::{
    CLIENTBOUND_CONTAINER_CLOSE_ID, CLIENTBOUND_GAME_EVENT_ID, CLIENTBOUND_LIGHT_UPDATE_ID,
    CLIENTBOUND_RESPAWN_ID, CLIENTBOUND_SET_TIME_ID, CLIENTBOUND_UPDATE_RECIPES_ID,
    ClientboundMultiplayer, HolderSetWire, RespawnInfo, SERVERBOUND_CHAT_COMMAND_ID,
    SERVERBOUND_CONTAINER_BUTTON_CLICK_ID, SERVERBOUND_PLACE_RECIPE_ID, SERVERBOUND_RENAME_ITEM_ID,
    ServerboundMultiplayer, SlotDisplayWire, TrimPatternHolder, decode_clientbound,
    decode_clientbound_with_geometry, decode_serverbound, encode_clientbound,
    encode_clientbound_with_geometry, encode_serverbound,
};
use ironleaf_model::{
    BlockEntityRecord, BlockEntityTypeId, BlockPos, BlockState, ChunkPos, DimensionGeometry,
    DimensionId, EntityWorldAccess, VanillaBlockState, VanillaItemId, WorldAccess, WorldError,
    blocks, items,
};
use ironleaf_nbt::views::{ValueView, view_exact};
use ironleaf_nbt::{NbtLimits, RootMode};
use ironleaf_sim::ender_dragon::{
    DRAGON_FIRST_KILL_XP, DRAGON_MAX_HEALTH, DragonPhase, EndDragonFight, EnderDragonPartKind,
    SPIKE_COUNT, end_gateway_pos,
};
use ironleaf_sim::entities::villager_trades::{VillagerBiomeType, VillagerProfession};
use ironleaf_sim::entities::{
    EntityKindState, EntityShardManager, EntityTypeId, VillagerOffer, VillagerState,
};
use ironleaf_sim::inventory::ItemId;
use ironleaf_sim::portals::{
    END_PLATFORM_Y, END_SPAWN_POS, EndPortalInsertOutcome, PortalForcer,
    generate_end_spawn_platform, insert_eye_of_ender, is_complete_end_portal_ring,
};
use ironleaf_storage::actors::StoredStack;
use ironleaf_storage::region_checkpoint::{
    REGION_CHECKPOINT_V3_MAGIC, RegionCheckpointV1, RegionCheckpointV2, StoredContainerKind,
    StoredContainerRecord, StoredPlayerRecord, StoredPlayerV3, StoredRegionGround,
    StoredRegionLedger, crc32_ieee, decode_region_checkpoint_v3,
    decode_region_checkpoint_v3_or_upgrade, encode_region_checkpoint, encode_region_checkpoint_v2,
    encode_region_checkpoint_v3,
};
use ironleaf_wire::frame::{FrameLimits, decode_compressed};
use ironleaf_wire::primitive::Reader;
use ironleaf_wire::zlib::{adler32, decompress_zlib};
use ironleaf_world::ChunkSnapshot;
use ironleaf_world::vanilla_generator::VanillaChunkGenerator;
use ironleaf_world::vanilla_structures::{
    PROCESSOR_LIST_COUNT, STRUCTURE_COUNT, TEMPLATE_COUNT, TEMPLATE_POOL_COUNT, TEMPLATES,
    template_from_name,
};

const REF_COMMIT: &str = "2b0e90a6";

fn dbg_err<E: core::fmt::Debug>(err: E) -> String {
    format!("{err:?}")
}

fn repo_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot resolve workspace root from CARGO_MANIFEST_DIR".to_owned())
}

fn git_ls_tree(prefix: &str) -> Result<Vec<String>, String> {
    let root = repo_root()?;
    let out = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["ls-tree", "-r", "--name-only", REF_COMMIT, prefix])
        .output()
        .map_err(|e| format!("failed to run git ls-tree for {prefix}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-tree failed for {REF_COMMIT}:{prefix}: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let stdout = String::from_utf8(out.stdout)
        .map_err(|e| format!("non-utf8 git ls-tree output for {prefix}: {e}"))?;
    Ok(stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

fn git_cat_batch(paths: &[String]) -> Result<Vec<Vec<u8>>, String> {
    let root = repo_root()?;
    let mut child = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn git cat-file --batch: {e}"))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "git cat-file missing stdin".to_owned())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "git cat-file missing stdout".to_owned())?;

    let results = std::thread::scope(|scope| -> Result<Vec<Vec<u8>>, String> {
        let writer = scope.spawn(move || -> Result<(), String> {
            for path in paths {
                writeln!(stdin, "{REF_COMMIT}:{path}")
                    .map_err(|e| format!("failed writing path {path} to git cat-file: {e}"))?;
            }
            drop(stdin);
            Ok(())
        });

        let mut reader = BufReader::new(stdout);
        let mut results = Vec::with_capacity(paths.len());

        for path in paths {
            let mut header = String::new();
            let n = reader
                .read_line(&mut header)
                .map_err(|e| format!("failed reading git cat-file header for {path}: {e}"))?;
            if n == 0 {
                return Err(format!("unexpected EOF from git cat-file for {path}"));
            }
            let header_trim = header.trim_end_matches(['\r', '\n']);
            if header_trim.ends_with(" missing") {
                return Err(format!("missing git object {REF_COMMIT}:{path}"));
            }
            let mut parts = header_trim.split_whitespace();
            let _oid = parts.next();
            let _kind = parts.next();
            let size_str = parts.next().ok_or_else(|| {
                format!("malformed git cat-file header '{header_trim}' for {path}")
            })?;
            let size: usize = size_str
                .parse()
                .map_err(|e| format!("invalid object size '{size_str}' for {path}: {e}"))?;
            let mut buf = vec![0_u8; size];
            reader
                .read_exact(&mut buf)
                .map_err(|e| format!("failed reading {size} bytes for {path}: {e}"))?;
            let mut lf = [0_u8; 1];
            reader
                .read_exact(&mut lf)
                .map_err(|e| format!("failed reading trailing LF for {path}: {e}"))?;
            results.push(buf);
        }

        match writer.join() {
            Ok(res) => res?,
            Err(_) => return Err("git cat-file writer thread failed".to_owned()),
        }
        Ok(results)
    })?;

    let status = child
        .wait()
        .map_err(|e| format!("failed waiting on git cat-file: {e}"))?;
    if !status.success() {
        return Err(format!("git cat-file exited with status {status}"));
    }
    Ok(results)
}

// ---------------------------------------------------------------------------
// Test-Only RFC 1952 Gzip + RFC 1951 Deflate Wrapper Around `ironleaf_wire::zlib`
// ---------------------------------------------------------------------------

fn parse_gzip_slice(gz: &[u8]) -> Result<(&[u8], u32, u32), String> {
    if gz.len() < 18 {
        return Err("gzip stream too short".to_owned());
    }
    if gz[0] != 0x1f || gz[1] != 0x8b || gz[2] != 0x08 {
        return Err("invalid gzip magic/method".to_owned());
    }
    let flg = gz[3];
    let mut pos = 10_usize;
    if (flg & 0x04) != 0 {
        let b = gz
            .get(pos..pos + 2)
            .ok_or_else(|| "truncated gzip FEXTRA".to_owned())?;
        let xlen = usize::from(u16::from_le_bytes([b[0], b[1]]));
        pos += 2 + xlen;
    }
    if (flg & 0x08) != 0 {
        while gz
            .get(pos)
            .copied()
            .ok_or_else(|| "unterminated FNAME".to_owned())?
            != 0
        {
            pos += 1;
        }
        pos += 1;
    }
    if (flg & 0x10) != 0 {
        while gz
            .get(pos)
            .copied()
            .ok_or_else(|| "unterminated FCOMMENT".to_owned())?
            != 0
        {
            pos += 1;
        }
        pos += 1;
    }
    if (flg & 0x02) != 0 {
        pos += 2;
    }
    let trailer_start = gz
        .len()
        .checked_sub(8)
        .ok_or_else(|| "missing gzip trailer".to_owned())?;
    if pos > trailer_start {
        return Err("gzip header overlaps trailer".to_owned());
    }
    let crc = u32::from_le_bytes([
        gz[trailer_start],
        gz[trailer_start + 1],
        gz[trailer_start + 2],
        gz[trailer_start + 3],
    ]);
    let isize_val = u32::from_le_bytes([
        gz[trailer_start + 4],
        gz[trailer_start + 5],
        gz[trailer_start + 6],
        gz[trailer_start + 7],
    ]);
    Ok((&gz[pos..trailer_start], crc, isize_val))
}

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u64,
    bit_cnt: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn ensure(&mut self, bits: u8) -> Result<(), String> {
        while self.bit_cnt < bits {
            let b = self
                .data
                .get(self.byte_pos)
                .copied()
                .ok_or_else(|| "unexpected EOF in deflate stream".to_owned())?;
            self.byte_pos += 1;
            self.bit_buf |= u64::from(b) << self.bit_cnt;
            self.bit_cnt += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, bits: u8) -> Result<u32, String> {
        if bits == 0 {
            return Ok(0);
        }
        self.ensure(bits)?;
        let mask = (1_u64 << bits) - 1;
        let v = (self.bit_buf & mask) as u32;
        self.bit_buf >>= bits;
        self.bit_cnt -= bits;
        Ok(v)
    }

    fn align_to_byte(&mut self) {
        let discard = self.bit_cnt % 8;
        self.bit_buf >>= discard;
        self.bit_cnt -= discard;
    }

    fn read_aligned_u16_le(&mut self) -> Result<u16, String> {
        self.align_to_byte();
        let lo = self.read_bits(8)? as u8;
        let hi = self.read_bits(8)? as u8;
        Ok(u16::from_le_bytes([lo, hi]))
    }
}

struct HuffTree {
    fast: [u16; 512],
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTree {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0_u16; 16];
        for &len in lengths {
            if usize::from(len) >= counts.len() {
                return Err("huffman code length > 15".to_owned());
            }
            if len > 0 {
                counts[usize::from(len)] += 1;
            }
        }
        let mut offsets = [0_u16; 16];
        let mut next_code = [0_u16; 16];
        let mut total = 0_u16;
        let mut code = 0_u16;
        for bits in 1..16 {
            offsets[bits] = total;
            total = total
                .checked_add(counts[bits])
                .ok_or_else(|| "huffman symbol overflow".to_owned())?;
            code = (code + counts[bits - 1]) << 1;
            next_code[bits] = code;
        }
        let mut fast = [0_u16; 512];
        let mut symbols = vec![0_u16; usize::from(total)];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let l = usize::from(len);
                let idx = usize::from(offsets[l]);
                offsets[l] += 1;
                if let Some(slot) = symbols.get_mut(idx) {
                    *slot = sym as u16;
                }
                let c = next_code[l];
                next_code[l] = c.wrapping_add(1);
                if l <= 9 {
                    let rev = (c.reverse_bits() >> (16 - l)) as usize;
                    let entry = ((sym as u16) << 4) | (l as u16);
                    let step = 1_usize << l;
                    let mut k = rev;
                    while k < 512 {
                        fast[k] = entry;
                        k += step;
                    }
                }
            }
        }
        Ok(Self {
            fast,
            counts,
            symbols,
        })
    }

    #[inline]
    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, String> {
        if reader.bit_cnt < 9 {
            while reader.bit_cnt < 15 {
                let Some(&b) = reader.data.get(reader.byte_pos) else {
                    break;
                };
                reader.byte_pos += 1;
                reader.bit_buf |= u64::from(b) << reader.bit_cnt;
                reader.bit_cnt += 8;
            }
        }
        let fast_entry = self.fast[(reader.bit_buf & 511) as usize];
        if fast_entry != 0 {
            let len = (fast_entry & 0x0f) as u8;
            if reader.bit_cnt >= len {
                reader.bit_buf >>= len;
                reader.bit_cnt -= len;
                return Ok(fast_entry >> 4);
            }
        }
        let mut code = 0_i32;
        let mut first = 0_i32;
        let mut index = 0_i32;
        for len in 1..16_usize {
            code |= reader.read_bits(1)? as i32;
            let count = i32::from(self.counts[len]);
            if code - count < first {
                let sym_idx = usize::try_from(index + (code - first))
                    .map_err(|_| "invalid huffman symbol index".to_owned())?;
                return self
                    .symbols
                    .get(sym_idx)
                    .copied()
                    .ok_or_else(|| "huffman symbol out of bounds".to_owned());
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("invalid huffman code".to_owned())
    }
}

fn inflate_deflate_into(deflate: &[u8], max_out: usize, out: &mut Vec<u8>) -> Result<(), String> {
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];

    out.clear();
    let mut r = BitReader::new(deflate);
    loop {
        let bfinal = r.read_bits(1)?;
        let btype = r.read_bits(2)?;
        if btype == 0 {
            let len = r.read_aligned_u16_le()?;
            let nlen = r.read_aligned_u16_le()?;
            if len ^ nlen != 0xffff {
                return Err("invalid stored block length".to_owned());
            }
            for _ in 0..len {
                if out.len() >= max_out {
                    return Err("inflate exceeded max_out".to_owned());
                }
                out.push(r.read_bits(8)? as u8);
            }
        } else if btype == 1 || btype == 2 {
            let (lit_tree, dist_tree) = if btype == 1 {
                let mut ll = [8_u8; 288];
                ll[144..256].fill(9);
                ll[256..280].fill(7);
                let dl = [5_u8; 32];
                (HuffTree::from_lengths(&ll)?, HuffTree::from_lengths(&dl)?)
            } else {
                let hlit = (r.read_bits(5)? + 257) as usize;
                let hdist = (r.read_bits(5)? + 1) as usize;
                let hclen = (r.read_bits(4)? + 4) as usize;
                let mut cl = [0_u8; 19];
                for i in 0..hclen {
                    cl[CL_ORDER[i]] = r.read_bits(3)? as u8;
                }
                let cl_tree = HuffTree::from_lengths(&cl)?;
                let mut lens = Vec::with_capacity(hlit + hdist);
                while lens.len() < hlit + hdist {
                    let sym = cl_tree.decode(&mut r)?;
                    match sym {
                        0..=15 => lens.push(sym as u8),
                        16 => {
                            let prev = lens
                                .last()
                                .copied()
                                .ok_or_else(|| "repeat with empty lengths".to_owned())?;
                            let rep = 3 + r.read_bits(2)? as usize;
                            lens.resize(lens.len() + rep, prev);
                        }
                        17 => {
                            let rep = 3 + r.read_bits(3)? as usize;
                            lens.resize(lens.len() + rep, 0);
                        }
                        18 => {
                            let rep = 11 + r.read_bits(7)? as usize;
                            lens.resize(lens.len() + rep, 0);
                        }
                        _ => return Err("invalid code length symbol".to_owned()),
                    }
                }
                if lens.len() != hlit + hdist {
                    return Err("dynamic huffman length mismatch".to_owned());
                }
                (
                    HuffTree::from_lengths(&lens[..hlit])?,
                    HuffTree::from_lengths(&lens[hlit..])?,
                )
            };

            loop {
                let sym = lit_tree.decode(&mut r)?;
                match sym {
                    0..=255 => {
                        if out.len() >= max_out {
                            return Err("inflate exceeded max_out".to_owned());
                        }
                        out.push(sym as u8);
                    }
                    256 => break,
                    257..=285 => {
                        let li = usize::from(sym - 257);
                        let len = usize::from(LEN_BASE[li]) + r.read_bits(LEN_EXTRA[li])? as usize;
                        let di = usize::from(dist_tree.decode(&mut r)?);
                        let dist =
                            usize::from(DIST_BASE[di]) + r.read_bits(DIST_EXTRA[di])? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err("invalid deflate back-reference".to_owned());
                        }
                        if out.len() + len > max_out {
                            return Err("inflate exceeded max_out".to_owned());
                        }
                        if dist >= len {
                            let start = out.len() - dist;
                            out.extend_from_within(start..start + len);
                        } else {
                            for _ in 0..len {
                                let b = out[out.len() - dist];
                                out.push(b);
                            }
                        }
                    }
                    _ => return Err("invalid literal/length symbol".to_owned()),
                }
            }
        } else {
            return Err("reserved deflate btype".to_owned());
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(())
}

fn decompress_gzip_nbt_into(
    gz: &[u8],
    verify_via_zlib: bool,
    out: &mut Vec<u8>,
    zlib_buf: &mut Vec<u8>,
) -> Result<(), String> {
    let (deflate, expected_crc, expected_isize) = parse_gzip_slice(gz)?;
    out.reserve(usize::try_from(expected_isize).unwrap_or(0));
    inflate_deflate_into(deflate, 16 * 1024 * 1024, out)?;
    if crc32_ieee(out) != expected_crc {
        return Err("gzip CRC32 mismatch".to_owned());
    }
    if (out.len() as u32) != expected_isize {
        return Err("gzip ISIZE mismatch".to_owned());
    }
    if verify_via_zlib {
        zlib_buf.clear();
        zlib_buf.reserve(2 + deflate.len() + 4);
        zlib_buf.extend_from_slice(&[0x78, 0x9c]);
        zlib_buf.extend_from_slice(deflate);
        zlib_buf.extend_from_slice(&adler32(out).to_be_bytes());
        let z_out = decompress_zlib(zlib_buf, 16 * 1024 * 1024).map_err(dbg_err)?;
        assert_eq!(z_out, *out);
    }
    Ok(())
}

#[test]
fn phase_e_1511_nbt_structures_decompress_and_match_vanilla_structures() -> Result<(), String> {
    assert_eq!(STRUCTURE_COUNT, 52);
    assert_eq!(TEMPLATE_POOL_COUNT, 245);
    assert_eq!(PROCESSOR_LIST_COUNT, 40);
    assert_eq!(TEMPLATE_COUNT, 1511);

    let files = git_ls_tree("assets/datapack/data/minecraft/structure")?;
    assert_eq!(files.len(), 1511);
    let blobs = git_cat_batch(&files)?;

    let nbt_limits = NbtLimits {
        maximum_bytes: 4 * 1024 * 1024,
        maximum_depth: 32,
        maximum_tags: 256_000,
        maximum_collection_length: 128_000,
        maximum_string_bytes: 1024,
    };

    let mut nbt_buf = Vec::with_capacity(64 * 1024);
    let mut zlib_buf = Vec::with_capacity(16 * 1024);

    for (idx, path) in files.iter().enumerate() {
        let stem = path
            .strip_prefix("assets/datapack/data/minecraft/structure/")
            .and_then(|s| s.strip_suffix(".nbt"))
            .ok_or_else(|| format!("unexpected structure path {path}"))?;
        let key = format!("minecraft:{stem}");
        let tid =
            template_from_name(&key).ok_or_else(|| format!("missing template_from_name({key})"))?;
        let meta = TEMPLATES[usize::from(tid.0)];
        assert_eq!(meta.name, key);

        // Verify RFC 1952 gzip decompression + CRC32 + fast-table inflate on all 1,511 templates,
        // cross-checking against ironleaf_wire::zlib on every 50th file with zero per-file buffer allocs.
        decompress_gzip_nbt_into(&blobs[idx], idx % 50 == 0, &mut nbt_buf, &mut zlib_buf)?;
        let root = view_exact(&nbt_buf, RootMode::NamedFile, nbt_limits)
            .map_err(|e| format!("NBT parse error for {key}: {e:?}"))?;
        let ValueView::Compound(comp) = root.value else {
            return Err(format!("expected root compound in {key}"));
        };
        let Some(ValueView::List(size_list)) = comp
            .find_first(b"size")
            .map_err(|e| format!("size lookup error in {key}: {e:?}"))?
        else {
            return Err(format!("missing size list in {key}"));
        };
        assert_eq!(size_list.len(), 3, "size len for {key}");
        let mut dims = [0_u8; 3];
        for (i, item) in size_list.iter().enumerate() {
            let v = item.map_err(|e| format!("size elem err in {key}: {e:?}"))?;
            let ValueView::Int(n) = v else {
                return Err(format!("non-int size element in {key}"));
            };
            dims[i] = n as u8;
        }
        assert_eq!(dims, meta.size, "template size mismatch for {key}");
    }

    Ok(())
}

#[test]
fn phase_e_vanilla_chunk_wire_35723_states_4096_be_and_light_seams() -> Result<(), String> {
    assert_eq!(MAX_VANILLA_CHUNK_BLOCK_ENTITIES, 4096);
    assert_eq!(MAX_CHUNK_BLOCK_ENTITIES, 4096);

    let chest_block = blocks::default_state_by_name("chest").ok_or("missing chest block")?;
    let furnace_block = blocks::default_state_by_name("furnace").ok_or("missing furnace block")?;
    let barrel_block = blocks::default_state_by_name("barrel").ok_or("missing barrel block")?;
    let dispenser_block =
        blocks::default_state_by_name("dispenser").ok_or("missing dispenser block")?;
    let decorated_pot_block =
        blocks::default_state_by_name("decorated_pot").ok_or("missing decorated_pot block")?;
    let chest_be = blocks::block_entity_type_from_name("chest")
        .ok_or_else(|| "missing chest be type".to_owned())?;
    let furnace_be = blocks::block_entity_type_from_name("furnace")
        .ok_or_else(|| "missing furnace be type".to_owned())?;
    let barrel_be = blocks::block_entity_type_from_name("barrel")
        .ok_or_else(|| "missing barrel be type".to_owned())?;
    let dispenser_be = blocks::block_entity_type_from_name("dispenser")
        .ok_or_else(|| "missing dispenser be type".to_owned())?;
    let decorated_pot_be = blocks::block_entity_type_from_name("decorated_pot")
        .ok_or_else(|| "missing decorated_pot be type".to_owned())?;

    let mut snapshots = Vec::with_capacity(9);
    for dz in -1_i32..=1 {
        for dx in -1_i32..=1 {
            let pos = ChunkPos { x: dx, z: dz };
            let mut entries = Vec::new();
            if dx == 0 && dz == 0 {
                // Place 350 distinct MC 26.3 states spanning 0..=35722 in section 0 (y=-64..-48)
                // to force 16-bit Direct block encoding (>256 states) across wire.
                for i in 0..350_i32 {
                    let state_id = ((i * 101) % 35_723) as u32;
                    if state_id != 0 {
                        entries.push((
                            ironleaf_world::LocalBlockPos {
                                x: (i % 16) as u8,
                                y: -64 + (i / 256),
                                z: ((i / 16) % 16) as u8,
                            },
                            BlockState(state_id),
                        ));
                    }
                }
                // Place real underlying blocks at y=64..=70 matching the 100 BEs (chest/furnace/barrel/dispenser/decorated_pot).
                for i in 0..100_i32 {
                    let st = match i % 5 {
                        0 => chest_block,
                        1 => furnace_block,
                        2 => barrel_block,
                        3 => dispenser_block,
                        _ => decorated_pot_block,
                    };
                    entries.push((
                        ironleaf_world::LocalBlockPos {
                            x: (i % 16) as u8,
                            y: 64 + (i / 16),
                            z: ((i / 16) % 16) as u8,
                        },
                        BlockState(st.0),
                    ));
                }
            }
            snapshots.push(ChunkSnapshot {
                position: pos,
                default_state: BlockState(0),
                entries,
            });
        }
    }

    let mut editor = ChunkEditor::new_vanilla_streaming_with_geometry(
        DimensionGeometry::OVERWORLD,
        ChunkPos { x: 0, z: 0 },
        1,
        snapshots,
    )
    .map_err(dbg_err)?;

    // Add 100 (>64) real NBT block entities in chunk (0, 0) matching their underlying blocks.
    for i in 0..100_i32 {
        let pos = BlockPos {
            x: i % 16,
            y: 64 + (i / 16),
            z: (i / 16) % 16,
        };
        let be_type = match i % 5 {
            0 => chest_be,
            1 => furnace_be,
            2 => barrel_be,
            3 => dispenser_be,
            _ => decorated_pot_be,
        };
        let nbt_payload = build_vanilla_block_entity_nbt(pos, be_type, None);
        editor
            .set_block_entity(BlockEntityRecord {
                pos,
                be_type,
                nbt_payload,
            })
            .map_err(dbg_err)?;
    }

    // 7-bit Direct biomes (all 67 biomes 0..=66).
    let biome_sections: Vec<[i32; 64]> = (0..24)
        .map(|sec| core::array::from_fn(|i| ((sec * 7 + i) % 67) as i32))
        .collect();

    let frame = stage_vanilla_chunk_compressed(
        &editor,
        ChunkPos { x: 0, z: 0 },
        &biome_sections,
        MAXIMUM_VANILLA_CHUNK_BYTES,
        256,
        FrameLimits {
            maximum_body_bytes: MAXIMUM_VANILLA_CHUNK_BYTES,
            maximum_length_prefix_bytes: 3,
        },
    )
    .map_err(dbg_err)?;

    let decoded_frame = decode_compressed(
        &frame,
        256,
        FrameLimits {
            maximum_body_bytes: MAXIMUM_VANILLA_CHUNK_BYTES,
            maximum_length_prefix_bytes: 3,
        },
    )
    .map_err(dbg_err)?
    .ok_or_else(|| "incomplete compressed chunk frame".to_owned())?;
    assert_eq!(decoded_frame.id, 0x2e);

    // Parse 0x2e body: chunk_x, chunk_z, heightmaps, sections_len + sections, be_count + BEs, light.
    let body = &*decoded_frame.payload;
    let mut r = Reader::new(body);
    let cx = r.i32_be().map_err(dbg_err)?;
    let cz = r.i32_be().map_err(dbg_err)?;
    assert_eq!((cx, cz), (0, 0));

    let hm_count = r.varint().map_err(dbg_err)? as usize;
    for _ in 0..hm_count {
        let _hm_type = r.varint().map_err(dbg_err)?;
        let longs = r.varint().map_err(dbg_err)? as usize;
        let _ = r.take(longs * 8, longs * 8).map_err(dbg_err)?;
    }

    let sec_len = r.varint().map_err(dbg_err)? as usize;
    let sec_bytes = r.take(sec_len, sec_len).map_err(dbg_err)?;
    let decoded_sections =
        decode_vanilla_chunk_sections(sec_bytes, DimensionGeometry::OVERWORLD).map_err(dbg_err)?;
    assert_eq!(decoded_sections.len(), 24);
    assert_eq!(decoded_sections[0].biomes, biome_sections[0]);

    let be_count = r.varint().map_err(dbg_err)? as usize;
    assert!(
        be_count >= 100,
        "expected >=100 block entities, got {be_count}"
    );
    let be_nbt_limits = NbtLimits {
        maximum_bytes: MAXIMUM_VANILLA_CHUNK_BYTES,
        maximum_depth: 16,
        maximum_tags: 256,
        maximum_collection_length: 128,
        maximum_string_bytes: 256,
    };
    let mut seen_be_names = Vec::new();
    let mut explicit_be_count = 0_usize;
    for _ in 0..be_count {
        let packed_xz = r.take(1, 1).map_err(dbg_err)?[0];
        let lx = usize::from((packed_xz >> 4) & 0x0f);
        let lz = usize::from(packed_xz & 0x0f);
        let y = i32::from(r.u16_be().map_err(dbg_err)? as i16);
        let be_type_id = r.varint().map_err(dbg_err)?;
        let expected_be_name = blocks::block_entity_type_name(BlockEntityTypeId(be_type_id as u16))
            .ok_or_else(|| format!("unknown block_entity_type id {be_type_id}"))?;
        let sec_idx =
            usize::try_from((y + 64) / 16).map_err(|_| format!("out-of-range BE y={y}"))?;
        let ly =
            usize::try_from((y + 64) % 16).map_err(|_| format!("out-of-range BE ly for y={y}"))?;
        let wire_state = VanillaBlockState(
            u32::try_from(decoded_sections[sec_idx].blocks[ly * 256 + lz * 16 + lx])
                .map_err(dbg_err)?,
        );
        let underlying_block_name = blocks::state_to_block(wire_state)
            .and_then(blocks::block_meta)
            .map(|m| m.name)
            .ok_or_else(|| format!("missing underlying block at ({lx}, {y}, {lz})"))?;
        assert_ne!(underlying_block_name, "air");

        let rem = r.remaining();
        let parsed = ironleaf_nbt::parse_prefix(rem, RootMode::UnnamedNetwork, be_nbt_limits)
            .map_err(dbg_err)?;
        assert_eq!(parsed.tag_id, 0x0a);
        let root_view = view_exact(
            &rem[..parsed.consumed],
            RootMode::UnnamedNetwork,
            be_nbt_limits,
        )
        .map_err(dbg_err)?;
        let ValueView::Compound(comp) = root_view.value else {
            return Err("expected BE root compound".to_owned());
        };
        let Some(ValueView::String(id_bytes)) = comp.find_unique(b"id").map_err(dbg_err)? else {
            return Err(format!("missing BE NBT id for {underlying_block_name}"));
        };
        let nbt_id = core::str::from_utf8(id_bytes).map_err(dbg_err)?;
        assert_eq!(
            nbt_id,
            format!("minecraft:{expected_be_name}"),
            "wire BE NBT id must match wire BE type at ({lx}, {y}, {lz}) ({underlying_block_name})"
        );
        if expected_be_name == "chest" {
            assert!(
                underlying_block_name.ends_with("chest"),
                "chest BE must not appear on {underlying_block_name}"
            );
        }
        if y >= 64 {
            assert_eq!(
                expected_be_name, underlying_block_name,
                "wire BE type must match underlying block at ({lx}, {y}, {lz})"
            );
            assert_eq!(
                nbt_id,
                format!("minecraft:{underlying_block_name}"),
                "BE NBT id mismatch for {underlying_block_name}"
            );
            explicit_be_count += 1;
        }
        if underlying_block_name == "barrel" {
            assert_ne!(nbt_id, "minecraft:chest");
        }
        seen_be_names.push(underlying_block_name);
        let _ = r.take(parsed.consumed, parsed.consumed).map_err(dbg_err)?;
    }
    assert_eq!(explicit_be_count, 100);
    for required in ["chest", "furnace", "barrel", "dispenser", "decorated_pot"] {
        assert!(
            seen_be_names.contains(&required),
            "expected verified BE NBT id for {required}"
        );
    }

    // Verify border edit invalidation for 0x31 LightUpdate on adjacent chunks.
    let affected = affected_light_chunks_for_edit(BlockPos { x: 15, y: 70, z: 0 });
    assert!(affected.contains(&ChunkPos { x: 0, z: 0 }));
    assert!(affected.contains(&ChunkPos { x: 1, z: 0 }));
    assert!(affected.contains(&ChunkPos { x: 0, z: -1 }));
    assert!(affected.contains(&ChunkPos { x: 1, z: -1 }));

    Ok(())
}

struct MiniEndWorld {
    dim: DimensionId,
    blocks: HashMap<BlockPos, VanillaBlockState>,
}

impl MiniEndWorld {
    fn new(dim: DimensionId) -> Self {
        Self {
            dim,
            blocks: HashMap::new(),
        }
    }
}

impl WorldAccess for MiniEndWorld {
    fn dimension(&self) -> DimensionId {
        self.dim
    }

    fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
        if !self.geometry().contains_y(pos.y) {
            return Err(WorldError::Unavailable);
        }
        Ok(self
            .blocks
            .get(&pos)
            .copied()
            .unwrap_or(VanillaBlockState::AIR))
    }

    fn set_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError> {
        if !self.geometry().contains_y(pos.y) {
            return Err(WorldError::Unavailable);
        }
        let prev = self.get_block(pos)?;
        if state == VanillaBlockState::AIR {
            self.blocks.remove(&pos);
        } else {
            self.blocks.insert(pos, state);
        }
        Ok(prev)
    }

    fn get_block_entity(&self, _pos: BlockPos) -> Option<&BlockEntityRecord> {
        None
    }

    fn set_block_entity(&mut self, _record: BlockEntityRecord) -> Result<(), WorldError> {
        Ok(())
    }

    fn remove_block_entity(&mut self, _pos: BlockPos) -> Option<BlockEntityRecord> {
        None
    }
}

#[derive(Default)]
struct MiniEvents {
    xp: Vec<u32>,
    explosions: Vec<([f64; 3], f32, bool, bool)>,
    level_events: Vec<u32>,
}

impl EntityWorldAccess for MiniEvents {
    fn spawn_item(
        &mut self,
        _pos: [f64; 3],
        _item: VanillaItemId,
        _count: u8,
    ) -> Result<u64, WorldError> {
        Ok(1)
    }

    fn spawn_xp_orb(&mut self, _pos: [f64; 3], amount: u32) -> Result<u64, WorldError> {
        self.xp.push(amount);
        Ok(self.xp.len() as u64)
    }

    fn spawn_falling_block(
        &mut self,
        _pos: BlockPos,
        _state: VanillaBlockState,
    ) -> Result<u64, WorldError> {
        Ok(1)
    }

    fn trigger_explosion(
        &mut self,
        pos: [f64; 3],
        power: f32,
        fire: bool,
        break_blocks: bool,
    ) -> Result<(), WorldError> {
        self.explosions.push((pos, power, fire, break_blocks));
        Ok(())
    }

    fn emit_block_event(&mut self, _pos: BlockPos, _event_id: u8, _param: u8) {}
    fn emit_sound(&mut self, _pos: [f64; 3], _sound_id: u16, _volume: f32, _pitch: f32) {}
    fn emit_level_event(&mut self, _pos: BlockPos, event_id: u32, _data: i32) {
        self.level_events.push(event_id);
    }
}

#[test]
fn phase_e_nether_end_dimensions_portals_dragon_and_ilrg_v3() -> Result<(), String> {
    // 1. Nether (16 sections 0..256, 128..256 air-padded, biomes 56..=60).
    let mut nether_gen = VanillaChunkGenerator::new(DimensionId::Nether, 777).map_err(dbg_err)?;
    let nchunk = nether_gen
        .generate_chunk(ChunkPos { x: 0, z: 0 })
        .map_err(dbg_err)?;
    assert_eq!(nchunk.geometry, DimensionGeometry::NETHER);
    assert_eq!(nchunk.geometry.section_count, 16);
    assert_eq!(nchunk.biome_sections.len(), 16);
    for x in 0..16_usize {
        for z in 0..16_usize {
            let col_base = (x + (z << 4)) * 256;
            for y in 128..256_usize {
                assert_eq!(
                    nchunk.blocks_y_fast[col_base + y],
                    VanillaBlockState::AIR,
                    "Nether must be air-padded above y=128"
                );
            }
        }
    }
    for sec in &nchunk.biome_sections {
        for &b in sec {
            assert!((56..=60).contains(&b), "unexpected Nether biome id {b}");
        }
    }

    // 2. End (16 sections 0..256, 128..256 air-padded, central + outer islands, End biomes 61..=65).
    let mut end_gen = VanillaChunkGenerator::new(DimensionId::End, 777).map_err(dbg_err)?;
    let echunk = end_gen
        .generate_chunk(ChunkPos { x: 0, z: 0 })
        .map_err(dbg_err)?;
    assert_eq!(echunk.geometry, DimensionGeometry::END);
    assert_eq!(echunk.geometry.section_count, 16);
    for x in 0..16_usize {
        for z in 0..16_usize {
            let col_base = (x + (z << 4)) * 256;
            for y in 128..256_usize {
                assert_eq!(
                    echunk.blocks_y_fast[col_base + y],
                    VanillaBlockState::AIR,
                    "End must be air-padded above y=128"
                );
            }
        }
    }
    let outer_chunk = end_gen
        .generate_chunk(ChunkPos { x: 70, z: 0 })
        .map_err(dbg_err)?;
    for sec in &outer_chunk.biome_sections {
        for &b in sec {
            assert!((61..=65).contains(&b), "unexpected End biome id {b}");
        }
    }

    // 3. Portal 8:1 scaling + Stronghold 12-frame End Portal + End Spawn Platform.
    assert_eq!(
        PortalForcer::scale_coordinates(
            BlockPos {
                x: 800,
                y: 70,
                z: -160
            },
            DimensionId::Overworld,
            DimensionId::Nether
        ),
        BlockPos {
            x: 100,
            y: 70,
            z: -20
        }
    );
    assert_eq!(
        PortalForcer::scale_coordinates(
            BlockPos {
                x: 100,
                y: 70,
                z: -20
            },
            DimensionId::Nether,
            DimensionId::Overworld
        ),
        BlockPos {
            x: 800,
            y: 70,
            z: -160
        }
    );

    let mut portal_world = MiniEndWorld::new(DimensionId::Overworld);
    let mut portal_events = MiniEvents::default();
    let frame_block = blocks::default_state_by_name("end_portal_frame")
        .ok_or_else(|| "missing end_portal_frame".to_owned())?;
    let center = BlockPos { x: 0, y: 40, z: 0 };
    // 12-frame ring around center: 3 frames on each of the 4 sides facing inward.
    let frame_offsets = [
        (-1, -2, "south"),
        (0, -2, "south"),
        (1, -2, "south"),
        (-1, 2, "north"),
        (0, 2, "north"),
        (1, 2, "north"),
        (-2, -1, "east"),
        (-2, 0, "east"),
        (-2, 1, "east"),
        (2, -1, "west"),
        (2, 0, "west"),
        (2, 1, "west"),
    ];
    for (dx, dz, facing) in frame_offsets {
        let st = blocks::with_property(frame_block, "facing", facing)
            .ok_or_else(|| "frame facing".to_owned())?;
        portal_world
            .set_block(
                BlockPos {
                    x: center.x + dx,
                    y: center.y,
                    z: center.z + dz,
                },
                st,
            )
            .map_err(dbg_err)?;
    }
    let end_portal_id =
        blocks::block_from_name("end_portal").ok_or_else(|| "missing end_portal".to_owned())?;
    for (idx, (dx, dz, _)) in frame_offsets.iter().enumerate() {
        let fpos = BlockPos {
            x: center.x + dx,
            y: center.y,
            z: center.z + dz,
        };
        let outcome =
            insert_eye_of_ender(&mut portal_world, &mut portal_events, fpos).map_err(dbg_err)?;
        assert_eq!(
            blocks::get_property(portal_world.get_block(fpos).map_err(dbg_err)?, "eye"),
            Some("true")
        );
        if idx < 11 {
            assert_eq!(
                outcome,
                EndPortalInsertOutcome::EyeInserted {
                    frame_pos: fpos,
                    portal_activated: false,
                    interior_center: None,
                }
            );
        } else {
            assert_eq!(
                outcome,
                EndPortalInsertOutcome::EyeInserted {
                    frame_pos: fpos,
                    portal_activated: true,
                    interior_center: Some(center),
                }
            );
            assert!(is_complete_end_portal_ring(&portal_world, center));
            for iz in -1..=1_i32 {
                for ix in -1..=1_i32 {
                    let ipos = BlockPos {
                        x: center.x + ix,
                        y: center.y,
                        z: center.z + iz,
                    };
                    assert_eq!(
                        blocks::state_to_block(portal_world.get_block(ipos).map_err(dbg_err)?),
                        Some(end_portal_id),
                        "activated 3x3 interior at {ipos:?} must be end_portal"
                    );
                }
            }
            assert_eq!(
                insert_eye_of_ender(&mut portal_world, &mut portal_events, fpos)
                    .map_err(dbg_err)?,
                EndPortalInsertOutcome::NotAnEmptyFrame
            );
        }
    }

    let mut end_world = MiniEndWorld::new(DimensionId::End);
    generate_end_spawn_platform(&mut end_world).map_err(dbg_err)?;
    let obsidian =
        blocks::default_state_by_name("obsidian").ok_or_else(|| "missing obsidian".to_owned())?;
    assert_eq!(
        END_SPAWN_POS,
        BlockPos {
            x: 100,
            y: 49,
            z: 0
        }
    );
    assert_eq!(
        end_world
            .get_block(BlockPos {
                x: 100,
                y: END_PLATFORM_Y,
                z: 0
            })
            .map_err(dbg_err)?,
        obsidian
    );

    // 4. EndDragonFight: 10 spikes, all 11 dragon phases stepped & verified, crystal destruction,
    //    death (12,000 XP + egg + exit portal + gateway), 4-crystal respawn.
    for pid in 0..=10_i32 {
        assert!(
            DragonPhase::from_id(pid).is_some(),
            "missing DragonPhase {pid}"
        );
    }
    let mut fight = EndDragonFight::new(777);
    let mut shard = EntityShardManager::new();
    let mut d_events = MiniEvents::default();
    let _end_player = shard.spawn_player([0x55_u8; 16], DimensionId::End, [8.0, 65.0, 0.0]);
    fight
        .initialize_arena(&mut end_world, &mut shard)
        .map_err(dbg_err)?;
    assert_eq!(fight.count_alive_crystals(&shard), SPIKE_COUNT);
    let dragon_eid = fight.spawn_dragon(&mut shard).map_err(dbg_err)?;
    assert_eq!(
        shard.get(dragon_eid).map(|e| e.health),
        Some(DRAGON_MAX_HEALTH)
    );

    // Destroy one crystal & verify explosion + beam break behavior.
    let first_crystal = shard
        .entities()
        .iter()
        .find(|e| e.type_id == EntityTypeId::END_CRYSTAL)
        .map(|e| e.id)
        .ok_or_else(|| "missing end crystal".to_owned())?;
    assert!(
        fight
            .damage_crystal(&mut shard, first_crystal, &mut d_events)
            .map_err(dbg_err)?
    );
    assert_eq!(fight.count_alive_crystals(&shard), SPIKE_COUNT - 1);
    assert!(!d_events.explosions.is_empty());

    // Step through and assert all 10 live DragonPhase variants before Dying (11th).
    for &phase in &[
        DragonPhase::HoldingPattern,
        DragonPhase::StrafePlayer,
        DragonPhase::LandingApproach,
        DragonPhase::Landing,
        DragonPhase::SittingScanning,
        DragonPhase::SittingAttacking,
        DragonPhase::SittingFlaming,
        DragonPhase::ChargingPlayer,
        DragonPhase::Takeoff,
        DragonPhase::Hovering,
    ] {
        let mut d_ent = shard
            .entities()
            .iter()
            .find(|e| e.id == dragon_eid)
            .cloned();
        if let Some(ref mut d_state) = fight.dragon {
            d_state.set_phase(phase, d_ent.as_mut());
            if phase == DragonPhase::StrafePlayer {
                d_state.target_pos = [8.0, 65.0, 0.0];
                d_state.fireball_cooldown = 0;
            }
            assert_eq!(d_state.phase, phase);
        }
        let ticks_to_run = if phase == DragonPhase::SittingFlaming {
            12
        } else {
            2
        };
        for _ in 0..ticks_to_run {
            fight
                .tick(&mut end_world, &mut shard, &mut d_events)
                .map_err(dbg_err)?;
        }
        if phase == DragonPhase::StrafePlayer {
            assert!(
                shard
                    .entities()
                    .iter()
                    .any(|e| e.type_id == EntityTypeId::DRAGON_FIREBALL),
                "StrafePlayer phase must spawn DragonFireball"
            );
        } else if phase == DragonPhase::SittingFlaming {
            assert!(
                shard
                    .entities()
                    .iter()
                    .any(|e| e.type_id == EntityTypeId::AREA_EFFECT_CLOUD),
                "SittingFlaming phase must spawn dragon breath AreaEffectCloud"
            );
        }
    }

    // Kill the dragon via head damage -> enters DragonPhase::Dying (11th phase) -> death animation (200 ticks).
    let dealt = fight.damage_dragon_part(
        &mut shard,
        EnderDragonPartKind::Head,
        10_000.0,
        false,
        &mut d_events,
    );
    assert!(dealt > 0.0);
    assert_eq!(
        fight.dragon.as_ref().map(|d| d.phase),
        Some(DragonPhase::Dying)
    );
    for _ in 0..205 {
        fight
            .tick(&mut end_world, &mut shard, &mut d_events)
            .map_err(dbg_err)?;
    }
    assert!(fight.dragon_killed);
    let total_dragon_xp: u32 = d_events.xp.iter().sum();
    assert_eq!(total_dragon_xp, DRAGON_FIRST_KILL_XP);
    let egg_block =
        blocks::block_from_name("dragon_egg").ok_or_else(|| "missing dragon_egg".to_owned())?;
    let has_egg = (-2..=2)
        .flat_map(|x| (-2..=2).map(move |z| (x, z)))
        .flat_map(|(x, z)| (60..=72).map(move |y| BlockPos { x, y, z }))
        .any(|p| end_world.get_block(p).ok().and_then(blocks::state_to_block) == Some(egg_block));
    assert!(has_egg, "dragon egg should spawn on exit portal");

    assert_eq!(fight.gateways.len(), 1);
    let gateway_block =
        blocks::block_from_name("end_gateway").ok_or_else(|| "missing end_gateway".to_owned())?;
    let initial_gw = end_gateway_pos(fight.gateways[0]);
    assert_eq!(
        blocks::state_to_block(end_world.get_block(initial_gw).map_err(dbg_err)?),
        Some(gateway_block),
        "first dragon kill must spawn end_gateway block at {initial_gw:?}"
    );

    let gw = fight
        .spawn_new_gateway(&mut end_world)
        .map_err(dbg_err)?
        .ok_or_else(|| "expected new end gateway".to_owned())?;
    assert_eq!(fight.gateways.len(), 2);
    assert_eq!(gw, end_gateway_pos(fight.gateways[1]));
    assert_ne!(fight.gateways[0], fight.gateways[1]);
    assert_eq!(
        blocks::state_to_block(end_world.get_block(gw).map_err(dbg_err)?),
        Some(gateway_block),
        "spawn_new_gateway must place end_gateway block at {gw:?}"
    );

    // Place 4 respawn crystals around podium & trigger respawn.
    let podium = fight.exit_portal_location;
    for [x, y, z] in [
        [
            f64::from(podium.x) + 3.5,
            f64::from(podium.y) + 1.0,
            f64::from(podium.z) + 0.5,
        ],
        [
            f64::from(podium.x) - 2.5,
            f64::from(podium.y) + 1.0,
            f64::from(podium.z) + 0.5,
        ],
        [
            f64::from(podium.x) + 0.5,
            f64::from(podium.y) + 1.0,
            f64::from(podium.z) + 3.5,
        ],
        [
            f64::from(podium.x) + 0.5,
            f64::from(podium.y) + 1.0,
            f64::from(podium.z) - 2.5,
        ],
    ] {
        shard
            .spawn_entity(EntityTypeId::END_CRYSTAL, DimensionId::End, [x, y, z])
            .map_err(dbg_err)?;
    }
    assert!(
        fight
            .try_respawn_dragon(&mut end_world, &shard)
            .map_err(dbg_err)?
    );
    assert!(fight.respawn.is_some());

    // 5. WorldRuntime end-to-end: dimension travel, ILRG v3 persistence, and ILRG v1/v2 -> v3 upgrade.
    let cfg = WorldRuntimeConfig {
        seed: 777,
        overworld_radius: 1,
        secondary_radius: 1,
        max_chunks_per_dimension: 64,
        random_tick_speed: 3,
        difficulty_normal_or_hard: true,
    };
    let mut runtime = WorldRuntime::new(cfg.clone()).map_err(dbg_err)?;
    let p_uuid = [0xAA_u8; 16];
    let diamond = items::item_from_name("diamond").ok_or_else(|| "diamond".to_owned())?;
    let _ = runtime.admit_or_get_player(p_uuid, "Tester".to_owned());
    if let Some(player) = runtime.players.get_mut(&p_uuid) {
        player.add_xp(1395);
        player.give_item(diamond, 12);
        player.ender_chest[0] = Some(RuntimeItemStack::new(diamond, 5));
    }
    runtime
        .travel_player_dimension(p_uuid, DimensionId::Nether, [16.0, 64.0, 16.0])
        .map_err(dbg_err)?;
    runtime
        .travel_player_dimension(p_uuid, DimensionId::End, [100.0, 49.0, 0.0])
        .map_err(dbg_err)?;
    let _ = runtime.step_tick().map_err(dbg_err)?;

    let cp3 = runtime.to_checkpoint_v3(5).map_err(dbg_err)?;
    let v3_bytes = encode_region_checkpoint_v3(&cp3).map_err(dbg_err)?;
    assert!(v3_bytes.starts_with(REGION_CHECKPOINT_V3_MAGIC));
    let decoded_cp3 = decode_region_checkpoint_v3(&v3_bytes).map_err(dbg_err)?;
    let restored = WorldRuntime::from_checkpoint_v3(cfg.clone(), &decoded_cp3).map_err(dbg_err)?;
    let restored_player = restored
        .players
        .get(&p_uuid)
        .ok_or_else(|| "missing restored player".to_owned())?;
    assert_eq!(restored_player.dimension, DimensionId::End);
    assert_eq!(restored_player.xp_total, 1395);
    assert_eq!(
        restored_player.ender_chest[0].as_ref().map(|s| s.count),
        Some(5)
    );

    // ILRG v1 -> v3 and ILRG v2 -> v3 lossless upgrade.
    let ledger = StoredRegionLedger {
        material_state: 10,
        resource_item: 23,
        resource_stack_limit: 64,
        tool_item: 0,
        tool_durability: 0,
        revision: 1,
        material_budget: 64,
        destroyed_material: 0,
        tool_budget: 0,
        spent_wear: 0,
        broken_tools: 0,
        issued_wear: 0,
        broken_wear: 0,
    };
    let ground = StoredRegionGround {
        revision: 1,
        tick: 0,
        next_id: 2,
        entries: Vec::new(),
    };
    let mut v1_slots = [None; 41];
    v1_slots[0] = Some(StoredStack {
        item: 23,
        count: 8,
        wear: None,
    });
    let v1 = RegionCheckpointV1 {
        generation: 1,
        seed: 777,
        center: ChunkPos { x: 0, z: 0 },
        world_revision: 1,
        player_uuid: p_uuid,
        actor_position: BlockPos { x: 0, y: 64, z: 0 },
        selected_slot: 0,
        rotation: [0.0, 0.0],
        motion: None,
        inventory_max_count: 64,
        slots: v1_slots,
        cursor: None,
        ground: ground.clone(),
        ledger,
        block_deltas: vec![(BlockPos { x: 1, y: 64, z: 1 }, BlockState(10))],
    };
    let v1_bytes = encode_region_checkpoint(&v1).map_err(dbg_err)?;
    let upg_v1 =
        decode_region_checkpoint_v3_or_upgrade(&v1_bytes, |b| b.0, |i| i).map_err(dbg_err)?;
    assert_eq!(upg_v1.dimensions.len(), 1);
    let restored_v1 = WorldRuntime::upgrade_and_restore(cfg.clone(), &v1_bytes).map_err(dbg_err)?;
    let expected_v1_block = legacy_to_vanilla_block(BlockState(10));
    let expected_v1_item = legacy_to_vanilla_item(ItemId(23));
    assert_eq!(
        restored_v1
            .get_block(DimensionId::Overworld, BlockPos { x: 1, y: 64, z: 1 })
            .map_err(dbg_err)?,
        expected_v1_block,
        "V1 upgrade_and_restore must preserve block_deltas"
    );
    assert_eq!(
        restored_v1
            .dim_runtime(DimensionId::Overworld)
            .block_deltas
            .get(&BlockPos { x: 1, y: 64, z: 1 }),
        Some(&expected_v1_block)
    );
    let v1_player = restored_v1
        .players
        .get(&p_uuid)
        .ok_or_else(|| "V1 upgrade_and_restore missing player".to_owned())?;
    assert_eq!(
        v1_player.slots[0].as_ref().map(|s| (s.item, s.count)),
        Some((expected_v1_item, 8)),
        "V1 upgrade_and_restore must preserve inventory slot 0"
    );

    let v2 = RegionCheckpointV2 {
        generation: 2,
        seed: 777,
        center: ChunkPos { x: 0, z: 0 },
        world_revision: 2,
        world_time: 100,
        day_time: 100,
        block_deltas: vec![(BlockPos { x: 2, y: 64, z: 2 }, BlockState(10))],
        ground,
        players: vec![StoredPlayerRecord {
            player_uuid: p_uuid,
            actor_position: BlockPos { x: 0, y: 64, z: 0 },
            selected_slot: 0,
            rotation: [0.0, 0.0],
            motion: None,
            health: 20.0,
            food: 20,
            saturation: 5.0,
            inventory_max_count: 64,
            slots: core::array::from_fn(|i| {
                if i == 0 {
                    Some(StoredStack {
                        item: 23, // legacy cobblestone
                        count: 16,
                        wear: None,
                    })
                } else {
                    None
                }
            }),
            cursor: None,
            ledger,
        }],
        containers: vec![StoredContainerRecord {
            position: BlockPos { x: 2, y: 65, z: 2 },
            kind: StoredContainerKind::Chest,
            burn_time: 0,
            cook_time: 0,
            slots: vec![Some(StoredStack {
                item: 23,
                count: 4,
                wear: None,
            })],
        }],
    };
    let v2_bytes = encode_region_checkpoint_v2(&v2).map_err(dbg_err)?;
    let restored_v2 = WorldRuntime::upgrade_and_restore(cfg, &v2_bytes).map_err(dbg_err)?;
    let v2_be = restored_v2
        .dim_runtime(DimensionId::Overworld)
        .block_entities
        .get(&BlockPos { x: 2, y: 65, z: 2 })
        .ok_or_else(|| "v2 chest should upgrade to v3 block entity".to_owned())?;
    assert_eq!(v2_be.be_type.name(), Some("chest"));

    Ok(())
}

#[test]
fn phase_e_ilrg_v3_components_and_entity_payload_roundtrip() -> Result<(), String> {
    let cfg = WorldRuntimeConfig {
        seed: 4242,
        overworld_radius: 1,
        secondary_radius: 1,
        max_chunks_per_dimension: 64,
        random_tick_speed: 3,
        difficulty_normal_or_hard: true,
    };
    let mut runtime = WorldRuntime::new(cfg.clone()).map_err(dbg_err)?;
    let p_uuid = [0x3C_u8; 16];

    let diamond_sword = items::item_from_name("diamond_sword").ok_or("diamond_sword")?;
    let enchanted_book = items::item_from_name("enchanted_book").ok_or("enchanted_book")?;
    let potion_item = items::item_from_name("potion").ok_or("potion")?;
    let crossbow = items::item_from_name("crossbow").ok_or("crossbow")?;
    let arrow = items::item_from_name("arrow").ok_or("arrow")?;
    let shulker_box = items::item_from_name("shulker_box").ok_or("shulker_box")?;
    let white_banner = items::item_from_name("white_banner").ok_or("white_banner")?;
    let stone = items::item_from_name("stone").ok_or("stone")?;
    let emerald = items::item_from_name("emerald").ok_or("emerald")?;
    let bread = items::item_from_name("bread").ok_or("bread")?;

    let rich_sword = VanillaItemStack {
        count: 1,
        item_id: diamond_sword.0 as i32,
        added_components: vec![
            ItemDataComponent::Damage(42),
            ItemDataComponent::CustomName(TextComponentNbt::Compound {
                text: "Sunblade".to_owned(),
                color: Some("gold".to_owned()),
                bold: Some(true),
            }),
            ItemDataComponent::Lore(vec![TextComponentNbt::Plain("Forged in 26.3".to_owned())]),
            ItemDataComponent::Enchantments(vec![(16, 5), (20, 2)]),
            ItemDataComponent::RepairCost(7),
            ItemDataComponent::DyedColor(0x11_22_33),
            ItemDataComponent::Trim(ArmorTrimData {
                material: RegistryOrDirect::Reference(3),
                pattern: RegistryOrDirect::Reference(8),
            }),
        ],
        removed_components: vec![DATA_COMPONENT_ENCHANTMENTS],
    };
    let book_stack = VanillaItemStack {
        count: 1,
        item_id: enchanted_book.0 as i32,
        added_components: vec![ItemDataComponent::StoredEnchantments(vec![(33, 1)])],
        removed_components: Vec::new(),
    };
    let potion_stack = VanillaItemStack {
        count: 1,
        item_id: potion_item.0 as i32,
        added_components: vec![ItemDataComponent::PotionContents(PotionContentsData {
            potion_id: Some(34),
            custom_color: Some(0xAA_33_FF),
            custom_effects: vec![MobEffectInstanceWire {
                effect_id: 4,
                details: MobEffectDetails {
                    amplifier: 1,
                    duration: 1200,
                    ambient: false,
                    show_particles: true,
                    show_icon: true,
                    hidden_effect: None,
                },
            }],
            custom_name: Some("strength_ii".to_owned()),
        })],
        removed_components: Vec::new(),
    };
    let loaded_crossbow = VanillaItemStack {
        count: 1,
        item_id: crossbow.0 as i32,
        added_components: vec![ItemDataComponent::ChargedProjectiles(vec![
            VanillaItemStack {
                count: 1,
                item_id: arrow.0 as i32,
                added_components: Vec::new(),
                removed_components: Vec::new(),
            },
        ])],
        removed_components: Vec::new(),
    };
    let banner_stack = VanillaItemStack {
        count: 1,
        item_id: white_banner.0 as i32,
        added_components: vec![ItemDataComponent::BannerPatterns(vec![
            BannerPatternLayerData {
                pattern: RegistryOrDirect::Reference(4),
                color: 11,
            },
        ])],
        removed_components: Vec::new(),
    };
    let shulker_stack = VanillaItemStack {
        count: 1,
        item_id: shulker_box.0 as i32,
        added_components: vec![ItemDataComponent::Container(vec![
            Some(VanillaItemStack {
                count: 64,
                item_id: stone.0 as i32,
                added_components: Vec::new(),
                removed_components: Vec::new(),
            }),
            None,
        ])],
        removed_components: Vec::new(),
    };

    let mut emerald_stack = RuntimeItemStack::new(emerald, 16);
    emerald_stack.with_custom_name(Some("Trade Token"));

    let _ = runtime.admit_or_get_player(p_uuid, "V3Tester".to_owned());
    let player = runtime
        .players
        .get_mut(&p_uuid)
        .ok_or("missing admitted player")?;
    let expected_stacks = [
        &rich_sword,
        &book_stack,
        &potion_stack,
        &loaded_crossbow,
        &banner_stack,
        &shulker_stack,
    ];
    for (idx, jstack) in expected_stacks.iter().enumerate() {
        let rt_stack = RuntimeItemStack::from_java_stack(jstack)
            .ok_or_else(|| format!("from_java_stack failed at {idx}"))?;
        player.slots[idx] = Some(rt_stack);
    }
    player.slots[6] = Some(emerald_stack);
    player.ender_chest[0] = RuntimeItemStack::from_java_stack(&shulker_stack);
    player.cursor = RuntimeItemStack::from_java_stack(&rich_sword);

    // 1. RuntimePlayer::to_stored_v3() produces inventory_max_count == 64.
    let stored_player: StoredPlayerV3 = player.to_stored_v3();
    assert_eq!(stored_player.inventory_max_count, 64);

    // Spawn villager with custom trade offers and oak_boat with paddle state.
    let villager_eid = runtime
        .spawn_mob(
            DimensionId::Overworld,
            EntityTypeId::VILLAGER,
            [4.5, 64.0, 4.5],
        )
        .map_err(dbg_err)?;
    if let Some(villager) = runtime
        .dim_runtime_mut(DimensionId::Overworld)
        .entities
        .get_mut(villager_eid)
    {
        let mut vs = VillagerState::new(VillagerBiomeType::Plains, VillagerProfession::Farmer);
        vs.level = 2;
        vs.xp = 15;
        vs.offers.push(VillagerOffer {
            trade_index: 0,
            base_cost_a_item: emerald,
            base_cost_a_count: 1,
            cost_b_item: None,
            cost_b_count: 0,
            result_item: bread,
            result_count: 6,
            uses: 1,
            max_uses: 16,
            xp: 2,
            special_price_diff: 0,
            price_multiplier: 0.05,
            demand: 0,
            enchantment_id: None,
            enchantment_level: 0,
            potion_id: None,
            exploration_decoration: None,
        });
        if let EntityKindState::Mob(ref mut brain) = villager.kind {
            brain.villager = Some(Box::new(vs));
        }
    }

    let boat_eid = runtime
        .spawn_mob(
            DimensionId::Overworld,
            EntityTypeId::OAK_BOAT,
            [6.5, 64.0, 6.5],
        )
        .map_err(dbg_err)?;
    if let Some(boat_ent) = runtime
        .dim_runtime_mut(DimensionId::Overworld)
        .entities
        .get_mut(boat_eid)
        && let EntityKindState::Boat(ref mut boat) = boat_ent.kind
    {
        boat.paddle_left = true;
        boat.paddle_right = true;
    }

    // 2. Encode ILRG v3 and decode with a poisoned legacy mapper (+10_000) to prove v3 never
    //    double-maps item or block IDs.
    let cp3 = runtime.to_checkpoint_v3(77).map_err(dbg_err)?;
    let v3_bytes = encode_region_checkpoint_v3(&cp3).map_err(dbg_err)?;
    let decoded_v3 =
        decode_region_checkpoint_v3_or_upgrade(&v3_bytes, |b| b.0 + 10_000, |i| i + 10_000)
            .map_err(dbg_err)?;
    assert_eq!(decoded_v3.players.len(), 1);
    assert_eq!(decoded_v3.players[0].inventory_max_count, 64);

    let mut restored = WorldRuntime::upgrade_and_restore(cfg, &v3_bytes).map_err(dbg_err)?;
    let rp = restored
        .players
        .get(&p_uuid)
        .ok_or_else(|| "missing restored player".to_owned())?;
    for (idx, expected) in expected_stacks.iter().enumerate() {
        let got = rp.slots[idx]
            .as_ref()
            .ok_or_else(|| format!("missing restored slot {idx}"))?
            .to_java_stack();
        assert_eq!(
            &got, *expected,
            "lossless 12-component roundtrip slot {idx}"
        );
    }
    assert_eq!(
        rp.slots[6]
            .as_ref()
            .and_then(RuntimeItemStack::custom_name_text),
        Some("Trade Token".to_owned())
    );
    assert_eq!(
        rp.slots[6].as_ref().map(|s| s.item),
        Some(emerald),
        "v3 item ID must not suffer legacy double-mapping"
    );
    assert_eq!(
        rp.ender_chest[0]
            .as_ref()
            .map(RuntimeItemStack::to_java_stack)
            .as_ref(),
        Some(&shulker_stack)
    );
    assert_eq!(
        rp.cursor
            .as_ref()
            .map(RuntimeItemStack::to_java_stack)
            .as_ref(),
        Some(&rich_sword)
    );
    let _ = InventoryLimits::vanilla_extended();

    // 3. Verify restore_entity_kind_payload preserved villager offers and boat paddle state.
    let restored_villager_id = restored
        .dim_runtime(DimensionId::Overworld)
        .entities
        .entities()
        .iter()
        .find(|e| e.type_id == EntityTypeId::VILLAGER)
        .map(|e| e.id)
        .ok_or_else(|| "missing restored villager".to_owned())?;
    {
        let villager_ent = restored
            .dim_runtime(DimensionId::Overworld)
            .entities
            .get(restored_villager_id)
            .ok_or_else(|| "villager lookup failed".to_owned())?;
        let EntityKindState::Mob(ref brain) = villager_ent.kind else {
            return Err("restored villager is not Mob".to_owned());
        };
        let vs = brain
            .villager
            .as_ref()
            .ok_or_else(|| "restored villager missing VillagerState".to_owned())?;
        assert_eq!(vs.level, 2);
        assert_eq!(vs.xp, 15);
        assert_eq!(vs.offers.len(), 1);
        assert_eq!(vs.offers[0].base_cost_a_item, emerald);
        assert_eq!(vs.offers[0].result_item, bread);
        assert_eq!(vs.offers[0].result_count, 6);
        assert_eq!(vs.offers[0].uses, 1);
        assert_eq!(vs.offers[0].max_uses, 16);
    }
    // Execute a trade against the restored villager.
    let trade_res = restored
        .trade_with_villager(p_uuid, restored_villager_id, 0)
        .map_err(dbg_err)?;
    assert_eq!(trade_res.result_item, bread);
    assert_eq!(trade_res.result_count, 6);

    let restored_boat = restored
        .dim_runtime(DimensionId::Overworld)
        .entities
        .entities()
        .iter()
        .find(|e| e.type_id == EntityTypeId::OAK_BOAT)
        .ok_or_else(|| "missing restored oak_boat".to_owned())?;
    let EntityKindState::Boat(ref boat_state) = restored_boat.kind else {
        return Err("restored oak_boat is not BoatState".to_owned());
    };
    assert!(boat_state.paddle_left);
    assert!(boat_state.paddle_right);

    Ok(())
}

#[test]
fn phase_e_portals_light_geometry_respawn_and_play_packets() -> Result<(), String> {
    let cfg = WorldRuntimeConfig {
        seed: 777,
        overworld_radius: 1,
        secondary_radius: 1,
        max_chunks_per_dimension: 64,
        random_tick_speed: 3,
        difficulty_normal_or_hard: true,
    };
    let mut runtime = WorldRuntime::new(cfg).map_err(dbg_err)?;
    let p_uuid = [0x5E_u8; 16];
    let _ = runtime.admit_or_get_player(p_uuid, "PortalTester".to_owned());

    let obsidian =
        blocks::default_state_by_name("obsidian").ok_or_else(|| "missing obsidian".to_owned())?;
    let nether_portal = blocks::default_state_by_name("nether_portal")
        .ok_or_else(|| "missing nether_portal".to_owned())?;
    let end_portal = blocks::default_state_by_name("end_portal")
        .ok_or_else(|| "missing end_portal".to_owned())?;
    let stone = blocks::default_state_by_name("stone").ok_or_else(|| "missing stone".to_owned())?;
    let glowstone =
        blocks::default_state_by_name("glowstone").ok_or_else(|| "missing glowstone".to_owned())?;

    // 1. PortalForcer::scale_coordinates 8:1 and Nether -> Overworld (*8) inside WorldRuntime.
    assert_eq!(
        PortalForcer::scale_coordinates(
            BlockPos {
                x: 10,
                y: 70,
                z: -20
            },
            DimensionId::Nether,
            DimensionId::Overworld,
        ),
        BlockPos {
            x: 80,
            y: 70,
            z: -160
        }
    );
    assert_eq!(
        PortalForcer::scale_coordinates(
            BlockPos {
                x: 80,
                y: 70,
                z: -160
            },
            DimensionId::Overworld,
            DimensionId::Nether,
        ),
        BlockPos {
            x: 10,
            y: 70,
            z: -20
        }
    );

    runtime
        .travel_player_dimension(p_uuid, DimensionId::Nether, [10.5, 70.0, -19.5])
        .map_err(dbg_err)?;
    let _ = runtime.drain_events();

    // Build an obsidian frame in Nether at (9..=12, 69..=73, -20) with nether_portal at (10, 70, -20).
    for x in 9..=12_i32 {
        for y in 69..=73_i32 {
            let is_border = x == 9 || x == 12 || y == 69 || y == 73;
            let state = if is_border { obsidian } else { nether_portal };
            let _ = runtime
                .set_block(DimensionId::Nether, BlockPos { x, y, z: -20 }, state)
                .map_err(dbg_err)?;
        }
    }
    runtime
        .ensure_chunk(DimensionId::Overworld, ChunkPos { x: 5, z: -10 })
        .map_err(dbg_err)?;

    let mut returned_from_nether = None;
    for _ in 0..85 {
        let _ = runtime.step_tick().map_err(dbg_err)?;
        for ev in runtime.drain_events() {
            if let RuntimeEvent::PlayerDimensionChanged {
                from: DimensionId::Nether,
                to: DimensionId::Overworld,
                pos,
                ..
            } = ev
            {
                returned_from_nether = Some(pos);
            }
        }
        if returned_from_nether.is_some() {
            break;
        }
    }
    let nether_ret = returned_from_nether
        .ok_or_else(|| "Nether -> Overworld portal return did not trigger".to_owned())?;
    assert!(
        (nether_ret[0] - 80.0).abs() <= 32.0 && (nether_ret[2] + 160.0).abs() <= 32.0,
        "Nether -> Overworld return must scale *8 near (80, -160), got {nether_ret:?}"
    );

    // 2. End -> Overworld returns to actual world spawn / player respawn rather than hardcoded (6, 0).
    let custom_world_spawn = BlockPos {
        x: 160,
        y: 72,
        z: -96,
    };
    runtime.default_spawn_pos = custom_world_spawn;
    if let Some(p) = runtime.players.get_mut(&p_uuid) {
        p.respawn = None;
    }
    runtime
        .travel_player_dimension(p_uuid, DimensionId::End, [0.5, 64.0, 0.5])
        .map_err(dbg_err)?;
    let _ = runtime
        .set_block(DimensionId::End, BlockPos { x: 0, y: 64, z: 0 }, end_portal)
        .map_err(dbg_err)?;
    let _ = runtime.drain_events();
    let _ = runtime.step_tick().map_err(dbg_err)?;
    let end_to_world_spawn = runtime
        .drain_events()
        .into_iter()
        .find_map(|ev| match ev {
            RuntimeEvent::PlayerDimensionChanged {
                from: DimensionId::End,
                to: DimensionId::Overworld,
                pos,
                ..
            } => Some(pos),
            _ => None,
        })
        .ok_or_else(|| "End -> Overworld world spawn return did not fire".to_owned())?;
    assert_eq!(end_to_world_spawn, [160.5, 72.0, -95.5]);

    // With explicit player respawn set, End -> Overworld returns to player's respawn position.
    let custom_respawn = BlockPos {
        x: 240,
        y: 75,
        z: -120,
    };
    if let Some(p) = runtime.players.get_mut(&p_uuid) {
        p.respawn = Some((DimensionId::Overworld, custom_respawn, true));
    }
    runtime
        .travel_player_dimension(p_uuid, DimensionId::End, [0.5, 64.0, 0.5])
        .map_err(dbg_err)?;
    let _ = runtime.drain_events();
    let _ = runtime.step_tick().map_err(dbg_err)?;
    let end_to_respawn = runtime
        .drain_events()
        .into_iter()
        .find_map(|ev| match ev {
            RuntimeEvent::PlayerDimensionChanged {
                from: DimensionId::End,
                to: DimensionId::Overworld,
                pos,
                ..
            } => Some(pos),
            _ => None,
        })
        .ok_or_else(|| "End -> Overworld player respawn return did not fire".to_owned())?;
    assert_eq!(end_to_respawn, [240.5, 75.0, -119.5]);

    // 3. Respawn (0x54) with vanilla_dimension_type_wire_id (2 for Nether, 3 for End).
    assert_eq!(
        vanilla_dimension_type_wire_id("minecraft:overworld"),
        Some(0)
    );
    let nether_dim_id = vanilla_dimension_type_wire_id("minecraft:the_nether")
        .ok_or_else(|| "missing nether wire id".to_owned())?;
    let end_dim_id = vanilla_dimension_type_wire_id("minecraft:the_end")
        .ok_or_else(|| "missing end wire id".to_owned())?;
    assert_eq!(nether_dim_id, 2);
    assert_eq!(end_dim_id, 3);
    for (dim_wire_id, dim_key, sea_level) in [
        (nether_dim_id, "minecraft:the_nether", 32),
        (end_dim_id, "minecraft:the_end", 0),
    ] {
        let pkt = ClientboundMultiplayer::Respawn(RespawnInfo {
            dimension_type: dim_wire_id,
            dimension_key: dim_key.to_owned(),
            seed: 777,
            game_type: 0,
            previous_game_type: Some(0),
            is_debug: false,
            is_flat: false,
            last_death_location: None,
            portal_cooldown: 300,
            sea_level,
            data_to_keep: 0x03,
        });
        assert_eq!(pkt.id(), CLIENTBOUND_RESPAWN_ID);
        let enc = encode_clientbound(&pkt).map_err(dbg_err)?;
        let dec = decode_clientbound(CLIENTBOUND_RESPAWN_ID, &enc).map_err(dbg_err)?;
        assert_eq!(dec, pkt);
    }

    // 4. Both use 18 light layers. Only the End has sky light.
    let nether_geo = ChunkGeometry::new(0, 256).map_err(dbg_err)?;
    let valid_18_layer_mask = (1_u32 << 18) - 1;
    for dim in [DimensionId::Nether, DimensionId::End] {
        runtime
            .ensure_chunk(dim, ChunkPos { x: 0, z: 0 })
            .map_err(dbg_err)?;
        let light_bytes = runtime
            .encode_chunk_light_packet_payload(dim, ChunkPos { x: 0, z: 0 })
            .map_err(dbg_err)?;
        let decoded_light = decode_light(
            &light_bytes,
            nether_geo,
            SemanticLimits {
                maximum_bytes: MAXIMUM_SEMANTIC_BYTES,
            },
        )
        .map_err(dbg_err)?;
        let masks = decoded_light.masks();
        assert_eq!(masks[0] != 0, dim == DimensionId::End);
        assert_eq!((masks[0] | masks[2]) & !valid_18_layer_mask, 0);
        assert_eq!((masks[1] | masks[3]) & !valid_18_layer_mask, 0);
        let sky_updates: Vec<Vec<u8>> = decoded_light.sky_arrays().map(<[u8]>::to_vec).collect();
        if dim == DimensionId::End {
            assert!(
                sky_updates
                    .iter()
                    .any(|layer| layer.iter().all(|&b| b == 255))
            );
        } else {
            assert!(sky_updates.is_empty());
        }
        let dim_light = runtime
            .dimensions
            .dimension(dim)
            .light_data(ChunkPos { x: 0, z: 0 })
            .ok_or_else(|| format!("missing {dim:?} light_data"))?;
        for y in 0..256_i32 {
            for z in (0..16_u8).step_by(4) {
                for x in (0..16_u8).step_by(4) {
                    if dim == DimensionId::Nether {
                        assert_eq!(dim_light.sky_light(x, y, z), 0);
                    } else if y >= 128 {
                        assert_eq!(dim_light.sky_light(x, y, z), 15);
                    }
                }
            }
        }
        let light_pkt = ClientboundMultiplayer::LightUpdate {
            chunk_x: 0,
            chunk_z: 0,
            sky_y_mask: masks[0],
            block_y_mask: masks[1],
            empty_sky_y_mask: masks[2],
            empty_block_y_mask: masks[3],
            sky_updates,
            block_updates: decoded_light.block_arrays().map(<[u8]>::to_vec).collect(),
        };
        assert_eq!(light_pkt.id(), CLIENTBOUND_LIGHT_UPDATE_ID);
        let enc_light =
            encode_clientbound_with_geometry(&light_pkt, nether_geo).map_err(dbg_err)?;
        let dec_light =
            decode_clientbound_with_geometry(CLIENTBOUND_LIGHT_UPDATE_ID, &enc_light, nether_geo)
                .map_err(dbg_err)?;
        assert_eq!(dec_light, light_pkt);
    }

    // Real sky_light & block_light in Overworld DimensionState (used by EnvSnapshot).
    runtime
        .ensure_chunk(DimensionId::Overworld, ChunkPos { x: 0, z: 0 })
        .map_err(dbg_err)?;
    for x in 4..=12_i32 {
        for z in 4..=12_i32 {
            let _ = runtime
                .set_block(DimensionId::Overworld, BlockPos { x, y: 200, z }, stone)
                .map_err(dbg_err)?;
        }
    }
    let _ = runtime
        .set_block(
            DimensionId::Overworld,
            BlockPos { x: 8, y: 220, z: 8 },
            glowstone,
        )
        .map_err(dbg_err)?;
    let ov_light = runtime
        .dimensions
        .dimension(DimensionId::Overworld)
        .light_data(ChunkPos { x: 0, z: 0 })
        .ok_or_else(|| "missing Overworld light_data".to_owned())?;
    assert_eq!(ov_light.sky_light(8, 250, 8), 15);
    assert!(ov_light.sky_light(8, 199, 8) < 15);
    assert_eq!(ov_light.block_light(8, 220, 8), 15);
    assert_eq!(ov_light.block_light(9, 220, 8), 14);

    // 5. Player join/move/time & Play packets (0x11, 0x31, 0x27, 0x88, /time ChatCommand).
    let peer_uuid = [0x99_u8; 16];
    let _ = runtime.admit_or_get_player(peer_uuid, "JoinPeer".to_owned());
    runtime.update_player_movement(peer_uuid, [12.5, 66.0, -4.5], 90.0, 15.0, true, None, None);
    let peer = runtime
        .players
        .get(&peer_uuid)
        .ok_or_else(|| "missing admitted peer".to_owned())?;
    assert_eq!(peer.position, [12.5, 66.0, -4.5]);
    assert_eq!(
        runtime
            .dim_runtime(peer.dimension)
            .entities
            .get(peer.entity_id)
            .map(|e| e.pos),
        Some([12.5, 66.0, -4.5])
    );

    let tick_before = runtime.world_tick;
    let time_cmd = ServerboundMultiplayer::ChatCommand {
        command: "time set 6000".to_owned(),
    };
    assert_eq!(time_cmd.id(), SERVERBOUND_CHAT_COMMAND_ID);
    let cmd_bytes = encode_serverbound(&time_cmd).map_err(dbg_err)?;
    assert_eq!(
        decode_serverbound(SERVERBOUND_CHAT_COMMAND_ID, &cmd_bytes).map_err(dbg_err)?,
        time_cmd
    );
    runtime.day_time = 6000;
    let step_rep = runtime.step_tick().map_err(dbg_err)?;
    assert_eq!(step_rep.world_tick, tick_before + 1);
    assert_eq!(step_rep.day_time, 6001);
    let set_time_pkt = ClientboundMultiplayer::SetTime {
        game_time: step_rep.world_tick as i64,
        overworld_ticks: step_rep.day_time as i64,
        partial_tick: 0.0,
        rate: 1.0,
    };
    assert_eq!(set_time_pkt.id(), CLIENTBOUND_SET_TIME_ID);
    let st_bytes = encode_clientbound(&set_time_pkt).map_err(dbg_err)?;
    assert_eq!(
        decode_clientbound(CLIENTBOUND_SET_TIME_ID, &st_bytes).map_err(dbg_err)?,
        set_time_pkt
    );

    // Serverbound & Clientbound Play handlers 0x11, 0x31, 0x27, 0x88.
    let sb_packets = [
        (
            SERVERBOUND_CONTAINER_BUTTON_CLICK_ID,
            ServerboundMultiplayer::ContainerButtonClick {
                container_id: 1,
                button_id: 2,
            },
        ),
        (
            SERVERBOUND_PLACE_RECIPE_ID,
            ServerboundMultiplayer::PlaceRecipe {
                container_id: 1,
                recipe_display_id: 7,
                use_max_items: true,
            },
        ),
        (
            SERVERBOUND_RENAME_ITEM_ID,
            ServerboundMultiplayer::RenameItem {
                name: "Moonblade".to_owned(),
            },
        ),
    ];
    for (expected_id, pkt) in sb_packets {
        assert_eq!(pkt.id(), expected_id);
        let enc = encode_serverbound(&pkt).map_err(dbg_err)?;
        let dec = decode_serverbound(expected_id, &enc).map_err(dbg_err)?;
        assert_eq!(dec, pkt);
    }

    let stone_item_id =
        items::item_from_name("stone").ok_or_else(|| "missing stone item".to_owned())?;
    let sword_item_id = items::item_from_name("diamond_sword")
        .ok_or_else(|| "missing diamond_sword item".to_owned())?;
    let cb_packets = [
        (
            CLIENTBOUND_CONTAINER_CLOSE_ID,
            ClientboundMultiplayer::ContainerClose { container_id: 1 },
        ),
        (
            CLIENTBOUND_GAME_EVENT_ID,
            ClientboundMultiplayer::GameEvent {
                event_id: 2,
                param: 0.0,
            },
        ),
        (
            CLIENTBOUND_UPDATE_RECIPES_ID,
            ClientboundMultiplayer::UpdateRecipes {
                item_sets: vec![(
                    "minecraft:stonecutter".to_owned(),
                    vec![stone_item_id.0 as i32],
                )],
                stonecutter_recipes: vec![(
                    HolderSetWire::Direct(vec![stone_item_id.0 as i32]),
                    SlotDisplayWire::SmithingTrim {
                        base: Box::new(SlotDisplayWire::Item(sword_item_id.0 as i32)),
                        material: Box::new(SlotDisplayWire::Item(stone_item_id.0 as i32)),
                        trim_pattern: TrimPatternHolder::Reference(0),
                    },
                )],
            },
        ),
    ];
    for (expected_id, pkt) in cb_packets {
        assert_eq!(pkt.id(), expected_id);
        let enc = encode_clientbound(&pkt).map_err(dbg_err)?;
        let dec = decode_clientbound(expected_id, &enc).map_err(dbg_err)?;
        assert_eq!(dec, pkt);
    }

    Ok(())
}
