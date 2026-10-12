use ironleaf_server_config::{Admission, ConfigError, Limits, PlayerUuid, parse};
use std::path::Path;

const BASE: [&str; 6] = [
    "--bind",
    "127.0.0.1",
    "--port",
    "25565",
    "--fresh-world-root",
    "/owned/playtest-fresh",
];
const UUID: &str = "12345678-1234-5678-9abc-def012345678";

#[test]
fn explicit_settings_remain_closed_and_allowlist_is_only_membership() -> Result<(), ConfigError> {
    let config = parse(&BASE)?;
    assert_eq!(config.admission(), Admission::Closed);
    assert_eq!(config.bind().to_string(), "127.0.0.1:25565");
    assert_eq!(config.limits(), Limits::default());
    assert!(config.allowlist().is_empty());
    assert!(!config.contains_player(PlayerUuid::parse(UUID)?));
    let mut args = BASE.to_vec();
    args.extend(["--allow-uuid", UUID]);
    let populated = parse(&args)?;
    assert!(populated.contains_player(PlayerUuid::parse(UUID)?));
    assert_eq!(populated.admission(), Admission::Closed);
    let summary = format!("{populated:?}");
    assert!(!summary.contains(UUID));
    assert!(!summary.contains("playtest-fresh"));
    Ok(())
}

#[test]
fn explicit_network_settings_and_no_enable_option() -> Result<(), ConfigError> {
    for address in ["::1", "0.0.0.0", "192.0.2.1"] {
        let mut args = BASE;
        args[1] = address;
        assert_eq!(parse(&args)?.admission(), Admission::Closed);
    }
    for address in ["localhost", "127.0.0.1:25565", ""] {
        let mut args = BASE;
        args[1] = address;
        assert_eq!(parse(&args), Err(ConfigError::InvalidBind));
    }
    for port in ["0", "65536", "-1", "+1", "1.0", "", "18446744073709551616"] {
        let mut args = BASE;
        args[3] = port;
        assert_eq!(parse(&args), Err(ConfigError::InvalidPort));
    }
    assert_eq!(parse(&[]), Err(ConfigError::MissingField));
    assert_eq!(parse(&BASE[..5]), Err(ConfigError::MissingValue));
    for flag in ["--admission", "--gameplay", "--offline", "--bind=127.0.0.1"] {
        let mut args = BASE.to_vec();
        args.extend([flag, "true"]);
        assert_eq!(parse(&args), Err(ConfigError::UnknownFlag));
    }
    let mut args = BASE.to_vec();
    args.extend(["--port", "25566"]);
    assert_eq!(parse(&args), Err(ConfigError::DuplicateFlag));
    Ok(())
}

#[test]
fn roots_are_absolute_separate_and_lexical_only() -> Result<(), ConfigError> {
    for root in [
        "",
        "/",
        "relative",
        "/owned/../legacy",
        "/owned/./fresh",
        "/owned/\0fresh",
    ] {
        let mut args = BASE;
        args[5] = root;
        assert_eq!(parse(&args), Err(ConfigError::InvalidWorldRoot));
    }
    let config = parse(&BASE)?;
    config.validate_separation(&[
        Path::new("/legacy/world"),
        Path::new("/owned/playtest-fresh-sibling"),
    ])?;
    for root in [
        "/owned",
        "/owned/playtest-fresh",
        "/owned/playtest-fresh/nested",
    ] {
        assert_eq!(
            config.validate_separation(&[Path::new(root)]),
            Err(ConfigError::OverlappingWorldRoot)
        );
    }
    assert_eq!(
        config.validate_separation(&[Path::new("relative")]),
        Err(ConfigError::InvalidWorldRoot)
    );
    Ok(())
}

#[test]
fn uuid_duplicates_and_capacity_fail_closed() -> Result<(), ConfigError> {
    for value in [
        "",
        "00000000-0000-0000-0000-000000000000",
        "12345678123456789abcdef012345678",
        "12345678-1234-5678-9abc-def01234567z",
    ] {
        assert_eq!(PlayerUuid::parse(value), Err(ConfigError::InvalidUuid));
    }
    let mut args = BASE.to_vec();
    args.extend([
        "--allow-uuid",
        UUID,
        "--allow-uuid",
        "12345678-1234-5678-9ABC-DEF012345678",
    ]);
    assert_eq!(parse(&args), Err(ConfigError::DuplicateUuid));
    let ids: Vec<String> = (1..=65)
        .map(|n| format!("12345678-1234-5678-9abc-{n:012x}"))
        .collect();
    let mut args = BASE.to_vec();
    for id in &ids[..64] {
        args.extend(["--allow-uuid", id]);
    }
    assert_eq!(parse(&args)?.allowlist().len(), 64);
    args.extend(["--allow-uuid", &ids[64]]);
    assert_eq!(parse(&args), Err(ConfigError::AllowlistLimit));
    Ok(())
}

#[test]
fn finite_cross_field_limits_and_input_bounds() -> Result<(), ConfigError> {
    for (flag, value) in [
        ("--connections", "0"),
        ("--connections", "5"),
        ("--pending-auth", "5"),
        ("--auth-seconds", "11"),
        ("--session-seconds", "31"),
        ("--session-seconds", "9"),
        ("--play-envelopes", "17"),
        ("--frame-bytes", "4097"),
        ("--input-bytes", "4098"),
        ("--output-bytes", "65537"),
        ("--auth-seconds", "+1"),
        ("--connections", "18446744073709551616"),
    ] {
        let mut args = BASE.to_vec();
        args.extend([flag, value]);
        assert_eq!(parse(&args), Err(ConfigError::InvalidLimits));
    }
    let mut args = BASE.to_vec();
    args.extend([
        "--connections",
        "1",
        "--pending-auth",
        "1",
        "--auth-seconds",
        "1",
        "--session-seconds",
        "1",
    ]);
    assert_eq!(parse(&args)?.limits().connections, 1);
    assert_eq!(parse(&["x"; 161]), Err(ConfigError::ArgumentLimit));
    let huge = "x".repeat(4097);
    assert_eq!(parse(&[&huge]), Err(ConfigError::ArgumentBytes));
    Ok(())
}
