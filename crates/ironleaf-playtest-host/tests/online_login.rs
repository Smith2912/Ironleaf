//! Independent peer for the native railway login path. No external service calls.
#![cfg(feature = "railway-playtest")]
#![forbid(unsafe_code)]

use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::{HelloStep, ListenerSessionOwner, PendingSocketLogin};
use ironleaf_cipher_cutover_candidate::{CutoverError, CutoverStep, NativeCutover, SessionPlan};
use ironleaf_java::auth_destination;
use ironleaf_java::login::{self, ClientboundLogin, LoginLimits, Properties};
use ironleaf_native_offline_candidate::{KeyMode, NativeLoginFactory};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_wire::frame::{FrameLimits, encode_compressed};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

struct Vectors {
    hash: Vec<u8>,
    key: Vec<u8>,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
}

fn client(hello: &[u8], mode: &str) -> Result<Vectors, String> {
    let mut child = Command::new("python3")
        .args(["-I", "-S", "tests/login_client.py", mode])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(show)?;
    child
        .stdin
        .take()
        .ok_or("missing fixture pipe")?
        .write_all(hello)
        .map_err(show)?;
    let result = child.wait_with_output().map_err(show)?;
    if !result.status.success() || result.stdout.len() > 512 {
        return Err("client vector generation failed".into());
    }
    let mut parts = result.stdout.splitn(2, |byte| *byte == b'\n');
    let hash = parts.next().ok_or("missing server hash")?;
    let frames = parts.next().ok_or("missing client frames")?;
    let (key, tail) = frames.split_at_checked(263).ok_or("short KEY")?;
    let (incoming, outgoing) = tail.split_at_checked(3).ok_or("short ACK")?;
    Ok(Vectors {
        hash: hash.to_vec(),
        key: key.to_vec(),
        incoming: incoming.to_vec(),
        outgoing: outgoing.to_vec(),
    })
}

// One native factory per process, fresh challenge and streams for each login.
#[test]
fn rsa_key_cfb8_cutover_and_signed_session_hash() -> Result<(), String> {
    let factory = NativeLoginFactory::new(KeyMode::LegacyLogin1024).map_err(show)?;
    for mode in ["wrong-token", "valid"] {
        let login = factory
            .mint_login(SessionPolicy::Multiplayer)
            .map_err(show)?;
        let mut server =
            NativeCutover::new(login, Instant::now() + Duration::from_secs(10)).map_err(show)?;
        let hello = server.output().map_err(show)?;
        let Vectors {
            key,
            incoming,
            outgoing,
            hash,
        } = client(hello, mode)?;
        server.consume_output(hello.len()).map_err(show)?;

        server.receive(&key[..1]).map_err(show)?;
        assert_eq!(server.process_key(), Ok(CutoverStep::NeedInput));
        server.receive(&key[1..]).map_err(show)?;
        server.receive(&incoming[..1]).map_err(show)?;
        if mode == "wrong-token" {
            assert_eq!(server.process_key(), Err(CutoverError::Crypto));
            assert_eq!(server.process_key(), Err(CutoverError::Closed));
            assert!(server.server_hash().is_err());
            continue;
        }
        assert_eq!(
            server.process_key(),
            Ok(CutoverStep::CipherReadyAdmissionBlocked)
        );
        let actual = server
            .server_hash()
            .map_err(show)?
            .ok_or("missing server hash")?
            .as_str()
            .map_err(show)?;
        assert_eq!(actual.as_bytes(), hash);
        let query =
            auth_destination::build_query("IronleafTest", actual, None, 512).map_err(show)?;
        assert_eq!(
            query,
            [b"username=IronleafTest&serverId=".as_slice(), &hash].concat()
        );

        assert_eq!(server.plaintext().map_err(show)?, &[2]);
        server.consume_plaintext(1).map_err(show)?;
        server.receive(&incoming[1..]).map_err(show)?;
        assert_eq!(server.plaintext().map_err(show)?, &[0, 3]);
        server.consume_plaintext(2).map_err(show)?;
        let finished = ClientboundLogin::Finished {
            profile_id: [1; 16],
            name: "IronleafTest",
            properties: Properties::from_slice(&[]).map_err(show)?,
            session_id: [2; 16],
        };
        let payload = login::encode_clientbound(
            &finished,
            LoginLimits {
                maximum_payload_bytes: 4000,
                maximum_array_bytes: 4000,
                maximum_rest_bytes: 4000,
            },
        )
        .map_err(show)?;
        let frame = encode_compressed(
            finished.id(),
            &payload,
            256,
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 3,
            },
        )
        .map_err(show)?;
        assert_eq!(outgoing.len(), 4 + frame.len());
        for (plain, encrypted) in [
            (&[3, 3, 128, 2][..], &outgoing[..4]),
            (frame.as_slice(), &outgoing[4..]),
        ] {
            server.stage_diagnostic_output(plain).map_err(show)?;
            assert_eq!(server.output().map_err(show)?, encrypted);
            server.consume_output(1).map_err(show)?;
            assert_eq!(server.output().map_err(show)?, &encrypted[1..]);
            server.consume_output(encrypted.len() - 1).map_err(show)?;
        }
    }
    encrypted_refusal_over_tcp(&factory)
}

// Exercise the same socket and pre-authentication phase budget as the server.
// Cipher readiness alone must never be enough to produce a successful login.
fn encrypted_refusal_over_tcp(factory: &NativeLoginFactory) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(show)?;
    let addr = listener.local_addr().map_err(show)?;
    let mut peer = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(show)?;
    peer.set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(show)?;
    peer.set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(show)?;
    let (stream, _) = listener.accept().map_err(show)?;
    stream.set_nonblocking(true).map_err(show)?;
    let login = factory
        .mint_login(SessionPolicy::Multiplayer)
        .map_err(show)?;
    let start = Instant::now();
    let plan = SessionPlan::multiplayer(
        start + Duration::from_secs(10),
        start + Duration::from_secs(60),
    )
    .map_err(show)?;
    let listener_session = ListenerSessionOwner::new();
    let mut pending = PendingSocketLogin::new_with_plan(
        stream,
        login,
        plan,
        Cancellation::new(),
        &listener_session,
    )
    .map_err(show)?;
    let mut intro = b"\x08\x00\x89\x06\x01a".to_vec();
    intro.extend_from_slice(&addr.port().to_be_bytes());
    intro.extend_from_slice(b"\x02\x1e\x00\x0cIronleafTest");
    intro.extend_from_slice(&[0; 16]);
    peer.write_all(&intro).map_err(show)?;
    while pending.poll_hello().map_err(show)? == HelloStep::Pending {
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut owner = pending.into_auth().map_err(show)?;
    let mut written = 0;
    let mut hello = [0; 174];
    while written < hello.len() {
        written += owner.poll_io().map_err(show)?.written;
    }
    peer.read_exact(&mut hello).map_err(show)?;
    let vectors = client(&hello, "refusal")?;
    peer.write_all(&vectors.key).map_err(show)?;
    while !owner.poll_io().map_err(show)?.cipher_ready {
        std::thread::sleep(Duration::from_millis(1));
    }
    owner.stage_refusal().map_err(show)?;
    while !owner.poll_io().map_err(show)?.closed {
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut reply = Vec::new();
    peer.take(512).read_to_end(&mut reply).map_err(show)?;
    assert_eq!(reply, vectors.outgoing);
    Ok(())
}
