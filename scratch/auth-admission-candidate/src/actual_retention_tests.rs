//! Real native/loopback fixture source. Run only under its own reviewed allocation.
//! These checks observe local owner state, not peer delivery or OS closure.
use super::*;
use ironleaf_native_offline_candidate::KeyMode;
use ironleaf_wire::{
    frame::{self, FrameLimits},
    primitive::encode_varint,
};
use std::{
    net::{Ipv4Addr, TcpListener, TcpStream},
    time::Duration,
};

fn pending_fixture() -> Result<(PendingSocketLogin, Cancellation, TcpStream), String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
    let client = TcpStream::connect(listener.local_addr().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let (stream, _) = listener.accept().map_err(|e| e.to_string())?;
    let login = NativeLogin::new(KeyMode::LegacyLogin1024).map_err(|e| format!("{e:?}"))?;
    let cancellation = Cancellation::new();
    let owner = ListenerSessionOwner::new();
    let pending = PendingSocketLogin::new(
        stream,
        login,
        Instant::now() + Duration::from_secs(5),
        cancellation.clone(),
        &owner,
    )
    .map_err(|e| format!("{e:?}"))?;
    Ok((pending, cancellation, client))
}
fn parsed_prelude() -> Result<PreludeReady, String> {
    let limits = FrameLimits {
        maximum_body_bytes: 1024,
        maximum_length_prefix_bytes: 3,
    };
    let mut handshake = Vec::new();
    let (protocol, n) = encode_varint(777);
    handshake.extend_from_slice(&protocol[..n]);
    handshake.push(9);
    handshake.extend_from_slice(b"localhost");
    handshake.extend_from_slice(&25575_u16.to_be_bytes());
    handshake.push(2);
    let mut bytes =
        frame::encode_uncompressed(0, &handshake, limits).map_err(|e| format!("{e:?}"))?;
    let mut hello = vec![9];
    hello.extend_from_slice(b"Fixture77");
    hello.extend_from_slice(&[0x31; 16]);
    bytes.extend(frame::encode_uncompressed(0, &hello, limits).map_err(|e| format!("{e:?}"))?);
    bytes.extend_from_slice(&[0x85, 0x80, 0x00, 0xff]);
    let mut prelude = Prelude::new();
    if prelude.receive(&bytes).map_err(|e| format!("{e:?}"))? != HelloStep::Parsed {
        return Err("fixture did not parse".into());
    }
    prelude.take_ready().map_err(|e| format!("{e:?}"))
}

#[test]
#[ignore = "requires separately authorized native and loopback fixture allocation"]
fn early_transition_refusal_closes_and_cancels_actual_owner() -> Result<(), String> {
    let (pending, cancellation, _client) = pending_fixture()?;
    let mut transition = RetainedAuthTransition::new(pending);
    assert!(transition.into_auth_once().is_err());
    assert_eq!(transition.status(), RetainedAuthStatus::TerminalClosed);
    assert!(cancellation.is_cancelled());
    assert!(transition.pending.socket.is_none());
    assert!(transition.pending.login.is_none());
    assert!(transition.pending.session.is_none());
    assert!(transition.parsed.is_none());
    assert!(transition.into_auth_once().is_err());
    Ok(())
}

#[test]
#[ignore = "requires separately authorized native and loopback fixture allocation"]
fn terminal_error_drops_staged_parsed_name_and_tail() -> Result<(), String> {
    let (pending, cancellation, _client) = pending_fixture()?;
    let mut transition = RetainedAuthTransition::new(pending);
    // Explicitly staged synthetic parser result tests its ownership on failure;
    // this does not claim that a real peer sent these bytes or inspect freed memory.
    transition.parsed = Some(parsed_prelude()?);
    assert!(
        transition
            .parsed
            .as_ref()
            .is_some_and(|value| !value.tail().is_empty())
    );
    cancellation.cancel();
    assert!(transition.poll_hello().is_err());
    assert_eq!(transition.status(), RetainedAuthStatus::TerminalClosed);
    assert!(transition.parsed.is_none());
    assert!(transition.pending.socket.is_none());
    assert!(transition.pending.login.is_none());
    assert!(transition.pending.session.is_none());
    Ok(())
}
