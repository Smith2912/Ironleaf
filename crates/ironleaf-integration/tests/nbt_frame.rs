use ironleaf_integration::{IntegrationError, decode_internal_nbt_frame};
use ironleaf_nbt::{NbtError, NbtLimits, RootMode};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, encode_uncompressed},
};

fn frame_limits() -> FrameLimits {
    FrameLimits {
        maximum_body_bytes: 256,
        maximum_length_prefix_bytes: 2,
    }
}

fn nbt_limits() -> NbtLimits {
    NbtLimits {
        maximum_bytes: 128,
        maximum_depth: 8,
        maximum_tags: 32,
        maximum_collection_length: 16,
        maximum_string_bytes: 32,
    }
}

#[test]
fn framed_root_modes_are_explicit_and_borrowed() -> Result<(), String> {
    for (mode, payload, expected_name) in [
        (
            RootMode::NamedFile,
            &[10, 0, 1, b'n', 0][..],
            Some(&b"n"[..]),
        ),
        (RootMode::UnnamedNetwork, &[10, 0][..], None),
    ] {
        let frame =
            encode_uncompressed(1, payload, frame_limits()).map_err(|e| format!("{e:?}"))?;
        let parsed = decode_internal_nbt_frame(&frame, frame_limits(), mode, nbt_limits())
            .map_err(|e| format!("{e:?}"))?
            .ok_or("complete frame missing")?;
        assert_eq!(parsed.consumed, frame.len());
        assert_eq!(parsed.root.name, expected_name);
        assert_eq!(parsed.root.payload, &[0]);
        assert_eq!(parsed.root.tag_count, 1);
    }
    Ok(())
}

#[test]
fn partial_transport_and_malformed_complete_root_are_distinct() -> Result<(), String> {
    let frame = encode_uncompressed(1, &[10, 0], frame_limits()).map_err(|e| format!("{e:?}"))?;
    for end in 0..frame.len() {
        assert_eq!(
            decode_internal_nbt_frame(
                &frame[..end],
                frame_limits(),
                RootMode::UnnamedNetwork,
                nbt_limits()
            ),
            Ok(None)
        );
    }
    let incomplete_root =
        encode_uncompressed(1, &[10], frame_limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        decode_internal_nbt_frame(
            &incomplete_root,
            frame_limits(),
            RootMode::UnnamedNetwork,
            nbt_limits()
        ),
        Err(IntegrationError::Nbt(NbtError::Wire(WireError::Incomplete)))
    );
    let trailing_root =
        encode_uncompressed(1, &[10, 0, 0], frame_limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        decode_internal_nbt_frame(
            &trailing_root,
            frame_limits(),
            RootMode::UnnamedNetwork,
            nbt_limits()
        ),
        Err(IntegrationError::Nbt(NbtError::TrailingData))
    );
    Ok(())
}

#[test]
fn outer_stream_and_nested_budgets_remain_independent() -> Result<(), String> {
    let frame = encode_uncompressed(1, &[10, 0], frame_limits()).map_err(|e| format!("{e:?}"))?;
    let mut concatenated = frame.clone();
    concatenated.extend_from_slice(&frame);
    let parsed = decode_internal_nbt_frame(
        &concatenated,
        frame_limits(),
        RootMode::UnnamedNetwork,
        nbt_limits(),
    )
    .map_err(|e| format!("{e:?}"))?
    .ok_or("frame missing")?;
    assert_eq!(parsed.consumed, frame.len());
    let mut limited = nbt_limits();
    limited.maximum_bytes = 1;
    assert_eq!(
        decode_internal_nbt_frame(&frame, frame_limits(), RootMode::UnnamedNetwork, limited),
        Err(IntegrationError::Nbt(NbtError::InputLimit))
    );
    let unknown = encode_uncompressed(2, &[10, 0], frame_limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        decode_internal_nbt_frame(
            &unknown,
            frame_limits(),
            RootMode::UnnamedNetwork,
            nbt_limits()
        ),
        Err(IntegrationError::UnknownInternalCommand)
    );
    Ok(())
}
