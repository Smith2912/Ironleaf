//! Original synthetic structural admission tests; no generator or native fixture oracle.
//! Digests, semantic IDs and full-stage witnesses below are invented declarations.
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_world::chunk_output::{
    BIOME_CELLS, BLOCK_CELLS, Cell, ChunkOutputDraft, Domain, DraftError, DraftLimits, MAXIMUM_Y,
    MINIMUM_Y, OpaqueBiomeId, OpaqueBlockId, QuartPos, STORAGE_BYTES, TOTAL_CELLS,
};
use ironleaf_world::chunk_output_envelope::{
    DeclaredGenerationStage, DependencyDeclaration, Digest256, DomainPayload, EnvelopeError,
    EnvelopeInput, EnvelopeLimits, EnvelopeRequirements, ExternalStageDependencyWitness,
    GenerationIdentity, HEIGHTMAP_COLUMNS, Heightmap, IdentityField, MAX_GENERATION_FLAGS_BYTES,
    MAX_HEIGHTMAP_NAME_BYTES, MetadataDomain, MetadataDomains, admit_chunk_output,
    replace_admitted_chunk_output,
};

const CENTER: ChunkPos = ChunkPos { x: -1, z: -2 };
const NAMES: [&str; 2] = ["original:height_a", "original:height_b"];
const EXACT_WORK: usize = 100_363;
const CREDITS: usize = 400_000;
const DOMAINS: [MetadataDomain; 7] = [
    MetadataDomain::StructureStarts,
    MetadataDomain::StructureReferences,
    MetadataDomain::FeatureResults,
    MetadataDomain::BlockEntities,
    MetadataDomain::BlockTicks,
    MetadataDomain::FluidTicks,
    MetadataDomain::Lighting,
];

fn identity() -> GenerationIdentity<'static> {
    GenerationIdentity {
        version: "26.3",
        protocol: 777,
        data_version: 5023,
        seed: -17,
        dimension: "minecraft:overworld",
        generator: "minecraft:noise",
        minimum_y: -64,
        maximum_y: 320,
        settings_sha256: Digest256([1; 32]),
        registry_sha256: Digest256([2; 32]),
        data_packs_sha256: Digest256([3; 32]),
        generation_flags: b"[]",
    }
}

fn complete_draft(block: u32, biome: u32) -> Result<ChunkOutputDraft, String> {
    complete_draft_at(CENTER, block, biome)
}

fn complete_draft_at(
    position: ChunkPos,
    block: u32,
    biome: u32,
) -> Result<ChunkOutputDraft, String> {
    let mut draft = ChunkOutputDraft::new(
        position,
        DraftLimits {
            maximum_cells: TOTAL_CELLS,
            maximum_storage_bytes: STORAGE_BYTES,
        },
    )
    .map_err(|error| format!("{error:?}"))?;
    let blocks = vec![Cell::Id(OpaqueBlockId(block)); BLOCK_CELLS];
    let biomes = vec![Cell::Id(OpaqueBiomeId(biome)); BIOME_CELLS];
    draft
        .replace_complete(&blocks, &biomes)
        .map_err(|error| format!("{error:?}"))?;
    Ok(draft)
}

fn dependencies<'a>(identity: &'a GenerationIdentity<'a>) -> [DependencyDeclaration<'a>; 8] {
    [
        ChunkPos { x: -2, z: -3 },
        ChunkPos { x: -2, z: -2 },
        ChunkPos { x: -2, z: -1 },
        ChunkPos { x: -1, z: -3 },
        ChunkPos { x: -1, z: -1 },
        ChunkPos { x: 0, z: -3 },
        ChunkPos { x: 0, z: -2 },
        ChunkPos { x: 0, z: -1 },
    ]
    .map(|position| DependencyDeclaration {
        position,
        identity,
        stage: DeclaredGenerationStage::FullFrozenBeforeTicks,
        revision: 11,
        receipt_sha256: Digest256([4; 32]),
    })
}

fn witness<'a>(
    identity: &'a GenerationIdentity<'a>,
    dependencies: &'a [DependencyDeclaration<'a>],
) -> ExternalStageDependencyWitness<'a> {
    ExternalStageDependencyWitness {
        position: CENTER,
        identity,
        stage: DeclaredGenerationStage::FullFrozenBeforeTicks,
        revision: 7,
        receipt_sha256: Digest256([5; 32]),
        dependencies,
    }
}

fn metadata() -> MetadataDomains<'static> {
    MetadataDomains {
        structure_starts: DomainPayload::KnownEmpty,
        structure_references: DomainPayload::KnownEmpty,
        feature_results: DomainPayload::KnownEmpty,
        block_entities: DomainPayload::KnownEmpty,
        block_ticks: DomainPayload::KnownEmpty,
        fluid_ticks: DomainPayload::KnownEmpty,
        lighting: DomainPayload::Bytes(b"L"),
    }
}

fn set_metadata<'a>(
    metadata: &mut MetadataDomains<'a>,
    domain: MetadataDomain,
    payload: DomainPayload<'a>,
) {
    match domain {
        MetadataDomain::StructureStarts => metadata.structure_starts = payload,
        MetadataDomain::StructureReferences => metadata.structure_references = payload,
        MetadataDomain::FeatureResults => metadata.feature_results = payload,
        MetadataDomain::BlockEntities => metadata.block_entities = payload,
        MetadataDomain::BlockTicks => metadata.block_ticks = payload,
        MetadataDomain::FluidTicks => metadata.fluid_ticks = payload,
        MetadataDomain::Lighting => metadata.lighting = payload,
    }
}

fn heightmaps<'a>(low: &'a [i32], high: &'a [i32]) -> [Heightmap<'a>; 2] {
    [
        Heightmap {
            name: NAMES[0],
            columns: low,
        },
        Heightmap {
            name: NAMES[1],
            columns: high,
        },
    ]
}

fn envelope<'a>(
    identity: &'a GenerationIdentity<'a>,
    draft: &'a ChunkOutputDraft,
    heightmaps: &'a [Heightmap<'a>],
    witness: &'a ExternalStageDependencyWitness<'a>,
) -> EnvelopeInput<'a> {
    EnvelopeInput {
        identity,
        draft,
        heightmaps,
        metadata: metadata(),
        witness,
    }
}

fn requirements<'a>(
    identity: &'a GenerationIdentity<'a>,
    dependencies: &'a [DependencyDeclaration<'a>],
) -> EnvelopeRequirements<'a> {
    EnvelopeRequirements {
        identity,
        heightmap_names: &NAMES,
        revision: 7,
        receipt_sha256: Digest256([5; 32]),
        dependencies,
    }
}

fn limits() -> EnvelopeLimits {
    EnvelopeLimits {
        maximum_domain_payload_bytes: 16,
        maximum_total_metadata_bytes: 64,
    }
}

fn assert_refused(
    input: EnvelopeInput<'_>,
    requirements: EnvelopeRequirements<'_>,
    limits: EnvelopeLimits,
    error: EnvelopeError,
) {
    let mut credits = CREDITS;
    assert_eq!(
        admit_chunk_output(input, requirements, limits, &mut credits).err(),
        Some(error)
    );
    assert_eq!(credits, CREDITS);
}

#[test]
fn complete_negative_chunk_admits_only_a_borrowed_structural_view() -> Result<(), String> {
    let draft = complete_draft(u32::MAX, 0)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let low = [-64; HEIGHTMAP_COLUMNS];
    let high = [320; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&low, &high);
    let input = envelope(&identity, &draft, &maps, &witness);
    let mut credits = CREDITS;
    let admitted = admit_chunk_output(
        input,
        requirements(&identity, &dependencies),
        limits(),
        &mut credits,
    )
    .map_err(|error| format!("{error:?}"))?;
    assert_eq!(admitted.input().draft.position(), CENTER);
    assert!(core::ptr::eq(admitted.input().draft, &draft));
    assert_eq!(admitted.input().draft.block_coverage().known, 98_304);
    assert_eq!(admitted.input().draft.biome_coverage().known, 1_536);
    assert_eq!(
        admitted.input().metadata.structure_starts,
        DomainPayload::KnownEmpty
    );
    assert_eq!(
        admitted.input().metadata.lighting,
        DomainPayload::Bytes(b"L")
    );
    assert_eq!(
        admitted.input().draft.block_id(BlockPos {
            x: -1,
            y: 319,
            z: -17
        }),
        Ok(OpaqueBlockId(u32::MAX))
    );
    assert_eq!(
        admitted.input().draft.biome_id(QuartPos {
            x: -1,
            y: 79,
            z: -5
        }),
        Ok(OpaqueBiomeId(0))
    );
    assert_eq!(admitted.work_units(), EXACT_WORK);
    assert_eq!(credits, CREDITS - EXACT_WORK);
    Ok(())
}

#[test]
fn seed_flags_and_all_digest_words_must_match_exactly() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let required = requirements(&identity, &dependencies);
    let mut wrong_seed = identity;
    wrong_seed.seed = 0;
    let mut wrong_flags = identity;
    wrong_flags.generation_flags = b"{}";
    let mut wrong_settings = identity;
    wrong_settings.settings_sha256 = Digest256([9; 32]);
    let mut wrong_registry = identity;
    wrong_registry.registry_sha256 = Digest256([9; 32]);
    let mut wrong_packs = identity;
    wrong_packs.data_packs_sha256 = Digest256([9; 32]);
    for changed in [
        wrong_seed,
        wrong_flags,
        wrong_settings,
        wrong_registry,
        wrong_packs,
    ] {
        assert_refused(
            EnvelopeInput {
                identity: &changed,
                ..input
            },
            required,
            limits(),
            EnvelopeError::IdentityMismatch,
        );
    }
    Ok(())
}

#[test]
fn fixed_target_layout_and_flag_shape_are_checked_on_both_sides() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let required = requirements(&identity, &dependencies);
    let oversized_flags = vec![b'x'; MAX_GENERATION_FLAGS_BYTES + 1];
    let changes = [
        (
            GenerationIdentity {
                version: "other",
                ..identity
            },
            IdentityField::Version,
        ),
        (
            GenerationIdentity {
                protocol: 776,
                ..identity
            },
            IdentityField::Protocol,
        ),
        (
            GenerationIdentity {
                data_version: 5022,
                ..identity
            },
            IdentityField::DataVersion,
        ),
        (
            GenerationIdentity {
                dimension: "original:other",
                ..identity
            },
            IdentityField::Dimension,
        ),
        (
            GenerationIdentity {
                generator: "original:flat",
                ..identity
            },
            IdentityField::Generator,
        ),
        (
            GenerationIdentity {
                minimum_y: -60,
                ..identity
            },
            IdentityField::VerticalRange,
        ),
        (
            GenerationIdentity {
                maximum_y: 319,
                ..identity
            },
            IdentityField::VerticalRange,
        ),
        (
            GenerationIdentity {
                generation_flags: b"",
                ..identity
            },
            IdentityField::GenerationFlags,
        ),
        (
            GenerationIdentity {
                generation_flags: &oversized_flags,
                ..identity
            },
            IdentityField::GenerationFlags,
        ),
    ];
    for (changed, field) in changes {
        assert_refused(
            EnvelopeInput {
                identity: &changed,
                ..input
            },
            required,
            limits(),
            EnvelopeError::UnsupportedIdentity(field),
        );
        assert_refused(
            input,
            EnvelopeRequirements {
                identity: &changed,
                ..required
            },
            limits(),
            EnvelopeError::UnsupportedIdentity(field),
        );
    }
    Ok(())
}

#[test]
fn missing_and_unknown_cells_in_either_draft_domain_refuse_without_debit() -> Result<(), String> {
    let mut draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let block = BlockPos {
        x: -16,
        y: -64,
        z: -32,
    };
    let biome = QuartPos {
        x: -1,
        y: 79,
        z: -5,
    };
    for (cell, error) in [
        (
            Cell::Missing,
            DraftError::MissingCell {
                domain: Domain::Blocks,
                index: 0,
            },
        ),
        (
            Cell::Unknown,
            DraftError::UnknownCell {
                domain: Domain::Blocks,
                index: 0,
            },
        ),
    ] {
        draft
            .set_block(block, cell)
            .map_err(|error| format!("{error:?}"))?;
        assert_refused(
            envelope(&identity, &draft, &maps, &witness),
            requirements(&identity, &dependencies),
            limits(),
            EnvelopeError::Draft(error),
        );
    }
    draft
        .set_block(block, Cell::Id(OpaqueBlockId(5)))
        .map_err(|error| format!("{error:?}"))?;
    for (cell, error) in [
        (
            Cell::Missing,
            DraftError::MissingCell {
                domain: Domain::Biomes,
                index: 1535,
            },
        ),
        (
            Cell::Unknown,
            DraftError::UnknownCell {
                domain: Domain::Biomes,
                index: 1535,
            },
        ),
    ] {
        draft
            .set_biome(biome, cell)
            .map_err(|error| format!("{error:?}"))?;
        assert_refused(
            envelope(&identity, &draft, &maps, &witness),
            requirements(&identity, &dependencies),
            limits(),
            EnvelopeError::Draft(error),
        );
    }
    Ok(())
}

#[test]
fn every_missing_or_unknown_metadata_domain_is_explicitly_refused() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    for domain in DOMAINS {
        for (payload, error) in [
            (
                DomainPayload::Missing,
                EnvelopeError::MissingMetadata(domain),
            ),
            (
                DomainPayload::Unknown,
                EnvelopeError::UnknownMetadata(domain),
            ),
        ] {
            let mut metadata = metadata();
            set_metadata(&mut metadata, domain, payload);
            assert_refused(
                EnvelopeInput { metadata, ..input },
                requirements(&identity, &dependencies),
                limits(),
                error,
            );
        }
    }
    Ok(())
}

#[test]
fn empty_bytes_are_not_known_empty_and_lighting_must_carry_bytes() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    for domain in DOMAINS {
        let mut metadata = metadata();
        set_metadata(&mut metadata, domain, DomainPayload::Bytes(b""));
        assert_refused(
            EnvelopeInput { metadata, ..input },
            requirements(&identity, &dependencies),
            limits(),
            EnvelopeError::EmptyPayload(domain),
        );
    }
    let mut metadata = metadata();
    metadata.lighting = DomainPayload::KnownEmpty;
    assert_refused(
        EnvelopeInput { metadata, ..input },
        requirements(&identity, &dependencies),
        limits(),
        EnvelopeError::EmptyLighting,
    );
    Ok(())
}

#[test]
fn domain_and_total_metadata_limits_are_inclusive_and_charge_literal_bytes() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let mut input = envelope(&identity, &draft, &maps, &witness);
    input.metadata.structure_starts = DomainPayload::Bytes(b"AB");
    input.metadata.structure_references = DomainPayload::Bytes(b"CD");
    let required = requirements(&identity, &dependencies);
    let exact_limits = EnvelopeLimits {
        maximum_domain_payload_bytes: 2,
        maximum_total_metadata_bytes: 5,
    };
    let mut credits = CREDITS;
    let admitted = admit_chunk_output(input, required, exact_limits, &mut credits)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(admitted.work_units(), 100_367);
    assert_eq!(credits, CREDITS - 100_367);
    assert_refused(
        input,
        required,
        EnvelopeLimits {
            maximum_domain_payload_bytes: 1,
            ..exact_limits
        },
        EnvelopeError::DomainPayloadLimit(MetadataDomain::StructureStarts),
    );
    assert_refused(
        input,
        required,
        EnvelopeLimits {
            maximum_total_metadata_bytes: 4,
            ..exact_limits
        },
        EnvelopeError::TotalMetadataLimit,
    );
    assert_refused(
        envelope(&identity, &draft, &maps, &witness),
        required,
        EnvelopeLimits {
            maximum_domain_payload_bytes: 0,
            maximum_total_metadata_bytes: 0,
        },
        EnvelopeError::DomainPayloadLimit(MetadataDomain::Lighting),
    );
    Ok(())
}

#[test]
fn heightmap_requirements_are_nonempty_bounded_unique_ordered_names() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let required = requirements(&identity, &dependencies);
    let long_name = "x".repeat(MAX_HEIGHTMAP_NAME_BYTES + 1);
    let empty: [&str; 0] = [];
    let duplicated = [NAMES[0], NAMES[0]];
    let reversed = [NAMES[1], NAMES[0]];
    let unnamed = [""];
    let control = ["original:bad\nname"];
    let overlong = [long_name.as_str()];
    let too_many = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    for names in [
        &empty[..],
        &duplicated,
        &reversed,
        &unnamed,
        &control,
        &overlong,
        &too_many,
    ] {
        assert_refused(
            input,
            EnvelopeRequirements {
                heightmap_names: names,
                ..required
            },
            limits(),
            EnvelopeError::HeightmapNames,
        );
    }
    Ok(())
}

#[test]
fn heightmaps_require_exact_names_and_exactly_256_columns() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let required = requirements(&identity, &dependencies);
    assert_refused(
        EnvelopeInput {
            heightmaps: &maps[..1],
            ..input
        },
        required,
        limits(),
        EnvelopeError::HeightmapCount,
    );
    let extra = [maps[0], maps[1], maps[1]];
    assert_refused(
        EnvelopeInput {
            heightmaps: &extra,
            ..input
        },
        required,
        limits(),
        EnvelopeError::HeightmapCount,
    );
    let renamed = [
        Heightmap {
            name: "original:unknown",
            ..maps[0]
        },
        maps[1],
    ];
    assert_refused(
        EnvelopeInput {
            heightmaps: &renamed,
            ..input
        },
        required,
        limits(),
        EnvelopeError::HeightmapName { index: 0 },
    );
    let short = [0; 255];
    let long = [0; 257];
    for values in [&short[..], &long[..]] {
        let changed = [
            maps[0],
            Heightmap {
                columns: values,
                ..maps[1]
            },
        ];
        assert_refused(
            EnvelopeInput {
                heightmaps: &changed,
                ..input
            },
            required,
            limits(),
            EnvelopeError::HeightmapColumns { index: 1 },
        );
    }
    Ok(())
}

#[test]
fn heightmap_values_refuse_both_outside_vertical_bounds_at_the_exact_column() -> Result<(), String>
{
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    for outside in [MINIMUM_Y - 1, MAXIMUM_Y + 1] {
        let mut bad_columns = columns;
        bad_columns[255] = outside;
        let maps = heightmaps(&columns, &bad_columns);
        assert_refused(
            envelope(&identity, &draft, &maps, &witness),
            requirements(&identity, &dependencies),
            limits(),
            EnvelopeError::HeightmapValue {
                map: 1,
                column: 255,
            },
        );
    }
    Ok(())
}

#[test]
fn witness_binds_position_identity_stage_revision_and_receipt() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let other_identity = GenerationIdentity {
        seed: 99,
        ..identity
    };
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let changes = [
        (
            ExternalStageDependencyWitness {
                position: ChunkPos { x: 0, z: -2 },
                ..witness
            },
            EnvelopeError::WitnessPosition,
        ),
        (
            ExternalStageDependencyWitness {
                identity: &other_identity,
                ..witness
            },
            EnvelopeError::WitnessIdentity,
        ),
        (
            ExternalStageDependencyWitness {
                stage: DeclaredGenerationStage::Unspecified,
                ..witness
            },
            EnvelopeError::WitnessStage,
        ),
        (
            ExternalStageDependencyWitness {
                stage: DeclaredGenerationStage::AfterTicks,
                ..witness
            },
            EnvelopeError::WitnessStage,
        ),
        (
            ExternalStageDependencyWitness {
                revision: 8,
                ..witness
            },
            EnvelopeError::WitnessRevision,
        ),
        (
            ExternalStageDependencyWitness {
                receipt_sha256: Digest256([9; 32]),
                ..witness
            },
            EnvelopeError::WitnessReceipt,
        ),
    ];
    for (changed, error) in changes {
        assert_refused(
            EnvelopeInput {
                witness: &changed,
                ..input
            },
            requirements(&identity, &dependencies),
            limits(),
            error,
        );
    }
    Ok(())
}

#[test]
fn exactly_eight_dependencies_are_required_on_both_sides() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let required = requirements(&identity, &dependencies);
    let mut extra = dependencies.to_vec();
    extra.push(dependencies[7]);
    for wrong in [&dependencies[..7], &extra[..]] {
        assert_refused(
            input,
            EnvelopeRequirements {
                dependencies: wrong,
                ..required
            },
            limits(),
            EnvelopeError::DependencyCount,
        );
        let changed = ExternalStageDependencyWitness {
            dependencies: wrong,
            ..witness
        };
        assert_refused(
            EnvelopeInput {
                witness: &changed,
                ..input
            },
            required,
            limits(),
            EnvelopeError::DependencyCount,
        );
    }
    Ok(())
}

#[test]
fn dependency_requirements_bind_order_identity_and_full_stage() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let other_identity = GenerationIdentity {
        seed: 99,
        ..identity
    };
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let required = requirements(&identity, &dependencies);
    let mut swapped = dependencies;
    swapped.swap(0, 1);
    assert_refused(
        input,
        EnvelopeRequirements {
            dependencies: &swapped,
            ..required
        },
        limits(),
        EnvelopeError::DependencyPosition { index: 0 },
    );
    let mut repeated = dependencies;
    repeated[7].position = repeated[6].position;
    assert_refused(
        input,
        EnvelopeRequirements {
            dependencies: &repeated,
            ..required
        },
        limits(),
        EnvelopeError::DependencyPosition { index: 7 },
    );
    let mut changed_identity = dependencies;
    changed_identity[7].identity = &other_identity;
    assert_refused(
        input,
        EnvelopeRequirements {
            dependencies: &changed_identity,
            ..required
        },
        limits(),
        EnvelopeError::DependencyIdentity { index: 7 },
    );
    let mut changed_stage = dependencies;
    changed_stage[7].stage = DeclaredGenerationStage::AfterTicks;
    assert_refused(
        input,
        EnvelopeRequirements {
            dependencies: &changed_stage,
            ..required
        },
        limits(),
        EnvelopeError::DependencyStage { index: 7 },
    );
    Ok(())
}

#[test]
fn supplied_dependencies_must_match_every_declared_binding() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let other_identity = GenerationIdentity {
        seed: 99,
        ..identity
    };
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let mut swapped = dependencies;
    swapped.swap(0, 1);
    let changed = ExternalStageDependencyWitness {
        dependencies: &swapped,
        ..witness
    };
    assert_refused(
        EnvelopeInput {
            witness: &changed,
            ..input
        },
        requirements(&identity, &dependencies),
        limits(),
        EnvelopeError::DependencyMismatch { index: 0 },
    );
    for mutation in 0..4 {
        let mut actual = dependencies;
        match mutation {
            0 => actual[7].identity = &other_identity,
            1 => actual[7].stage = DeclaredGenerationStage::Unspecified,
            2 => actual[7].revision = 12,
            _ => actual[7].receipt_sha256 = Digest256([9; 32]),
        }
        let changed = ExternalStageDependencyWitness {
            dependencies: &actual,
            ..witness
        };
        assert_refused(
            EnvelopeInput {
                witness: &changed,
                ..input
            },
            requirements(&identity, &dependencies),
            limits(),
            EnvelopeError::DependencyMismatch { index: 7 },
        );
    }
    Ok(())
}

#[test]
fn last_dependency_refusal_preserves_prior_destination_and_all_credits() -> Result<(), String> {
    let old_draft = complete_draft(17, 29)?;
    let next_draft = complete_draft(31, 43)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let mut wrong_dependencies = dependencies;
    wrong_dependencies[7].revision = 12;
    let wrong_witness = ExternalStageDependencyWitness {
        dependencies: &wrong_dependencies,
        ..witness
    };
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let required = requirements(&identity, &dependencies);
    let mut credits = CREDITS;
    let mut destination = None;
    replace_admitted_chunk_output(
        &mut destination,
        envelope(&identity, &old_draft, &maps, &witness),
        required,
        limits(),
        &mut credits,
    )
    .map_err(|error| format!("{error:?}"))?;
    let before = credits;
    assert_eq!(
        replace_admitted_chunk_output(
            &mut destination,
            envelope(&identity, &next_draft, &maps, &wrong_witness),
            required,
            limits(),
            &mut credits
        ),
        Err(EnvelopeError::DependencyMismatch { index: 7 })
    );
    assert_eq!(credits, before);
    let old = destination
        .as_ref()
        .ok_or("prior admitted destination lost")?;
    assert!(core::ptr::eq(old.input().draft, &old_draft));
    assert_eq!(old.work_units(), EXACT_WORK);
    assert_eq!(
        old.input().draft.block_id(BlockPos {
            x: -16,
            y: -64,
            z: -32
        }),
        Ok(OpaqueBlockId(17))
    );
    assert_eq!(
        old.input().draft.biome_id(QuartPos {
            x: -4,
            y: -16,
            z: -8
        }),
        Ok(OpaqueBiomeId(29))
    );
    replace_admitted_chunk_output(
        &mut destination,
        envelope(&identity, &next_draft, &maps, &witness),
        required,
        limits(),
        &mut credits,
    )
    .map_err(|error| format!("{error:?}"))?;
    assert_eq!(credits, CREDITS - 2 * EXACT_WORK);
    let next = destination
        .as_ref()
        .ok_or("replacement destination missing")?;
    assert!(core::ptr::eq(next.input().draft, &next_draft));
    Ok(())
}

#[test]
fn work_limit_refuses_without_debit_and_exact_work_budget_is_consumed() -> Result<(), String> {
    let draft = complete_draft(5, 7)?;
    let identity = identity();
    let dependencies = dependencies(&identity);
    let witness = witness(&identity, &dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    let input = envelope(&identity, &draft, &maps, &witness);
    let required = requirements(&identity, &dependencies);
    let mut short = EXACT_WORK - 1;
    assert_eq!(
        admit_chunk_output(input, required, limits(), &mut short).err(),
        Some(EnvelopeError::WorkLimit)
    );
    assert_eq!(short, EXACT_WORK - 1);
    let mut exact = EXACT_WORK;
    let admitted = admit_chunk_output(input, required, limits(), &mut exact)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(admitted.work_units(), 100_363);
    assert_eq!(exact, 0);
    Ok(())
}

#[test]
fn neighbor_block_extent_overflow_preserves_prior_slot_and_credits() -> Result<(), String> {
    let old_draft = complete_draft(17, 29)?;
    let identity = identity();
    let old_dependencies = dependencies(&identity);
    let old_witness = witness(&identity, &old_dependencies);
    let columns = [0; HEIGHTMAP_COLUMNS];
    let maps = heightmaps(&columns, &columns);
    for position in [
        ChunkPos {
            x: 134_217_727,
            z: 0,
        },
        ChunkPos {
            x: -134_217_728,
            z: 0,
        },
        ChunkPos {
            x: 0,
            z: 134_217_727,
        },
        ChunkPos {
            x: 0,
            z: -134_217_728,
        },
    ] {
        // Each center is a valid complete signed block-coordinate extent.
        // Its correctly ordered halo contains one unrepresentable neighbor.
        let boundary_draft = complete_draft_at(position, 31, 43)?;
        let boundary_dependencies = [
            (-1, -1),
            (-1, 0),
            (-1, 1),
            (0, -1),
            (0, 1),
            (1, -1),
            (1, 0),
            (1, 1),
        ]
        .map(|(dx, dz)| DependencyDeclaration {
            position: ChunkPos {
                x: position.x + dx,
                z: position.z + dz,
            },
            identity: &identity,
            stage: DeclaredGenerationStage::FullFrozenBeforeTicks,
            revision: 11,
            receipt_sha256: Digest256([4; 32]),
        });
        let boundary_witness = ExternalStageDependencyWitness {
            position,
            dependencies: &boundary_dependencies,
            ..old_witness
        };
        let mut destination = None;
        let mut credits = CREDITS;
        replace_admitted_chunk_output(
            &mut destination,
            envelope(&identity, &old_draft, &maps, &old_witness),
            requirements(&identity, &old_dependencies),
            limits(),
            &mut credits,
        )
        .map_err(|error| format!("{error:?}"))?;
        let before = credits;
        assert_eq!(
            replace_admitted_chunk_output(
                &mut destination,
                envelope(&identity, &boundary_draft, &maps, &boundary_witness),
                requirements(&identity, &boundary_dependencies),
                limits(),
                &mut credits,
            ),
            Err(EnvelopeError::CoordinateOverflow)
        );
        assert_eq!(credits, before);
        let retained = destination
            .as_ref()
            .ok_or("boundary refusal lost prior slot")?;
        assert!(core::ptr::eq(retained.input().draft, &old_draft));
        assert_eq!(retained.work_units(), EXACT_WORK);
    }
    Ok(())
}
