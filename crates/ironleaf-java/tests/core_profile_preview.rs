//! Original immutable preview fixtures; no client, network or authentication run.
use ironleaf_java::{
    configuration::{ConfigurationLimits, KnownPacks},
    configuration_frame::{
        CandidateConfigurationPayload, decode_candidate_clientbound_configuration_frame,
    },
    configuration_nested::{ClientboundNested, NestedLimits},
    core_profile::CandidateCoreProfile,
    core_profile_preview::*,
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::frame::{FrameLimits, decode_uncompressed};

const ECHO: &[u8] = b"\x01\x09minecraft\x04core\x0426.3";
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn limits() -> CorePreviewLimits {
    CorePreviewLimits {
        maximum_output_bytes: 65536,
        maximum_frames: PREVIEW_FRAMES,
        frame: FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
        simple: ConfigurationLimits {
            maximum_payload_bytes: 4096,
            maximum_rest_bytes: 0,
            maximum_cookie_bytes: 0,
            maximum_list_entries: 64,
        },
        nested: NestedLimits {
            maximum_payload_bytes: 4096,
            maximum_entries: 256,
            maximum_text_bytes: 4096,
            maximum_nbt_bytes: 0,
            maximum_nbt_nodes: 0,
            maximum_work_units: 65536,
            nbt: NbtLimits {
                maximum_bytes: 0,
                maximum_depth: 1,
                maximum_tags: 0,
                maximum_collection_length: 0,
                maximum_string_bytes: 0,
            },
        },
    }
}
fn echo(bytes: &[u8]) -> Result<KnownPacks<'_>, String> {
    KnownPacks::from_encoded(bytes, 64).map_err(show)
}

#[test]
fn exact_offer_and_all_registry_omissions_plus_three_scoped_tag_bindings() -> Result<(), String> {
    let preview = CoreProfilePreview::new().map_err(show)?;
    let offer = preview.offer(limits()).map_err(show)?;
    let mut literal = vec![22, 0x0f];
    literal.extend_from_slice(ECHO);
    assert_eq!(offer, literal);
    let output = preview.render(echo(ECHO)?, limits()).map_err(show)?;
    assert_eq!(output.frames().len(), 33);
    assert_eq!(
        output.total_bytes(),
        output.frames().iter().map(Vec::len).sum()
    );
    let manifest = CandidateCoreProfile::new().map_err(show)?;
    let mut entries = 0;
    let mut empty = 0;
    for (index, frame) in output.frames().iter().enumerate() {
        let decoded = decode_candidate_clientbound_configuration_frame(
            frame,
            limits().frame,
            limits().simple,
            limits().nested,
        )
        .map_err(show)?
        .ok_or("missing frame")?;
        assert_eq!(decoded.consumed, frame.len());
        match decoded.payload {
            CandidateConfigurationPayload::Nested(ClientboundNested::RegistryData {
                registry,
                entries: list,
            }) => {
                assert!(index < 32);
                assert_eq!(registry, manifest.registries()[index].registry);
                assert_eq!(list.len(), manifest.registries()[index].entries.len());
                entries += list.len();
                empty += usize::from(list.is_empty());
                for (entry, name) in list.iter().zip(manifest.registries()[index].entries) {
                    let entry = entry.map_err(show)?;
                    assert_eq!(entry.name, *name);
                    assert!(entry.value.is_none());
                }
            }
            CandidateConfigurationPayload::Nested(ClientboundNested::Tags(groups)) => {
                assert_eq!(index, 32);
                assert_eq!(groups.len(), 2);
                assert!(frame.ends_with(&[2, 0xce, 2, 0xd9, 5])); // Parent member-list literal 02ce02d905.
                let mut seen = Vec::new();
                for group in groups.iter() {
                    let group = group.map_err(show)?;
                    for tag in group.tags.iter() {
                        let tag = tag.map_err(show)?;
                        seen.push((
                            group.registry,
                            tag.name,
                            tag.entries
                                .iter()
                                .collect::<Result<Vec<_>, _>>()
                                .map_err(show)?,
                        ));
                    }
                }
                assert_eq!(
                    seen,
                    vec![
                        (
                            "minecraft:timeline",
                            "minecraft:in_overworld",
                            vec![0, 1, 2, 3]
                        ),
                        ("minecraft:timeline", "minecraft:universal", vec![3]),
                        (
                            "minecraft:block",
                            "minecraft:infiniburn_overworld",
                            vec![334, 729]
                        ),
                    ]
                );
            }
            other => return Err(format!("unapproved packet {other:?}")),
        }
        let raw = decode_uncompressed(frame, limits().frame)
            .map_err(show)?
            .ok_or("raw frame")?;
        assert!(matches!(raw.id, 7 | 0x0e)); // Never Finish, feature, custom packet or activation.
    }
    assert_eq!(entries, 45);
    assert_eq!(empty, 14);
    Ok(())
}

#[test]
fn mismatched_empty_duplicate_extra_and_wrong_tuple_echoes_emit_no_fallback() -> Result<(), String>
{
    let preview = CoreProfilePreview::new().map_err(show)?;
    let mut duplicate = vec![2];
    duplicate.extend_from_slice(&ECHO[1..]);
    duplicate.extend_from_slice(&ECHO[1..]);
    for bytes in [
        &b"\x00"[..],
        &b"\x01\x09minecraft\x04core\x0426.2"[..],
        &b"\x01\x09minecraft\x04more\x0426.3"[..],
        &b"\x01\x09othername\x04core\x0426.3"[..],
        &duplicate[..],
    ] {
        assert_eq!(
            preview.render(echo(bytes)?, limits()).err(),
            Some(CorePreviewError::PackMismatch)
        );
    }
    // Immutable failed previews do not poison a later exact caller input.
    assert_eq!(
        preview
            .render(echo(ECHO)?, limits())
            .map_err(show)?
            .frames()
            .len(),
        33
    );
    assert_eq!(
        preview.offer(limits()).map_err(show)?.as_slice(),
        [&[22, 0x0f][..], ECHO].concat()
    );
    Ok(())
}

#[test]
fn exact_aggregate_frame_caps_and_current_nested_quotas_refuse_complete_artifact()
-> Result<(), String> {
    let preview = CoreProfilePreview::new().map_err(show)?;
    let output = preview.render(echo(ECHO)?, limits()).map_err(show)?;
    let exact = CorePreviewLimits {
        maximum_output_bytes: output.total_bytes(),
        ..limits()
    };
    assert_eq!(
        preview
            .render(echo(ECHO)?, exact)
            .map_err(show)?
            .total_bytes(),
        output.total_bytes()
    );
    assert_eq!(
        preview
            .render(
                echo(ECHO)?,
                CorePreviewLimits {
                    maximum_output_bytes: output.total_bytes() - 1,
                    ..limits()
                }
            )
            .err(),
        Some(CorePreviewError::OutputLimit)
    );
    assert_eq!(
        preview
            .render(
                echo(ECHO)?,
                CorePreviewLimits {
                    maximum_frames: 32,
                    ..limits()
                }
            )
            .err(),
        Some(CorePreviewError::FrameLimit)
    );
    let mut small = limits();
    small.nested.maximum_entries = 24;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Nested(_))
    ));
    let mut small = limits();
    small.nested.maximum_text_bytes = 1;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Nested(_))
    ));
    let mut small = limits();
    small.nested.maximum_work_units = 0;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Nested(_))
    ));
    let mut small = limits();
    small.frame.maximum_body_bytes = 1;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Wire(_))
    ));
    let mut small = limits();
    small.frame.maximum_length_prefix_bytes = 1;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Wire(_))
    ));
    assert_eq!(output.frames().len(), 33); // Existing complete artifact is immutable.
    Ok(())
}

#[test]
fn borrowed_echo_cannot_bypass_current_simple_limits_or_hard_preview_policy() -> Result<(), String>
{
    let preview = CoreProfilePreview::new().map_err(show)?;
    let borrowed = echo(ECHO)?;
    let mut small = limits();
    small.simple.maximum_list_entries = 0;
    assert!(matches!(
        preview.render(borrowed, small),
        Err(CorePreviewError::Simple(_))
    ));
    let mut small = limits();
    small.simple.maximum_payload_bytes = 20;
    assert!(matches!(
        preview.render(borrowed, small),
        Err(CorePreviewError::Simple(_))
    ));
    for policy in [
        CorePreviewLimits {
            maximum_output_bytes: MAXIMUM_PREVIEW_BYTES + 1,
            ..limits()
        },
        CorePreviewLimits {
            maximum_frames: PREVIEW_FRAMES + 1,
            ..limits()
        },
        CorePreviewLimits {
            frame: FrameLimits {
                maximum_body_bytes: MAXIMUM_PREVIEW_BYTES + 1,
                ..limits().frame
            },
            ..limits()
        },
        CorePreviewLimits {
            frame: FrameLimits {
                maximum_length_prefix_bytes: 0,
                ..limits().frame
            },
            ..limits()
        },
    ] {
        assert_eq!(
            preview.render(borrowed, policy).err(),
            Some(CorePreviewError::InvalidLimits)
        );
        assert_eq!(
            preview.offer(policy).err(),
            Some(CorePreviewError::InvalidLimits)
        );
    }
    assert_eq!(
        preview
            .offer(CorePreviewLimits {
                maximum_output_bytes: 22,
                ..limits()
            })
            .err(),
        Some(CorePreviewError::OutputLimit)
    );
    assert_eq!(
        preview
            .offer(CorePreviewLimits {
                maximum_output_bytes: 23,
                ..limits()
            })
            .map_err(show)?
            .len(),
        23
    );
    Ok(())
}
