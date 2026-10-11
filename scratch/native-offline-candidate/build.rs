//! No discovery, download, pkg-config or system-library fallback.
use std::{env, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-env-changed=IRONLEAF_OPENSSL_359_PREFIX");
    if env::var_os("CARGO_FEATURE_NATIVE").is_none() {
        return Ok(());
    }
    if env::var("TARGET")? != "x86_64-unknown-linux-gnu" {
        return Err("native build is scoped to qualified Linux x86_64 GNU ABI".into());
    }
    let prefix = PathBuf::from(
        env::var_os("IRONLEAF_OPENSSL_359_PREFIX")
            .ok_or("explicit qualified 3.5.9 prefix required")?,
    );
    if !prefix.is_absolute() {
        return Err("prefix must be absolute".into());
    }
    let header = fs::read_to_string(prefix.join("include/openssl/opensslv.h"))?;
    if !header.contains("\"3.5.9\"") {
        return Err("3.5.9 header marker missing; no fallback".into());
    }
    // This marker is only an accidental-version guard, not package provenance.
    let library = prefix.join("lib/libcrypto.so");
    if !library.is_file() {
        return Err("explicit Linux lib/libcrypto.so missing".into());
    }
    println!(
        "cargo:rustc-link-search=native={}",
        prefix.join("lib").display()
    );
    println!("cargo:rustc-link-lib=dylib=crypto");
    Ok(())
}
