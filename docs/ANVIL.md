# Java Edition 26.3 disk storage

`ironleaf_storage::anvil::AnvilStore` opens a separate existing local directory for world version 5023. Opening it takes the session lock and writes the UTF-8 snowman marker. Drop the store to release the lock. The checkpoint host still uses ILRG and its original fresh/resume guards. Opening an Anvil store is an explicit library operation. It does not switch the live server, migrate an ILRG root, or convert a running world.

## Using a generated chunk

```rust
use ironleaf_storage::anvil::{AnvilStore, Result, chunk::SerializableChunkData};
use ironleaf_world::vanilla_generator::GeneratedChunk;
use std::path::Path;

fn save_overworld_chunk(root: &Path, generated: &GeneratedChunk) -> Result<()> {
    let mut world = AnvilStore::open(root)?;
    let chunk = SerializableChunkData::from_generated(generated)?;
    world.write_chunk("minecraft:overworld", chunk)?;
    Ok(())
}
```

Keep one store open for a sequence of operations. Use a disposable local directory for testing. The caller supplies world settings, game state and the dimension key. The generator adapter accepts full chunks. It converts Y-fast columns into X-fast sections, packs block and biome palettes, carries light layers and block entities, and computes the four runtime heightmaps. Structure starts and references, ticks, postprocessing and other metadata can be supplied as NBT. The generator's public chunk does not expose structure starts. The adapter does not infer those records from placed blocks.

| Store methods | Disk contents |
| --- | --- |
| `read_level`, `read_level_old`, `write_level` | GZip `level.dat` and the last verified `level.dat_old`. Pass the contents of the `Data` compound. Recovery from the backup is explicit. |
| `read_chunk`, `write_chunk` | Terrain sections, light arrays, heightmaps, structures and metadata in `dimensions/<namespace>/<path>/region`. |
| `read_entities`, `write_entities` | V3 entity records in the dimension's `entities` directory. |
| `read_region`, `write_region`, `delete_region_record` | One named-file NBT root per chunk. Use `RegionKind::Poi` for points of interest, `Terrain` or `Entities` for raw access to the other two stores. |
| `read_player`, `write_player`, `read_player_data`, `write_player_data` | GZip `players/data/<uuid>.dat`. The data methods expose the whole compound. |
| `read_player_json`, `write_player_json` | UTF-8 objects in `players/advancements` and `players/stats`. JSON is syntax checked and kept byte-for-byte. The caller owns game-specific validation. |
| `read_saved_data`, `write_saved_data` | GZip `data/<namespace>/<path>.dat`. Pass the contents of the lowercase `data` compound. |

## Compatibility boundaries

The adapter writes zlib region records and reads GZip, zlib, uncompressed and Java LZ4Block streams. It uses 4 KiB sectors, two header sectors, Euclidean region coordinates and external `c.<x>.<z>.mcc` records above 255 sectors. The writer uses `id` and `properties`. The reader also handles default states encoded as strings and empty-key wrappers in mixed palettes, as observed in the [26.3 comparison](QUALIFICATION.md#observed-seed-0-differences). A single value needs no data array. Other palettes store a whole number of entries per 64-bit word.

The typed actor codecs expose vanilla fields and use `ironleaf:*` tags for exact V3 state, including simulation counters, relationship IDs, opaque component bytes and entity-specific data. Vanilla software may drop extensions. The typed reader can only map fields that Ironleaf models. Network-only item patches remain opaque unless represented as NBT. Use raw compound access to retain arbitrary vanilla components, passenger trees, mod data or unsupported entity fields. No data fixer or general cross-version migration is provided. The [read-only comparison](QUALIFICATION.md#read-only-world-comparison) covers an archived 26.3 Overworld sample. Broader live verification remains open under README section 10.

## Locking and recovery

- Use a trusted local root with stable ancestors and contents. Generated subdirectories and targets reject symlinks. The APIs assume no hostile directory replacement or hard-link manipulation.
- Linux uses `/usr/bin/flock --fcntl` on an inherited descriptor. This open-file-description lock conflicts with Java's POSIX record lock. On x86-64 with older util-linux, isolated system Python 3 can request the same kernel lock. Windows uses exclusive sharing at open. Unsupported systems fail closed.
- Files are staged with exclusive creation, synced and renamed in the target directory. On Unix the parent directory is synced after rename. A region update streams neighboring sectors to a compact replacement. An external record is installed before its region pointer. A crash can leave a temporary file or orphan sidecar. Inspect leftovers before retrying. An I/O error after rename can mean the change is already visible. There is no transaction spanning multiple files.
- The adapter caps decoded NBT and JSON at 16 MiB per record. NBT allows 262,144 tags, depth 48 and 65,535 encoded bytes per string. JSON depth is bounded at 64. A region can hold 1,024 entries of up to 255 sectors each plus the header. Callers must budget disk space, including replacement files, and concurrent work.

## Verification and references

Run `cargo test --jobs 2 -p ironleaf-storage -p ironleaf-wire` and `cargo test --jobs 2 -p ironleaf-integration --features shared-snapshot-renderer --lib`. Tests use temporary directories, generated terrain and original synthetic NBT. Independent GZip and zlib vectors use the Python standard library. The LZ4 test checks an overlapping copy and independently calculated XXH32 values.

Format references include the project README section 9, the public [region file format](https://minecraft.wiki/w/Region_file_format), [chunk format](https://minecraft.wiki/w/Chunk_format), [NBT format](https://minecraft.wiki/w/NBT_format), [RFC 1952](https://www.rfc-editor.org/rfc/rfc1952), [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259), [LZ4 block format](https://github.com/lz4/lz4/blob/dev/doc/lz4_Block_format.md) and [XXH32 specification](https://github.com/Cyan4973/xxHash/blob/dev/doc/xxhash_spec.md). The implementation reuses the workspace block, biome, effect, item and entity registries.
