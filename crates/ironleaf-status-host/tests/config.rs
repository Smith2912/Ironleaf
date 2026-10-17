//! Pure launch-policy fixture source; no executable or listener is run.
use ironleaf_status_host::config::{ConfigError, Launch, parse_launch};
use std::time::Duration;

#[test]
fn disabled_default_and_explicit_loopback_launch_are_separate() -> Result<(), ConfigError> {
    assert_eq!(parse_launch(&[])?, Launch::Disabled);
    assert_eq!(parse_launch(&["--help"])?, Launch::Help);
    let Launch::StatusOnly(default) =
        parse_launch(&["--bind", "127.0.0.1:25565", "--status-only"])?
    else {
        return Err(ConfigError::MissingOptIn);
    };
    assert_eq!(default.bind_address().to_string(), "127.0.0.1:25565");
    assert_eq!(default.run_for(), Duration::from_secs(60));
    for seconds in ["1", "300"] {
        let Launch::StatusOnly(config) = parse_launch(&[
            "--run-for-seconds",
            seconds,
            "--status-only",
            "--bind",
            "[::1]:25565",
        ])?
        else {
            return Err(ConfigError::MissingOptIn);
        };
        assert!(config.bind_address().ip().is_loopback());
        assert_eq!(config.run_for().as_secs().to_string(), seconds);
    }
    Ok(())
}

#[test]
fn address_opt_in_and_duration_fail_closed_before_host_construction() {
    assert_eq!(
        parse_launch(&["--bind", "127.0.0.1:25565"]),
        Err(ConfigError::MissingOptIn)
    );
    assert_eq!(
        parse_launch(&["--status-only"]),
        Err(ConfigError::MissingBind)
    );
    for (address, error) in [
        ("0.0.0.0:25565", ConfigError::NotLoopback),
        ("192.0.2.1:25565", ConfigError::NotLoopback),
        ("[::]:25565", ConfigError::NotLoopback),
        ("localhost:25565", ConfigError::InvalidAddress),
        ("127.0.0.1:0", ConfigError::InvalidPort),
    ] {
        assert_eq!(
            parse_launch(&["--status-only", "--bind", address]),
            Err(error)
        );
    }
    for seconds in ["0", "301", "-1", "+1", "", "18446744073709551616"] {
        assert_eq!(
            parse_launch(&[
                "--status-only",
                "--bind",
                "127.0.0.1:25565",
                "--run-for-seconds",
                seconds
            ]),
            Err(ConfigError::InvalidDuration)
        );
    }
}

#[test]
fn argument_count_length_duplicates_and_unknown_flags_are_independently_bounded() {
    assert_eq!(
        parse_launch(&["--status-only", "--status-only"]),
        Err(ConfigError::DuplicateArgument)
    );
    assert_eq!(
        parse_launch(&[
            "--status-only",
            "--bind",
            "127.0.0.1:1",
            "--bind",
            "127.0.0.1:2"
        ]),
        Err(ConfigError::DuplicateArgument)
    );
    assert_eq!(
        parse_launch(&["--status-only", "--bind"]),
        Err(ConfigError::MissingValue)
    );
    assert_eq!(
        parse_launch(&["--status-only", "--run-for-seconds"]),
        Err(ConfigError::MissingValue)
    );
    assert_eq!(
        parse_launch(&["--help", "--status-only"]),
        Err(ConfigError::UnknownArgument)
    );
    assert_eq!(
        parse_launch(&["--gameplay"]),
        Err(ConfigError::UnknownArgument)
    );
    assert_eq!(parse_launch(&["x"; 7]), Err(ConfigError::TooManyArguments));
    let long = "x".repeat(65);
    assert_eq!(parse_launch(&[&long]), Err(ConfigError::ArgumentTooLong));
}
