//! Original offline fixtures; no service response or Gson compatibility proof.
use ironleaf_auth_json_candidate::{
    CandidateError,
    binding::{BindingError, ConnectionOwner},
    discovery::parse_discovery,
    json::{self, JsonError, JsonLimits},
    profile::{ProfileAction, parse_profile},
};
use std::time::{Duration, Instant};
const URI: &str = "https://sessionserver.mojang.com/session/minecraft/hasJoined";
fn profile(id: &str) -> String {
    format!(r#"{{"id":"{id}","properties":null,"profileActions":[]}}"#)
}
fn discovery(uri: &str) -> String {
    format!(
        r#"{{"environment":"prod","product":"minecraft","discovery":{{"product":"minecraft","authentication":{{"endpoints":{{}}}},"session":{{"endpoints":{{"verify":{{"uri":"{uri}","validUris":[]}}}}}},"player":{{"endpoints":{{}}}},"profiles":{{"endpoints":{{}}}},"telemetry":{{"endpoints":{{}}}}}}}}"#
    )
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
#[test]
fn discovery_requires_complete_shapes_and_exact_selection() -> Result<(), String> {
    let original = discovery(URI);
    assert_eq!(
        parse_discovery(original.as_bytes(), JsonLimits::default())
            .map_err(show)?
            .uri(),
        URI
    );
    for bad in [
        original.replace("prod\"", "stage\""),
        original.replacen("minecraft", "other", 1),
        original.replace(
            "\"discovery\":{\"product\":\"minecraft\"",
            "\"discovery\":{\"product\":\"other\"",
        ),
        original.replace("\"validUris\":[]", "\"validUris\":null"),
        original.replace("\"validUris\":[]", "\"validUris\":[0]"),
        original.replace(
            "\"telemetry\":{\"endpoints\":{}}",
            "\"extra\":{\"endpoints\":{}}",
        ),
        original.replace("\"validUris\":[]", "\"validUris\":[],\"extra\":0"),
    ] {
        assert!(parse_discovery(bad.as_bytes(), JsonLimits::default()).is_err());
    }
    for uri in [
        "http://sessionserver.mojang.com/session/minecraft/hasJoined",
        "https://sessionserver.mojang.com:443/session/minecraft/hasJoined",
        "https://sessionserver.mojang.com/session/minecraft/hasJoined?x=1",
        "https://other.invalid/",
    ] {
        assert!(matches!(
            parse_discovery(discovery(uri).as_bytes(), JsonLimits::default()),
            Err(CandidateError::Selection)
        ));
    }
    // The allow-list is not a fallback selection route.
    let override_list = discovery("https://other.invalid/")
        .replace("\"validUris\":[]", &format!("\"validUris\":[\"{URI}\"]"));
    assert!(matches!(
        parse_discovery(override_list.as_bytes(), JsonLimits::default()),
        Err(CandidateError::Selection)
    ));
    Ok(())
}
#[test]
fn profile_requires_fields_and_optional_name_is_metadata() -> Result<(), String> {
    let original = profile("01234567-89ab-cdef-0123-456789abcdef");
    assert_eq!(
        parse_profile(original.as_bytes(), JsonLimits::default())
            .map_err(show)?
            .uuid(),
        [
            1, 35, 69, 103, 137, 171, 205, 239, 1, 35, 69, 103, 137, 171, 205, 239
        ]
    );
    for bad in [
        original.replace("\"profileActions\":[]", "\"profileActions\":null"),
        original.replace("\"profileActions\":[]", "\"profileActions\":[\"OTHER\"]"),
        original.replace("\"properties\":null,", ""),
        original.replace(
            "\"id\":\"01234567-89ab-cdef-0123-456789abcdef\"",
            "\"id\":null",
        ),
    ] {
        assert!(parse_profile(bad.as_bytes(), JsonLimits::default()).is_err());
    }
    assert!(parse_profile(b"null", JsonLimits::default()).is_err());
    Ok(())
}
#[test]
fn uuid_spelling_is_strict_original_policy_not_uuid_version_validation() -> Result<(), String> {
    for (text, expected) in [
        ("00000000-0000-0000-0000-000000000000", [0; 16]),
        ("ffffffff-ffff-ffff-ffff-ffffffffffff", [255; 16]),
    ] {
        assert_eq!(
            parse_profile(profile(text).as_bytes(), JsonLimits::default())
                .map_err(show)?
                .uuid(),
            expected
        );
    }
    for bad in [
        "FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF",
        "0000000000000000000000000000000",
        "00000000_0000-0000-0000-000000000000",
        "g0000000-0000-0000-0000-000000000000",
        "0",
    ] {
        assert!(matches!(
            parse_profile(profile(bad).as_bytes(), JsonLimits::default()),
            Err(CandidateError::Uuid)
        ));
    }
    Ok(())
}
#[test]
fn grammar_consumes_all_and_rejects_decoded_duplicate_aliases() -> Result<(), String> {
    for valid in [
        "null",
        " true\r\n",
        "false",
        "-0",
        "1.25e-2",
        "[0,{},[],true,null]",
        r#"{"x":{"x":0},"y":1}"#,
    ] {
        json::parse(valid.as_bytes(), JsonLimits::default()).map_err(show)?;
    }
    for bad in [
        "",
        "01",
        "-",
        "1.",
        "1e",
        "+1",
        "NaN",
        "[0,]",
        "{\"x\":0,}",
        "null false",
        "[true false]",
        "\u{000b}null",
    ] {
        assert!(json::parse(bad.as_bytes(), JsonLimits::default()).is_err());
    }
    for duplicate in [
        r#"{"id":0,"\u0069d":1}"#,
        r#"{"nested":{"a":0,"a":1}}"#,
        r#"{"😀":0,"\ud83d\ude00":1}"#,
    ] {
        assert!(matches!(
            json::parse(duplicate.as_bytes(), JsonLimits::default()),
            Err(JsonError::DuplicateKey)
        ));
    }
    let parsed = json::parse(br#""private-content""#, JsonLimits::default()).map_err(show)?;
    assert_eq!(format!("{parsed:?}"), "Document { content: [redacted] }");
    Ok(())
}
#[test]
fn utf8_escapes_surrogates_and_decoded_byte_caps_are_checked() -> Result<(), String> {
    for valid in [
        r#""\ud83d\ude00""#,
        r#""\u0000\b\f\n\r\t\/\\\"""#,
        "\"é😀\"",
    ] {
        json::parse(valid.as_bytes(), JsonLimits::default()).map_err(show)?;
    }
    for bad in [
        r#""\ud800""#,
        r#""\ud800\u0000""#,
        r#""\udc00""#,
        r#""\u00xz""#,
        r#""\x""#,
        "\"raw\ncontrol\"",
    ] {
        assert!(matches!(
            json::parse(bad.as_bytes(), JsonLimits::default()),
            Err(JsonError::Syntax)
        ));
    }
    assert!(matches!(
        json::parse(&[b'"', 0xff, b'"'], JsonLimits::default()),
        Err(JsonError::Utf8)
    ));
    let limits = JsonLimits {
        decoded: 4,
        string: 4,
        ..JsonLimits::default()
    };
    json::parse(br#""\ud83d\ude00""#, limits).map_err(show)?;
    assert!(matches!(
        json::parse(
            br#""\ud83d\ude00""#,
            JsonLimits {
                string: 3,
                ..limits
            }
        ),
        Err(JsonError::StringLimit)
    ));
    Ok(())
}
#[test]
fn independent_exact_limits_and_comparison_work_fail_closed() -> Result<(), String> {
    let exact = JsonLimits {
        input: 5,
        depth: 1,
        tokens: 1,
        decoded: 3,
        string: 3,
        comparisons: 0,
    };
    json::parse(br#""abc""#, exact).map_err(show)?;
    for limits in [
        JsonLimits { input: 4, ..exact },
        JsonLimits { depth: 0, ..exact },
        JsonLimits { tokens: 0, ..exact },
        JsonLimits {
            decoded: 2,
            ..exact
        },
        JsonLimits { string: 2, ..exact },
    ] {
        assert!(json::parse(br#""abc""#, limits).is_err());
    }
    json::parse(
        b"[[0]]",
        JsonLimits {
            depth: 3,
            tokens: 3,
            ..JsonLimits::default()
        },
    )
    .map_err(show)?;
    assert!(matches!(
        json::parse(
            b"[[0]]",
            JsonLimits {
                depth: 2,
                ..JsonLimits::default()
            }
        ),
        Err(JsonError::Depth)
    ));
    let object = br#"{"a":0,"b":0}"#;
    json::parse(
        object,
        JsonLimits {
            tokens: 5,
            decoded: 2,
            string: 1,
            comparisons: 2,
            ..JsonLimits::default()
        },
    )
    .map_err(show)?;
    assert!(matches!(
        json::parse(
            object,
            JsonLimits {
                tokens: 4,
                ..JsonLimits::default()
            }
        ),
        Err(JsonError::Tokens)
    ));
    assert!(matches!(
        json::parse(
            object,
            JsonLimits {
                comparisons: 1,
                ..JsonLimits::default()
            }
        ),
        Err(JsonError::WorkLimit)
    ));
    Ok(())
}
#[test]
fn hard_limits_cannot_be_relaxed_by_caller() {
    let baseline = JsonLimits::default();
    for limits in [
        JsonLimits {
            input: 65_537,
            ..baseline
        },
        JsonLimits {
            depth: 17,
            ..baseline
        },
        JsonLimits {
            tokens: 513,
            ..baseline
        },
        JsonLimits {
            decoded: 8193,
            ..baseline
        },
        JsonLimits {
            string: 4097,
            ..baseline
        },
        JsonLimits {
            comparisons: 1_048_577,
            ..baseline
        },
    ] {
        assert!(matches!(
            json::parse(b"null", limits),
            Err(JsonError::InvalidLimits)
        ));
    }
    assert!(matches!(
        json::parse(&vec![b' '; 65_537], baseline),
        Err(JsonError::InputLimit)
    ));
}
#[test]
fn one_shot_burned_requests_keep_independent_names_and_returned_uuid() -> Result<(), String> {
    let body = profile("ffffffff-ffff-ffff-ffff-ffffffffffff");
    let mut first = ConnectionOwner::new();
    let mut second = ConnectionOwner::new();
    let deadline = || Instant::now() + Duration::from_secs(2);
    {
        let canceled = first.start("Discard", deadline()).map_err(show)?;
        assert_eq!(canceled.attempt(), 1);
    }
    {
        let bound = first
            .start("First", deadline())
            .map_err(show)?
            .finish(body.as_bytes(), JsonLimits::default())
            .map_err(show)?;
        let other = second
            .start("Second", deadline())
            .map_err(show)?
            .finish(body.as_bytes(), JsonLimits::default())
            .map_err(show)?;
        assert_eq!(bound.attempt(), 2);
        assert_eq!(other.attempt(), 1);
        assert_eq!(bound.requested_name().map_err(show)?, "First");
        assert_eq!(other.requested_name().map_err(show)?, "Second");
        assert_eq!(bound.uuid().map_err(show)?, other.uuid().map_err(show)?);
        assert_eq!(format!("{bound:?}"), "BoundProfile { content: [redacted] }");
    }
    assert_eq!(first.attempts(), 2);
    first.reconnect().map_err(show)?;
    assert_eq!(first.generation(), 2);
    assert_eq!(first.attempts(), 0);
    let malformed = first.start("First", deadline()).map_err(show)?;
    assert!(matches!(
        malformed.finish(b"{}", JsonLimits::default()),
        Err(BindingError::Candidate(_))
    ));
    assert_eq!(first.attempts(), 1);
    Ok(())
}
#[test]
fn rejected_start_preserves_owner_and_name_caps_use_utf16() -> Result<(), String> {
    let mut owner = ConnectionOwner::new();
    for name in ["".to_owned(), "a".repeat(17), "😀".repeat(9)] {
        assert!(matches!(
            owner.start(&name, Instant::now() + Duration::from_secs(2)),
            Err(BindingError::Name)
        ));
    }
    assert!(matches!(
        owner.start("Valid", Instant::now()),
        Err(BindingError::Deadline)
    ));
    assert!(matches!(
        owner.start("Valid", Instant::now() + Duration::from_secs(11)),
        Err(BindingError::Deadline)
    ));
    assert_eq!(owner.attempts(), 0);
    assert_eq!(owner.generation(), 1);
    for name in ["中".repeat(16), "😀".repeat(8)] {
        let guard = owner
            .start(&name, Instant::now() + Duration::from_secs(2))
            .map_err(show)?;
        assert_eq!(guard.generation(), 1);
    }
    assert_eq!(owner.attempts(), 2);
    Ok(())
}

fn profile_parts(properties: &str, actions: &str, name: Option<&str>) -> String {
    let name = name.map_or(String::new(), |name| format!(r#", "name":"{name}""#));
    format!(
        r#"{{"id":"0123456789abcdef0123456789abcdef","properties":{properties},"profileActions":{actions}{name}}}"#
    )
}
#[test]
fn both_property_forms_preserve_order_repeated_names_and_unverified_signatures()
-> Result<(), String> {
    for empty in ["null", "{}", "[]", r#"{"textures":[]}"#] {
        let p = parse_profile(
            profile_parts(empty, "[]", None).as_bytes(),
            JsonLimits::default(),
        )
        .map_err(show)?;
        assert!(p.properties().is_empty() && p.actions().is_empty());
        assert!(p.returned_name().is_none());
        assert_eq!(
            p.uuid(),
            [
                1, 35, 69, 103, 137, 171, 205, 239, 1, 35, 69, 103, 137, 171, 205, 239
            ]
        );
    }
    let object = r#"{"textures":["first","second"],"other":["third"]}"#;
    let array = r#"[{"name":"textures","value":"first"},{"name":"textures","value":"second","signature":"not-verified"},{"name":"other","value":"third"}]"#;
    for (raw, signed) in [(object, false), (array, true)] {
        let p = parse_profile(
            profile_parts(raw, "[]", Some("Other")).as_bytes(),
            JsonLimits::default(),
        )
        .map_err(show)?;
        assert_eq!(p.returned_name(), Some("Other"));
        assert_eq!(p.properties().len(), 3);
        for (entry, (name, value)) in p.properties().iter().zip([
            ("textures", "first"),
            ("textures", "second"),
            ("other", "third"),
        ]) {
            assert_eq!((entry.name(), entry.value()), (name, value));
            assert_eq!(
                format!("{entry:?}"),
                "ProfileProperty { content: [redacted] }"
            );
        }
        assert_eq!(p.properties()[0].signature(), None);
        assert_eq!(
            p.properties()[1].signature(),
            signed.then_some("not-verified")
        );
        assert_eq!(format!("{p:?}"), "ParsedProfile { content: [redacted] }");
    }
    Ok(())
}
#[test]
fn known_actions_are_retained_without_ban_and_duplicates_preserve_order() -> Result<(), String> {
    let raw = r#"[{"type":"USING_BANNED_SKIN"},{"type":"FORCED_NAME_CHANGE"},{"type":"USING_BANNED_SKIN"}]"#;
    let p = parse_profile(
        profile_parts("null", raw, None).as_bytes(),
        JsonLimits::default(),
    )
    .map_err(show)?;
    assert_eq!(
        p.actions(),
        &[
            ProfileAction::UsingBannedSkin,
            ProfileAction::ForcedNameChange,
            ProfileAction::UsingBannedSkin
        ]
    );
    let repeated = r#"{"type":"FORCED_NAME_CHANGE"}"#;
    for (count, accepted) in [(16, true), (17, false)] {
        let raw = format!("[{}]", vec![repeated; count].join(","));
        let result = parse_profile(
            profile_parts("null", &raw, None).as_bytes(),
            JsonLimits::default(),
        );
        assert_eq!(result.is_ok(), accepted);
        if let Ok(p) = result {
            assert_eq!(p.actions().len(), count);
        }
    }
    Ok(())
}
#[test]
fn property_entry_and_string_caps_include_utf16_boundaries() -> Result<(), String> {
    for (count, accepted) in [(16, true), (17, false)] {
        let raw = format!("[{}]", vec![r#"{"name":"x","value":"v"}"#; count].join(","));
        assert_eq!(
            parse_profile(
                profile_parts(&raw, "[]", None).as_bytes(),
                JsonLimits::default()
            )
            .is_ok(),
            accepted
        );
    }
    for (name, value, signature, accepted) in [
        ("n".repeat(64), "v".repeat(4096), "s".repeat(1024), true),
        ("n".repeat(65), "v".into(), "s".into(), false),
        ("😀".repeat(32), "v".into(), "😀".repeat(512), true),
        ("😀".repeat(33), "v".into(), "s".into(), false),
        ("n".into(), "v".repeat(4097), "s".into(), false),
        ("n".into(), "v".into(), "s".repeat(1025), false),
        ("n".into(), "v".into(), "😀".repeat(513), false),
    ] {
        let raw = format!(r#"[{{"name":"{name}","value":"{value}","signature":"{signature}"}}]"#);
        assert_eq!(
            parse_profile(
                profile_parts(&raw, "[]", None).as_bytes(),
                JsonLimits::default()
            )
            .is_ok(),
            accepted
        );
    }
    let long_name = "n".repeat(65);
    let object = format!(r#"{{"{long_name}":[]}}"#);
    assert!(
        parse_profile(
            profile_parts(&object, "[]", None).as_bytes(),
            JsonLimits::default()
        )
        .is_err()
    );
    for (name, accepted) in [
        ("n".repeat(16), true),
        ("n".repeat(17), false),
        ("😀".repeat(8), true),
        ("😀".repeat(9), false),
        (String::new(), false),
    ] {
        assert_eq!(
            parse_profile(
                profile_parts("null", "[]", Some(&name)).as_bytes(),
                JsonLimits::default()
            )
            .is_ok(),
            accepted
        );
    }
    Ok(())
}
#[test]
fn strict_property_and_action_shape_refusals_do_not_guess_gson_coercion() -> Result<(), String> {
    for raw in [
        "true",
        r#"{"x":"v"}"#,
        r#"{"x":[0]}"#,
        r#"[null]"#,
        r#"["x"]"#,
        r#"[{}]"#,
        r#"[{"name":"x"}]"#,
        r#"[{"name":0,"value":"v"}]"#,
        r#"[{"name":"x","value":null}]"#,
        r#"[{"name":"x","value":"v","signature":null}]"#,
        r#"[{"name":"x","value":"v","signature":0}]"#,
        r#"[{"name":"x","value":"v","extra":0}]"#,
        r#"[{"name":"x","na\u006de":"y","value":"v"}]"#,
        r#"{"x":[],"\u0078":[]}"#,
    ] {
        assert!(
            parse_profile(
                profile_parts(raw, "[]", None).as_bytes(),
                JsonLimits::default()
            )
            .is_err()
        );
    }
    for raw in [
        "null",
        r#"[0]"#,
        r#"[{}]"#,
        r#"[{"type":null}]"#,
        r#"[{"type":"OTHER"}]"#,
        r#"[{"type":"FORCED_NAME_CHANGE","extra":0}]"#,
        r#"[{"type":"FORCED_NAME_CHANGE","t\u0079pe":"USING_BANNED_SKIN"}]"#,
    ] {
        assert!(
            parse_profile(
                profile_parts("null", raw, None).as_bytes(),
                JsonLimits::default()
            )
            .is_err()
        );
    }
    Ok(())
}
#[test]
fn profile_caps_full_consumption_and_compact_uuid_remain_strict() -> Result<(), String> {
    let valid = profile_parts(
        r#"[{"name":"x","value":"\u0061"}]"#,
        r#"[{"type":"USING_BANNED_SKIN"}]"#,
        None,
    );
    let parsed = parse_profile(valid.as_bytes(), JsonLimits::default()).map_err(show)?;
    assert_eq!(parsed.properties()[0].value(), "a");
    for len in 0..valid.len() {
        assert!(parse_profile(&valid.as_bytes()[..len], JsonLimits::default()).is_err());
    }
    assert!(parse_profile(format!("{valid} false").as_bytes(), JsonLimits::default()).is_err());
    assert!(
        parse_profile(
            valid
                .replace(
                    "0123456789abcdef0123456789abcdef",
                    "0123456789ABCDEF0123456789ABCDEF"
                )
                .as_bytes(),
            JsonLimits::default()
        )
        .is_err()
    );
    let limits = JsonLimits {
        decoded: 1,
        ..JsonLimits::default()
    };
    assert!(matches!(
        parse_profile(valid.as_bytes(), limits),
        Err(CandidateError::Json(JsonError::DecodedLimit))
    ));
    let limits = JsonLimits {
        comparisons: 0,
        ..JsonLimits::default()
    };
    assert!(matches!(
        parse_profile(valid.as_bytes(), limits),
        Err(CandidateError::Json(JsonError::WorkLimit))
    ));
    let raw = format!(
        r#"[{{"name":"x","value":"{}"}},{{"name":"y","value":"{}"}}]"#,
        "a".repeat(4096),
        "b".repeat(4096)
    );
    assert!(matches!(
        parse_profile(
            profile_parts(&raw, "[]", None).as_bytes(),
            JsonLimits::default()
        ),
        Err(CandidateError::Json(JsonError::DecodedLimit))
    ));
    Ok(())
}

#[test]
fn returned_name_match_is_strict_policy_and_profile_metadata_is_not_a_grant() -> Result<(), String>
{
    let mut owner = ConnectionOwner::new();
    let input = br#"{"id":"0123456789abcdef0123456789abcdef","name":"First","properties":[{"name":"textures","value":"synthetic","signature":"unverified"}],"profileActions":[{"type":"USING_BANNED_SKIN"}]}"#;
    {
        let bound = owner
            .start("First", Instant::now() + Duration::from_secs(2))
            .map_err(show)?
            .finish(input, JsonLimits::default())
            .map_err(show)?;
        assert_eq!(bound.returned_name().map_err(show)?, Some("First"));
        assert_eq!(
            bound.properties().map_err(show)?[0].signature(),
            Some("unverified")
        );
        assert_eq!(
            bound.actions().map_err(show)?,
            [ProfileAction::UsingBannedSkin]
        );
    }
    for name in ["first", "Other"] {
        let request = owner
            .start(name, Instant::now() + Duration::from_secs(2))
            .map_err(show)?;
        assert!(matches!(
            request.finish(input, JsonLimits::default()),
            Err(BindingError::Name)
        ));
    }
    assert_eq!(owner.attempts(), 3);
    Ok(())
}
