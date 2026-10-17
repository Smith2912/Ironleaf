//! Original nonnative worker fixture. Never queries a service or logs payloads.
#![forbid(unsafe_code)]
use std::{
    fs,
    io::{Read, Write},
    process::{self, Command, Stdio},
    thread,
    time::Duration,
};
fn stall() -> ! {
    loop {
        thread::sleep(Duration::from_millis(100));
    }
}
fn run() -> Result<(), ()> {
    let mode = std::env::args().nth(1).ok_or(())?;
    if mode == "descendant-child" {
        stall();
    }
    if process::id() != 1 {
        return Err(());
    }
    let status = fs::read_to_string("/proc/self/status").map_err(|_| ())?;
    for (field, expected) in [
        ("NoNewPrivs:", "1"),
        ("CapEff:", "0000000000000000"),
        ("CapPrm:", "0000000000000000"),
        ("CapBnd:", "0000000000000000"),
    ] {
        if status
            .lines()
            .find_map(|l| l.strip_prefix(field))
            .map(str::trim)
            != Some(expected)
        {
            return Err(());
        }
    }
    if std::env::vars_os().any(|(key, _)| key != "LANG" && key != "LC_ALL") {
        return Err(());
    }
    let namespace = fs::read_link("/proc/self/ns/pid").map_err(|_| ())?;
    let namespace = namespace.to_str().ok_or(())?;
    if namespace.len() > 32 {
        return Err(());
    }
    let mut output = std::io::stdout().lock();
    output.write_all(b"IRONLEAF-WORKER-V1 ").map_err(|_| ())?;
    output.write_all(namespace.as_bytes()).map_err(|_| ())?;
    output.write_all(b"\n").map_err(|_| ())?;
    output.flush().map_err(|_| ())?;
    let mut go = [0];
    std::io::stdin().read_exact(&mut go).map_err(|_| ())?;
    if go != [1] {
        return Err(());
    }
    match mode.as_str() {
        "exit" => Ok(()),
        "crash" => process::abort(),
        "wait" | "ignore-term" => stall(),
        "descendant" => {
            let child = Command::new("/worker")
                .arg("descendant-child")
                .env_clear()
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| ())?;
            // Intentional fixture: PID1 death must terminate its unreaped helper.
            std::mem::forget(child);
            let _blocked = thread::spawn(|| stall());
            let mut files = Vec::new();
            for n in 0..16 {
                files.push(fs::File::create(format!("/scratch/fixture-{n}")).map_err(|_| ())?);
            }
            // Both descriptors and private tmpfs artifacts remain live until kill.
            std::mem::forget(files);
            stall()
        }
        _ => Err(()),
    }
}
fn main() {
    if run().is_err() {
        process::exit(90);
    }
}
