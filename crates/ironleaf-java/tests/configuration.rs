//! Independently authored literal/boundary fixture source; never execute here.
use ironleaf_java::configuration::*;
use ironleaf_wire::{WireError, primitive::encode_varint};
fn limits() -> ConfigurationLimits {
    ConfigurationLimits {
        maximum_payload_bytes: 131072,
        maximum_rest_bytes: 65536,
        maximum_cookie_bytes: 5120,
        maximum_list_entries: 256,
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
// Fixture assembly uses already-reviewed shared framing; expectations below are independent literals.
fn length(output: &mut Vec<u8>, n: usize) {
    let (bytes, width) = encode_varint(n as i32);
    output.extend_from_slice(&bytes[..width]);
}
fn text(output: &mut Vec<u8>, value: &str) {
    length(output, value.len());
    output.extend_from_slice(value.as_bytes());
}
const INFO: [u8; 14] = [
    5, b'e', b'n', b'_', b'u', b's', 0x80, 2, 0xfe, 0xff, 1, 2, 0, 2,
];

#[test]
fn client_information_literal_signed_fields_enums_and_boolean_normalization() -> Result<(), String>
{
    let packet = decode_serverbound(0, &INFO, limits()).map_err(show)?;
    match packet {
        ServerboundConfiguration::ClientInformation(info) => {
            assert_eq!(
                info,
                ClientInformation {
                    language: "en_us",
                    view_distance: i8::MIN,
                    chat_visibility: 2,
                    chat_colors: true,
                    model_customization: 255,
                    main_hand: 1,
                    text_filtering: true,
                    allows_listing: false,
                    particles: 2
                }
            );
        }
        other => return Err(show(other)),
    }
    let mut canonical = INFO;
    canonical[8] = 1;
    canonical[11] = 1;
    assert_eq!(
        encode_serverbound(&packet, limits()).map_err(show)?,
        canonical
    );
    for (index, value) in [(7, 3), (10, 2), (13, 3)] {
        let mut invalid = INFO;
        invalid[index] = value;
        assert_eq!(
            decode_serverbound(0, &invalid, limits()),
            Err(ConfigurationError::InvalidEnum)
        );
    }
    let invalid = ServerboundConfiguration::ClientInformation(ClientInformation {
        language: "x",
        view_distance: 0,
        chat_visibility: -1,
        chat_colors: false,
        model_customization: 0,
        main_hand: 0,
        text_filtering: false,
        allows_listing: false,
        particles: 0,
    });
    assert_eq!(
        encode_serverbound(&invalid, limits()),
        Err(ConfigurationError::InvalidEnum)
    );
    Ok(())
}

#[test]
fn exact_empty_roles_and_excluded_component_or_disputed_packets_fail_closed() -> Result<(), String>
{
    for (id, expected) in [
        (3, ServerboundConfiguration::FinishAcknowledged),
        (9, ServerboundConfiguration::AcceptConduct),
    ] {
        assert_eq!(
            decode_serverbound(id, &[], limits()).map_err(show)?,
            expected
        );
        assert_eq!(
            encode_serverbound(&expected, limits()).map_err(show)?,
            Vec::<u8>::new()
        );
        assert_eq!(
            decode_serverbound(id, &[0], limits()),
            Err(ConfigurationError::TrailingPayload)
        );
    }
    for (id, expected) in [
        (3, ClientboundConfiguration::Finish),
        (6, ClientboundConfiguration::ResetChat),
        (0x12, ClientboundConfiguration::ClearDialog),
    ] {
        assert_eq!(
            decode_clientbound(id, &[], limits()).map_err(show)?,
            expected
        );
        assert_eq!(
            encode_clientbound(&expected, limits()).map_err(show)?,
            Vec::<u8>::new()
        );
        assert_eq!(
            decode_clientbound(id, &[0], limits()),
            Err(ConfigurationError::TrailingPayload)
        );
    }
    assert_eq!(
        decode_clientbound(2, &[10, 0], limits()),
        Ok(ClientboundConfiguration::Disconnect {
            reason: ConfigNbt::from_encoded_component(&[10, 0], 1024).map_err(show)?
        })
    );
    for id in [-1, 7, 0x15] {
        assert_eq!(
            decode_clientbound(id, &[], limits()),
            Err(ConfigurationError::UnknownPacketId(id))
        );
    }
    for id in [8, 9, 0x11] {
        assert_eq!(
            decode_clientbound(id, &[], limits()),
            Err(ConfigurationError::Wire(WireError::Incomplete))
        );
    }
    assert_eq!(
        decode_clientbound(0x13, &[], limits()),
        Err(ConfigurationError::Nbt(ironleaf_nbt::NbtError::Wire(
            WireError::Incomplete
        )))
    );
    assert_eq!(
        decode_serverbound(8, &[], limits()),
        Err(ConfigurationError::Wire(WireError::Incomplete))
    );
    assert_eq!(
        decode_serverbound(10, &[], limits()),
        Err(ConfigurationError::UnknownPacketId(10))
    );

    // Round-trip CB 0x02 Disconnect (NBT string & compound), CB 0x08/0x09/0x10/0x11/0x13, SB 0x08.
    let disconnect_str = ClientboundConfiguration::Disconnect {
        reason: ConfigNbt::from_encoded_component(&[0x08, 0x00, 0x02, b'h', b'i'], 1024)
            .map_err(show)?,
    };
    let enc = encode_clientbound(&disconnect_str, limits()).map_err(show)?;
    assert_eq!(
        decode_clientbound(2, &enc, limits()).map_err(show)?,
        disconnect_str
    );

    let pop = ClientboundConfiguration::ResourcePackPop { id: Some([1; 16]) };
    let enc_pop = encode_clientbound(&pop, limits()).map_err(show)?;
    assert_eq!(
        decode_clientbound(8, &enc_pop, limits()).map_err(show)?,
        pop
    );

    let push = ClientboundConfiguration::ResourcePackPush {
        id: [2; 16],
        url: "https://example.invalid/pack.zip",
        hash: "0123456789abcdef0123456789abcdef01234567",
        required: true,
        prompt: Some(
            ConfigNbt::from_encoded_component(&[0x08, 0x00, 0x02, b'o', b'k'], 1024)
                .map_err(show)?,
        ),
    };
    let enc_push = encode_clientbound(&push, limits()).map_err(show)?;
    assert_eq!(
        decode_clientbound(9, &enc_push, limits()).map_err(show)?,
        push
    );

    let mut details_raw = Vec::new();
    length(&mut details_raw, 1);
    text(&mut details_raw, "engine");
    text(&mut details_raw, "ironleaf");
    let details = ClientboundConfiguration::CustomReportDetails(
        ReportDetails::from_encoded(&details_raw, 32).map_err(show)?,
    );
    let enc_details = encode_clientbound(&details, limits()).map_err(show)?;
    assert_eq!(
        decode_clientbound(0x10, &enc_details, limits()).map_err(show)?,
        details
    );

    let mut links_raw = Vec::new();
    length(&mut links_raw, 2);
    links_raw.push(1);
    length(&mut links_raw, 6); // Website
    text(&mut links_raw, "https://example.invalid/");
    links_raw.push(0);
    links_raw.extend_from_slice(&[0x08, 0x00, 0x04, b'H', b'o', b'm', b'e']);
    text(&mut links_raw, "https://example.invalid/home");
    let links = ClientboundConfiguration::ServerLinks(
        ServerLinks::from_encoded(&links_raw, 16, 1024).map_err(show)?,
    );
    let enc_links = encode_clientbound(&links, limits()).map_err(show)?;
    assert_eq!(
        decode_clientbound(0x11, &enc_links, limits()).map_err(show)?,
        links
    );

    // CB 0x13 ShowDialog: context-free compound NBT, no leading VarInt; reject non-compound.
    let dialog = ClientboundConfiguration::ShowDialog {
        dialog: ConfigNbt::from_encoded_compound(&[0x0a, 0x00], 1024).map_err(show)?,
    };
    let enc_dialog = encode_clientbound(&dialog, limits()).map_err(show)?;
    assert_eq!(enc_dialog, [0x0a, 0x00]);
    assert_eq!(
        decode_clientbound(0x13, &enc_dialog, limits()).map_err(show)?,
        dialog
    );
    assert_eq!(
        decode_clientbound(0x13, &[0x08, 0x00, 0x02, b'h', b'i'], limits()),
        Err(ConfigurationError::InvalidNbt)
    );

    // SB 0x08 CustomClickAction: None (0x00) and Some(compound NBT).
    let sb_none = ServerboundConfiguration::CustomClickAction {
        id: "ironleaf:none",
        payload: None,
    };
    let enc_sb_none = encode_serverbound(&sb_none, limits()).map_err(show)?;
    assert_eq!(
        decode_serverbound(8, &enc_sb_none, limits()).map_err(show)?,
        sb_none
    );
    let sb_some = ServerboundConfiguration::CustomClickAction {
        id: "ironleaf:btn",
        payload: Some(ConfigNbt::from_encoded(&[0x0a, 0x00], 1024).map_err(show)?),
    };
    let enc_sb_some = encode_serverbound(&sb_some, limits()).map_err(show)?;
    assert_eq!(
        decode_serverbound(8, &enc_sb_some, limits()).map_err(show)?,
        sb_some
    );
    Ok(())
}

#[test]
fn keepalive_ping_and_pong_use_signed_big_endian_literals_without_time_claims() -> Result<(), String>
{
    let wide = [0x80, 0, 0, 0, 0, 0, 0, 0];
    let narrow = [0x80, 0, 0, 0];
    let sb = decode_serverbound(4, &wide, limits()).map_err(show)?;
    let cb = decode_clientbound(4, &wide, limits()).map_err(show)?;
    assert_eq!(sb, ServerboundConfiguration::KeepAlive(i64::MIN));
    assert_eq!(cb, ClientboundConfiguration::KeepAlive(i64::MIN));
    assert_eq!(encode_serverbound(&sb, limits()).map_err(show)?, wide);
    assert_eq!(encode_clientbound(&cb, limits()).map_err(show)?, wide);
    assert_eq!(
        decode_serverbound(5, &narrow, limits()).map_err(show)?,
        ServerboundConfiguration::Pong(i32::MIN)
    );
    assert_eq!(
        decode_clientbound(5, &narrow, limits()).map_err(show)?,
        ClientboundConfiguration::Ping(i32::MIN)
    );
    assert_eq!(
        encode_serverbound(&ServerboundConfiguration::Pong(i32::MAX), limits()).map_err(show)?,
        [0x7f, 0xff, 0xff, 0xff]
    );
    assert_eq!(
        encode_clientbound(&ClientboundConfiguration::Ping(-1), limits()).map_err(show)?,
        [0xff; 4]
    );
    assert_eq!(
        decode_serverbound(4, &wide[..7], limits()),
        Err(ConfigurationError::Wire(WireError::Incomplete))
    );
    let mut trailing = wide.to_vec();
    trailing.push(0);
    assert_eq!(
        decode_clientbound(4, &trailing, limits()),
        Err(ConfigurationError::TrailingPayload)
    );
    Ok(())
}

#[test]
fn cookie_presence_is_independent_of_empty_payload_and_byte_caps() -> Result<(), String> {
    assert_eq!(
        decode_clientbound(0, &[1, b'k'], limits()).map_err(show)?,
        ClientboundConfiguration::CookieRequest { key: "k" }
    );
    let none = decode_serverbound(1, &[1, b'k', 0], limits()).map_err(show)?;
    assert_eq!(
        none,
        ServerboundConfiguration::CookieResponse {
            key: "k",
            payload: None
        }
    );
    let empty = decode_serverbound(1, &[1, b'k', 0xfe, 0], limits()).map_err(show)?;
    assert_eq!(
        empty,
        ServerboundConfiguration::CookieResponse {
            key: "k",
            payload: Some(&[])
        }
    );
    assert_eq!(
        encode_serverbound(&empty, limits()).map_err(show)?,
        [1, b'k', 1, 0]
    );
    assert_eq!(
        decode_serverbound(1, &[1, b'k', 0, 0], limits()),
        Err(ConfigurationError::TrailingPayload)
    );
    let bytes = vec![7; 5120];
    let packet = ClientboundConfiguration::StoreCookie {
        key: "k",
        payload: &bytes,
    };
    let encoded = encode_clientbound(&packet, limits()).map_err(show)?;
    assert_eq!(&encoded[..4], &[1, b'k', 0x80, 0x28]);
    assert_eq!(
        decode_clientbound(0x0b, &encoded, limits()).map_err(show)?,
        packet
    );
    let too_many = vec![7; 5121];
    assert_eq!(
        encode_clientbound(
            &ClientboundConfiguration::StoreCookie {
                key: "k",
                payload: &too_many
            },
            limits()
        ),
        Err(ConfigurationError::CookieLimit)
    );
    let tighter = ConfigurationLimits {
        maximum_cookie_bytes: 5119,
        ..limits()
    };
    assert_eq!(
        decode_clientbound(0x0b, &encoded, tighter),
        Err(ConfigurationError::CookieLimit)
    );
    let negative = [1, b'k', 1, 0xff, 0xff, 0xff, 0xff, 0x0f];
    assert_eq!(
        decode_serverbound(1, &negative, limits()),
        Err(ConfigurationError::Wire(WireError::NegativeLength))
    );
    Ok(())
}

#[test]
fn custom_payload_borrows_unprefixed_rest_and_enforces_independent_rest_cap() -> Result<(), String>
{
    let input = [1, b'x', 0, 0xff, 0x80];
    let sb = decode_serverbound(2, &input, limits()).map_err(show)?;
    let cb = decode_clientbound(1, &input, limits()).map_err(show)?;
    match sb {
        ServerboundConfiguration::CustomPayload {
            identifier,
            payload,
        } => {
            assert_eq!(identifier, "x");
            assert_eq!(payload, &input[2..]);
            assert_eq!(payload.as_ptr(), input[2..].as_ptr());
        }
        other => return Err(show(other)),
    }
    assert_eq!(encode_serverbound(&sb, limits()).map_err(show)?, input);
    assert_eq!(encode_clientbound(&cb, limits()).map_err(show)?, input);
    let tighter = ConfigurationLimits {
        maximum_rest_bytes: 2,
        ..limits()
    };
    assert_eq!(
        decode_serverbound(2, &input, tighter),
        Err(ConfigurationError::RestLimit)
    );
    assert_eq!(
        encode_clientbound(&cb, tighter),
        Err(ConfigurationError::RestLimit)
    );
    // The codec promises framing only, not Identifier grammar or payload interpretation.
    assert!(decode_serverbound(2, &[1, b'!'], limits()).is_ok());
    Ok(())
}

#[test]
fn identifier_lists_preserve_order_duplicates_and_bounded_borrowed_descriptors()
-> Result<(), String> {
    let input = [3, 1, b'a', 1, b'a', 1, b'b'];
    let list = Identifiers::from_encoded(&input, 3).map_err(show)?;
    assert_eq!(list.iter().collect::<Vec<_>>(), ["a", "a", "b"]);
    assert_eq!(list.len(), 3);
    let first = list.iter().next().ok_or("missing identifier")?;
    assert_eq!(first.as_ptr(), input[2..].as_ptr());
    for (id, packet) in [
        (0x0a, ClientboundConfiguration::PostEffects(list)),
        (0x0d, ClientboundConfiguration::Features(list)),
    ] {
        assert_eq!(
            decode_clientbound(id, &input, limits()).map_err(show)?,
            packet
        );
        assert_eq!(encode_clientbound(&packet, limits()).map_err(show)?, input);
        assert_eq!(
            encode_clientbound(
                &packet,
                ConfigurationLimits {
                    maximum_list_entries: 2,
                    ..limits()
                }
            ),
            Err(ConfigurationError::ListLimit)
        );
    }
    assert_eq!(
        Identifiers::from_encoded(&[0xff, 0xff, 0xff, 0xff, 0x0f], 256),
        Err(ConfigurationError::Wire(WireError::NegativeLength))
    );
    assert_eq!(
        Identifiers::from_encoded(&[0, 1], 256),
        Err(ConfigurationError::TrailingPayload)
    );
    let mut full = vec![0x80, 2];
    full.extend_from_slice(&[0; 256]);
    assert_eq!(
        Identifiers::from_encoded(&full, 256).map_err(show)?.len(),
        256
    );
    let mut over = vec![0x81, 2];
    over.extend_from_slice(&[0; 257]);
    assert_eq!(
        Identifiers::from_encoded(&over, 256),
        Err(ConfigurationError::ListLimit)
    );
    assert_eq!(
        Identifiers::from_encoded(&[0], 257),
        Err(ConfigurationError::InvalidLimits)
    );
    Ok(())
}

#[test]
fn known_pack_tuple_order_and_sixty_four_bound_are_explicit() -> Result<(), String> {
    let input = [1, 1, b'n', 1, b'i', 1, b'v'];
    let packs = KnownPacks::from_encoded(&input, 64).map_err(show)?;
    assert_eq!(
        packs.iter().collect::<Vec<_>>(),
        [KnownPack {
            namespace: "n",
            id: "i",
            version: "v"
        }]
    );
    let sb = ServerboundConfiguration::KnownPacks(packs);
    let cb = ClientboundConfiguration::KnownPacks(packs);
    assert_eq!(decode_serverbound(7, &input, limits()).map_err(show)?, sb);
    assert_eq!(
        decode_clientbound(0x0f, &input, limits()).map_err(show)?,
        cb
    );
    assert_eq!(encode_serverbound(&sb, limits()).map_err(show)?, input);
    assert_eq!(encode_clientbound(&cb, limits()).map_err(show)?, input);
    let mut full = vec![64];
    full.extend_from_slice(&[0; 64 * 3]);
    assert_eq!(KnownPacks::from_encoded(&full, 64).map_err(show)?.len(), 64);
    let mut over = vec![65];
    over.extend_from_slice(&[0; 65 * 3]);
    assert_eq!(
        KnownPacks::from_encoded(&over, 64),
        Err(ConfigurationError::ListLimit)
    );
    assert_eq!(
        decode_serverbound(
            7,
            &input,
            ConfigurationLimits {
                maximum_list_entries: 0,
                ..limits()
            }
        ),
        Err(ConfigurationError::ListLimit)
    );
    assert_eq!(
        KnownPacks::from_encoded(&input[..6], 64),
        Err(ConfigurationError::Wire(WireError::Incomplete))
    );
    assert_eq!(
        KnownPacks::from_encoded(&[0], 65),
        Err(ConfigurationError::InvalidLimits)
    );
    Ok(())
}

#[test]
fn resource_pack_result_uuid_bytes_and_all_reported_status_values_are_exact() -> Result<(), String>
{
    let id: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    for status in 0..=7 {
        let mut payload = id.to_vec();
        payload.push(status);
        let packet = ServerboundConfiguration::ResourcePackResult {
            id,
            status: i32::from(status),
        };
        assert_eq!(
            decode_serverbound(6, &payload, limits()).map_err(show)?,
            packet
        );
        assert_eq!(
            encode_serverbound(&packet, limits()).map_err(show)?,
            payload
        );
    }
    let mut invalid = id.to_vec();
    invalid.push(8);
    assert_eq!(
        decode_serverbound(6, &invalid, limits()),
        Err(ConfigurationError::InvalidEnum)
    );
    assert_eq!(
        encode_serverbound(
            &ServerboundConfiguration::ResourcePackResult { id, status: -1 },
            limits()
        ),
        Err(ConfigurationError::InvalidEnum)
    );
    assert_eq!(
        decode_serverbound(6, &id[..15], limits()),
        Err(ConfigurationError::Wire(WireError::Incomplete))
    );
    Ok(())
}

#[test]
fn transfer_and_conduct_string_caps_do_not_imply_endpoint_or_consent_trust() -> Result<(), String> {
    let literal = [1, b'h', 0xff, 0xff, 0xff, 0xff, 0x0f];
    let packet = ClientboundConfiguration::Transfer {
        host: "h",
        port: -1,
    };
    assert_eq!(
        decode_clientbound(0x0c, &literal, limits()).map_err(show)?,
        packet
    );
    assert_eq!(
        encode_clientbound(&packet, limits()).map_err(show)?,
        literal
    );
    let wide = "x".repeat(32767);
    let mut input = Vec::new();
    text(&mut input, &wide);
    assert_eq!(&input[..3], &[0xff, 0xff, 1]);
    let packet = ClientboundConfiguration::Conduct { text: &wide };
    assert_eq!(
        decode_clientbound(0x14, &input, limits()).map_err(show)?,
        packet
    );
    assert_eq!(encode_clientbound(&packet, limits()).map_err(show)?, input);
    let over = "x".repeat(32768);
    assert_eq!(
        encode_clientbound(&ClientboundConfiguration::Conduct { text: &over }, limits()),
        Err(ConfigurationError::StringLimit)
    );
    let mut supplementary = Vec::new();
    text(&mut supplementary, &"\u{1f600}".repeat(16384));
    assert_eq!(
        decode_clientbound(0x14, &supplementary, limits()),
        Err(ConfigurationError::Wire(WireError::LimitExceeded))
    );
    Ok(())
}

#[test]
fn independent_limits_truncation_and_utf16_language_caps_precede_allocation() -> Result<(), String>
{
    assert_eq!(
        ("\u{1f600}".len(), "\u{1f600}".encode_utf16().count()),
        (4, 2)
    );
    for invalid in [
        ConfigurationLimits {
            maximum_payload_bytes: 0,
            ..limits()
        },
        ConfigurationLimits {
            maximum_rest_bytes: 131073,
            ..limits()
        },
        ConfigurationLimits {
            maximum_cookie_bytes: 5121,
            ..limits()
        },
        ConfigurationLimits {
            maximum_list_entries: 257,
            ..limits()
        },
    ] {
        assert_eq!(
            decode_serverbound(3, &[], invalid),
            Err(ConfigurationError::InvalidLimits)
        );
        assert_eq!(
            encode_clientbound(&ClientboundConfiguration::Finish, invalid),
            Err(ConfigurationError::InvalidLimits)
        );
    }
    for end in 0..INFO.len() {
        assert!(decode_serverbound(0, &INFO[..end], limits()).is_err());
    }
    let tiny = ConfigurationLimits {
        maximum_payload_bytes: 13,
        maximum_rest_bytes: 0,
        maximum_cookie_bytes: 0,
        maximum_list_entries: 0,
    };
    assert_eq!(
        decode_serverbound(0, &INFO, tiny),
        Err(ConfigurationError::PayloadLimit)
    );
    let packet = decode_serverbound(0, &INFO, limits()).map_err(show)?;
    assert_eq!(
        encode_serverbound(&packet, tiny),
        Err(ConfigurationError::PayloadLimit)
    );
    let mut exact = Vec::new();
    text(&mut exact, &"\u{1f600}".repeat(8));
    exact.extend_from_slice(&INFO[6..]);
    assert!(decode_serverbound(0, &exact, limits()).is_ok());
    let mut over = Vec::new();
    text(&mut over, &"\u{1f600}".repeat(9));
    over.extend_from_slice(&INFO[6..]);
    assert_eq!(
        decode_serverbound(0, &over, limits()),
        Err(ConfigurationError::Wire(WireError::LimitExceeded))
    );
    let mut invalid = INFO.to_vec();
    invalid[1] = 0xff;
    assert_eq!(
        decode_serverbound(0, &invalid, limits()),
        Err(ConfigurationError::Wire(WireError::InvalidUtf8))
    );
    Ok(())
}
