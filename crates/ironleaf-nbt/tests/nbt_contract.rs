//! Independently authored synthetic fixtures; compile only, never execute here.
use ironleaf_nbt::{NbtError, NbtLimits, RootMode, parse_exact, parse_prefix, parse_reader};
use ironleaf_wire::primitive::Reader;

fn limits() -> NbtLimits {
    NbtLimits {
        maximum_bytes: 4096,
        maximum_depth: 64,
        maximum_tags: 1024,
        maximum_collection_length: 128,
        maximum_string_bytes: 128,
    }
}

fn unnamed(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![tag];
    bytes.extend_from_slice(payload);
    bytes
}

fn compounds(depth: usize) -> Vec<u8> {
    let mut bytes = vec![10, 0, 0];
    for _ in 1..depth {
        bytes.extend_from_slice(&[10, 0, 0]);
    }
    bytes.resize(bytes.len() + depth, 0);
    bytes
}

#[test]
fn every_known_payload_type_has_independent_width_fixture() {
    let fixtures: [(u8, Vec<u8>, usize); 12] = [
        (1, vec![0xff], 1),
        (2, vec![0x80, 0], 1),
        (3, vec![0x80, 0, 0, 0], 1),
        (4, vec![0x80, 0, 0, 0, 0, 0, 0, 0], 1),
        (5, vec![0x7f, 0x80, 0, 0], 1),
        (6, vec![0x7f, 0xf0, 0, 0, 0, 0, 0, 0], 1),
        (7, vec![0, 0, 0, 2, 0xff, 0x80], 1),
        (8, vec![0, 2, 0xff, 0x80], 1),
        (9, vec![3, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2], 3),
        (10, vec![0], 1),
        (
            11,
            vec![0, 0, 0, 2, 0x80, 0, 0, 0, 0x7f, 0xff, 0xff, 0xff],
            1,
        ),
        (
            12,
            vec![
                0, 0, 0, 2, 0x80, 0, 0, 0, 0, 0, 0, 0, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
                0xff,
            ],
            1,
        ),
    ];
    for (tag, payload, tags) in fixtures {
        let bytes = unnamed(tag, &payload);
        let result = parse_exact(&bytes, RootMode::UnnamedNetwork, limits());
        assert!(result.is_ok(), "known tag {tag}: {result:?}");
        if let Ok(root) = result {
            assert_eq!(root.tag_id, tag);
            assert_eq!(root.name, None);
            assert_eq!(root.payload, &payload);
            assert_eq!(root.consumed, bytes.len());
            assert_eq!(root.tag_count, tags);
        }
        for end in 0..bytes.len() {
            assert!(
                parse_exact(&bytes[..end], RootMode::UnnamedNetwork, limits()).is_err(),
                "tag {tag} truncated at {end}"
            );
        }
    }
}

#[test]
fn root_modes_preserve_raw_names_and_enforce_their_envelopes() {
    let named = [10, 0, 2, 0xff, 0x80, 0];
    let result = parse_exact(&named, RootMode::NamedFile, limits());
    assert!(result.is_ok());
    if let Ok(root) = result {
        assert_eq!(root.tag_id, 10);
        assert_eq!(root.name, Some(&named[3..5]));
        assert_eq!(root.payload, &[0]);
        assert_eq!(root.tag_count, 1);
    }
    for end in 0..named.len() {
        assert!(parse_exact(&named[..end], RootMode::NamedFile, limits()).is_err());
    }
    assert!(parse_exact(&[10, 0], RootMode::UnnamedNetwork, limits()).is_ok());
    assert!(parse_exact(&[10, 0], RootMode::NamedFile, limits()).is_err());
    for tag in 1..=12 {
        if tag != 10 {
            assert!(matches!(
                parse_exact(&[tag, 0, 0, 0], RootMode::NamedFile, limits()),
                Err(NbtError::InvalidRoot)
            ));
        }
    }
    for tag in [0, 13, 255] {
        assert!(parse_exact(&[tag], RootMode::UnnamedNetwork, limits()).is_err());
    }
    assert!(matches!(
        parse_exact(&[0], RootMode::UnnamedNetwork, limits()),
        Err(NbtError::InvalidRoot)
    ));
    assert!(matches!(
        parse_exact(&[13], RootMode::UnnamedNetwork, limits()),
        Err(NbtError::UnknownTag(13))
    ));
}

#[test]
fn prefixes_exact_input_byte_caps_and_reader_commit_are_distinct() {
    let bytes = [3, 0, 0, 0, 7, 0xaa, 0xbb];
    let result = parse_prefix(&bytes, RootMode::UnnamedNetwork, limits());
    assert!(result.is_ok());
    if let Ok(root) = result {
        assert_eq!(root.consumed, 5);
        assert_eq!(root.payload, &bytes[1..5]);
    }
    assert!(matches!(
        parse_exact(&bytes, RootMode::UnnamedNetwork, limits()),
        Err(NbtError::TrailingData)
    ));
    let mut reader = Reader::new(&bytes);
    assert!(parse_reader(&mut reader, RootMode::UnnamedNetwork, limits()).is_ok());
    assert_eq!(reader.remaining(), &bytes[5..]);
    let mut capped = limits();
    capped.maximum_bytes = 5;
    assert!(matches!(
        parse_prefix(&bytes, RootMode::UnnamedNetwork, capped),
        Err(NbtError::InputLimit)
    ));
    assert!(parse_exact(&bytes[..5], RootMode::UnnamedNetwork, capped).is_ok());
    let malformed = [7, 0xff, 0xff, 0xff, 0xff];
    let mut reader = Reader::new(&malformed);
    assert!(parse_reader(&mut reader, RootMode::UnnamedNetwork, limits()).is_err());
    assert_eq!(reader.remaining(), &malformed);
    let mut reader = Reader::new(&bytes);
    assert!(parse_reader(&mut reader, RootMode::UnnamedNetwork, capped).is_err());
    assert_eq!(reader.remaining(), &bytes);
    for end in 0..5 {
        let mut reader = Reader::new(&bytes[..end]);
        assert!(parse_reader(&mut reader, RootMode::UnnamedNetwork, limits()).is_err());
        assert_eq!(reader.remaining(), &bytes[..end]);
    }
}

#[test]
fn collections_reject_negative_lengths_and_unknown_empty_list_types() {
    for tag in [7, 11, 12] {
        assert!(matches!(
            parse_exact(
                &[tag, 0xff, 0xff, 0xff, 0xff],
                RootMode::UnnamedNetwork,
                limits()
            ),
            Err(NbtError::NegativeLength)
        ));
        assert!(matches!(
            parse_exact(&[tag, 0x80, 0, 0, 0], RootMode::UnnamedNetwork, limits()),
            Err(NbtError::NegativeLength)
        ));
        assert!(parse_exact(&[tag, 0, 0, 0, 0], RootMode::UnnamedNetwork, limits()).is_ok());
        assert!(
            parse_exact(
                &[tag, 0x7f, 0xff, 0xff, 0xff],
                RootMode::UnnamedNetwork,
                limits()
            )
            .is_err()
        );
    }
    assert!(
        parse_exact(
            &[9, 1, 0xff, 0xff, 0xff, 0xff],
            RootMode::UnnamedNetwork,
            limits()
        )
        .is_err()
    );
    assert!(matches!(
        parse_exact(&[9, 1, 0x80, 0, 0, 0], RootMode::UnnamedNetwork, limits()),
        Err(NbtError::NegativeLength)
    ));
    assert!(parse_exact(&[9, 0, 0, 0, 0, 1], RootMode::UnnamedNetwork, limits()).is_err());
    for element_tag in 0..=12 {
        assert!(
            parse_exact(
                &[9, element_tag, 0, 0, 0, 0],
                RootMode::UnnamedNetwork,
                limits()
            )
            .is_ok()
        );
    }
    for element_tag in [13, 255] {
        assert!(matches!(
            parse_exact(
                &[9, element_tag, 0, 0, 0, 0],
                RootMode::UnnamedNetwork,
                limits()
            ),
            Err(NbtError::InvalidListType)
        ));
    }
    assert!(
        parse_exact(
            &[9, 1, 0x7f, 0xff, 0xff, 0xff],
            RootMode::UnnamedNetwork,
            limits()
        )
        .is_err()
    );
}

#[test]
fn huge_array_extents_and_list_work_are_rejected_without_supplied_payload() {
    let mut permissive = limits();
    permissive.maximum_collection_length = usize::MAX;
    for tag in [7, 11, 12] {
        // No actual huge storage is constructed. On wide usize the absent
        // payload is incomplete; narrow usize can reject checked width overflow.
        let bytes = [tag, 0x7f, 0xff, 0xff, 0xff];
        let mut reader = Reader::new(&bytes);
        assert!(matches!(
            parse_reader(&mut reader, RootMode::UnnamedNetwork, permissive),
            Err(NbtError::Wire(ironleaf_wire::WireError::Incomplete)) | Err(NbtError::SizeOverflow)
        ));
        assert_eq!(reader.remaining(), &bytes);
    }
    let bytes = [9, 1, 0x7f, 0xff, 0xff, 0xff];
    assert!(matches!(
        parse_exact(&bytes, RootMode::UnnamedNetwork, permissive),
        Err(NbtError::TagLimit)
    ));
}

#[test]
fn independent_collection_string_and_tag_budgets_have_exact_boundaries() {
    let array = [7, 0, 0, 0, 2, 1, 2];
    let mut policy = limits();
    policy.maximum_collection_length = 2;
    policy.maximum_tags = 1;
    assert!(parse_exact(&array, RootMode::UnnamedNetwork, policy).is_ok());
    policy.maximum_collection_length = 1;
    assert!(matches!(
        parse_exact(&array, RootMode::UnnamedNetwork, policy),
        Err(NbtError::CollectionLimit)
    ));
    let string = [8, 0, 2, 0xff, 0x80];
    policy = limits();
    policy.maximum_string_bytes = 2;
    assert!(parse_exact(&string, RootMode::UnnamedNetwork, policy).is_ok());
    policy.maximum_string_bytes = 1;
    assert!(matches!(
        parse_exact(&string, RootMode::UnnamedNetwork, policy),
        Err(NbtError::StringLimit)
    ));
    let name = [10, 0, 2, 0xff, 0x80, 0];
    assert!(parse_exact(&name, RootMode::NamedFile, policy).is_err());
    let list = [9, 1, 0, 0, 0, 2, 1, 2];
    policy = limits();
    policy.maximum_tags = 3;
    assert!(parse_exact(&list, RootMode::UnnamedNetwork, policy).is_ok());
    policy.maximum_tags = 2;
    assert!(matches!(
        parse_exact(&list, RootMode::UnnamedNetwork, policy),
        Err(NbtError::TagLimit)
    ));
    policy.maximum_tags = 0;
    assert!(parse_exact(&[1, 0], RootMode::UnnamedNetwork, policy).is_err());
}

#[test]
fn depth_is_root_inclusive_with_small_and_hard_boundaries() {
    let mut policy = limits();
    policy.maximum_depth = 1;
    assert!(parse_exact(&compounds(1), RootMode::NamedFile, policy).is_ok());
    assert!(parse_exact(&compounds(2), RootMode::NamedFile, policy).is_err());
    policy.maximum_depth = 2;
    assert!(parse_exact(&compounds(2), RootMode::NamedFile, policy).is_ok());
    assert!(parse_exact(&compounds(3), RootMode::NamedFile, policy).is_err());
    assert!(parse_exact(&compounds(64), RootMode::NamedFile, limits()).is_ok());
    assert!(parse_exact(&compounds(65), RootMode::NamedFile, limits()).is_err());
    for invalid in [0, 65, usize::MAX] {
        policy.maximum_depth = invalid;
        assert!(matches!(
            parse_exact(&[1, 0], RootMode::UnnamedNetwork, policy),
            Err(NbtError::InvalidLimits)
        ));
        assert!(matches!(
            parse_exact(&[], RootMode::UnnamedNetwork, policy),
            Err(NbtError::InvalidLimits)
        ));
    }
}

#[test]
fn nested_lists_count_elements_as_tags_and_enforce_depth() {
    // Root list -> one list -> two byte values: four tags, leaf depth three.
    let bytes = [9, 9, 0, 0, 0, 1, 1, 0, 0, 0, 2, 0xff, 0x80];
    let mut policy = limits();
    policy.maximum_depth = 3;
    policy.maximum_tags = 4;
    let result = parse_exact(&bytes, RootMode::UnnamedNetwork, policy);
    assert!(result.is_ok());
    if let Ok(root) = result {
        assert_eq!(root.tag_count, 4);
    }
    policy.maximum_tags = 3;
    assert!(parse_exact(&bytes, RootMode::UnnamedNetwork, policy).is_err());
    policy.maximum_tags = 4;
    policy.maximum_depth = 2;
    assert!(parse_exact(&bytes, RootMode::UnnamedNetwork, policy).is_err());
}

#[test]
fn compounds_accept_duplicate_raw_names_without_interpretation() {
    // Two byte children with identical non-UTF-8 one-byte names.
    let bytes = [10, 0, 0, 1, 0, 1, 0xff, 7, 1, 0, 1, 0xff, 8, 0];
    let result = parse_exact(&bytes, RootMode::NamedFile, limits());
    assert!(result.is_ok());
    if let Ok(root) = result {
        assert_eq!(root.tag_count, 3);
        assert_eq!(root.payload, &bytes[3..]);
    }
    for end in 0..bytes.len() {
        assert!(parse_exact(&bytes[..end], RootMode::NamedFile, limits()).is_err());
    }
    let unknown_child = [10, 0, 0, 13, 0, 0, 0];
    assert!(matches!(
        parse_exact(&unknown_child, RootMode::NamedFile, limits()),
        Err(NbtError::UnknownTag(13))
    ));
    let mut policy = limits();
    policy.maximum_collection_length = 2;
    assert!(parse_exact(&bytes, RootMode::NamedFile, policy).is_ok());
    policy.maximum_collection_length = 1;
    assert!(matches!(
        parse_exact(&bytes, RootMode::NamedFile, policy),
        Err(NbtError::CollectionLimit)
    ));
    let mut reader = Reader::new(&bytes);
    assert!(matches!(
        parse_reader(&mut reader, RootMode::NamedFile, policy),
        Err(NbtError::CollectionLimit)
    ));
    assert_eq!(reader.remaining(), &bytes);
    policy.maximum_collection_length = 2;
    policy.maximum_tags = 2;
    assert!(matches!(
        parse_exact(&bytes, RootMode::NamedFile, policy),
        Err(NbtError::TagLimit)
    ));
}
