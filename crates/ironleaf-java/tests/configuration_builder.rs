//! Original nongame payload fixtures; no captured registry data or live execution.
use ironleaf_java::configuration_nested::{
    ClientboundNested, NbtValue, NestedError, NestedLimits, builder::*, decode_clientbound,
    encode_clientbound,
};
use ironleaf_nbt::NbtLimits;

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn limits() -> NestedLimits {
    NestedLimits {
        maximum_payload_bytes: 65536,
        maximum_entries: 4096,
        maximum_text_bytes: 8192,
        maximum_nbt_bytes: 8192,
        maximum_nbt_nodes: 1024,
        maximum_work_units: 1000000,
        nbt: NbtLimits {
            maximum_bytes: 512,
            maximum_depth: 8,
            maximum_tags: 64,
            maximum_collection_length: 64,
            maximum_string_bytes: 256,
        },
    }
}
const EMPTY_COMPOUND: [u8; 2] = [10, 0];

#[test]
fn literal_registry_payload_has_present_values_and_retains_order() -> Result<(), String> {
    let value = NbtValue::from_encoded(&EMPTY_COMPOUND, limits()).map_err(show)?;
    let entries = [
        RegistryEntryInput { name: "b", value },
        RegistryEntryInput { name: "a", value },
    ];
    let output = encode_registry_data(
        RegistryInput {
            registry: "r",
            entries: &entries,
        },
        limits(),
    )
    .map_err(show)?;
    assert_eq!(output, [1, b'r', 2, 1, b'b', 1, 10, 0, 1, b'a', 1, 10, 0]);
    let decoded = decode_clientbound(7, &output, limits()).map_err(show)?;
    match decoded {
        ClientboundNested::RegistryData { registry, entries } => {
            assert_eq!(registry, "r");
            let mut iter = entries.iter();
            for expected in ["b", "a"] {
                let entry = iter.next().ok_or("missing entry")?.map_err(show)?;
                assert_eq!(entry.name, expected);
                assert_eq!(
                    entry.value.ok_or("missing present value")?.bytes(),
                    EMPTY_COMPOUND
                );
            }
            assert!(iter.next().is_none());
        }
        other => return Err(show(other)),
    }
    assert_eq!(
        encode_clientbound(&decoded, limits()).map_err(show)?,
        output
    );
    Ok(())
}

#[test]
fn literal_tags_payload_retains_opaque_ids_and_empty_lists() -> Result<(), String> {
    let tags = [
        TagInput {
            name: "t",
            entries: &[0, 128, i32::MAX, 0],
        },
        TagInput {
            name: "e",
            entries: &[],
        },
    ];
    let groups = [TagGroupInput {
        registry: "r",
        tags: &tags,
    }];
    let output = encode_tags(TagsInput { groups: &groups }, limits()).map_err(show)?;
    assert_eq!(
        output,
        [
            1, 1, b'r', 2, 1, b't', 4, 0, 0x80, 1, 0xff, 0xff, 0xff, 0xff, 7, 0, 1, b'e', 0
        ]
    );
    let decoded = decode_clientbound(0x0e, &output, limits()).map_err(show)?;
    assert_eq!(
        encode_clientbound(&decoded, limits()).map_err(show)?,
        output
    );
    assert_eq!(
        encode_tags(TagsInput { groups: &[] }, limits()).map_err(show)?,
        [0]
    );
    let empty = encode_registry_data(
        RegistryInput {
            registry: "r",
            entries: &[],
        },
        limits(),
    )
    .map_err(show)?;
    assert_eq!(empty, [1, b'r', 0]);
    let mut trailing = output;
    trailing.push(0);
    assert!(matches!(
        decode_clientbound(0x0e, &trailing, limits()),
        Err(NestedError::TrailingPayload)
    ));
    Ok(())
}

#[test]
fn original_duplicate_and_negative_policy_is_explicit() -> Result<(), String> {
    let value = NbtValue::from_encoded(&EMPTY_COMPOUND, limits()).map_err(show)?;
    let entries = [RegistryEntryInput { name: "a", value }; 2];
    assert_eq!(
        encode_registry_data(
            RegistryInput {
                registry: "r",
                entries: &entries
            },
            limits()
        ),
        Err(BuilderError::DuplicateRegistryEntry)
    );
    let tags = [TagInput {
        name: "t",
        entries: &[],
    }; 2];
    let groups = [TagGroupInput {
        registry: "r",
        tags: &tags,
    }];
    assert_eq!(
        encode_tags(TagsInput { groups: &groups }, limits()),
        Err(BuilderError::DuplicateTag)
    );
    let groups = [TagGroupInput {
        registry: "r",
        tags: &[],
    }; 2];
    assert_eq!(
        encode_tags(TagsInput { groups: &groups }, limits()),
        Err(BuilderError::DuplicateRegistryGroup)
    );
    for negative in [-1, i32::MIN] {
        let ids = [negative];
        let tags = [TagInput {
            name: "t",
            entries: &ids,
        }];
        let groups = [TagGroupInput {
            registry: "r",
            tags: &tags,
        }];
        assert_eq!(
            encode_tags(TagsInput { groups: &groups }, limits()),
            Err(BuilderError::NegativeEntryId(negative))
        );
    }
    Ok(())
}

#[test]
fn exact_registry_byte_text_entry_nbt_and_two_pass_work_limits() -> Result<(), String> {
    let value = NbtValue::from_encoded(&EMPTY_COMPOUND, limits()).map_err(show)?;
    let entries = [RegistryEntryInput { name: "a", value }];
    let input = RegistryInput {
        registry: "r",
        entries: &entries,
    };
    let mut exact = limits();
    exact.maximum_payload_bytes = 8;
    exact.maximum_entries = 1;
    exact.maximum_text_bytes = 2;
    exact.maximum_nbt_bytes = 2;
    exact.maximum_nbt_nodes = 1;
    exact.maximum_work_units = 50; // Each pass: 2 text + 1 entry + 2*(depth 8 + 3) NBT.
    exact.nbt.maximum_bytes = 2;
    assert_eq!(
        encode_registry_data(input, exact).map_err(show)?,
        [1, b'r', 1, 1, b'a', 1, 10, 0]
    );
    let mut short = exact;
    short.maximum_payload_bytes = 7;
    assert_eq!(
        encode_registry_data(input, short),
        Err(BuilderError::Nested(NestedError::PayloadLimit))
    );
    short = exact;
    short.maximum_entries = 0;
    assert_eq!(
        encode_registry_data(input, short),
        Err(BuilderError::Nested(NestedError::EntryLimit))
    );
    short = exact;
    short.maximum_text_bytes = 1;
    assert_eq!(
        encode_registry_data(input, short),
        Err(BuilderError::Nested(NestedError::TextLimit))
    );
    short = exact;
    short.maximum_nbt_nodes = 0;
    assert_eq!(
        encode_registry_data(input, short),
        Err(BuilderError::Nested(NestedError::NbtNodeLimit))
    );
    short = exact;
    short.maximum_nbt_bytes = 0;
    assert_eq!(
        encode_registry_data(input, short),
        Err(BuilderError::Nested(NestedError::NbtByteLimit))
    );
    short = exact;
    short.maximum_work_units = 49;
    assert_eq!(
        encode_registry_data(input, short),
        Err(BuilderError::Nested(NestedError::WorkLimit))
    );
    // NbtValue validated with generous limits is revalidated under the builder's limits.
    short = exact;
    short.nbt.maximum_bytes = 1;
    assert!(matches!(
        encode_registry_data(input, short),
        Err(BuilderError::Nested(NestedError::Nbt(_)))
    ));
    Ok(())
}

#[test]
fn every_individual_count_has_a_hard_256_ceiling() -> Result<(), String> {
    let ids = [0; 257];
    let tags = [TagInput {
        name: "t",
        entries: &ids[..256],
    }];
    let groups = [TagGroupInput {
        registry: "r",
        tags: &tags,
    }];
    let mut exact = limits();
    exact.maximum_entries = 258; // group + tag + IDs share one aggregate account.
    let output = encode_tags(TagsInput { groups: &groups }, exact).map_err(show)?;
    assert_eq!(&output[6..8], &[0x80, 2]);
    exact.maximum_entries = 257;
    assert_eq!(
        encode_tags(TagsInput { groups: &groups }, exact),
        Err(BuilderError::Nested(NestedError::EntryLimit))
    );
    let tags = [TagInput {
        name: "t",
        entries: &ids,
    }];
    let groups = [TagGroupInput {
        registry: "r",
        tags: &tags,
    }];
    assert_eq!(
        encode_tags(TagsInput { groups: &groups }, limits()),
        Err(BuilderError::Nested(NestedError::EntryLimit))
    );
    let tags = [TagInput {
        name: "t",
        entries: &[],
    }; 257];
    let groups = [TagGroupInput {
        registry: "r",
        tags: &tags,
    }];
    assert_eq!(
        encode_tags(TagsInput { groups: &groups }, limits()),
        Err(BuilderError::Nested(NestedError::EntryLimit))
    );
    let groups = [TagGroupInput {
        registry: "r",
        tags: &[],
    }; 257];
    assert_eq!(
        encode_tags(TagsInput { groups: &groups }, limits()),
        Err(BuilderError::Nested(NestedError::EntryLimit))
    );
    let value = NbtValue::from_encoded(&EMPTY_COMPOUND, limits()).map_err(show)?;
    let entries = [RegistryEntryInput { name: "a", value }; 257];
    assert_eq!(
        encode_registry_data(
            RegistryInput {
                registry: "r",
                entries: &entries
            },
            limits()
        ),
        Err(BuilderError::Nested(NestedError::EntryLimit))
    );
    Ok(())
}

#[test]
fn duplicate_scan_work_and_invalid_limits_fail_without_output() -> Result<(), String> {
    let tags = [
        TagInput {
            name: "a",
            entries: &[],
        },
        TagInput {
            name: "b",
            entries: &[],
        },
    ];
    let groups = [TagGroupInput {
        registry: "r",
        tags: &tags,
    }];
    let input = TagsInput { groups: &groups };
    let mut exact = limits();
    // Each pass: 3 entries + 3 text bytes + 2 comparison units.
    exact.maximum_work_units = 16;
    assert_eq!(
        encode_tags(input, exact).map_err(show)?,
        [1, 1, b'r', 2, 1, b'a', 0, 1, b'b', 0]
    );
    exact.maximum_work_units = 15;
    assert_eq!(
        encode_tags(input, exact),
        Err(BuilderError::Nested(NestedError::WorkLimit))
    );
    exact = limits();
    exact.maximum_payload_bytes = 0;
    assert_eq!(
        encode_tags(input, exact),
        Err(BuilderError::Nested(NestedError::InvalidLimits))
    );
    Ok(())
}
