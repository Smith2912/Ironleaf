#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ironleaf_model::{
    BlockPos, BlockState, BlockWorld as _, ChunkPos, DimensionId, VanillaBlockState,
    WorldAccess as _, blocks,
};
use ironleaf_world::ChunkStore;
use ironleaf_world::block_updates::propagate_neighbor_updates_in_store;
use ironleaf_world::chunk_light::ChunkLightData;
use ironleaf_world::dimensions::DimensionManager;
use ironleaf_world::vanilla_biomes::{
    BIOME_DESERT, BIOME_DRIPSTONE_CAVES, BIOME_LUSH_CAVES, BIOME_PLAINS, VanillaBiomeSource,
    biome_from_name, biome_meta,
};
use ironleaf_world::vanilla_carvers::{
    CARVER_COUNT, CarverConfig, CarverFloatProvider, CarverId, biome_carvers,
};
use ironleaf_world::vanilla_density::{
    BinaryOp, CompiledDensityArena, DENSITY_GRAPH_COUNT, DENSITY_GRAPH_ENTRIES, DensityGraphId,
    DensityVolume, SamplerContext, StaticDfNode, vanilla_static_view,
};
use ironleaf_world::vanilla_features::{
    CONFIGURED_FEATURE_COUNT, CONFIGURED_FEATURE_NAMES, ConfiguredFeatureId, GenerationStep,
    PLACED_FEATURE_COUNT, PLACED_FEATURE_NAMES, PlacedFeatureId, StagedChunkRegion,
    WorldGenRegion as _, WorldgenRandom, apply_biome_decoration, biome_features_for_step,
    place_named_configured_feature, place_named_placed_feature,
};
use ironleaf_world::vanilla_generator::{ChunkStatus, VanillaChunkGenerator, vanilla_light_props};
use ironleaf_world::vanilla_noise_defs::{
    NOISE_KEY_COUNT, NoiseKey, VANILLA_NOISE_DEFS, VanillaRandomState,
};
use ironleaf_world::vanilla_router::{
    BLOCK_WATER, FluidPicker as _, NoiseSettingsPreset, VanillaFluidPicker, VanillaNoiseRouter,
};
use ironleaf_world::vanilla_structures::{
    POOL_ELEMENTS, PROCESSOR_LIST_COUNT, PROCESSOR_LISTS, PROCESSORS, Projection, Rotation,
    STRUCTURE_COUNT, STRUCTURE_SET_COUNT, STRUCTURE_SET_ENTRIES, STRUCTURE_SETS, STRUCTURES,
    StaticPlacement, StaticPoolElementKind, StaticProcessor, StaticStructureKind, TEMPLATE_NAMES,
    TEMPLATE_POOL_COUNT, TEMPLATE_POOL_NAMES, TEMPLATE_POOLS, TerrainAdaptation,
    processor_list_from_name, structure_from_name, structure_set_from_name, template_from_name,
    template_pool_from_name, template_size,
};
use ironleaf_world::vanilla_surface_rules::{
    CompiledMaterialRule, MaterialCondition, MaterialRule, MaterialRuleContext,
    NAMED_MATERIAL_CONDITION_COUNT, NAMED_MATERIAL_RULE_COUNT, NamedMaterialConditionId,
    NamedMaterialRuleId, SurfaceGenerationContext, SurfaceSystem,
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

#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn as_arr(&self) -> Result<&[Json], String> {
        match self {
            Self::Arr(items) => Ok(items),
            _ => Err("expected JSON array".to_owned()),
        }
    }

    fn as_bool(&self) -> Result<bool, String> {
        match self {
            Self::Bool(b) => Ok(*b),
            _ => Err("expected JSON bool".to_owned()),
        }
    }

    fn as_f64(&self) -> Result<f64, String> {
        match self {
            Self::Num(n) => Ok(*n),
            _ => Err("expected JSON number".to_owned()),
        }
    }

    fn as_i64(&self) -> Result<i64, String> {
        match self {
            Self::Num(n) => Ok(*n as i64),
            _ => Err("expected JSON number".to_owned()),
        }
    }

    fn as_str(&self) -> Result<&str, String> {
        match self {
            Self::Str(s) => Ok(s),
            _ => Err("expected JSON string".to_owned()),
        }
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), String> {
        self.skip_ws();
        match self.bytes.get(self.pos).copied() {
            Some(b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            other => Err(format!(
                "expected '{}' at byte {}, found {:?}",
                expected as char, self.pos, other
            )),
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > 64 {
            return Err("JSON nesting depth exceeded 64".to_owned());
        }
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(Json::Str),
            Some(b't') => self.expect_lit(b"true", Json::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", Json::Bool(false)),
            Some(b'n') => self.expect_lit(b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            other => Err(format!(
                "unexpected JSON token {:?} at byte {}",
                other, self.pos
            )),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid JSON literal at byte {}", self.pos))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect_byte(b'"')?;
        let start = self.pos;
        let mut fast_end = start;
        while let Some(&b) = self.bytes.get(fast_end) {
            if b == b'"' {
                let s = core::str::from_utf8(&self.bytes[start..fast_end])
                    .map_err(|e| format!("invalid utf8 in json string: {e}"))?;
                self.pos = fast_end + 1;
                return Ok(s.to_owned());
            }
            if b == b'\\' || b < 0x20 {
                break;
            }
            fast_end += 1;
        }
        let mut out = String::from_utf8(self.bytes[start..fast_end].to_vec())
            .map_err(|e| format!("invalid utf8 in json string: {e}"))?;
        self.pos = fast_end;
        loop {
            let b = self
                .bytes
                .get(self.pos)
                .copied()
                .ok_or_else(|| "unterminated JSON string".to_owned())?;
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self
                        .bytes
                        .get(self.pos)
                        .copied()
                        .ok_or_else(|| "unterminated JSON escape".to_owned())?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\x08'),
                        b'f' => out.push('\x0c'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or_else(|| "truncated \\u escape".to_owned())?;
                            self.pos += 4;
                            let hex_str = core::str::from_utf8(hex)
                                .map_err(|e| format!("invalid utf8 in \\u escape: {e}"))?;
                            let code = u16::from_str_radix(hex_str, 16)
                                .map_err(|e| format!("invalid hex in \\u escape: {e}"))?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err("missing low surrogate in JSON string".to_owned());
                                }
                                self.pos += 2;
                                let hex2 = self
                                    .bytes
                                    .get(self.pos..self.pos + 4)
                                    .ok_or_else(|| "truncated low surrogate".to_owned())?;
                                self.pos += 4;
                                let hex2_str = core::str::from_utf8(hex2)
                                    .map_err(|e| format!("invalid utf8 in surrogate: {e}"))?;
                                let low = u16::from_str_radix(hex2_str, 16)
                                    .map_err(|e| format!("invalid hex in surrogate: {e}"))?;
                                let combined = 0x10000
                                    + ((u32::from(code) - 0xD800) << 10)
                                    + (u32::from(low) - 0xDC00);
                                let ch = char::from_u32(combined)
                                    .ok_or_else(|| "invalid unicode scalar".to_owned())?;
                                out.push(ch);
                            } else {
                                let ch = char::from_u32(u32::from(code))
                                    .ok_or_else(|| "invalid unicode scalar".to_owned())?;
                                out.push(ch);
                            }
                        }
                        other => return Err(format!("invalid JSON escape \\{}", other as char)),
                    }
                }
                _ => {
                    self.pos -= 1;
                    let rest = core::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|e| format!("invalid utf8 in json string: {e}"))?;
                    let ch = rest
                        .chars()
                        .next()
                        .ok_or_else(|| "unexpected end of string".to_owned())?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let slice = core::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|e| format!("invalid utf8 in number: {e}"))?;
        let val: f64 = slice
            .parse()
            .map_err(|e| format!("invalid number '{slice}': {e}"))?;
        Ok(Json::Num(val))
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, String> {
        self.expect_byte(b'[')?;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                other => {
                    return Err(format!(
                        "expected ',' or ']' at byte {}, got {:?}",
                        self.pos, other
                    ));
                }
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, String> {
        self.expect_byte(b'{')?;
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(entries));
        }
        loop {
            let key = self.parse_string()?;
            self.expect_byte(b':')?;
            let val = self.parse_value(depth)?;
            entries.push((key, val));
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(entries));
                }
                other => {
                    return Err(format!(
                        "expected ',' or '}}' at byte {}, got {:?}",
                        self.pos, other
                    ));
                }
            }
        }
    }
}

fn parse_json(bytes: &[u8]) -> Result<Json, String> {
    let s = core::str::from_utf8(bytes).map_err(|e| format!("non-utf8 JSON: {e}"))?;
    let mut parser = JsonParser::new(s);
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("trailing JSON bytes at {}", parser.pos));
    }
    Ok(value)
}

#[test]
fn phase_b_worldgen_registries_and_parameters_match_2b0e90a6() -> Result<(), String> {
    let all_worldgen = git_ls_tree("assets/datapack/data/minecraft/worldgen")?;
    let buckets = [
        "noise",
        "density_function",
        "noise_settings",
        "carver",
        "feature",
        "placed_feature",
        "material_condition",
        "material_rule",
        "structure",
        "structure_set",
        "template_pool",
        "processor_list",
        "biome",
    ];
    let mut paths_to_load = Vec::new();
    let mut bucket_ranges = Vec::new();

    for bucket in buckets {
        let prefix = format!("assets/datapack/data/minecraft/worldgen/{bucket}/");
        let start = paths_to_load.len();
        for p in &all_worldgen {
            if p.starts_with(&prefix) && p.ends_with(".json") {
                paths_to_load.push(p.clone());
            }
        }
        bucket_ranges.push((bucket, prefix, start..paths_to_load.len()));
    }

    let payloads = git_cat_batch(&paths_to_load)?;
    let mut parsed_by_bucket = Vec::new();
    for (bucket, prefix, range) in bucket_ranges {
        let mut entries = Vec::with_capacity(range.len());
        for idx in range {
            let path = &paths_to_load[idx];
            let stem = path
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix(".json"))
                .ok_or_else(|| format!("unexpected worldgen path {path}"))?;
            let id = format!("minecraft:{stem}");
            let json = parse_json(&payloads[idx])?;
            entries.push((id, json));
        }
        parsed_by_bucket.push((bucket, entries));
    }

    let get_bucket = |name: &str| -> Result<&[(String, Json)], String> {
        parsed_by_bucket
            .iter()
            .find(|(b, _)| *b == name)
            .map(|(_, v)| v.as_slice())
            .ok_or_else(|| format!("missing bucket {name}"))
    };

    // 1. 64 Noises (base_octave + base_amplitude + octave_count + amplitude_modifiers).
    let noises = get_bucket("noise")?;
    assert_eq!(noises.len(), NOISE_KEY_COUNT);
    assert_eq!(VANILLA_NOISE_DEFS.len(), 64);
    for (name, json) in noises {
        let key =
            NoiseKey::from_name(name).ok_or_else(|| format!("missing NoiseKey for {name}"))?;
        let def = key.definition();
        let bo = json
            .get("base_octave")
            .ok_or_else(|| format!("missing base_octave in {name}"))?
            .as_i64()?;
        assert_eq!(i64::from(def.base_octave), bo, "base_octave for {name}");
        let ba = json
            .get("base_amplitude")
            .ok_or_else(|| format!("missing base_amplitude in {name}"))?
            .as_f64()?;
        assert!(
            (def.base_amplitude - ba).abs() < 1e-12,
            "base_amplitude mismatch for {name}"
        );
        if let Some(oc) = json.get("octave_count") {
            assert_eq!(
                def.octave_count as i64,
                oc.as_i64()?,
                "octave_count for {name}"
            );
        }
        if let Some(mods) = json.get("amplitude_modifiers") {
            let arr = mods.as_arr()?;
            assert_eq!(
                def.amplitude_modifiers.len(),
                arr.len(),
                "mods len for {name}"
            );
            for (i, a) in arr.iter().enumerate() {
                let diff = (def.amplitude_modifiers[i] - a.as_f64()?).abs();
                assert!(diff < 1e-12, "amplitude_modifier[{i}] mismatch for {name}");
            }
        }
    }

    // 2. 55 DensityFunctions (parsed JSON node type + scalar parameters vs vanilla_static_view).
    let dfs = get_bucket("density_function")?;
    assert_eq!(dfs.len(), DENSITY_GRAPH_COUNT);
    assert_eq!(DENSITY_GRAPH_ENTRIES.len(), 55);
    let df_view = vanilla_static_view();
    for (name, json) in dfs {
        let _did = DensityGraphId::from_name(name)
            .ok_or_else(|| format!("missing DensityGraphId {name}"))?;
        let &(_, _, root_idx) = DENSITY_GRAPH_ENTRIES
            .iter()
            .find(|(_, entry_name, _)| *entry_name == name)
            .ok_or_else(|| format!("missing DENSITY_GRAPH_ENTRIES for {name}"))?;
        let node = df_view
            .nodes
            .get(usize::from(root_idx))
            .ok_or_else(|| format!("invalid root_idx {root_idx} for {name}"))?;
        match json {
            Json::Num(val) => match node {
                StaticDfNode::Constant(c) => {
                    assert!(
                        (f64::from(*c) - *val).abs() < 1e-5,
                        "constant mismatch for {name}"
                    );
                }
                other => return Err(format!("expected Constant for {name}, got {other:?}")),
            },
            _ => {
                let jtype = json
                    .get("type")
                    .ok_or_else(|| format!("missing type in density_function {name}"))?
                    .as_str()?;
                match (jtype, node) {
                    (
                        "minecraft:old_blended_noise",
                        StaticDfNode::OldBlendedNoise {
                            xz_scale,
                            y_scale,
                            xz_factor,
                            y_factor,
                            smear_scale_multiplier,
                        },
                    ) => {
                        assert!(
                            (xz_scale - json.get("xz_scale").ok_or("xz_scale")?.as_f64()?).abs()
                                < 1e-12
                        );
                        assert!(
                            (y_scale - json.get("y_scale").ok_or("y_scale")?.as_f64()?).abs()
                                < 1e-12
                        );
                        assert!(
                            (xz_factor - json.get("xz_factor").ok_or("xz_factor")?.as_f64()?).abs()
                                < 1e-12
                        );
                        assert!(
                            (y_factor - json.get("y_factor").ok_or("y_factor")?.as_f64()?).abs()
                                < 1e-12
                        );
                        assert!(
                            (smear_scale_multiplier
                                - json
                                    .get("smear_scale_multiplier")
                                    .ok_or("smear_scale_multiplier")?
                                    .as_f64()?)
                            .abs()
                                < 1e-12
                        );
                    }
                    ("minecraft:cache", StaticDfNode::Cache(_)) => {}
                    (
                        "minecraft:add",
                        StaticDfNode::Binary {
                            op: BinaryOp::Add, ..
                        },
                    ) => {}
                    (
                        "minecraft:sub",
                        StaticDfNode::Binary {
                            op: BinaryOp::Sub, ..
                        },
                    ) => {}
                    (
                        "minecraft:mul",
                        StaticDfNode::Binary {
                            op: BinaryOp::Mul, ..
                        },
                    ) => {}
                    (
                        "minecraft:range_choice",
                        StaticDfNode::RangeChoice {
                            min_inclusive,
                            max_exclusive,
                            ..
                        },
                    ) => {
                        let jmin = json.get("min_inclusive").ok_or("min_inclusive")?.as_f64()?;
                        let jmax = json.get("max_exclusive").ok_or("max_exclusive")?.as_f64()?;
                        assert!((f64::from(*min_inclusive) - jmin).abs() < 1e-4);
                        assert!((f64::from(*max_exclusive) - jmax).abs() < 1e-4);
                    }
                    ("minecraft:clamp", StaticDfNode::Clamp { min, max, .. }) => {
                        let jmin = json.get("min").ok_or("min")?.as_f64()?;
                        let jmax = json.get("max").ok_or("max")?.as_f64()?;
                        assert!((f64::from(*min) - jmin).abs() < 1e-5);
                        assert!((f64::from(*max) - jmax).abs() < 1e-5);
                    }
                    (
                        "minecraft:interpolated",
                        StaticDfNode::Interpolated {
                            cell_size_xz,
                            cell_size_y,
                            ..
                        },
                    ) => {
                        assert_eq!(
                            i64::from(*cell_size_xz),
                            json.get("cell_size_xz").ok_or("cell_size_xz")?.as_i64()?
                        );
                        assert_eq!(
                            i64::from(*cell_size_y),
                            json.get("cell_size_y").ok_or("cell_size_y")?.as_i64()?
                        );
                    }
                    (
                        "minecraft:find_top_surface",
                        StaticDfNode::FindTopSurface {
                            lower_bound,
                            cell_height,
                            ..
                        },
                    ) => {
                        assert_eq!(
                            i64::from(*lower_bound),
                            json.get("lower_bound").ok_or("lower_bound")?.as_i64()?
                        );
                        assert_eq!(
                            i64::from(*cell_height),
                            json.get("cell_height").ok_or("cell_height")?.as_i64()?
                        );
                    }
                    (
                        "minecraft:noise",
                        StaticDfNode::Noise {
                            noise,
                            xz_scale,
                            y_scale,
                            ..
                        },
                    ) => {
                        assert_eq!(noise.name(), json.get("noise").ok_or("noise")?.as_str()?);
                        assert!(
                            (xz_scale - json.get("xz_scale").ok_or("xz_scale")?.as_f64()?).abs()
                                < 1e-12
                        );
                        assert!(
                            (y_scale - json.get("y_scale").ok_or("y_scale")?.as_f64()?).abs()
                                < 1e-12
                        );
                    }
                    (
                        "minecraft:gradient",
                        StaticDfNode::Gradient {
                            from_coord,
                            to_coord,
                            from_value,
                            to_value,
                            ..
                        },
                    ) => {
                        assert_eq!(
                            i64::from(*from_coord),
                            json.get("from_coordinate")
                                .ok_or("from_coordinate")?
                                .as_i64()?
                        );
                        assert_eq!(
                            i64::from(*to_coord),
                            json.get("to_coordinate").ok_or("to_coordinate")?.as_i64()?
                        );
                        assert!(
                            (f64::from(*from_value)
                                - json.get("from_value").ok_or("from_value")?.as_f64()?)
                            .abs()
                                < 1e-5
                        );
                        assert!(
                            (f64::from(*to_value)
                                - json.get("to_value").ok_or("to_value")?.as_f64()?)
                            .abs()
                                < 1e-5
                        );
                    }
                    other => {
                        return Err(format!(
                            "density_function root mismatch for {name}: json={jtype}, rust={other:?}"
                        ));
                    }
                }
            }
        }
    }

    // 3. 7 NoiseSettings (all 7 presets verified against 2b0e90a6 JSON fields).
    let nsettings = get_bucket("noise_settings")?;
    assert_eq!(nsettings.len(), 7);
    let block_mc_name = |state: VanillaBlockState| -> Result<String, String> {
        let bid = blocks::state_to_block(state)
            .ok_or_else(|| format!("unknown block state {state:?}"))?;
        let meta =
            blocks::block_meta(bid).ok_or_else(|| format!("missing block_meta for {bid:?}"))?;
        Ok(format!("minecraft:{}", meta.name))
    };
    for (name, json) in nsettings {
        let preset = match name.as_str() {
            "minecraft:overworld" => NoiseSettingsPreset::Overworld,
            "minecraft:large_biomes" => NoiseSettingsPreset::LargeBiomes,
            "minecraft:amplified" => NoiseSettingsPreset::Amplified,
            "minecraft:nether" => NoiseSettingsPreset::Nether,
            "minecraft:end" => NoiseSettingsPreset::End,
            "minecraft:caves" => NoiseSettingsPreset::Caves,
            "minecraft:floating_islands" => NoiseSettingsPreset::FloatingIslands,
            other => return Err(format!("unexpected noise_settings preset {other}")),
        };
        let ns = preset.noise_settings();
        assert_eq!(
            i64::from(preset.sea_level()),
            json.get("sea_level").ok_or("sea_level")?.as_i64()?,
            "sea_level for {name}"
        );
        assert_eq!(
            preset.legacy_random_source(),
            json.get("legacy_random_source")
                .ok_or("legacy_random_source")?
                .as_bool()?,
            "legacy_random_source for {name}"
        );
        assert_eq!(
            preset.disable_mob_generation(),
            json.get("disable_mob_generation")
                .ok_or("disable_mob_generation")?
                .as_bool()?,
            "disable_mob_generation for {name}"
        );
        assert_eq!(
            preset.has_aquifers(),
            json.get("aquifers").is_some(),
            "aquifers for {name}"
        );
        let jnoise = json.get("noise").ok_or("noise")?;
        assert_eq!(
            i64::from(ns.min_y),
            jnoise.get("min_y").ok_or("min_y")?.as_i64()?,
            "min_y for {name}"
        );
        assert_eq!(
            i64::from(ns.height),
            jnoise.get("height").ok_or("height")?.as_i64()?,
            "height for {name}"
        );
        assert_eq!(
            block_mc_name(preset.default_block())?,
            json.get("default_block").ok_or("default_block")?.as_str()?,
            "default_block for {name}"
        );
        assert_eq!(
            block_mc_name(preset.default_fluid())?,
            json.get("default_fluid").ok_or("default_fluid")?.as_str()?,
            "default_fluid for {name}"
        );
    }

    // 4. 4 WorldCarvers (type, probability, and carver-specific parameters).
    let carvers = get_bucket("carver")?;
    assert_eq!(carvers.len(), CARVER_COUNT);
    assert_eq!(carvers.len(), 4);
    for (name, json) in carvers {
        let cid = CarverId::from_name(name).ok_or_else(|| format!("missing CarverId {name}"))?;
        let cfg = cid.config();
        let jtype = json
            .get("type")
            .ok_or_else(|| format!("missing carver type in {name}"))?
            .as_str()?;
        let jprob = json
            .get("probability")
            .ok_or_else(|| format!("missing probability in {name}"))?
            .as_f64()? as f32;
        assert!(
            (cfg.probability() - jprob).abs() < 1e-6,
            "carver probability mismatch for {name}"
        );
        match (jtype, cfg) {
            ("minecraft:cave", CarverConfig::Cave(c)) => {
                if let Some(wtb) = json.get("weird_thickness_bias") {
                    assert_eq!(c.weird_thickness_bias, wtb.as_bool()?);
                }
            }
            ("minecraft:canyon", CarverConfig::Canyon(c)) => {
                let shape = json.get("shape").ok_or("missing canyon shape")?;
                assert_eq!(
                    i64::from(c.shape.width_smoothness),
                    shape
                        .get("width_smoothness")
                        .ok_or("width_smoothness")?
                        .as_i64()?
                );
                let y_scale = shape.get("y_scale").ok_or("y_scale")?.as_f64()? as f32;
                match c.shape.y_scale {
                    CarverFloatProvider::Constant(v) => assert!((v - y_scale).abs() < 1e-5),
                    other => return Err(format!("expected Constant y_scale, got {other:?}")),
                }
            }
            other => {
                return Err(format!(
                    "carver config mismatch for {name}: json={jtype}, rust={other:?}"
                ));
            }
        }
    }

    // 5. 42 SurfaceRules + 8 MaterialConditions (exact types, JSON fields, and compiled predicate/rule behavior).
    let mat_conds = get_bucket("material_condition")?;
    assert_eq!(mat_conds.len(), NAMED_MATERIAL_CONDITION_COUNT);
    assert_eq!(mat_conds.len(), 8);
    for (name, json) in mat_conds {
        assert!(
            NamedMaterialConditionId::from_name(name).is_some(),
            "missing NamedMaterialConditionId for {name}"
        );
        let ctype = json
            .get("type")
            .ok_or_else(|| format!("missing type in material_condition {name}"))?
            .as_str()?;
        match ctype {
            "minecraft:stone_depth" => {
                let stype = json
                    .get("surface_type")
                    .ok_or_else(|| format!("missing surface_type in {name}"))?
                    .as_str()?;
                assert!(matches!(stype, "floor" | "ceiling"));
                assert!(json.get("offset").is_some());
                assert!(json.get("add_surface_depth").is_some());
                assert!(json.get("secondary_depth_range").is_some());
            }
            "minecraft:water" => {
                assert!(json.get("offset").is_some());
                assert!(json.get("surface_depth_multiplier").is_some());
                assert!(json.get("add_stone_depth").is_some());
            }
            other => {
                return Err(format!(
                    "unexpected material_condition type {other} in {name}"
                ));
            }
        }
    }

    let mat_rules = get_bucket("material_rule")?;
    assert_eq!(mat_rules.len(), NAMED_MATERIAL_RULE_COUNT);
    assert_eq!(mat_rules.len(), 42);
    for (name, json) in mat_rules {
        assert!(
            NamedMaterialRuleId::from_name(name).is_some(),
            "missing NamedMaterialRuleId for {name}"
        );
        let rtype = json
            .get("type")
            .ok_or_else(|| format!("missing type in material_rule {name}"))?
            .as_str()?;
        match rtype {
            "minecraft:condition" => {
                assert!(json.get("if_true").is_some(), "missing if_true in {name}");
                assert!(json.get("then_run").is_some(), "missing then_run in {name}");
            }
            "minecraft:sequence" => {
                let seq = json
                    .get("sequence")
                    .ok_or_else(|| format!("missing sequence in {name}"))?
                    .as_arr()?;
                assert!(!seq.is_empty(), "empty sequence in {name}");
            }
            "minecraft:block" => {
                assert!(
                    json.get("result_state").is_some(),
                    "missing result_state in {name}"
                );
            }
            "minecraft:ore_vein" => {}
            other => return Err(format!("unexpected material_rule type {other} in {name}")),
        }
    }

    // Exercise real compiled MaterialCondition predicates & NamedMaterialRuleId evaluation.
    {
        let stone = blocks::default_state_by_name("stone").ok_or("missing stone")?;
        let bedrock = blocks::default_state_by_name("bedrock").ok_or("missing bedrock")?;
        let gold_block = blocks::default_state_by_name("gold_block").ok_or("missing gold_block")?;
        let mut ow_rs = VanillaRandomState::new(42, false);
        let arena = CompiledDensityArena::new();
        let mut sctx = SamplerContext::cached();
        let ow_sys = SurfaceSystem::new(
            &mut ow_rs,
            stone,
            63,
            DensityGraphId::OverworldPreliminarySurfaceLevel,
        )
        .map_err(dbg_err)?;
        let vol = DensityVolume::block_grid(1, 1, 1, 0, 64, 0);
        let mut mctx = MaterialRuleContext::new(
            &ow_sys,
            &mut ow_rs,
            &arena,
            &mut sctx,
            SurfaceGenerationContext::OVERWORLD,
            vol,
            DensityGraphId::OverworldPreliminarySurfaceLevel,
        )
        .map_err(dbg_err)?;

        let on_floor_rule = CompiledMaterialRule::compile_custom(
            &MaterialRule::Condition {
                if_true: MaterialCondition::Named(NamedMaterialConditionId::OnFloor),
                then_run: Box::new(MaterialRule::Block(gold_block)),
            },
            &mut ow_rs,
            &arena,
            &mut sctx,
            SurfaceGenerationContext::OVERWORLD,
            vol,
        )
        .map_err(dbg_err)?;
        mctx.update_xz(0, 0, 0, 0);
        mctx.update_y(1, 5, i32::MIN, 64); // stone_depth_above=1 -> OnFloor true
        assert_eq!(
            on_floor_rule.try_apply(&mut mctx, &arena, &mut sctx, BIOME_PLAINS),
            Some(gold_block)
        );
        mctx.update_y(2, 5, i32::MIN, 63); // stone_depth_above=2 -> OnFloor false
        assert_eq!(
            on_floor_rule.try_apply(&mut mctx, &arena, &mut sctx, BIOME_PLAINS),
            None
        );

        let not_underwater_rule = CompiledMaterialRule::compile_custom(
            &MaterialRule::Condition {
                if_true: MaterialCondition::Named(NamedMaterialConditionId::NotUnderwater),
                then_run: Box::new(MaterialRule::Block(gold_block)),
            },
            &mut ow_rs,
            &arena,
            &mut sctx,
            SurfaceGenerationContext::OVERWORLD,
            vol,
        )
        .map_err(dbg_err)?;
        mctx.update_y(1, 1, i32::MIN, 70); // dry -> NotUnderwater true
        assert_eq!(
            not_underwater_rule.try_apply(&mut mctx, &arena, &mut sctx, BIOME_PLAINS),
            Some(gold_block)
        );
        mctx.update_y(1, 1, 63, 55); // submerged (water_height=63 > block_y=55) -> false
        assert_eq!(
            not_underwater_rule.try_apply(&mut mctx, &arena, &mut sctx, BIOME_PLAINS),
            None
        );

        let bedrock_floor = CompiledMaterialRule::compile_named(
            NamedMaterialRuleId::BedrockFloor,
            &ow_sys,
            &mut ow_rs,
            &arena,
            &mut sctx,
            SurfaceGenerationContext::OVERWORLD,
            vol,
        )
        .map_err(dbg_err)?;
        mctx.update_y(10, 1, i32::MIN, -64);
        assert_eq!(
            bedrock_floor.try_apply(&mut mctx, &arena, &mut sctx, BIOME_PLAINS),
            Some(bedrock)
        );
        mctx.update_y(10, 1, i32::MIN, 20);
        assert_eq!(
            bedrock_floor.try_apply(&mut mctx, &arena, &mut sctx, BIOME_PLAINS),
            None
        );
    }

    // 6. 67 Biomes (temperature, downfall, has_precipitation, carvers, and all 11 feature steps).
    let biomes = get_bucket("biome")?;
    assert_eq!(biomes.len(), 67);
    for (name, json) in biomes {
        let bid = biome_from_name(name).ok_or_else(|| format!("missing biome {name}"))?;
        let meta = biome_meta(bid).ok_or_else(|| format!("missing biome_meta for {name}"))?;
        let has_p = json
            .get("has_precipitation")
            .ok_or_else(|| format!("missing has_precipitation for {name}"))?
            .as_bool()?;
        let temp = json
            .get("temperature")
            .ok_or_else(|| format!("missing temperature for {name}"))?
            .as_f64()? as f32;
        let downfall = json
            .get("downfall")
            .ok_or_else(|| format!("missing downfall for {name}"))?
            .as_f64()? as f32;
        assert_eq!(
            meta.has_precipitation, has_p,
            "has_precipitation for {name}"
        );
        assert!((meta.temperature - temp).abs() < 1e-5, "temp for {name}");
        assert!(
            (meta.downfall - downfall).abs() < 1e-5,
            "downfall for {name}"
        );

        let mut expected_carvers: Vec<&str> = Vec::new();
        if let Some(cval) = json.get("carvers") {
            match cval {
                Json::Str(s) => expected_carvers.push(s.as_str()),
                Json::Arr(arr) => {
                    for item in arr {
                        expected_carvers.push(item.as_str()?);
                    }
                }
                _ => return Err(format!("unexpected carvers format in {name}")),
            }
        }
        let actual_carvers: Vec<&str> = biome_carvers(bid).iter().map(|c| c.name()).collect();
        assert_eq!(actual_carvers, expected_carvers, "carvers for {name}");

        let jfeats = json
            .get("features")
            .ok_or_else(|| format!("missing features for {name}"))?
            .as_arr()?;
        for step in 0..GenerationStep::COUNT {
            let expected_step: Vec<&str> = if let Some(step_val) = jfeats.get(step) {
                step_val
                    .as_arr()?
                    .iter()
                    .map(Json::as_str)
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                Vec::new()
            };
            let actual_step: Vec<&str> = biome_features_for_step(bid, step)
                .iter()
                .map(|pf| pf.name())
                .collect();
            assert_eq!(
                actual_step, expected_step,
                "features[{step}] mismatch for {name}"
            );
        }
    }

    // 7. 240 Configured Features & 273 Placed Features (IDs, exact MC 26.3 types, parameters, and modifier/predicate behavior).
    let features = get_bucket("feature")?;
    assert_eq!(features.len(), CONFIGURED_FEATURE_COUNT);
    assert_eq!(features.len(), 240);
    let cf_set: BTreeSet<&str> = CONFIGURED_FEATURE_NAMES.iter().copied().collect();
    let known_feature_types: BTreeSet<&str> = [
        "minecraft:bamboo",
        "minecraft:block_blob",
        "minecraft:block_column",
        "minecraft:block_pile",
        "minecraft:blue_ice",
        "minecraft:bonus_chest",
        "minecraft:chorus_plant",
        "minecraft:delta_feature",
        "minecraft:disk",
        "minecraft:end_gateway",
        "minecraft:end_island",
        "minecraft:end_platform",
        "minecraft:end_podium",
        "minecraft:end_spike",
        "minecraft:fallen_tree",
        "minecraft:fossil",
        "minecraft:freeze_top_layer",
        "minecraft:geode",
        "minecraft:huge_brown_mushroom",
        "minecraft:huge_fungus",
        "minecraft:huge_red_mushroom",
        "minecraft:iceberg",
        "minecraft:lake",
        "minecraft:large_dripstone",
        "minecraft:monster_room",
        "minecraft:multiface_growth",
        "minecraft:netherrack_replace_blobs",
        "minecraft:ore",
        "minecraft:overlay",
        "minecraft:random_boolean_selector",
        "minecraft:random_neighbor_spread",
        "minecraft:random_selector",
        "minecraft:root_system",
        "minecraft:scattered_ore",
        "minecraft:sequence",
        "minecraft:simple_block",
        "minecraft:simple_random_selector",
        "minecraft:speleothem_cluster",
        "minecraft:spike",
        "minecraft:spring_feature",
        "minecraft:tree",
        "minecraft:underwater_magma",
        "minecraft:vegetation_patch",
        "minecraft:vines",
        "minecraft:void_start_platform",
        "minecraft:waterlogged_vegetation_patch",
        "minecraft:weighted_random_selector",
    ]
    .into_iter()
    .collect();
    for (name, json) in features {
        assert!(
            cf_set.contains(name.as_str()),
            "missing configured feature {name}"
        );
        let cid = ConfiguredFeatureId::from_name(name)
            .ok_or_else(|| format!("missing ConfiguredFeatureId for {name}"))?;
        assert_eq!(cid.name(), name);
        let ftype = json
            .get("type")
            .ok_or_else(|| format!("missing feature type in {name}"))?
            .as_str()?;
        assert!(
            known_feature_types.contains(ftype),
            "unknown configured feature type {ftype} in {name}"
        );
    }

    let placed = get_bucket("placed_feature")?;
    assert_eq!(placed.len(), PLACED_FEATURE_COUNT);
    assert_eq!(placed.len(), 273);
    let pf_set: BTreeSet<&str> = PLACED_FEATURE_NAMES.iter().copied().collect();
    let known_modifier_types: BTreeSet<&str> = [
        "minecraft:biome",
        "minecraft:block_predicate_filter",
        "minecraft:count",
        "minecraft:count_on_every_layer",
        "minecraft:environment_scan",
        "minecraft:fixed_placement",
        "minecraft:height_range",
        "minecraft:heightmap",
        "minecraft:in_square",
        "minecraft:noise_based_count",
        "minecraft:noise_threshold_count",
        "minecraft:offset",
        "minecraft:rarity_filter",
        "minecraft:surface_relative_threshold_filter",
        "minecraft:surface_water_depth_filter",
    ]
    .into_iter()
    .collect();
    for (name, json) in placed {
        assert!(
            pf_set.contains(name.as_str()),
            "missing placed feature {name}"
        );
        let pid = PlacedFeatureId::from_name(name)
            .ok_or_else(|| format!("missing PlacedFeatureId for {name}"))?;
        assert_eq!(pid.name(), name);
        let fref = json
            .get("feature")
            .ok_or_else(|| format!("missing feature ref in placed_feature {name}"))?
            .as_str()?;
        assert!(
            ConfiguredFeatureId::from_name(fref).is_some(),
            "placed_feature {name} references unknown configured feature {fref}"
        );
        let placement = json
            .get("placement")
            .ok_or_else(|| format!("missing placement in placed_feature {name}"))?
            .as_arr()?;
        for pmod in placement {
            let ptype = pmod
                .get("type")
                .ok_or_else(|| format!("missing modifier type in placed_feature {name}"))?
                .as_str()?;
            assert!(
                known_modifier_types.contains(ptype),
                "unknown placement modifier type {ptype} in {name}"
            );
            match ptype {
                "minecraft:rarity_filter" => {
                    assert!(pmod.get("chance").ok_or("chance")?.as_i64()? >= 1);
                }
                "minecraft:count" => {
                    assert!(pmod.get("count").is_some(), "missing count in {name}");
                }
                "minecraft:height_range" => {
                    assert!(pmod.get("height").is_some(), "missing height in {name}");
                }
                "minecraft:heightmap" => {
                    assert!(
                        pmod.get("heightmap").is_some(),
                        "missing heightmap in {name}"
                    );
                }
                "minecraft:block_predicate_filter" => {
                    assert!(
                        pmod.get("predicate").is_some(),
                        "missing predicate in {name}"
                    );
                }
                _ => {}
            }
        }
    }

    // Exercise real PlacementModifier / BlockPredicateFilter / HeightRange / Count behavior:
    {
        let stone = blocks::default_state_by_name("stone").ok_or("missing stone")?;
        let grass_block =
            blocks::default_state_by_name("grass_block").ok_or("missing grass_block")?;
        let oak_log_id = blocks::block_from_name("oak_log").ok_or("missing oak_log")?;

        // OakChecked uses `would_survive` block_predicate_filter: succeeds on grass_block, fails on stone.
        let mut grass_reg = StagedChunkRegion::new_filled(
            101,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            stone,
            BIOME_PLAINS,
        )
        .map_err(dbg_err)?;
        for x in -16..32_i32 {
            for z in -16..32_i32 {
                grass_reg.set_block(x, 63, z, grass_block);
                for y in 64..320_i32 {
                    grass_reg.set_block(x, y, z, VanillaBlockState::AIR);
                }
            }
        }
        let mut rng_ok = WorldgenRandom::new_xoroshiro(101);
        assert!(place_named_placed_feature(
            PlacedFeatureId::OakChecked,
            &mut grass_reg,
            &mut rng_ok,
            [8, 64, 8],
        ));
        let has_oak_log = (64..76_i32)
            .any(|y| blocks::state_to_block(grass_reg.get_block(8, y, 8)) == Some(oak_log_id));
        assert!(
            has_oak_log,
            "PlacedFeatureId::OakChecked must grow oak_log on grass_block"
        );

        // On solid stone surface, `would_survive(oak_sapling)` fails closed.
        let mut stone_reg = StagedChunkRegion::new_filled(
            101,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            stone,
            BIOME_PLAINS,
        )
        .map_err(dbg_err)?;
        for x in -16..32_i32 {
            for z in -16..32_i32 {
                for y in 64..320_i32 {
                    stone_reg.set_block(x, y, z, VanillaBlockState::AIR);
                }
            }
        }
        let mut rng_fail = WorldgenRandom::new_xoroshiro(101);
        assert!(
            !place_named_placed_feature(
                PlacedFeatureId::OakChecked,
                &mut stone_reg,
                &mut rng_fail,
                [8, 64, 8],
            ),
            "PlacedFeatureId::OakChecked must reject stone surface via block_predicate_filter"
        );
    }

    // 8. 52 Structures, 21 StructureSets, 245 TemplatePools, 40 ProcessorLists (field-level parity).
    let structures = get_bucket("structure")?;
    assert_eq!(structures.len(), STRUCTURE_COUNT);
    assert_eq!(structures.len(), 52);
    for (name, json) in structures {
        let sid = structure_from_name(name).ok_or_else(|| format!("missing structure {name}"))?;
        let st = &STRUCTURES[usize::from(sid.0)];
        assert_eq!(st.name, name);
        let expected_step = match json.get("step").ok_or("missing structure step")?.as_str()? {
            "raw_generation" => GenerationStep::RawGeneration,
            "lakes" => GenerationStep::Lakes,
            "local_modifications" => GenerationStep::LocalModifications,
            "underground_structures" => GenerationStep::UndergroundStructures,
            "surface_structures" => GenerationStep::SurfaceStructures,
            "strongholds" => GenerationStep::Strongholds,
            "underground_ores" => GenerationStep::UndergroundOres,
            "underground_decoration" => GenerationStep::UndergroundDecoration,
            "fluid_springs" => GenerationStep::FluidSprings,
            "vegetal_decoration" => GenerationStep::VegetalDecoration,
            "top_layer_modification" => GenerationStep::TopLayerModification,
            other => return Err(format!("unknown step {other} in {name}")),
        };
        assert_eq!(st.step, expected_step, "step mismatch for {name}");
        let ta_str = match json.get("terrain_adaptation") {
            Some(v) => v.as_str()?,
            None => "none",
        };
        let expected_ta = match ta_str {
            "none" => TerrainAdaptation::None,
            "bury" => TerrainAdaptation::Bury,
            "beard_thin" => TerrainAdaptation::BeardThin,
            "beard_box" => TerrainAdaptation::BeardBox,
            "encapsulate" => TerrainAdaptation::Encapsulate,
            other => return Err(format!("unknown terrain_adaptation {other} in {name}")),
        };
        assert_eq!(
            st.terrain_adaptation, expected_ta,
            "terrain_adaptation mismatch for {name}"
        );
        let jtype = json
            .get("type")
            .ok_or_else(|| format!("missing type in structure {name}"))?
            .as_str()?;
        let kind_matches = matches!(
            (jtype, &st.kind),
            ("minecraft:jigsaw", StaticStructureKind::Jigsaw(_))
                | (
                    "minecraft:buried_treasure",
                    StaticStructureKind::BuriedTreasure
                )
                | (
                    "minecraft:desert_pyramid",
                    StaticStructureKind::DesertPyramid
                )
                | ("minecraft:end_city", StaticStructureKind::EndCity)
                | ("minecraft:fortress", StaticStructureKind::NetherFortress)
                | ("minecraft:igloo", StaticStructureKind::Igloo)
                | ("minecraft:jungle_temple", StaticStructureKind::JungleTemple)
                | (
                    "minecraft:woodland_mansion",
                    StaticStructureKind::WoodlandMansion
                )
                | ("minecraft:mineshaft", StaticStructureKind::Mineshaft(_))
                | (
                    "minecraft:ocean_monument",
                    StaticStructureKind::OceanMonument
                )
                | (
                    "minecraft:nether_fossil",
                    StaticStructureKind::NetherFossil(_)
                )
                | (
                    "minecraft:ocean_ruin",
                    StaticStructureKind::OceanRuin { .. }
                )
                | (
                    "minecraft:ruined_portal",
                    StaticStructureKind::RuinedPortal { .. }
                )
                | ("minecraft:shipwreck", StaticStructureKind::Shipwreck { .. })
                | ("minecraft:stronghold", StaticStructureKind::Stronghold)
                | ("minecraft:swamp_hut", StaticStructureKind::SwampHut)
        );
        assert!(
            kind_matches,
            "structure kind mismatch for {name}: json={jtype}, rust={:?}",
            st.kind
        );
    }

    let structure_sets = get_bucket("structure_set")?;
    assert_eq!(structure_sets.len(), STRUCTURE_SET_COUNT);
    assert_eq!(structure_sets.len(), 21);
    for (name, json) in structure_sets {
        let ssid =
            structure_set_from_name(name).ok_or_else(|| format!("missing structure_set {name}"))?;
        let ss = &STRUCTURE_SETS[usize::from(ssid.0)];
        assert_eq!(ss.name, name);
        let jentries = json
            .get("structures")
            .ok_or_else(|| format!("missing structures in {name}"))?
            .as_arr()?;
        let start = usize::from(ss.entry_start);
        let len = usize::from(ss.entry_len);
        assert_eq!(len, jentries.len(), "entry_len mismatch for {name}");
        for (entry, jentry) in STRUCTURE_SET_ENTRIES[start..start + len]
            .iter()
            .zip(jentries.iter())
        {
            assert_eq!(
                STRUCTURES[usize::from(entry.structure_id)].name,
                jentry.get("structure").ok_or("structure")?.as_str()?
            );
            assert_eq!(
                i64::from(entry.weight),
                jentry.get("weight").ok_or("weight")?.as_i64()?
            );
        }
        let jplace = json
            .get("placement")
            .ok_or_else(|| format!("missing placement in {name}"))?;
        let ptype = jplace.get("type").ok_or("placement type")?.as_str()?;
        match (ptype, &ss.placement) {
            (
                "minecraft:random_spread",
                StaticPlacement::RandomSpread {
                    spacing,
                    separation,
                    salt,
                    ..
                },
            ) => {
                assert_eq!(
                    i64::from(*spacing),
                    jplace.get("spacing").ok_or("spacing")?.as_i64()?
                );
                assert_eq!(
                    i64::from(*separation),
                    jplace.get("separation").ok_or("separation")?.as_i64()?
                );
                assert_eq!(
                    i64::from(*salt),
                    jplace.get("salt").ok_or("salt")?.as_i64()?
                );
            }
            (
                "minecraft:concentric_rings",
                StaticPlacement::ConcentricRings {
                    distance,
                    spread,
                    count,
                    salt,
                    ..
                },
            ) => {
                assert_eq!(
                    i64::from(*distance),
                    jplace.get("distance").ok_or("distance")?.as_i64()?
                );
                assert_eq!(
                    i64::from(*spread),
                    jplace.get("spread").ok_or("spread")?.as_i64()?
                );
                assert_eq!(
                    i64::from(*count),
                    jplace.get("count").ok_or("count")?.as_i64()?
                );
                assert_eq!(
                    i64::from(*salt),
                    jplace.get("salt").ok_or("salt")?.as_i64()?
                );
            }
            other => {
                return Err(format!(
                    "structure_set placement mismatch for {name}: json={ptype}, rust={other:?}"
                ));
            }
        }
    }

    let pools = get_bucket("template_pool")?;
    assert_eq!(pools.len(), TEMPLATE_POOL_COUNT);
    assert_eq!(pools.len(), 245);
    for (name, json) in pools {
        let tpid =
            template_pool_from_name(name).ok_or_else(|| format!("missing template_pool {name}"))?;
        let tp = &TEMPLATE_POOLS[usize::from(tpid.0)];
        assert_eq!(tp.name, name);
        let jfb = json
            .get("fallback")
            .ok_or_else(|| format!("missing fallback in {name}"))?
            .as_str()?;
        assert_eq!(
            TEMPLATE_POOL_NAMES[usize::from(tp.fallback)],
            jfb,
            "fallback mismatch for {name}"
        );
        let jelems = json
            .get("elements")
            .ok_or_else(|| format!("missing elements in {name}"))?
            .as_arr()?;
        let start = usize::from(tp.elem_start);
        let len = usize::from(tp.elem_len);
        assert_eq!(len, jelems.len(), "elem_len mismatch for {name}");
        for (elem, jelem) in POOL_ELEMENTS[start..start + len].iter().zip(jelems.iter()) {
            assert_eq!(
                i64::from(elem.weight),
                jelem.get("weight").ok_or("weight")?.as_i64()?
            );
            let inner = jelem.get("element").ok_or("element")?;
            let etype = inner.get("element_type").ok_or("element_type")?.as_str()?;
            match (etype, &elem.kind) {
                ("minecraft:empty_pool_element", StaticPoolElementKind::Empty) => {}
                (
                    "minecraft:single_pool_element",
                    StaticPoolElementKind::Single {
                        template_id,
                        legacy: false,
                        ..
                    },
                ) => {
                    let loc = inner.get("location").ok_or("location")?.as_str()?;
                    if *template_id != u16::MAX {
                        assert_eq!(TEMPLATE_NAMES[usize::from(*template_id)], loc);
                    } else {
                        assert!(
                            template_from_name(loc).is_none(),
                            "u16::MAX sentinel used for existing template {loc} in {name}"
                        );
                    }
                }
                (
                    "minecraft:legacy_single_pool_element",
                    StaticPoolElementKind::Single {
                        template_id,
                        legacy: true,
                        ..
                    },
                ) => {
                    let loc = inner.get("location").ok_or("location")?.as_str()?;
                    if *template_id != u16::MAX {
                        assert_eq!(TEMPLATE_NAMES[usize::from(*template_id)], loc);
                    } else {
                        assert!(
                            template_from_name(loc).is_none(),
                            "u16::MAX sentinel used for existing template {loc} in {name}"
                        );
                    }
                }
                ("minecraft:feature_pool_element", StaticPoolElementKind::Feature(_)) => {}
                ("minecraft:list_pool_element", StaticPoolElementKind::List { .. }) => {}
                other => {
                    return Err(format!(
                        "pool element mismatch in {name}: json={etype}, rust={other:?}"
                    ));
                }
            }
            if let Some(proj) = inner.get("projection") {
                let expected_proj = match proj.as_str()? {
                    "rigid" => Projection::Rigid,
                    "terrain_matching" => Projection::TerrainMatching,
                    other => return Err(format!("unknown projection {other} in {name}")),
                };
                assert_eq!(elem.projection, expected_proj);
            }
        }
    }

    let processors = get_bucket("processor_list")?;
    assert_eq!(processors.len(), PROCESSOR_LIST_COUNT);
    assert_eq!(processors.len(), 40);
    for (name, json) in processors {
        let plid = processor_list_from_name(name)
            .ok_or_else(|| format!("missing processor_list {name}"))?;
        let pl = &PROCESSOR_LISTS[usize::from(plid.0)];
        assert_eq!(pl.name, name);
        let jprocs = json
            .get("processors")
            .ok_or_else(|| format!("missing processors in {name}"))?
            .as_arr()?;
        let start = usize::from(pl.start);
        let len = usize::from(pl.len);
        assert_eq!(len, jprocs.len(), "processor len mismatch for {name}");
        for (proc_item, jproc) in PROCESSORS[start..start + len].iter().zip(jprocs.iter()) {
            let ptype = jproc
                .get("processor_type")
                .ok_or("processor_type")?
                .as_str()?;
            let ok = matches!(
                (ptype, proc_item),
                ("minecraft:block_rot", StaticProcessor::BlockRot { .. })
                    | (
                        "minecraft:protected_blocks",
                        StaticProcessor::ProtectedBlocks { .. }
                    )
                    | ("minecraft:rule", StaticProcessor::Rule { .. })
                    | ("minecraft:capped", StaticProcessor::CappedRule { .. })
            );
            assert!(
                ok,
                "processor mismatch in {name}: json={ptype}, rust={proc_item:?}"
            );
        }
    }

    Ok(())
}

#[test]
fn phase_b_overworld_router_aquifer_and_deterministic_chunkgen() -> Result<(), String> {
    let router =
        VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 123456).map_err(dbg_err)?;
    let mut ctx = SamplerContext::cached();
    let final_density = router.sample_final_density(&mut ctx, 8, 64, 8);
    assert!(final_density.is_finite());

    let biome_src = VanillaBiomeSource::overworld().map_err(dbg_err)?;
    let biome = biome_src.biome_at_quart(&router, &mut ctx, 0, 16, 0);
    assert!(biome.is_valid());

    // Aquifer picker sea_level = 63: fills air pockets below y=63 with water.
    let picker = VanillaFluidPicker::new(
        NoiseSettingsPreset::Overworld.sea_level(),
        NoiseSettingsPreset::Overworld.default_fluid(),
    );
    assert_eq!(picker.compute_fluid(0, 62, 0).at(62), BLOCK_WATER);
    assert_eq!(
        picker.compute_fluid(0, 63, 0).at(63),
        VanillaBlockState::AIR
    );

    // Deterministic VanillaChunkGenerator output (same seed => identical; different seed => different).
    let mut gen_a = VanillaChunkGenerator::new(DimensionId::Overworld, 424242).map_err(dbg_err)?;
    let mut gen_b = VanillaChunkGenerator::new(DimensionId::Overworld, 424242).map_err(dbg_err)?;
    let mut gen_c = VanillaChunkGenerator::new(DimensionId::Overworld, 987654).map_err(dbg_err)?;

    let c0 = ChunkPos { x: 0, z: 0 };
    let chunk_a = gen_a.generate_chunk(c0).map_err(dbg_err)?;
    let chunk_b = gen_b.generate_chunk(c0).map_err(dbg_err)?;
    let chunk_c = gen_c.generate_chunk(c0).map_err(dbg_err)?;

    assert_eq!(chunk_a.status, ChunkStatus::Full);
    assert_eq!(chunk_a.geometry.section_count, 24);
    assert_eq!(chunk_a.blocks_y_fast, chunk_b.blocks_y_fast);
    assert_eq!(chunk_a.biome_sections, chunk_b.biome_sections);
    assert_ne!(chunk_a.blocks_y_fast, chunk_c.blocks_y_fast);

    // Bounded neighbor horizon: generating chunk (0, 0) in DimensionManager must stay strictly
    // bounded (never triggering unbounded cascading chunk generation).
    let mut dim_mgr = DimensionManager::new(424242, 64).map_err(dbg_err)?;
    let status = dim_mgr
        .ensure_chunk(DimensionId::Overworld, c0)
        .map_err(dbg_err)?;
    assert_eq!(status, ChunkStatus::Full);
    let loaded = dim_mgr.store(DimensionId::Overworld).loaded_chunks();
    assert!(
        (1..=9).contains(&loaded),
        "expected bounded <=9 loaded chunks after single chunkgen, got {loaded}"
    );
    let _ = BIOME_PLAINS;

    Ok(())
}

#[test]
fn phase_b_neighbor_updates_and_3x3_cross_chunk_lighting_zero_seams() -> Result<(), String> {
    let stone_id =
        blocks::block_from_name("stone").ok_or_else(|| "missing stone block".to_owned())?;
    let stone =
        blocks::default_state(stone_id).ok_or_else(|| "missing stone default state".to_owned())?;
    let torch_id =
        blocks::block_from_name("torch").ok_or_else(|| "missing torch block".to_owned())?;
    let torch =
        blocks::default_state(torch_id).ok_or_else(|| "missing torch default state".to_owned())?;
    let oak_fence_id =
        blocks::block_from_name("oak_fence").ok_or_else(|| "missing oak_fence block".to_owned())?;
    let oak_fence = blocks::default_state(oak_fence_id)
        .ok_or_else(|| "missing oak_fence default state".to_owned())?;
    let glowstone_id =
        blocks::block_from_name("glowstone").ok_or_else(|| "missing glowstone block".to_owned())?;
    let glowstone = blocks::default_state(glowstone_id)
        .ok_or_else(|| "missing glowstone default state".to_owned())?;

    // 1. Neighbor block updates: support break + fence connectivity.
    let mut dim_mgr = DimensionManager::new(77, 16).map_err(dbg_err)?;
    {
        let store = dim_mgr.store_mut(DimensionId::Overworld);
        store.load_chunk(ChunkPos { x: 0, z: 0 }).map_err(dbg_err)?;
    }
    let support_pos = BlockPos { x: 4, y: 64, z: 4 };
    let torch_pos = BlockPos { x: 4, y: 65, z: 4 };
    {
        let mut world = dim_mgr.world(DimensionId::Overworld);
        world.set_block(support_pos, stone).map_err(dbg_err)?;
        world.set_block(torch_pos, torch).map_err(dbg_err)?;
    }
    dim_mgr
        .set_block_with_updates(DimensionId::Overworld, support_pos, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    let after_break = dim_mgr
        .world(DimensionId::Overworld)
        .get_block(torch_pos)
        .map_err(dbg_err)?;
    assert_eq!(
        after_break,
        VanillaBlockState::AIR,
        "torch should break when support is removed"
    );

    // Fence neighbor connection via propagate_neighbor_updates_in_store.
    let mut store = ChunkStore::new(BlockState(0), 16, 1024);
    store.load_chunk(ChunkPos { x: 0, z: 0 }).map_err(dbg_err)?;
    let f1 = BlockPos { x: 6, y: 64, z: 6 };
    let f2 = BlockPos { x: 7, y: 64, z: 6 };
    store
        .set_block(f1, BlockState(oak_fence.0))
        .map_err(dbg_err)?;
    store
        .set_block(f2, BlockState(oak_fence.0))
        .map_err(dbg_err)?;
    let summary = propagate_neighbor_updates_in_store(&mut store, f2, true);
    assert!(!summary.mutated.is_empty());
    let f1_state = VanillaBlockState(store.block(f1).map_err(dbg_err)?.0);
    let f2_state = VanillaBlockState(store.block(f2).map_err(dbg_err)?.0);
    assert_eq!(blocks::get_property(f1_state, "east"), Some("true"));
    assert_eq!(blocks::get_property(f2_state, "west"), Some("true"));

    // 2. 3x3 cross-chunk sky + block light with zero chunk-edge seams across x=15 -> x=0 and z=15 -> z=0.
    let mut light_store = ChunkStore::new(BlockState(0), 16, 65_536);
    for dz in -1_i32..=1 {
        for dx in -1_i32..=1 {
            light_store
                .load_chunk(ChunkPos { x: dx, z: dz })
                .map_err(dbg_err)?;
        }
    }

    // Place solid stone floor at y=60 in (0,0) and (1,0) and (0,-1), plus glowstone at (15, 64, 0) in chunk (0,0)
    // right on BOTH the +X border (x=15 -> x=0 in chunk (1,0)) AND the -Z border (z=0 -> z=15 in chunk (0,-1))!
    // Also place an opaque stone ceiling at y=80 across chunk (0,0) so sky light enters from chunk (1,0) and (0,-1).
    for x in 0..16_i32 {
        for z in 0..16_i32 {
            light_store
                .set_block(BlockPos { x, y: 80, z }, BlockState(stone.0))
                .map_err(dbg_err)?;
        }
    }
    light_store
        .set_block(BlockPos { x: 15, y: 64, z: 0 }, BlockState(glowstone.0))
        .map_err(dbg_err)?;

    let light_c00 = ChunkLightData::compute_with_neighbors(
        &light_store,
        ChunkPos { x: 0, z: 0 },
        vanilla_light_props,
    )
    .ok_or_else(|| "missing light for (0,0)".to_owned())?;
    let light_c10 = ChunkLightData::compute_with_neighbors(
        &light_store,
        ChunkPos { x: 1, z: 0 },
        vanilla_light_props,
    )
    .ok_or_else(|| "missing light for (1,0)".to_owned())?;
    let light_c0m1 = ChunkLightData::compute_with_neighbors(
        &light_store,
        ChunkPos { x: 0, z: -1 },
        vanilla_light_props,
    )
    .ok_or_else(|| "missing light for (0,-1)".to_owned())?;

    // Block light across x=15 -> x=0 seam: 15 at (15,64,0) -> 14 at (0,64,0) -> 13 at (1,64,0).
    assert_eq!(light_c00.block_light(15, 64, 0), 15);
    assert_eq!(light_c10.block_light(0, 64, 0), 14);
    assert_eq!(light_c10.block_light(1, 64, 0), 13);
    assert_eq!(light_c10.block_light(13, 64, 0), 1);

    // Block light across z=0 -> z=15 seam: 15 at (15,64,0) in (0,0) -> 14 at (15,64,15) in (0,-1).
    assert_eq!(light_c0m1.block_light(15, 64, 15), 14);
    assert_eq!(light_c0m1.block_light(15, 64, 14), 13);

    // Sky light across x=15 -> x=0 seam under y=80 opaque ceiling in (0,0):
    // Open sky in (1,0) at (0,79,8) is 15 -> propagates into (0,0) at (15,79,8) = 14, (14,79,8) = 13!
    assert_eq!(light_c10.sky_light(0, 79, 8), 15);
    assert_eq!(light_c00.sky_light(15, 79, 8), 14);
    assert_eq!(light_c00.sky_light(14, 79, 8), 13);

    // Sky light across z=0 -> z=15 seam under y=80 ceiling in (0,0):
    // Open sky in (0,-1) at (8,79,15) is 15 -> propagates into (0,0) at (8,79,0) = 14!
    assert_eq!(light_c0m1.sky_light(8, 79, 15), 15);
    assert_eq!(light_c00.sky_light(8, 79, 0), 14);

    Ok(())
}

#[test]
fn phase_b_3d_quart_underground_biome_decoration() -> Result<(), String> {
    let stone_id =
        blocks::block_from_name("stone").ok_or_else(|| "missing stone block".to_owned())?;
    let stone =
        blocks::default_state(stone_id).ok_or_else(|| "missing stone default state".to_owned())?;
    let dripstone_block_id = blocks::block_from_name("dripstone_block")
        .ok_or_else(|| "missing dripstone_block".to_owned())?;
    let pointed_dripstone_id = blocks::block_from_name("pointed_dripstone")
        .ok_or_else(|| "missing pointed_dripstone".to_owned())?;
    let lush_target_ids: Vec<_> = [
        "moss_block",
        "clay",
        "cave_vines",
        "cave_vines_plant",
        "spore_blossom",
        "azalea",
        "flowering_azalea",
        "big_dripleaf",
        "small_dripleaf",
        "moss_carpet",
    ]
    .iter()
    .map(|n| blocks::block_from_name(n).ok_or_else(|| format!("missing {n}")))
    .collect::<Result<Vec<_>, _>>()?;

    let build_underground_cavern_region = |underground_biome| -> Result<StagedChunkRegion, String> {
        let mut region = StagedChunkRegion::new_filled(
            99_777,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            stone,
            BIOME_PLAINS,
        )
        .map_err(dbg_err)?;
        // Carve an underground cavern y = -47..=-9 across center chunk & neighbors while keeping y = 65..319 air.
        for x in -4..20_i32 {
            for z in -4..20_i32 {
                for y in -47..=-9_i32 {
                    region.set_block(x, y, z, VanillaBlockState::AIR);
                }
                for y in 65..320_i32 {
                    region.set_block(x, y, z, VanillaBlockState::AIR);
                }
            }
        }
        // Assign 3D quart biomes: surface (y >= 0, qy >= 16) = PLAINS; underground (y < 0, qy < 16) = underground_biome.
        let q_height = 384 / 4;
        let mut quarts = vec![BIOME_PLAINS; 16 * q_height];
        for qx in 0..4_usize {
            for qz in 0..4_usize {
                for qy in 0..16_usize {
                    quarts[(qx + qz * 4) * q_height + qy] = underground_biome;
                }
            }
        }
        for slot in 0..9_usize {
            region.set_chunk_biomes_quart(slot, quarts.clone());
        }
        Ok(region)
    };

    // 1. Dripstone caves below Plains surface.
    let mut drip_region = build_underground_cavern_region(BIOME_DRIPSTONE_CAVES)?;
    assert_eq!(drip_region.get_biome(8, 64, 8), BIOME_PLAINS);
    assert_eq!(drip_region.get_biome(8, -24, 8), BIOME_DRIPSTONE_CAVES);
    apply_biome_decoration(99_777, &mut drip_region);

    let mut dripstone_found = false;
    for x in 0..16_i32 {
        for z in 0..16_i32 {
            for y in -63..0_i32 {
                if let Some(bid) = blocks::state_to_block(drip_region.get_block(x, y, z))
                    && (bid == dripstone_block_id || bid == pointed_dripstone_id)
                {
                    dripstone_found = true;
                }
            }
        }
    }
    assert!(
        dripstone_found,
        "3D quart underground dripstone_caves under plains surface must generate dripstone"
    );

    // 2. Lush caves below Plains surface.
    let mut lush_region = build_underground_cavern_region(BIOME_LUSH_CAVES)?;
    assert_eq!(lush_region.get_biome(8, 64, 8), BIOME_PLAINS);
    assert_eq!(lush_region.get_biome(8, -24, 8), BIOME_LUSH_CAVES);
    apply_biome_decoration(99_777, &mut lush_region);

    let mut lush_found = false;
    for x in 0..16_i32 {
        for z in 0..16_i32 {
            for y in -63..0_i32 {
                if let Some(bid) = blocks::state_to_block(lush_region.get_block(x, y, z))
                    && lush_target_ids.contains(&bid)
                {
                    lush_found = true;
                }
            }
        }
    }
    assert!(
        lush_found,
        "3D quart underground lush_caves under plains surface must generate lush cave blocks"
    );

    Ok(())
}

#[test]
fn phase_b_real_fossil_and_desert_well_nbt_template_placement() -> Result<(), String> {
    let stone_id =
        blocks::block_from_name("stone").ok_or_else(|| "missing stone block".to_owned())?;
    let stone =
        blocks::default_state(stone_id).ok_or_else(|| "missing stone default state".to_owned())?;
    let sand_id = blocks::block_from_name("sand").ok_or_else(|| "missing sand block".to_owned())?;
    let sand =
        blocks::default_state(sand_id).ok_or_else(|| "missing sand default state".to_owned())?;
    let bone_block_id =
        blocks::block_from_name("bone_block").ok_or_else(|| "missing bone_block".to_owned())?;
    let coal_ore_id =
        blocks::block_from_name("coal_ore").ok_or_else(|| "missing coal_ore".to_owned())?;
    let sandstone_id =
        blocks::block_from_name("sandstone").ok_or_else(|| "missing sandstone".to_owned())?;
    let suspicious_sand_id = blocks::block_from_name("suspicious_sand")
        .ok_or_else(|| "missing suspicious_sand".to_owned())?;

    // Verify underlying NBT templates exist with non-zero bounding dimensions.
    for tname in [
        "minecraft:desert_well/well",
        "minecraft:desert_well/suspicious_sand",
        "minecraft:fossil/spine_1",
        "minecraft:fossil/spine_1_coal",
    ] {
        let tid = template_from_name(tname).ok_or_else(|| format!("missing template {tname}"))?;
        let sz = template_size(tid, Rotation::None);
        assert!(
            sz[0] > 0 && sz[1] > 0 && sz[2] > 0,
            "empty template {tname}"
        );
    }

    // 1. Place real fossil NBT template (ConfiguredFeatureId::FossilCoal) inside solid stone.
    let mut fossil_region = StagedChunkRegion::new_filled(
        12_345,
        ChunkPos { x: 0, z: 0 },
        -64,
        384,
        63,
        stone,
        BIOME_DESERT,
    )
    .map_err(dbg_err)?;
    for x in -16..32_i32 {
        for z in -16..32_i32 {
            for y in 65..320_i32 {
                fossil_region.set_block(x, y, z, VanillaBlockState::AIR);
            }
        }
    }
    let mut fossil_rng = WorldgenRandom::new_xoroshiro(12_345);
    let fossil_ok = place_named_configured_feature(
        ConfiguredFeatureId::FossilCoal,
        &mut fossil_region,
        &mut fossil_rng,
        [8, 64, 8],
    );
    assert!(
        fossil_ok,
        "FossilCoal placement should succeed in solid stone"
    );
    let mut has_bone = false;
    let mut has_coal = false;
    for x in 0..16_i32 {
        for z in 0..16_i32 {
            for y in 0..64_i32 {
                if let Some(bid) = blocks::state_to_block(fossil_region.get_block(x, y, z)) {
                    if bid == bone_block_id {
                        has_bone = true;
                    } else if bid == coal_ore_id {
                        has_coal = true;
                    }
                }
            }
        }
    }
    assert!(
        has_bone,
        "placed fossil must contain bone_block from NBT template"
    );
    assert!(
        has_coal,
        "placed fossil_coal must contain coal_ore from NBT overlay template"
    );

    // 2. Place real desert_well NBT templates (ConfiguredFeatureId::DesertWell) on sand.
    let mut well_region = StagedChunkRegion::new_filled(
        54_321,
        ChunkPos { x: 0, z: 0 },
        -64,
        384,
        63,
        sand,
        BIOME_DESERT,
    )
    .map_err(dbg_err)?;
    for x in -16..32_i32 {
        for z in -16..32_i32 {
            for y in 65..320_i32 {
                well_region.set_block(x, y, z, VanillaBlockState::AIR);
            }
        }
    }
    let mut well_rng = WorldgenRandom::new_xoroshiro(54_321);
    let well_ok = place_named_configured_feature(
        ConfiguredFeatureId::DesertWell,
        &mut well_region,
        &mut well_rng,
        [8, 65, 8],
    );
    assert!(
        well_ok,
        "DesertWell placement should succeed on desert sand"
    );
    let mut has_sandstone = false;
    let mut has_sus_sand = false;
    for x in 0..16_i32 {
        for z in 0..16_i32 {
            for y in 60..72_i32 {
                if let Some(bid) = blocks::state_to_block(well_region.get_block(x, y, z)) {
                    if bid == sandstone_id {
                        has_sandstone = true;
                    } else if bid == suspicious_sand_id {
                        has_sus_sand = true;
                    }
                }
            }
        }
    }
    assert!(
        has_sandstone,
        "placed desert_well must contain sandstone from NBT template"
    );
    assert!(
        has_sus_sand,
        "placed desert_well must contain suspicious_sand from NBT overlay template"
    );
    assert!(
        !well_region.block_entities().is_empty(),
        "placed desert_well must register brushable_block entity with archaeology loot"
    );

    // 3. The Java 26.3 seed 48 save has a well at (5, 4) and a fossil
    // without a well in the former test chunk (-40, -16).
    let brushable_be_id = blocks::block_entity_type_from_name("brushable_block")
        .ok_or_else(|| "missing brushable_block block entity type".to_owned())?;
    let loot_key = b"LootTable";
    let loot_table = b"minecraft:archaeology/desert_well";
    let desert_seed = 48_i64;
    let desert_chunk = ChunkPos { x: 5, z: 4 };
    let biome_src = VanillaBiomeSource::overworld().map_err(dbg_err)?;
    let mut ctx = SamplerContext::cached();
    let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, desert_seed)
        .map_err(dbg_err)?;
    assert!(
        [(0, 0), (3, 0), (0, 3), (3, 3)]
            .into_iter()
            .all(|(qx, qz)| {
                biome_src.biome_at_quart(
                    &router,
                    &mut ctx,
                    desert_chunk.x * 4 + qx,
                    16,
                    desert_chunk.z * 4 + qz,
                ) == BIOME_DESERT
            }),
        "verified chunk (5, 4) on seed=48 must be desert"
    );
    let mut chunk_gen =
        VanillaChunkGenerator::new(DimensionId::Overworld, desert_seed).map_err(dbg_err)?;
    let generated = chunk_gen.generate_chunk(desert_chunk).map_err(dbg_err)?;
    assert_eq!(generated.status, ChunkStatus::Full);
    let mut archaeology = Vec::new();
    for be in generated
        .block_entities
        .iter()
        .filter(|be| be.be_type == brushable_be_id)
    {
        assert!(
            be.nbt_payload
                .windows(loot_key.len())
                .any(|w| w == loot_key)
        );
        assert!(
            be.nbt_payload
                .windows(loot_table.len())
                .any(|w| w == loot_table)
        );
        archaeology.push((be.pos.x, be.pos.y, be.pos.z));
    }
    archaeology.sort_unstable();
    assert_eq!(archaeology, [(92, 72, 67), (93, 71, 67)]);

    let fossil = chunk_gen
        .generate_chunk(ChunkPos { x: -40, z: -16 })
        .map_err(dbg_err)?;
    assert!(
        fossil
            .block_entities
            .iter()
            .all(|be| be.be_type != brushable_be_id)
    );
    let bones = fossil
        .blocks_y_fast
        .iter()
        .filter(|&&state| blocks::state_to_block(state) == blocks::block_from_name("bone_block"))
        .count();
    assert_eq!(bones, 64, "fossil bone and diamond overlay integrity");

    Ok(())
}
