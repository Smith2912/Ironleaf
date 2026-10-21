//! Original synthetic export tests, using real structural admission and the existing ILCS codec.
//! All identities, IDs, payloads and witnesses are invented; no native fixture or parity oracle.
use core::mem::size_of;
use std::collections::BTreeMap;

use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_world::LocalBlockPos;
use ironleaf_world::admitted_snapshot_export::{
    AdmittedSnapshotExport, ExportError, ExportLimits, encode_admitted_snapshot_export,
    render_snapshot_view,
};
use ironleaf_world::chunk_output::{
    BIOME_CELLS, BLOCK_CELLS, Cell, ChunkOutputDraft, DraftLimits, OpaqueBiomeId, OpaqueBlockId,
    STORAGE_BYTES, TOTAL_CELLS,
};
use ironleaf_world::chunk_output_envelope::{
    AdmittedChunkOutput, DeclaredGenerationStage, DependencyDeclaration, Digest256, DomainPayload,
    EnvelopeInput, EnvelopeLimits, EnvelopeRequirements, ExternalStageDependencyWitness,
    GenerationIdentity, Heightmap, MetadataDomains, admit_chunk_output,
};
use ironleaf_world::snapshot::{CodecError, SnapshotLimits, decode_snapshot};

const CENTER: ChunkPos = ChunkPos { x: -1, z: -2 };
const NAMES: [&str; 2] = ["original:a\"\\é", "original:z"];
const EXPORT_CREDITS: usize = 100_000_000;
const DEPENDENCY_POSITIONS: [ChunkPos; 8] = [
    ChunkPos { x: -2, z: -3 },
    ChunkPos { x: -2, z: -2 },
    ChunkPos { x: -2, z: -1 },
    ChunkPos { x: -1, z: -3 },
    ChunkPos { x: -1, z: -1 },
    ChunkPos { x: 0, z: -3 },
    ChunkPos { x: 0, z: -2 },
    ChunkPos { x: 0, z: -1 },
];
const DEPENDENCY_REVISIONS: [u64; 8] = [31, 32, 33, 34, 35, 36, 37, 38];
const DEPENDENCY_DIGESTS: [[u8; 32]; 8] = [
    [0x50; 32], [0x51; 32], [0x52; 32], [0x53; 32], [0x54; 32], [0x55; 32], [0x56; 32], [0x57; 32],
];
const EXPECTED_VIEW: &str = concat!(
    "{\"schema\":\"ironleaf-candidate-snapshot-view-v1\",\"position\":[-1,-2],",
    "\"default_state\":5,\"entries\":[[0,-63,15,0],[0,0,0,4294967295],",
    "[15,-64,0,7],[15,319,15,12]]}\n"
);
const EXPECTED_ILCS: [u8; 64] = [
    0x49, 0x4c, 0x43, 0x53, 0x00, 0x01, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe,
    0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x04, 0x00, 0xff, 0xff, 0xff, 0xc1, 0x0f, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff,
    0xc0, 0x00, 0x00, 0x00, 0x00, 0x07, 0x0f, 0x00, 0x00, 0x01, 0x3f, 0x0f, 0x00, 0x00, 0x00, 0x0c,
];

fn limits() -> ExportLimits {
    ExportLimits {
        snapshot: SnapshotLimits {
            maximum_bytes: 1_310_744,
            maximum_entries: 131_072,
        },
        maximum_view_bytes: 16 * 1024 * 1024,
        maximum_evidence_bytes: 16 * 1024 * 1024,
        maximum_returned_bytes: 32 * 1024 * 1024,
        maximum_staging_bytes: 64 * 1024 * 1024,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join("")
}

fn numbers<T: core::fmt::Display>(values: &[T]) -> String {
    values
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn text(bytes: &[u8]) -> Result<&str, String> {
    core::str::from_utf8(bytes).map_err(|error| error.to_string())
}

struct Fixture {
    draft: ChunkOutputDraft,
    identity: GenerationIdentity<'static>,
    low: [i32; 256],
    high: [i32; 256],
    biome_ids: Vec<u32>,
    metadata: MetadataDomains<'static>,
}

impl Fixture {
    fn new(default: u32, patterned: bool) -> Result<Self, String> {
        let mut draft = ChunkOutputDraft::new(
            CENTER,
            DraftLimits {
                maximum_cells: TOTAL_CELLS,
                maximum_storage_bytes: STORAGE_BYTES,
            },
        )
        .map_err(|error| format!("{error:?}"))?;
        let blocks = vec![Cell::Id(OpaqueBlockId(default)); BLOCK_CELLS];
        let mut biome_ids = vec![11; BIOME_CELLS];
        biome_ids[0] = u32::MAX;
        biome_ids[BIOME_CELLS - 1] = 0;
        let biomes = biome_ids
            .iter()
            .map(|id| Cell::Id(OpaqueBiomeId(*id)))
            .collect::<Vec<_>>();
        draft
            .replace_complete(&blocks, &biomes)
            .map_err(|error| format!("{error:?}"))?;
        if patterned {
            for (position, id) in [
                (
                    BlockPos {
                        x: -16,
                        y: -63,
                        z: -17,
                    },
                    0,
                ),
                (
                    BlockPos {
                        x: -16,
                        y: 0,
                        z: -32,
                    },
                    u32::MAX,
                ),
                (
                    BlockPos {
                        x: -1,
                        y: -64,
                        z: -32,
                    },
                    7,
                ),
                (
                    BlockPos {
                        x: -1,
                        y: 319,
                        z: -17,
                    },
                    12,
                ),
            ] {
                draft
                    .set_block(position, Cell::Id(OpaqueBlockId(id)))
                    .map_err(|error| format!("{error:?}"))?;
            }
        }
        let mut low = [-64; 256];
        let mut high = [320; 256];
        low[0] = -63;
        low[255] = 319;
        high[1] = 0;
        Ok(Self {
            draft,
            identity: GenerationIdentity {
                version: "26.3",
                protocol: 777,
                data_version: 5023,
                seed: -17,
                dimension: "minecraft:overworld",
                generator: "minecraft:noise",
                minimum_y: -64,
                maximum_y: 320,
                settings_sha256: Digest256([0x11; 32]),
                registry_sha256: Digest256([0x22; 32]),
                data_packs_sha256: Digest256([0x33; 32]),
                generation_flags: b"\x00\xff\"\\[]",
            },
            low,
            high,
            biome_ids,
            metadata: MetadataDomains {
                structure_starts: DomainPayload::KnownEmpty,
                structure_references: DomainPayload::Bytes(b"\x00\xff"),
                feature_results: DomainPayload::KnownEmpty,
                block_entities: DomainPayload::Bytes(b"{\"fictional\":true}"),
                block_ticks: DomainPayload::KnownEmpty,
                fluid_ticks: DomainPayload::Bytes(b"[]"),
                lighting: DomainPayload::Bytes(b"\x00L\xff"),
            },
        })
    }

    fn with_admitted<R>(
        &self,
        check: impl FnOnce(&AdmittedChunkOutput<'_>) -> Result<R, String>,
    ) -> Result<R, String> {
        let dependencies: [DependencyDeclaration<'_>; 8] =
            core::array::from_fn(|index| DependencyDeclaration {
                position: DEPENDENCY_POSITIONS[index],
                identity: &self.identity,
                stage: DeclaredGenerationStage::FullFrozenBeforeTicks,
                revision: DEPENDENCY_REVISIONS[index],
                receipt_sha256: Digest256(DEPENDENCY_DIGESTS[index]),
            });
        let witness = ExternalStageDependencyWitness {
            position: CENTER,
            identity: &self.identity,
            stage: DeclaredGenerationStage::FullFrozenBeforeTicks,
            revision: u64::MAX,
            receipt_sha256: Digest256([0x44; 32]),
            dependencies: &dependencies,
        };
        let maps = [
            Heightmap {
                name: NAMES[0],
                columns: &self.low,
            },
            Heightmap {
                name: NAMES[1],
                columns: &self.high,
            },
        ];
        let mut credits = 1_000_000;
        let admitted = admit_chunk_output(
            EnvelopeInput {
                identity: &self.identity,
                draft: &self.draft,
                heightmaps: &maps,
                metadata: self.metadata,
                witness: &witness,
            },
            EnvelopeRequirements {
                identity: &self.identity,
                heightmap_names: &NAMES,
                revision: u64::MAX,
                receipt_sha256: Digest256([0x44; 32]),
                dependencies: &dependencies,
            },
            EnvelopeLimits {
                maximum_domain_payload_bytes: 64,
                maximum_total_metadata_bytes: 256,
            },
            &mut credits,
        )
        .map_err(|error| format!("{error:?}"))?;
        check(&admitted)
    }
}

fn export<'a>(admitted: &AdmittedChunkOutput<'a>) -> Result<AdmittedSnapshotExport<'a>, String> {
    let mut credits = EXPORT_CREDITS;
    let output = encode_admitted_snapshot_export(admitted, limits(), &mut credits)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(credits, EXPORT_CREDITS - output.work_units());
    Ok(output)
}

fn refused(admitted: &AdmittedChunkOutput<'_>, limits: ExportLimits, error: ExportError) {
    let mut credits = EXPORT_CREDITS;
    assert_eq!(
        encode_admitted_snapshot_export(admitted, limits, &mut credits).err(),
        Some(error)
    );
    assert_eq!(credits, EXPORT_CREDITS);
}

fn returned_bytes(output: &AdmittedSnapshotExport<'_>) -> usize {
    output.snapshot_bytes().len() + output.view_bytes().len() + output.evidence_bytes().len()
}

fn expected_identity(seed: i64) -> String {
    format!(
        concat!(
            "{{\"version\":\"26.3\",\"protocol\":777,\"data_version\":5023,\"seed\":{},",
            "\"dimension\":\"minecraft:overworld\",\"generator\":\"minecraft:noise\",",
            "\"minimum_y\":-64,\"maximum_y\":320,\"settings_sha256\":\"{}\",",
            "\"registry_sha256\":\"{}\",\"data_packs_sha256\":\"{}\",",
            "\"generation_flags_hex\":\"00ff225c5b5d\"}}"
        ),
        seed,
        "11".repeat(32),
        "22".repeat(32),
        "33".repeat(32),
    )
}

#[test]
fn real_admission_exports_literal_negative_snapshot_and_unchanged_view() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let output = export(admitted)?;
        assert_eq!(output.snapshot_bytes(), &EXPECTED_ILCS);
        assert_eq!(text(output.view_bytes())?, EXPECTED_VIEW);
        let decoded = decode_snapshot(output.snapshot_bytes(), limits().snapshot)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(decoded.position, CENTER);
        assert_eq!(decoded.default_state, BlockState(5));
        assert_eq!(
            decoded.entries,
            vec![
                (
                    LocalBlockPos {
                        x: 0,
                        y: -63,
                        z: 15
                    },
                    BlockState(0)
                ),
                (LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(u32::MAX)),
                (
                    LocalBlockPos {
                        x: 15,
                        y: -64,
                        z: 0
                    },
                    BlockState(7)
                ),
                (
                    LocalBlockPos {
                        x: 15,
                        y: 319,
                        z: 15
                    },
                    BlockState(12)
                ),
            ]
        );
        assert_eq!(
            render_snapshot_view(&decoded, limits().snapshot, 16 * 1024 * 1024)
                .map_err(|error| format!("{error:?}"))?,
            EXPECTED_VIEW
        );
        Ok(())
    })
}

#[test]
fn every_dense_block_round_trips_without_filling_unknown_or_air() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let output = export(admitted)?;
        let decoded = decode_snapshot(output.snapshot_bytes(), limits().snapshot)
            .map_err(|error| format!("{error:?}"))?;
        let entries = decoded.entries.iter().copied().collect::<BTreeMap<_, _>>();
        let mut compared = 0;
        for x in 0_u8..16 {
            for y in -64..320 {
                for z in 0_u8..16 {
                    let local = LocalBlockPos { x, y, z };
                    let got = entries
                        .get(&local)
                        .map_or(decoded.default_state, |state| *state);
                    let expected = fixture
                        .draft
                        .block_id(BlockPos {
                            x: -16 + i32::from(x),
                            y,
                            z: -32 + i32::from(z),
                        })
                        .map_err(|error| format!("{error:?}"))?;
                    assert_eq!(got.0, expected.0, "{local:?}");
                    compared += 1;
                }
            }
        }
        assert_eq!(compared, 98_304);
        Ok(())
    })
}

#[test]
fn first_dense_word_is_the_default_even_at_both_numeric_extremes() -> Result<(), String> {
    for default in [0, u32::MAX] {
        let fixture = Fixture::new(default, false)?;
        fixture.with_admitted(|admitted| {
            let output = export(admitted)?;
            let decoded = decode_snapshot(output.snapshot_bytes(), limits().snapshot)
                .map_err(|error| format!("{error:?}"))?;
            assert_eq!(decoded.default_state, BlockState(default));
            assert!(decoded.entries.is_empty());
            assert_eq!(output.snapshot_bytes().len(), 24);
            assert_eq!(text(output.view_bytes())?, format!(
                "{{\"schema\":\"ironleaf-candidate-snapshot-view-v1\",\"position\":[-1,-2],\"default_state\":{default},\"entries\":[]}}\n"
            ));
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn immutable_input_getter_retains_every_original_domain() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let output = export(admitted)?;
        assert!(core::ptr::eq(output.input().draft, admitted.input().draft));
        assert!(core::ptr::eq(
            output.input().identity,
            admitted.input().identity
        ));
        assert!(core::ptr::eq(
            output.input().witness,
            admitted.input().witness
        ));
        assert_eq!(output.input().heightmaps, admitted.input().heightmaps);
        assert_eq!(output.input().metadata, fixture.metadata);
        assert_eq!(
            output.input().draft.biome_cells(),
            fixture.draft.biome_cells()
        );
        assert_eq!(output.input().draft.block_coverage().known, 98_304);
        assert_eq!(output.input().draft.biome_coverage().known, 1_536);
        Ok(())
    })
}

#[test]
fn evidence_retains_full_identity_and_every_expanded_dependency_binding() -> Result<(), String> {
    for seed in [i64::MIN, -17, i64::MAX] {
        let mut fixture = Fixture::new(5, true)?;
        fixture.identity.seed = seed;
        fixture.with_admitted(|admitted| {
            let output = export(admitted)?;
            let evidence = text(output.evidence_bytes())?;
            let identity = expected_identity(seed);
            assert_eq!(evidence.matches(identity.as_str()).count(), 10);
            assert!(evidence.starts_with(concat!(
                "{\"schema\":\"ironleaf-admitted-snapshot-evidence-v1\",",
                "\"projection\":\"original-ilcs-block-projection-v1\",\"identity\":"
            )));
            let dependencies = (0..8).map(|index| format!(
                "{{\"position\":[{},{}],\"identity\":{},\"stage\":\"full-frozen-before-ticks\",\"revision\":{},\"receipt_sha256\":\"{}\"}}",
                DEPENDENCY_POSITIONS[index].x, DEPENDENCY_POSITIONS[index].z,
                identity, DEPENDENCY_REVISIONS[index], hex(&DEPENDENCY_DIGESTS[index]),
            )).collect::<Vec<_>>().join(",");
            let witness = format!(
                "\"witness\":{{\"position\":[-1,-2],\"identity\":{},\"stage\":\"full-frozen-before-ticks\",\"revision\":18446744073709551615,\"receipt_sha256\":\"{}\",\"dependencies\":[{}]}}",
                identity, "44".repeat(32), dependencies,
            );
            assert!(evidence.contains(witness.as_str()));
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn evidence_contains_exact_snapshot_hex_full_quart_domain_and_heightmaps() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let output = export(admitted)?;
        let evidence = text(output.evidence_bytes())?;
        assert!(evidence.contains("\"position\":[-1,-2],\"vertical\":[-64,320]"));
        assert!(evidence.contains(format!("\"snapshot_hex\":\"{}\"", hex(&EXPECTED_ILCS)).as_str()));
        assert!(evidence.contains(format!(
            "\"biomes\":{{\"layout\":\"x-z-y-global-quart\",\"ids\":[{}]}}",
            numbers(&fixture.biome_ids),
        ).as_str()));
        assert_eq!(fixture.biome_ids.len(), 1_536);
        assert!(evidence.contains(format!(
            "\"heightmaps\":[{{\"name\":\"original:a\\\"\\\\é\",\"columns\":[{}]}},{{\"name\":\"original:z\",\"columns\":[{}]}}]",
            numbers(&fixture.low), numbers(&fixture.high),
        ).as_str()));
        Ok(())
    })
}

#[test]
fn evidence_distinguishes_known_empty_from_opaque_bytes_and_escapes_names() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let output = export(admitted)?;
        let evidence = text(output.evidence_bytes())?;
        assert!(evidence.contains(concat!(
            "\"metadata\":{\"structure_starts\":{\"status\":\"known-empty\"},",
            "\"structure_references\":{\"status\":\"opaque-bytes\",\"payload_hex\":\"00ff\"},",
            "\"feature_results\":{\"status\":\"known-empty\"},",
            "\"block_entities\":{\"status\":\"opaque-bytes\",\"payload_hex\":\"7b2266696374696f6e616c223a747275657d\"},",
            "\"block_ticks\":{\"status\":\"known-empty\"},",
            "\"fluid_ticks\":{\"status\":\"opaque-bytes\",\"payload_hex\":\"5b5d\"},",
            "\"lighting\":{\"status\":\"opaque-bytes\",\"payload_hex\":\"004cff\"}}"
        )));
        assert!(evidence.contains("\"name\":\"original:a\\\"\\\\é\""));
        assert!(!evidence.contains("\u{fffd}"));
        assert!(output.evidence_bytes().iter().all(|byte| *byte >= 0x20 || *byte == b'\n'));
        assert!(evidence.ends_with("}\n"));
        Ok(())
    })
}

#[test]
fn retained_evidence_has_no_semantic_native_neighbor_or_parity_upgrade() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let output = export(admitted)?;
        assert!(text(output.evidence_bytes())?.ends_with(concat!(
            "\"qualifications\":{\"source_receipts_authenticated\":false,",
            "\"semantics_qualified\":false,\"full_neighbor_closure_qualified\":false,",
            "\"native_phase_qualified\":false,\"genuine_vanilla_comparison\":false,",
            "\"worldgen_parity\":false,\"downstream_python_identity_validation\":\"not-attempted\"}}\n"
        )));
        Ok(())
    })
}

#[test]
fn shared_view_renderer_keeps_exact_shape_and_refuses_bounds_or_invalid_order() -> Result<(), String>
{
    let snapshot =
        decode_snapshot(&EXPECTED_ILCS, limits().snapshot).map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        render_snapshot_view(&snapshot, limits().snapshot, EXPECTED_VIEW.len())
            .map_err(|error| format!("{error:?}"))?,
        EXPECTED_VIEW
    );
    assert_eq!(
        render_snapshot_view(&snapshot, limits().snapshot, EXPECTED_VIEW.len() - 1).err(),
        Some(ExportError::ViewByteLimit)
    );
    let mut invalid = snapshot.clone();
    invalid.entries.swap(0, 1);
    assert!(matches!(
        render_snapshot_view(&invalid, limits().snapshot, 4096),
        Err(ExportError::Snapshot(CodecError::NonCanonicalOrder { .. }))
    ));
    invalid = snapshot;
    invalid.entries[0].1 = invalid.default_state;
    assert!(matches!(
        render_snapshot_view(&invalid, limits().snapshot, 4096),
        Err(ExportError::Snapshot(
            CodecError::RedundantDefaultEntry { .. }
        ))
    ));
    Ok(())
}

#[test]
fn snapshot_entry_and_byte_limits_are_inclusive_and_refusal_does_not_debit() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let mut exact = limits();
        exact.snapshot = SnapshotLimits {
            maximum_entries: 4,
            maximum_bytes: 64,
        };
        let mut credits = EXPORT_CREDITS;
        let output = encode_admitted_snapshot_export(admitted, exact, &mut credits)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(output.snapshot_bytes(), &EXPECTED_ILCS);
        assert_eq!(credits, EXPORT_CREDITS - output.work_units());
        let mut below = exact;
        below.snapshot.maximum_entries = 3;
        refused(
            admitted,
            below,
            ExportError::Snapshot(CodecError::EntryLimit),
        );
        below = exact;
        below.snapshot.maximum_bytes = 63;
        refused(
            admitted,
            below,
            ExportError::Snapshot(CodecError::ByteLimit),
        );
        Ok(())
    })
}

#[test]
fn view_evidence_and_combined_returned_byte_limits_have_exact_boundaries() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let baseline = export(admitted)?;
        let mut exact = limits();
        exact.maximum_view_bytes = baseline.view_bytes().len();
        exact.maximum_evidence_bytes = baseline.evidence_bytes().len();
        exact.maximum_returned_bytes = returned_bytes(&baseline);
        let mut credits = EXPORT_CREDITS;
        let output = encode_admitted_snapshot_export(admitted, exact, &mut credits)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(output.snapshot_bytes(), baseline.snapshot_bytes());
        assert_eq!(output.view_bytes(), baseline.view_bytes());
        assert_eq!(output.evidence_bytes(), baseline.evidence_bytes());
        for (field, error) in [
            (0, ExportError::ViewByteLimit),
            (1, ExportError::EvidenceByteLimit),
            (2, ExportError::ReturnedByteLimit),
        ] {
            let mut below = exact;
            match field {
                0 => below.maximum_view_bytes -= 1,
                1 => below.maximum_evidence_bytes -= 1,
                _ => below.maximum_returned_bytes -= 1,
            }
            refused(admitted, below, error);
        }
        Ok(())
    })
}

#[test]
fn logical_staging_counts_four_entry_records_and_all_returned_bytes() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let baseline = export(admitted)?;
        let staging = 4 * size_of::<(LocalBlockPos, BlockState)>() + returned_bytes(&baseline);
        let mut exact = limits();
        exact.maximum_staging_bytes = staging;
        let mut credits = EXPORT_CREDITS;
        let output = encode_admitted_snapshot_export(admitted, exact, &mut credits)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(output.evidence_bytes(), baseline.evidence_bytes());
        exact.maximum_staging_bytes = staging - 1;
        refused(admitted, exact, ExportError::StagingByteLimit);
        Ok(())
    })
}

#[test]
fn exact_export_work_debits_once_and_one_less_refuses_transactionally() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let baseline = export(admitted)?;
        // Literal fixed-domain charge: 4*98304 + 2*1536 + 2*2*256 = 397312.
        let expected = 397_312 + 2 * returned_bytes(&baseline);
        assert_eq!(baseline.work_units(), expected);
        let mut credits = expected - 1;
        assert_eq!(
            encode_admitted_snapshot_export(admitted, limits(), &mut credits).err(),
            Some(ExportError::WorkLimit)
        );
        assert_eq!(credits, expected - 1);
        credits = expected;
        let output = encode_admitted_snapshot_export(admitted, limits(), &mut credits)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(output.work_units(), expected);
        assert_eq!(credits, 0);
        assert_eq!(output.snapshot_bytes(), baseline.snapshot_bytes());
        Ok(())
    })
}

#[test]
fn a_later_refusal_preserves_the_previous_export_and_all_available_credit() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let previous = export(admitted)?;
        let snapshot = previous.snapshot_bytes().to_vec();
        let view = previous.view_bytes().to_vec();
        let evidence = previous.evidence_bytes().to_vec();
        let mut restrictive = limits();
        restrictive.maximum_evidence_bytes = evidence.len() - 1;
        refused(admitted, restrictive, ExportError::EvidenceByteLimit);
        assert_eq!(previous.snapshot_bytes(), snapshot);
        assert_eq!(previous.view_bytes(), view);
        assert_eq!(previous.evidence_bytes(), evidence);
        assert!(core::ptr::eq(previous.input().draft, &fixture.draft));
        Ok(())
    })
}

#[test]
fn changing_only_an_opaque_nonblock_domain_changes_retained_evidence() -> Result<(), String> {
    let first = Fixture::new(5, true)?;
    let mut second = Fixture::new(5, true)?;
    second.metadata.fluid_ticks = DomainPayload::KnownEmpty;
    let first_bytes = first.with_admitted(|admitted| {
        let output = export(admitted)?;
        Ok((
            output.snapshot_bytes().to_vec(),
            output.view_bytes().to_vec(),
            output.evidence_bytes().to_vec(),
        ))
    })?;
    second.with_admitted(|admitted| {
        let output = export(admitted)?;
        assert_eq!(output.snapshot_bytes(), first_bytes.0);
        assert_eq!(output.view_bytes(), first_bytes.1);
        assert_ne!(output.evidence_bytes(), first_bytes.2);
        assert!(
            text(output.evidence_bytes())?.contains("\"fluid_ticks\":{\"status\":\"known-empty\"}")
        );
        Ok(())
    })
}

#[test]
fn dense_axis_distinguishing_blocks_reconstruct_all_cells_and_exceed_receipt_size()
-> Result<(), String> {
    let mut fixture = Fixture::new(5, false)?;
    let dense_word = |x: u8, y: i32, z: u8| -> Result<u32, String> {
        let height = u32::try_from(y + 64).map_err(|error| error.to_string())?;
        if x == 0 && height == 0 && z == 0 {
            return Ok(5);
        }
        Ok(u32::from(x) * 1_000_000 + u32::from(z) * 10_000 + height + 100)
    };
    assert_eq!(dense_word(0, -63, 0)?, 101);
    assert_eq!(dense_word(0, -64, 1)?, 10_100);
    assert_eq!(dense_word(1, -64, 0)?, 1_000_100);
    assert_eq!(dense_word(15, 319, 15)?, 15_150_483);
    for x in 0_u8..16 {
        for y in -64..320 {
            for z in 0_u8..16 {
                fixture
                    .draft
                    .set_block(
                        BlockPos {
                            x: -16 + i32::from(x),
                            y,
                            z: -32 + i32::from(z),
                        },
                        Cell::Id(OpaqueBlockId(dense_word(x, y, z)?)),
                    )
                    .map_err(|error| format!("{error:?}"))?;
            }
        }
    }
    fixture.with_admitted(|admitted| {
        let output = export(admitted)?;
        let decoded = decode_snapshot(output.snapshot_bytes(), limits().snapshot)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(decoded.default_state, BlockState(5));
        assert_eq!(decoded.entries.len(), 98_303);
        assert_eq!(output.snapshot_bytes().len(), 983_054);
        assert!(decoded.entries.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(output.evidence_bytes().len() > 262_144);
        assert!(output.evidence_bytes().len() <= limits().maximum_evidence_bytes);
        let entries = decoded.entries.iter().copied().collect::<BTreeMap<_, _>>();
        let mut compared = 0_usize;
        for x in 0_u8..16 {
            for y in -64..320 {
                for z in 0_u8..16 {
                    let local = LocalBlockPos { x, y, z };
                    let got = entries
                        .get(&local)
                        .map_or(decoded.default_state, |state| *state);
                    assert_eq!(got.0, dense_word(x, y, z)?, "{local:?}");
                    compared += 1;
                }
            }
        }
        assert_eq!(compared, 98_304);
        Ok(())
    })
}

#[test]
fn emits_one_bounded_original_admitted_cross_language_vector() -> Result<(), String> {
    let fixture = Fixture::new(5, true)?;
    fixture.with_admitted(|admitted| {
        let output = export(admitted)?;
        assert_eq!(output.snapshot_bytes(), &EXPECTED_ILCS);
        let view = text(output.view_bytes())?;
        let evidence = text(output.evidence_bytes())?;
        assert_eq!(view, EXPECTED_VIEW);
        let identity = expected_identity(-17);
        assert_eq!(evidence.matches(identity.as_str()).count(), 10);
        assert!(evidence.starts_with(concat!(
            "{\"schema\":\"ironleaf-admitted-snapshot-evidence-v1\",",
            "\"projection\":\"original-ilcs-block-projection-v1\",\"identity\":"
        )));
        assert_eq!(fixture.biome_ids.len(), 1_536);
        assert!(evidence.contains(format!(
            "\"biomes\":{{\"layout\":\"x-z-y-global-quart\",\"ids\":[{}]}}",
            numbers(&fixture.biome_ids),
        ).as_str()));
        for name in [
            "structure_starts", "structure_references", "feature_results", "block_entities",
            "block_ticks", "fluid_ticks", "lighting",
        ] {
            assert_eq!(evidence.matches(format!("\"{name}\":").as_str()).count(), 1);
        }
        assert_eq!(evidence.matches("\"status\":\"known-empty\"").count(), 3);
        assert_eq!(evidence.matches("\"status\":\"opaque-bytes\"").count(), 4);
        let dependencies = (0..8).map(|index| format!(
            "{{\"position\":[{},{}],\"identity\":{},\"stage\":\"full-frozen-before-ticks\",\"revision\":{},\"receipt_sha256\":\"{}\"}}",
            DEPENDENCY_POSITIONS[index].x, DEPENDENCY_POSITIONS[index].z,
            identity, DEPENDENCY_REVISIONS[index], hex(&DEPENDENCY_DIGESTS[index]),
        )).collect::<Vec<_>>().join(",");
        assert!(evidence.contains(format!("\"dependencies\":[{dependencies}]").as_str()));
        let requirements = format!(
            concat!(
                "{{\"schema\":\"ironleaf-admitted-snapshot-requirements-v1\",",
                "\"identity\":{},\"position\":[-1,-2],",
                "\"heightmap_names\":[\"original:a\\\"\\\\é\",\"original:z\"],",
                "\"revision\":18446744073709551615,\"receipt_sha256\":\"{}\",",
                "\"dependencies\":[{}]}}"
            ),
            identity, "44".repeat(32), dependencies,
        );
        let line = format!(
            "IRONLEAF_ADMITTED_VECTOR_V1 {{\"snapshot_hex\":\"{}\",\"view\":{},\"evidence\":{},\"requirements\":{}}}",
            hex(output.snapshot_bytes()), view.trim_end(), evidence.trim_end(), requirements,
        );
        assert_eq!(line.matches("IRONLEAF_ADMITTED_VECTOR_V1 ").count(), 1);
        assert!(!line.contains('\n'));
        assert!(!line.contains('\r'));
        assert!(line.len() < 128 * 1024);
        println!("{line}");
        Ok(())
    })
}
