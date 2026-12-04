//! Public first-party metadata captured Oct18; no account or verification response.
use ironleaf_auth_json_candidate::{discovery::parse_discovery, json::JsonLimits};
const CURRENT: &[u8] = include_bytes!("fixtures/discovery-prod-20261018.json");
const VERIFY: &str = "https://sessionserver.mojang.com/session/minecraft/hasJoined";

#[test]
fn actual_prod_discovery_without_nested_product_and_with_union_endpoints() -> Result<(), String> {
    let selected = parse_discovery(CURRENT, JsonLimits::default()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(selected.uri(), VERIFY);
    Ok(())
}

#[test]
fn current_shape_never_weakens_identity_destination_or_complete_family_checks() -> Result<(), String>
{
    let source = std::str::from_utf8(CURRENT).map_err(|e| e.to_string())?;
    let variants = [
        source.replacen("\"prod\"", "\"stage\"", 1),
        source.replacen("\"minecraft\"", "\"other\"", 1),
        source.replace(VERIFY, "https://untrusted.invalid/hasJoined"),
        source.replace(
            VERIFY,
            "http://sessionserver.mojang.com/session/minecraft/hasJoined",
        ),
        source.replace(
            VERIFY,
            "https://sessionserver.mojang.com:443/session/minecraft/hasJoined",
        ),
        source.replace(
            VERIFY,
            "https://sessionserver.mojang.com/session/minecraft/hasJoined?x=1",
        ),
        // A matching allow-list cannot substitute for the actual verify.uri.
        source.replace(
            &format!("\"uri\" : \"{VERIFY}\""),
            &format!("\"validUris\" : [\"{VERIFY}\"]"),
        ),
        source.replacen(
            "\"discovery\" : {",
            "\"discovery\" : {\"product\":\"other\",",
            1,
        ),
        source.replacen("\"telemetry\"", "\"unexpectedFamily\"", 1),
        source.replacen(
            "\"uri\" : \"https://api.minecraftservices.com/publickeys\"",
            "\"uri\":null",
            1,
        ),
        source.replacen("\"validUris\" : [", "\"unknown\" : [", 1),
        source.replacen(
            "\"environment\" : \"prod\"",
            "\"environment\":\"prod\",\"environment\":\"prod\"",
            1,
        ),
    ];
    for bad in variants {
        assert_ne!(bad, source, "fixture mutation must be effective");
        assert!(parse_discovery(bad.as_bytes(), JsonLimits::default()).is_err());
    }
    Ok(())
}

#[test]
fn current_signaling_is_validated_but_cannot_select_verification() -> Result<(), String> {
    let source = std::str::from_utf8(CURRENT).map_err(|error| error.to_string())?;
    let with_signaling = source.replacen(
        "\"discovery\" : {",
        r#""discovery" : {"signaling":{"endpoints":{"connect":{"uri":"{signalingUri}/example"}}},"#,
        1,
    );
    assert_ne!(with_signaling, source);
    let selected = parse_discovery(with_signaling.as_bytes(), JsonLimits::default())
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(selected.uri(), VERIFY);

    let malformed = with_signaling.replace(
        "\"signaling\":{\"endpoints\":",
        "\"signaling\":{\"invalid\":",
    );
    let substituted = with_signaling.replace(VERIFY, "https://untrusted.invalid/hasJoined");
    for refused in [malformed, substituted] {
        assert_ne!(refused, with_signaling);
        assert!(parse_discovery(refused.as_bytes(), JsonLimits::default()).is_err());
    }
    Ok(())
}
