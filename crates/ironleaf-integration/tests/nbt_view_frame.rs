use ironleaf_integration::{IntegrationError, decode_internal_nbt_view_frame};
use ironleaf_nbt::text::{Mutf8Limits, ValidationMode, validate_mutf8};
use ironleaf_nbt::views::{LookupError, ValueView};
use ironleaf_nbt::{NbtError, NbtLimits, RootMode};
use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};

fn frame_limits() -> FrameLimits {
    FrameLimits {
        maximum_body_bytes: 512,
        maximum_length_prefix_bytes: 2,
    }
}

fn nbt_limits() -> NbtLimits {
    NbtLimits {
        maximum_bytes: 256,
        maximum_depth: 8,
        maximum_tags: 32,
        maximum_collection_length: 16,
        maximum_string_bytes: 64,
    }
}

#[test]
fn typed_frame_text_validation_preserves_units_without_mutation() -> Result<(), String> {
    // Named empty compound root; string child named "label" stores NUL and U+1F600.
    let payload = [
        10, 0, 0, 8, 0, 5, b'l', b'a', b'b', b'e', b'l', 0, 8, 0xc0, 0x80, 0xed, 0xa0, 0xbd, 0xed,
        0xb8, 0x80, 0,
    ];
    let frame = encode_uncompressed(1, &payload, frame_limits()).map_err(|e| format!("{e:?}"))?;
    let parsed =
        decode_internal_nbt_view_frame(&frame, frame_limits(), RootMode::NamedFile, nbt_limits())
            .map_err(|e| format!("{e:?}"))?
            .ok_or("complete frame missing")?;
    assert_eq!(parsed.consumed, frame.len());
    let ValueView::Compound(compound) = parsed.root.value else {
        return Err("compound expected".into());
    };
    let ValueView::String(raw) = compound
        .find_unique(b"label")
        .map_err(|e| format!("{e:?}"))?
        .ok_or("label missing")?
    else {
        return Err("string expected".into());
    };
    let text = validate_mutf8(
        raw,
        Mutf8Limits {
            maximum_bytes: 8,
            maximum_utf16_units: 3,
        },
        ValidationMode::Canonical,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(text.len_units(), 3);
    assert_eq!(text.units().collect::<Vec<_>>(), vec![0, 0xd83d, 0xde00]);
    assert_eq!(
        text.scalars()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{e:?}"))?,
        vec!['\0', '\u{1f600}']
    );
    Ok(())
}

#[test]
fn raw_duplicate_lookup_is_distinct_from_text_unit_equivalence() -> Result<(), String> {
    // Distinct raw names: canonical encoded NUL and literal byte NUL.
    let payload = [10, 0, 0, 1, 0, 2, 0xc0, 0x80, 7, 1, 0, 1, 0, 8, 0];
    let frame = encode_uncompressed(1, &payload, frame_limits()).map_err(|e| format!("{e:?}"))?;
    let parsed =
        decode_internal_nbt_view_frame(&frame, frame_limits(), RootMode::NamedFile, nbt_limits())
            .map_err(|e| format!("{e:?}"))?
            .ok_or("frame missing")?;
    let ValueView::Compound(compound) = parsed.root.value else {
        return Err("compound expected".into());
    };
    assert!(matches!(
        compound.find_unique(&[0xc0, 0x80]),
        Ok(Some(ValueView::Byte(7)))
    ));
    assert!(matches!(
        compound.find_unique(&[0]),
        Ok(Some(ValueView::Byte(8)))
    ));
    let text_limits = Mutf8Limits {
        maximum_bytes: 2,
        maximum_utf16_units: 1,
    };
    let canonical = validate_mutf8(&[0xc0, 0x80], text_limits, ValidationMode::Canonical)
        .map_err(|e| format!("{e:?}"))?;
    let compatible = validate_mutf8(&[0], text_limits, ValidationMode::DataInputCompatible)
        .map_err(|e| format!("{e:?}"))?;
    assert!(canonical.eq_units(&compatible));
    let duplicate_payload = [10, 0, 0, 1, 0, 1, b'x', 7, 1, 0, 1, b'x', 8, 0];
    let duplicate_frame =
        encode_uncompressed(1, &duplicate_payload, frame_limits()).map_err(|e| format!("{e:?}"))?;
    let parsed = decode_internal_nbt_view_frame(
        &duplicate_frame,
        frame_limits(),
        RootMode::NamedFile,
        nbt_limits(),
    )
    .map_err(|e| format!("{e:?}"))?
    .ok_or("frame missing")?;
    let ValueView::Compound(compound) = parsed.root.value else {
        return Err("compound expected".into());
    };
    assert!(matches!(
        compound.find_first(b"x"),
        Ok(Some(ValueView::Byte(7)))
    ));
    assert!(matches!(
        compound.find_unique(b"x"),
        Err(LookupError::DuplicateName)
    ));
    Ok(())
}

#[test]
fn typed_frame_preserves_complete_payload_and_transport_error_boundary() -> Result<(), String> {
    let frame = encode_uncompressed(1, &[10, 0], frame_limits()).map_err(|e| format!("{e:?}"))?;
    for end in 0..frame.len() {
        assert!(matches!(
            decode_internal_nbt_view_frame(
                &frame[..end],
                frame_limits(),
                RootMode::UnnamedNetwork,
                nbt_limits()
            ),
            Ok(None)
        ));
    }
    let malformed =
        encode_uncompressed(1, &[10, 0, 1], frame_limits()).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        decode_internal_nbt_view_frame(
            &malformed,
            frame_limits(),
            RootMode::UnnamedNetwork,
            nbt_limits()
        ),
        Err(IntegrationError::Nbt(NbtError::TrailingData))
    ));
    let mut limited = nbt_limits();
    limited.maximum_tags = 0;
    assert!(matches!(
        decode_internal_nbt_view_frame(&frame, frame_limits(), RootMode::UnnamedNetwork, limited),
        Err(IntegrationError::Nbt(NbtError::TagLimit))
    ));
    Ok(())
}
