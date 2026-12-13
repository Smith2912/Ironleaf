//! Independent prospective nested payload fixtures; source only, never execute here.
use ironleaf_java::configuration_nested::*;
use ironleaf_nbt::{NbtError, NbtLimits, text::Mutf8Error};
use ironleaf_wire::{WireError, primitive::encode_varint};
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn limits() -> NestedLimits {
    NestedLimits {
        maximum_payload_bytes: 65536,
        maximum_entries: 64,
        maximum_text_bytes: 8192,
        maximum_nbt_bytes: 8192,
        maximum_nbt_nodes: 128,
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
fn length(output: &mut Vec<u8>, n: usize) {
    let (bytes, width) = encode_varint(n as i32);
    output.extend_from_slice(&bytes[..width]);
}
fn text(output: &mut Vec<u8>, value: &str) {
    length(output, value.len());
    output.extend_from_slice(value.as_bytes());
}
const REGISTRY: [u8; 11] = [1, b'r', 2, 1, b'a', 0, 1, b'a', 0xff, 10, 0];
const TAGS: [u8; 17] = [
    1, 1, b'r', 2, 1, b't', 2, 1, 1, 1, b't', 1, 0xff, 0xff, 0xff, 0xff, 0x0f,
];

#[test]
fn registry_boolean_presence_borrowing_order_and_duplicates_are_explicit() -> Result<(), String> {
    let packet = decode_clientbound(7, &REGISTRY, limits()).map_err(show)?;
    match packet {
        ClientboundNested::RegistryData { registry, entries } => {
            assert_eq!(registry, "r");
            assert_eq!(entries.len(), 2);
            let values = entries
                .iter()
                .collect::<Result<Vec<_>, _>>()
                .map_err(show)?;
            assert_eq!((values[0].name, values[1].name), ("a", "a"));
            assert_eq!(values[0].value, None);
            let root = values[1].value.ok_or("missing NBT")?;
            assert_eq!(root.root_tag(), 10);
            assert_eq!(root.bytes(), &REGISTRY[9..]);
            assert_eq!(root.bytes().as_ptr(), REGISTRY[9..].as_ptr());
        }
        other => return Err(show(other)),
    }
    let mut canonical = REGISTRY;
    canonical[8] = 1;
    assert_eq!(
        encode_clientbound(&packet, limits()).map_err(show)?,
        canonical
    );
    let tag_end = [1, b'r', 1, 1, b'a', 1, 0];
    assert_eq!(
        decode_clientbound(7, &tag_end, limits()),
        Err(NestedError::Nbt(NbtError::InvalidRoot))
    );
    let absent_with_sentinel = [1, b'r', 1, 1, b'a', 0, 0];
    assert_eq!(
        decode_clientbound(7, &absent_with_sentinel, limits()),
        Err(NestedError::TrailingPayload)
    );
    Ok(())
}

#[test]
fn registry_nodes_bytes_and_text_caps_span_all_roots() -> Result<(), String> {
    let input = [1, b'r', 2, 1, b'a', 1, 10, 0, 1, b'b', 1, 10, 0];
    assert!(decode_clientbound(7, &input, limits()).is_ok());
    assert_eq!(
        decode_clientbound(
            7,
            &input,
            NestedLimits {
                maximum_nbt_nodes: 1,
                ..limits()
            }
        ),
        Err(NestedError::NbtNodeLimit)
    );
    assert_eq!(
        decode_clientbound(
            7,
            &input,
            NestedLimits {
                maximum_nbt_bytes: 2,
                ..limits()
            }
        ),
        Err(NestedError::NbtByteLimit)
    );
    assert_eq!(
        decode_clientbound(
            7,
            &input,
            NestedLimits {
                maximum_text_bytes: 2,
                ..limits()
            }
        ),
        Err(NestedError::TextLimit)
    );
    let packet = decode_clientbound(7, &input, limits()).map_err(show)?;
    assert_eq!(
        encode_clientbound(
            &packet,
            NestedLimits {
                maximum_nbt_nodes: 1,
                ..limits()
            }
        ),
        Err(NestedError::NbtNodeLimit)
    );
    assert_eq!(
        encode_clientbound(
            &packet,
            NestedLimits {
                maximum_entries: 1,
                ..limits()
            }
        ),
        Err(NestedError::EntryLimit)
    );
    // First root's capped prefix can be shorter than the remaining packet suffix.
    let tiny_root = NestedLimits {
        nbt: NbtLimits {
            maximum_bytes: 2,
            ..limits().nbt
        },
        ..limits()
    };
    assert!(decode_clientbound(7, &input, tiny_root).is_ok());
    Ok(())
}

#[test]
fn tags_nested_aggregate_counts_preserve_duplicate_names_and_signed_id_bits() -> Result<(), String>
{
    let packet = decode_clientbound(0x0e, &TAGS, limits()).map_err(show)?;
    match packet {
        ClientboundNested::Tags(groups) => {
            assert_eq!(groups.len(), 1);
            let group = groups.iter().next().ok_or("group")?.map_err(show)?;
            assert_eq!(group.registry, "r");
            let tags = group
                .tags
                .iter()
                .collect::<Result<Vec<_>, _>>()
                .map_err(show)?;
            assert_eq!(tags.len(), 2);
            assert_eq!((tags[0].name, tags[1].name), ("t", "t"));
            assert_eq!(
                tags[0]
                    .entries
                    .iter()
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(show)?,
                [1, 1]
            );
            assert_eq!(
                tags[1]
                    .entries
                    .iter()
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(show)?,
                [-1]
            );
        }
        other => return Err(show(other)),
    }
    assert_eq!(encode_clientbound(&packet, limits()).map_err(show)?, TAGS);
    // One group + two tags + three IDs = six schema entries, not three separate caps.
    assert_eq!(
        decode_clientbound(
            0x0e,
            &TAGS,
            NestedLimits {
                maximum_entries: 5,
                ..limits()
            }
        ),
        Err(NestedError::EntryLimit)
    );
    assert!(
        decode_clientbound(
            0x0e,
            &TAGS,
            NestedLimits {
                maximum_entries: 6,
                ..limits()
            }
        )
        .is_ok()
    );
    assert_eq!(
        encode_clientbound(
            &packet,
            NestedLimits {
                maximum_entries: 5,
                ..limits()
            }
        ),
        Err(NestedError::EntryLimit)
    );
    assert_eq!(
        decode_clientbound(0x0e, &[0xff, 0xff, 0xff, 0xff, 0x0f], limits()),
        Err(NestedError::Wire(WireError::NegativeLength))
    );
    Ok(())
}

#[test]
fn removal_uuid_presence_is_independent_of_zero_uuid_and_scope_semantics() -> Result<(), String> {
    let none = decode_clientbound(8, &[0], limits()).map_err(show)?;
    assert_eq!(none, ClientboundNested::ResourcePackRemoval { id: None });
    let mut input = vec![0xfe];
    input.extend_from_slice(&[0; 16]);
    let some = decode_clientbound(8, &input, limits()).map_err(show)?;
    assert_eq!(
        some,
        ClientboundNested::ResourcePackRemoval { id: Some([0; 16]) }
    );
    let mut expected = input.clone();
    expected[0] = 1;
    assert_eq!(encode_clientbound(&some, limits()).map_err(show)?, expected);
    assert_eq!(
        decode_clientbound(8, &input[..16], limits()),
        Err(NestedError::Wire(WireError::Incomplete))
    );
    assert_eq!(
        decode_clientbound(8, &[0, 0], limits()),
        Err(NestedError::TrailingPayload)
    );
    Ok(())
}

#[test]
fn addition_prompt_is_structural_unnamed_nbt_with_canonical_outer_booleans() -> Result<(), String> {
    let mut input = (0_u8..16).collect::<Vec<_>>();
    input.extend_from_slice(&[1, b'u', 1, b'h', 2, 0xff, 8, 0, 1, b'p']);
    let packet = decode_clientbound(9, &input, limits()).map_err(show)?;
    match packet {
        ClientboundNested::ResourcePackAddition {
            id,
            url,
            hash,
            required,
            prompt,
        } => {
            assert_eq!(id, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
            assert_eq!((url, hash, required), ("u", "h", true));
            let prompt = prompt.ok_or("prompt")?;
            assert_eq!(prompt.root_tag(), 8);
            assert_eq!(prompt.bytes(), &[8, 0, 1, b'p']);
            assert_eq!(prompt.bytes().as_ptr(), input[22..].as_ptr());
        }
        other => return Err(show(other)),
    }
    let mut canonical = input.clone();
    canonical[20] = 1;
    canonical[21] = 1;
    assert_eq!(
        encode_clientbound(&packet, limits()).map_err(show)?,
        canonical
    );
    let prompt = NbtValue::from_encoded(&[10, 0], limits()).map_err(show)?;
    let packet = ClientboundNested::ResourcePackAddition {
        id: [0; 16],
        url: "u",
        hash: "x",
        required: false,
        prompt: Some(prompt),
    };
    assert!(encode_clientbound(&packet, limits()).is_ok()); // Compound structure alone is not component schema proof.
    assert_eq!(
        decode_clientbound(9, &input[..input.len() - 1], limits()),
        Err(NestedError::Nbt(NbtError::Wire(WireError::Incomplete)))
    );
    Ok(())
}

#[test]
fn modified_utf8_names_strings_and_unpaired_units_are_validated_without_normalization()
-> Result<(), String> {
    let compound = [10, 8, 0, 1, b'x', 0, 2, 0xc0, 0x80, 0];
    let value = NbtValue::from_encoded(&compound, limits()).map_err(show)?;
    assert_eq!(value.bytes(), compound);
    let compatible = [8, 0, 1, 0];
    assert_eq!(
        NbtValue::from_encoded(&compatible, limits())
            .map_err(show)?
            .bytes(),
        compatible
    );
    let surrogate = [8, 0, 3, 0xed, 0xa0, 0x80];
    assert!(NbtValue::from_encoded(&surrogate, limits()).is_ok());
    let invalid = [8, 0, 4, 0xf0, 0x9f, 0x98, 0x80];
    assert!(matches!(
        NbtValue::from_encoded(&invalid, limits()),
        Err(NestedError::Mutf8(Mutf8Error::InvalidLead {
            offset: 0,
            byte: 0xf0
        }))
    ));
    let bad_name = [10, 1, 0, 1, 0xff, 0, 0];
    assert!(matches!(
        NbtValue::from_encoded(&bad_name, limits()),
        Err(NestedError::Mutf8(Mutf8Error::InvalidLead {
            offset: 0,
            byte: 0xff
        }))
    ));
    assert_eq!(
        NbtValue::from_encoded(
            &compound,
            NestedLimits {
                maximum_text_bytes: 2,
                ..limits()
            }
        ),
        Err(NestedError::TextLimit)
    );
    assert_eq!(
        NbtValue::from_encoded(
            &compound,
            NestedLimits {
                maximum_nbt_nodes: 1,
                ..limits()
            }
        ),
        Err(NestedError::Nbt(NbtError::TagLimit))
    );
    assert_eq!(
        NbtValue::from_encoded(&[10, 0, 0, 0], limits()),
        Err(NestedError::TrailingPayload)
    );
    Ok(())
}

#[test]
fn report_details_count_field_caps_duplicate_order_and_supplementary_units() -> Result<(), String> {
    let input = [2, 1, b'k', 1, b'v', 1, b'k', 1, b'w'];
    let packet = decode_clientbound(0x10, &input, limits()).map_err(show)?;
    match packet {
        ClientboundNested::ReportDetails(details) => {
            let rows = details
                .iter()
                .collect::<Result<Vec<_>, _>>()
                .map_err(show)?;
            assert_eq!(
                (rows[0].key, rows[1].key, rows[0].value, rows[1].value),
                ("k", "k", "v", "w")
            );
        }
        other => return Err(show(other)),
    }
    assert_eq!(encode_clientbound(&packet, limits()).map_err(show)?, input);
    let mut full = vec![32];
    full.extend_from_slice(&[0; 64]);
    assert!(decode_clientbound(0x10, &full, limits()).is_ok());
    assert_eq!(
        decode_clientbound(0x10, &[33], limits()),
        Err(NestedError::EntryLimit)
    );
    let mut wide = vec![1];
    text(&mut wide, &"\u{1f600}".repeat(64));
    text(&mut wide, &"x".repeat(4096));
    assert!(decode_clientbound(0x10, &wide, limits()).is_ok());
    for (key, value) in [
        ("x".repeat(129), String::new()),
        (String::new(), "x".repeat(4097)),
    ] {
        let mut bytes = vec![1];
        text(&mut bytes, &key);
        text(&mut bytes, &value);
        assert_eq!(
            decode_clientbound(0x10, &bytes, limits()),
            Err(NestedError::Wire(WireError::LimitExceeded))
        );
    }
    Ok(())
}

#[test]
fn work_precedes_nbt_traversal_and_writer_shares_one_account_across_two_passes()
-> Result<(), String> {
    let packet = decode_clientbound(7, &REGISTRY, limits()).map_err(show)?;
    // Five schema/text units + root window2*(depth8+3)=22 =>27 per rendering pass.
    assert!(
        decode_clientbound(
            7,
            &REGISTRY,
            NestedLimits {
                maximum_work_units: 27,
                ..limits()
            }
        )
        .is_ok()
    );
    assert_eq!(
        decode_clientbound(
            7,
            &REGISTRY,
            NestedLimits {
                maximum_work_units: 26,
                ..limits()
            }
        ),
        Err(NestedError::WorkLimit)
    );
    assert!(
        encode_clientbound(
            &packet,
            NestedLimits {
                maximum_work_units: 54,
                ..limits()
            }
        )
        .is_ok()
    );
    assert_eq!(
        encode_clientbound(
            &packet,
            NestedLimits {
                maximum_work_units: 53,
                ..limits()
            }
        ),
        Err(NestedError::WorkLimit)
    );
    assert_eq!(
        encode_clientbound(
            &packet,
            NestedLimits {
                maximum_work_units: 1,
                ..limits()
            }
        ),
        Err(NestedError::WorkLimit)
    );
    let malformed = [0xff];
    assert_eq!(
        NbtValue::from_encoded(
            &malformed,
            NestedLimits {
                maximum_work_units: 0,
                ..limits()
            }
        ),
        Err(NestedError::WorkLimit)
    );
    let tags = decode_clientbound(0x0e, &TAGS, limits()).map_err(show)?;
    assert!(
        encode_clientbound(
            &tags,
            NestedLimits {
                maximum_work_units: 18,
                ..limits()
            }
        )
        .is_ok()
    );
    assert_eq!(
        encode_clientbound(
            &tags,
            NestedLimits {
                maximum_work_units: 17,
                ..limits()
            }
        ),
        Err(NestedError::WorkLimit)
    );
    Ok(())
}

#[test]
fn truncated_prefixes_invalid_caps_and_unknown_families_leave_borrowed_input_untouched()
-> Result<(), String> {
    for (id, input) in [(7, REGISTRY.as_slice()), (0x0e, TAGS.as_slice())] {
        let original = input.to_vec();
        for end in 0..input.len() {
            assert!(decode_clientbound(id, &input[..end], limits()).is_err());
        }
        assert_eq!(input, original);
        let mut trailing = input.to_vec();
        trailing.push(0);
        assert_eq!(
            decode_clientbound(id, &trailing, limits()),
            Err(NestedError::TrailingPayload)
        );
    }
    for id in [-1, 0, 2, 3, 0x11, 0x13] {
        assert_eq!(
            decode_clientbound(id, &[], limits()),
            Err(NestedError::UnknownPacketId(id))
        );
    }
    for invalid in [
        NestedLimits {
            maximum_payload_bytes: 0,
            ..limits()
        },
        NestedLimits {
            maximum_entries: ironleaf_java::configuration_nested::MAXIMUM_TOTAL_ENTRIES + 1,
            ..limits()
        },
        NestedLimits {
            maximum_text_bytes: 65537,
            ..limits()
        },
        NestedLimits {
            maximum_nbt_nodes: 65537,
            ..limits()
        },
        NestedLimits {
            maximum_work_units: MAXIMUM_WORK_UNITS + 1,
            ..limits()
        },
    ] {
        assert_eq!(
            decode_clientbound(8, &[0], invalid),
            Err(NestedError::InvalidLimits)
        );
    }
    assert_eq!(
        decode_clientbound(
            7,
            &REGISTRY,
            NestedLimits {
                maximum_payload_bytes: 10,
                maximum_text_bytes: 10,
                maximum_nbt_bytes: 10,
                nbt: NbtLimits {
                    maximum_bytes: 10,
                    ..limits().nbt
                },
                ..limits()
            }
        ),
        Err(NestedError::PayloadLimit)
    );
    Ok(())
}

#[test]
fn original_root_depth_and_string_caps_and_resource_hash_limits_remain_independent()
-> Result<(), String> {
    let nested = [10, 10, 0, 0, 0, 0]; // Empty named child compound within unnamed root.
    let shallow = NestedLimits {
        nbt: NbtLimits {
            maximum_depth: 1,
            ..limits().nbt
        },
        ..limits()
    };
    assert_eq!(
        NbtValue::from_encoded(&nested, shallow),
        Err(NestedError::Nbt(NbtError::DepthLimit))
    );
    let string = [8, 0, 1, b'x'];
    let no_text = NestedLimits {
        nbt: NbtLimits {
            maximum_string_bytes: 0,
            ..limits().nbt
        },
        ..limits()
    };
    assert_eq!(
        NbtValue::from_encoded(&string, no_text),
        Err(NestedError::Nbt(NbtError::StringLimit))
    );
    let mut input = vec![0; 16];
    text(&mut input, "u");
    text(&mut input, &"h".repeat(40));
    input.extend_from_slice(&[0, 0]);
    assert!(decode_clientbound(9, &input, limits()).is_ok());
    let mut over = vec![0; 16];
    text(&mut over, "u");
    text(&mut over, &"h".repeat(41));
    over.extend_from_slice(&[0, 0]);
    assert_eq!(
        decode_clientbound(9, &over, limits()),
        Err(NestedError::Wire(WireError::LimitExceeded))
    );
    let packet = ClientboundNested::ResourcePackAddition {
        id: [0; 16],
        url: "u",
        hash: &"h".repeat(41),
        required: false,
        prompt: None,
    };
    assert_eq!(
        encode_clientbound(&packet, limits()),
        Err(NestedError::Wire(WireError::LimitExceeded))
    );
    Ok(())
}
