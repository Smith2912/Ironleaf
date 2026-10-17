//! Original bounded policy fixtures, no discovery/HTTP/service/auth execution.
use ironleaf_java::auth_destination::*;
const URI: &str = "https://sessionserver.mojang.com/session/minecraft/hasJoined";
fn show(e: DestinationError) -> String {
    format!("{e:?}")
}
#[test]
fn only_exact_discovered_selection_is_admitted() -> Result<(), String> {
    let selected = validate_selection("prod", "minecraft", URI).map_err(show)?;
    assert_eq!(selected.uri(), URI);
    for uri in [
        "http://sessionserver.mojang.com/session/minecraft/hasJoined",
        "https://sessionserver.mojang.com:80/session/minecraft/hasJoined",
        "https://sessionserver.mojang.com:443/session/minecraft/hasJoined",
        "https://SESSIONserver.mojang.com/session/minecraft/hasJoined",
        "https://sessionserver.mojang.com/session/minecraft/hasjoined",
        "https://sessionserver.mojang.com/session/minecraft/hasJoined?x=1",
        "https://sessionserver.mojang.com/session/minecraft/hasJoined#x",
        "https://user@sessionserver.mojang.com/session/minecraft/hasJoined",
        "https://%73essionserver.mojang.com/session/minecraft/hasJoined",
        "https://sessionserver.mojang.com.evil.test/session/minecraft/hasJoined",
        " https://sessionserver.mojang.com/session/minecraft/hasJoined",
        "https://sessionserver.mojang.com/session/minecraft/hasJoined/",
    ] {
        assert_eq!(
            validate_selection("prod", "minecraft", uri).err(),
            Some(DestinationError::SelectionMismatch)
        );
    }
    for (environment, product) in [
        ("staging", "minecraft"),
        ("PROD", "minecraft"),
        ("prod", "Minecraft"),
        ("prod", ""),
    ] {
        assert_eq!(
            validate_selection(environment, product, URI).err(),
            Some(DestinationError::SelectionMismatch)
        );
    }
    Ok(())
}
#[test]
fn all_raw_selection_lengths_are_preflighted() -> Result<(), String> {
    let exact = "x".repeat(256);
    let oversized = "x".repeat(257);
    for (environment, product, uri) in [
        (&exact[..], "minecraft", URI),
        ("prod", &exact[..], URI),
        ("prod", "minecraft", &exact[..]),
    ] {
        assert_eq!(
            validate_selection(environment, product, uri).err(),
            Some(DestinationError::SelectionMismatch)
        );
    }
    for (environment, product, uri) in [
        (&oversized[..], "minecraft", URI),
        ("prod", &oversized[..], URI),
        ("prod", "minecraft", &oversized[..]),
    ] {
        assert_eq!(
            validate_selection(environment, product, uri).err(),
            Some(DestinationError::SelectionLimit)
        );
    }
    assert_eq!(
        validate_selection("wrong", "wrong", &oversized).err(),
        Some(DestinationError::SelectionLimit)
    );
    Ok(())
}
#[test]
fn exact_query_order_utf8_space_plus_and_opaque_ip_are_encoded() -> Result<(), String> {
    assert_eq!(
        build_query("a b+c/é", "-80", Some("2001:db8::1 +"), 512).map_err(show)?,
        b"username=a+b%2Bc%2F%C3%A9&serverId=-80&ip=2001%3Adb8%3A%3A1+%2B"
    );
    assert_eq!(
        build_query("a-._*~", "0", None, 512).map_err(show)?,
        b"username=a-._*%7E&serverId=0"
    );
    let exact = build_query("name", "1", Some("not an address"), 512).map_err(show)?;
    assert_eq!(
        build_query("name", "1", Some("not an address"), exact.len()).map_err(show)?,
        exact
    );
    assert_eq!(
        build_query("name", "1", Some("not an address"), exact.len() - 1).err(),
        Some(DestinationError::QueryLimit)
    );
    assert_eq!(
        build_query("a", "1", None, 0).err(),
        Some(DestinationError::QueryLimit)
    );
    assert_eq!(
        build_query("a", "1", None, 513).err(),
        Some(DestinationError::InvalidLimits)
    );
    Ok(())
}
#[test]
fn signed_lowercase_unpadded_digest_policy_accepts_boundaries_and_rejects_shape()
-> Result<(), String> {
    for digest in [
        "0",
        "1",
        "80",
        "-1",
        "-80",
        &"f".repeat(40),
        &format!("-{}", "f".repeat(40)),
    ] {
        assert!(build_query("a", digest, None, 512).is_ok());
    }
    for digest in [
        "",
        "-",
        "-0",
        "00",
        "01",
        "-01",
        "+1",
        "A",
        "0x1",
        "g",
        " 1",
        "1\n",
        &"f".repeat(41),
        &format!("-{}", "f".repeat(41)),
    ] {
        assert_eq!(
            build_query("a", digest, None, 512).err(),
            Some(DestinationError::Digest)
        );
    }
    Ok(())
}
#[test]
fn name_units_bytes_and_opaque_ip_limits_are_independent() -> Result<(), String> {
    let name = "\u{1f600}".repeat(8);
    assert!(build_query(&name, "1", None, 512).is_ok());
    let triple = "中".repeat(16);
    assert!(build_query(&triple, "1", None, 512).is_ok());
    for name in [
        "".to_string(),
        "a".repeat(17),
        "\u{1f600}".repeat(9),
        "x".repeat(49),
    ] {
        assert_eq!(
            build_query(&name, "1", None, 512).err(),
            Some(DestinationError::NameLimit)
        );
    }
    let exact = "x".repeat(64);
    assert!(build_query("a", "1", Some(&exact), 512).is_ok());
    for ip in ["".to_string(), "x".repeat(65)] {
        assert_eq!(
            build_query("a", "1", Some(&ip), 512).err(),
            Some(DestinationError::IpLimit)
        );
    }
    Ok(())
}
