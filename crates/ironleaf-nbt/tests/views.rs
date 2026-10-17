use ironleaf_nbt::views::{LookupError, ValueView, view_exact, view_reader};
use ironleaf_nbt::{NbtError, NbtLimits, ParsedRoot, RootMode};
use ironleaf_wire::{WireError, primitive::Reader};

fn limits() -> NbtLimits {
    NbtLimits {
        maximum_bytes: 4096,
        maximum_depth: 64,
        maximum_tags: 128,
        maximum_collection_length: 64,
        maximum_string_bytes: 64,
    }
}

fn failure(error: NbtError) -> String {
    format!("{error:?}")
}

#[test]
fn scalar_signed_values_and_nan_bits_are_preserved() -> Result<(), NbtError> {
    for (bytes, expected) in [
        (&[1, 0x80][..], ValueView::Byte(i8::MIN)),
        (&[2, 0x80, 0][..], ValueView::Short(i16::MIN)),
        (&[3, 0x80, 0, 0, 0][..], ValueView::Int(i32::MIN)),
        (
            &[4, 0x80, 0, 0, 0, 0, 0, 0, 0][..],
            ValueView::Long(i64::MIN),
        ),
        (&[5, 0x7f, 0xc0, 0, 1][..], ValueView::FloatBits(0x7fc00001)),
        (
            &[6, 0x7f, 0xf0, 0, 0, 0, 0, 0, 1][..],
            ValueView::DoubleBits(0x7ff0000000000001),
        ),
    ] {
        let root = view_exact(bytes, RootMode::UnnamedNetwork, limits())?;
        assert_eq!(root.value, expected);
        assert_eq!(root.name, None);
        assert_eq!(root.consumed, bytes.len());
        assert_eq!(root.tag_count, 1);
    }
    Ok(())
}

#[test]
fn raw_strings_and_byte_arrays_borrow_input_without_text_coercion() -> Result<(), NbtError> {
    let string = [8, 0, 3, 0xff, 0xc0, 0x80];
    let value = view_exact(&string, RootMode::UnnamedNetwork, limits())?.value;
    assert_eq!(value, ValueView::String(&string[3..]));
    if let ValueView::String(bytes) = value {
        assert_eq!(bytes.as_ptr(), string[3..].as_ptr());
    }
    let array = [7, 0, 0, 0, 3, 0, 0x80, 0xff];
    let value = view_exact(&array, RootMode::UnnamedNetwork, limits())?.value;
    assert_eq!(value, ValueView::ByteArray(&array[5..]));
    if let ValueView::ByteArray(bytes) = value {
        assert_eq!(bytes.as_ptr(), array[5..].as_ptr());
    }
    Ok(())
}

#[test]
fn integer_arrays_cover_signed_extremes_checked_access_and_fusion() -> Result<(), String> {
    let mut bytes = vec![11, 0, 0, 0, 3];
    for value in [i32::MIN, -1, i32::MAX] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    let ValueView::IntArray(array) = view_exact(&bytes, RootMode::UnnamedNetwork, limits())
        .map_err(failure)?
        .value
    else {
        return Err("expected int array".into());
    };
    assert_eq!(array.len(), 3);
    assert!(!array.is_empty());
    assert_eq!(array.get(0), Some(i32::MIN));
    assert_eq!(array.get(2), Some(i32::MAX));
    assert_eq!(array.get(3), None);
    assert_eq!(array.get(usize::MAX), None);
    let mut iter = array.iter();
    for value in [i32::MIN, -1, i32::MAX] {
        assert_eq!(iter.next(), Some(Ok(value)));
    }
    assert_eq!(iter.next(), None);
    assert_eq!(iter.next(), None);
    let mut bytes = vec![12, 0, 0, 0, 3];
    for value in [i64::MIN, 0, i64::MAX] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    let ValueView::LongArray(array) = view_exact(&bytes, RootMode::UnnamedNetwork, limits())
        .map_err(failure)?
        .value
    else {
        return Err("expected long array".into());
    };
    assert_eq!(array.len(), 3);
    assert_eq!(array.get(0), Some(i64::MIN));
    assert_eq!(array.get(2), Some(i64::MAX));
    assert_eq!(array.get(usize::MAX), None);
    let actual: Result<Vec<_>, _> = array.iter().collect();
    assert_eq!(actual.map_err(failure)?, vec![i64::MIN, 0, i64::MAX]);
    for tag in [11, 12] {
        let empty = [tag, 0, 0, 0, 0];
        match view_exact(&empty, RootMode::UnnamedNetwork, limits())
            .map_err(failure)?
            .value
        {
            ValueView::IntArray(array) => {
                assert!(array.is_empty());
                assert_eq!(array.get(0), None);
                assert_eq!(array.iter().next(), None);
            }
            ValueView::LongArray(array) => {
                assert!(array.is_empty());
                assert_eq!(array.get(0), None);
                assert_eq!(array.iter().next(), None);
            }
            _ => return Err("expected empty integer array".into()),
        }
    }
    Ok(())
}

#[test]
fn list_elements_are_lazy_typed_in_physical_order() -> Result<(), String> {
    let bytes = [9, 2, 0, 0, 0, 3, 0xff, 0xff, 0, 0, 0x7f, 0xff];
    let root = view_exact(&bytes, RootMode::UnnamedNetwork, limits()).map_err(failure)?;
    assert_eq!(root.tag_count, 4);
    let ValueView::List(list) = root.value else {
        return Err("expected list".into());
    };
    assert_eq!(list.element_tag(), 2);
    assert_eq!(list.len(), 3);
    assert!(!list.is_empty());
    let mut iter = list.iter();
    for value in [-1, 0, i16::MAX] {
        assert_eq!(iter.next(), Some(Ok(ValueView::Short(value))));
    }
    assert_eq!(iter.next(), None);
    assert_eq!(iter.next(), None);
    let empty = [9, 0, 0, 0, 0, 0];
    let ValueView::List(list) = view_exact(&empty, RootMode::UnnamedNetwork, limits())
        .map_err(failure)?
        .value
    else {
        return Err("expected empty list".into());
    };
    assert_eq!(list.element_tag(), 0);
    assert!(list.is_empty());
    assert_eq!(list.iter().next(), None);
    Ok(())
}

#[test]
fn duplicate_raw_names_preserve_order_and_explicit_lookup_semantics() -> Result<(), String> {
    // Three byte children with names ff, z, ff; duplicates are intentionally valid.
    let bytes = [10, 1, 0, 1, 0xff, 1, 1, 0, 1, b'z', 2, 1, 0, 1, 0xff, 3, 0];
    let ValueView::Compound(compound) = view_exact(&bytes, RootMode::UnnamedNetwork, limits())
        .map_err(failure)?
        .value
    else {
        return Err("expected compound".into());
    };
    let mut iter = compound.entries();
    for (name, value) in [(&[0xff][..], 1), (&b"z"[..], 2), (&[0xff][..], 3)] {
        let entry = iter.next().ok_or("missing child")?.map_err(failure)?;
        assert_eq!(entry.name, name);
        assert_eq!(entry.value, ValueView::Byte(value));
    }
    assert_eq!(iter.next(), None);
    assert_eq!(iter.next(), None);
    assert_eq!(
        compound.find_first(&[0xff]).map_err(failure)?,
        Some(ValueView::Byte(1))
    );
    assert_eq!(
        compound.find_unique(&[0xff]),
        Err(LookupError::DuplicateName)
    );
    assert_eq!(compound.find_unique(b"z"), Ok(Some(ValueView::Byte(2))));
    assert_eq!(compound.find_first(b"absent").map_err(failure)?, None);
    assert_eq!(compound.find_unique(b"absent"), Ok(None));
    assert_eq!(
        compound.find_first(&[0xef, 0xbf, 0xbd]).map_err(failure)?,
        None
    );
    Ok(())
}

#[test]
fn root_modes_and_transactional_reader_remain_explicit() -> Result<(), NbtError> {
    let named = [10, 0, 1, 0xff, 0];
    let root = view_exact(&named, RootMode::NamedFile, limits())?;
    assert_eq!(root.name, Some(&named[3..4]));
    assert!(matches!(root.value, ValueView::Compound(_)));
    let stream = [1, 0xff, 10];
    let mut reader = Reader::new(&stream);
    let root = view_reader(&mut reader, RootMode::UnnamedNetwork, limits())?;
    assert_eq!(root.value, ValueView::Byte(-1));
    assert_eq!(root.consumed, 2);
    assert_eq!(reader.remaining(), &[10]);
    let before = reader.remaining();
    assert_eq!(
        view_reader(&mut reader, RootMode::UnnamedNetwork, limits()),
        Err(NbtError::Wire(WireError::Incomplete))
    );
    assert_eq!(reader.remaining(), before);
    assert_eq!(
        view_exact(&stream, RootMode::UnnamedNetwork, limits()),
        Err(NbtError::TrailingData)
    );
    assert_eq!(
        view_exact(&[1, 0], RootMode::NamedFile, limits()),
        Err(NbtError::InvalidRoot)
    );
    Ok(())
}

#[test]
fn forged_metadata_cannot_bypass_byte_validation_and_limits() {
    // Caller-forgeable ParsedRoot is not an accepted typed-view input.
    let forged = ParsedRoot {
        tag_id: 11,
        name: None,
        payload: &[0, 0, 0, 1],
        consumed: 5,
        tag_count: 1,
    };
    let mut bytes = vec![forged.tag_id];
    bytes.extend_from_slice(forged.payload);
    assert_eq!(
        view_exact(&bytes, RootMode::UnnamedNetwork, limits()),
        Err(NbtError::Wire(WireError::Incomplete))
    );
    for invalid in [
        &[0][..],
        &[13][..],
        &[9, 0, 0, 0, 0, 1][..],
        &[11, 255, 255, 255, 255][..],
    ] {
        assert!(view_exact(invalid, RootMode::UnnamedNetwork, limits()).is_err());
    }
    let valid = [10, 1, 0, 1, b'x', 0, 0];
    for restricted in [
        NbtLimits {
            maximum_bytes: valid.len() - 1,
            ..limits()
        },
        NbtLimits {
            maximum_depth: 1,
            ..limits()
        },
        NbtLimits {
            maximum_tags: 1,
            ..limits()
        },
        NbtLimits {
            maximum_collection_length: 0,
            ..limits()
        },
        NbtLimits {
            maximum_string_bytes: 0,
            ..limits()
        },
    ] {
        let mut reader = Reader::new(&valid);
        assert!(view_reader(&mut reader, RootMode::UnnamedNetwork, restricted).is_err());
        assert_eq!(reader.remaining(), &valid);
    }
}

#[test]
fn nested_views_retain_absolute_depth_and_cover_all_container_types() -> Result<(), String> {
    // Root list -> compound element -> named empty int-array and list of strings.
    let bytes = [
        9, 10, 0, 0, 0, 1, 11, 0, 1, b'a', 0, 0, 0, 0, 9, 0, 1, b's', 8, 0, 0, 0, 1, 0, 1, 0xff, 0,
    ];
    let mut exact = limits();
    exact.maximum_depth = 4;
    exact.maximum_tags = 5;
    let ValueView::List(root) = view_exact(&bytes, RootMode::UnnamedNetwork, exact)
        .map_err(failure)?
        .value
    else {
        return Err("expected root list".into());
    };
    let ValueView::Compound(compound) = root
        .iter()
        .next()
        .ok_or("missing compound")?
        .map_err(failure)?
    else {
        return Err("expected compound element".into());
    };
    assert!(matches!(
        compound.find_unique(b"a"),
        Ok(Some(ValueView::IntArray(_)))
    ));
    let ValueView::List(strings) = compound
        .find_first(b"s")
        .map_err(failure)?
        .ok_or("missing strings")?
    else {
        return Err("expected string list".into());
    };
    assert_eq!(strings.iter().next(), Some(Ok(ValueView::String(&[0xff]))));
    exact.maximum_depth = 3;
    assert_eq!(
        view_exact(&bytes, RootMode::UnnamedNetwork, exact),
        Err(NbtError::DepthLimit)
    );
    Ok(())
}
