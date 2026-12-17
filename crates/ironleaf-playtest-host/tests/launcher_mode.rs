//! Exercise the same binary as the container without opening a save or socket.
#![cfg(feature = "railway-playtest")]
#![forbid(unsafe_code)]

use std::process::Command;

const FIRST: &str = "01010101-0101-0101-0101-010101010101";
const SECOND: &str = "02020202-0202-0202-0202-020202020202";
const OUTSIDE: &str = "03030303-0303-0303-0303-030303030303";

fn preflight(
    settings: &[(&str, &str)],
    expected_code: i32,
) -> Result<String, Box<dyn std::error::Error>> {
    let save = std::env::temp_dir().join(format!("ironleaf-not-created-{}", std::process::id()));
    let mut check = Command::new(env!("CARGO_BIN_EXE_ironleaf-railway-playtest"));
    check
        .env_clear()
        .arg("--check-config")
        .env("IRONLEAF_ALLOWED_UUIDS", format!("{FIRST},{SECOND}"))
        .env("IRONLEAF_WORLD_SEED", "739273527")
        .env(
            "IRONLEAF_BUG_REPORT_URL",
            "https://example.org/private-marker",
        );
    // CI builds against a pinned, non-system libcrypto. Reconstruct just
    // its loader paths after env_clear, keeping the caller's settings out.
    #[cfg(target_os = "linux")]
    if let Some(prefix) = std::env::var_os("IRONLEAF_OPENSSL_359_PREFIX") {
        let lib = std::path::PathBuf::from(prefix).join("lib");
        check
            .env("LD_LIBRARY_PATH", &lib)
            .env("OPENSSL_CONF", "/dev/null")
            .env("OPENSSL_MODULES", lib.join("ossl-modules"));
    }
    for (name, value) in settings {
        if *name == "IRONLEAF_REGION_SAVE_DIR" {
            assert!(!save.exists());
            check.env(name, &save);
        } else {
            check.env(name, value);
        }
    }
    let result = check.output()?;
    let out = format!(
        "{}{}",
        String::from_utf8(result.stdout)?,
        String::from_utf8(result.stderr)?
    );
    for private in [
        FIRST,
        SECOND,
        OUTSIDE,
        "739273527",
        "private-marker",
        "ironleaf-not-created-",
        "example.org",
    ] {
        assert!(!out.contains(private), "configuration value in log");
    }
    assert!(!save.exists());
    assert_eq!(result.status.code(), Some(expected_code), "{out}");
    if expected_code == 0 {
        assert_eq!(out.lines().count(), 1, "{out}");
        for expected in ["config=valid", "allowlisted=2", "network=not_started"] {
            assert!(out.contains(expected), "{out}");
        }
    } else {
        assert!(!out.contains("config=valid"));
    }
    Ok(out)
}

#[test]
fn persistent_preflight_reports_effective_permissions_and_connection_budget()
-> Result<(), Box<dyn std::error::Error>> {
    let mode = ("IRONLEAF_WORLD_MODE", "overworld-multiplayer");
    for selector in ["alpha30", "railway60"] {
        let output = preflight(
            &[
                mode,
                ("IRONLEAF_SESSION_POLICY", selector),
                ("IRONLEAF_OPERATOR_UUIDS", FIRST),
                ("IRONLEAF_REGION_SAVE_DIR", ""),
            ],
            0,
        )?;
        for field in [
            "world_mode=overworld-multiplayer listener=persistent",
            "connection_limit_seconds=86400",
            "level0=1 level2=0 level4=1",
            "storage=region safety_copy=check_at_open",
            "promotion_qualification=external_required",
        ] {
            assert!(output.contains(field), "{output}");
        }
        for misleading in [
            "alpha30",
            "railway60",
            "play_limit_seconds",
            "yard_profile",
            "generation=",
        ] {
            assert!(!output.contains(misleading), "{output}");
        }
    }
    let output = preflight(&[mode], 0)?;
    assert!(
        output.contains("level0=0 level2=2 level4=0 storage=memory safety_copy=disabled"),
        "{output}"
    );
    let rejected = preflight(&[mode, ("IRONLEAF_OPERATOR_UUIDS", OUTSIDE)], 78)?;
    assert!(!rejected.contains("connection_limit_seconds"));
    Ok(())
}

#[test]
fn bounded_preflight_reports_the_selected_play_and_whole_session_limits()
-> Result<(), Box<dyn std::error::Error>> {
    for (policy, play, whole) in [("railway60", 60, 78), ("alpha30", 1800, 1830)] {
        let output = preflight(&[("IRONLEAF_SESSION_POLICY", policy)], 0)?;
        let budget = format!(
            "world_mode=yard listener=single_session session_policy={policy} \
             play_limit_seconds={play} connection_limit_seconds={whole}"
        );
        assert!(output.contains(&budget), "{output}");
        assert!(
            output.contains(
                "multiplayer_permissions=inactive storage=memory safety_copy=disabled yard_profile=legacy8"
            ),
            "{output}"
        );
        assert!(!output.contains("level4="));
    }
    let region = preflight(
        &[
            ("IRONLEAF_WORLD_MODE", "overworld-streaming"),
            ("IRONLEAF_REGION_SAVE_DIR", ""),
        ],
        0,
    )?;
    assert!(
        region.contains("world_mode=overworld-streaming listener=single_session"),
        "{region}"
    );
    assert!(
        region.contains("storage=region safety_copy=disabled"),
        "{region}"
    );
    Ok(())
}
