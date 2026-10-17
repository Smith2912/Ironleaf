//! Original literal26.3 settings vectors; no client, socket or account activity.
use ironleaf_java::{configuration::*, play_settings};

const INFO: [u8; 14] = [5, b'e', b'n', b'_', b'u', b's', 8, 2, 1, 127, 1, 0, 1, 2];

#[test]
fn play_settings_includes_particles_and_matches_configuration_body()
-> Result<(), ConfigurationError> {
    let info = play_settings::decode(&INFO)?;
    assert_eq!(info.language, "en_us");
    assert_eq!(info.view_distance, 8);
    assert_eq!(info.chat_visibility, 2);
    assert!(info.chat_colors);
    assert_eq!(info.model_customization, 127);
    assert_eq!(info.main_hand, 1);
    assert!(!info.text_filtering);
    assert!(info.allows_listing);
    assert_eq!(info.particles, 2);
    let limits = ConfigurationLimits {
        maximum_payload_bytes: 96,
        maximum_rest_bytes: 0,
        maximum_cookie_bytes: 0,
        maximum_list_entries: 0,
    };
    assert_eq!(
        decode_serverbound(0, &INFO, limits)?,
        ServerboundConfiguration::ClientInformation(info)
    );
    for size in 0..INFO.len() {
        assert!(play_settings::decode(&INFO[..size]).is_err());
    }
    let mut extra = INFO.to_vec();
    extra.push(0);
    assert_eq!(
        play_settings::decode(&extra),
        Err(ConfigurationError::TrailingPayload)
    );
    Ok(())
}

#[test]
fn play_settings_rejects_invalid_enums_and_preserves_existing_scalar_policy()
-> Result<(), ConfigurationError> {
    for index in [7, 10, 13] {
        let mut invalid = INFO;
        invalid[index] = 3;
        assert_eq!(
            play_settings::decode(&invalid),
            Err(ConfigurationError::InvalidEnum)
        );
        let mut negative = INFO.to_vec();
        negative.splice(index..=index, [255, 255, 255, 255, 15]);
        assert_eq!(
            play_settings::decode(&negative),
            Err(ConfigurationError::InvalidEnum)
        );
    }
    let mut noncanonical_bool = INFO;
    noncanonical_bool[8] = 255;
    noncanonical_bool[11] = 128;
    noncanonical_bool[12] = 2;
    let info = play_settings::decode(&noncanonical_bool)?;
    assert!(info.chat_colors && info.text_filtering && info.allows_listing);
    let mut signed = INFO;
    signed[6] = 128;
    assert_eq!(play_settings::decode(&signed)?.view_distance, -128);
    Ok(())
}

#[test]
fn play_settings_bounds_utf16_and_utf8_without_allocating_owned_preferences()
-> Result<(), ConfigurationError> {
    for (language, accepted) in [
        ("abcdefghijklmnop".to_owned(), true),
        ("abcdefghijklmnopq".to_owned(), false),
        ("😀".repeat(8), true),
        ("😀".repeat(9), false),
    ] {
        let mut body = vec![language.len() as u8];
        body.extend(language.as_bytes());
        body.extend_from_slice(&INFO[6..]);
        assert_eq!(play_settings::decode(&body).is_ok(), accepted);
    }
    let mut invalid_utf8 = INFO;
    invalid_utf8[1] = 255;
    assert!(play_settings::decode(&invalid_utf8).is_err());
    assert_eq!(
        play_settings::decode(&[0; 97]),
        Err(ConfigurationError::PayloadLimit)
    );
    Ok(())
}
