//! Independently authored source fixtures, compiled but never executed here.
use ironleaf_java::{
    login::{LoginError, LoginLimits},
    login_gate::{LoginGate, LoginGateError, LoginPhase},
};

const LIMITS: LoginLimits = LoginLimits {
    maximum_payload_bytes: 128,
    maximum_array_bytes: 64,
    maximum_rest_bytes: 64,
};

#[test]
fn hello_claim_stops_at_authentication_and_has_no_success_transition() -> Result<(), String> {
    let mut gate = LoginGate::new(LIMITS).map_err(|error| format!("{error:?}"))?;
    let payload = [
        1, b'a', 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ];
    let hello = gate
        .receive(0, &payload)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(hello.name, "a");
    assert_eq!(
        hello.profile_id,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
    );
    assert_eq!(gate.phase(), LoginPhase::AuthenticationBlocked);
    for (id, bytes) in [
        (0, payload.as_slice()),
        (1, &[0, 0][..]),
        (3, &[][..]),
        (99, &[255][..]),
    ] {
        assert_eq!(
            gate.receive(id, bytes),
            Err(LoginGateError::AuthenticationUnavailable)
        );
        assert_eq!(gate.phase(), LoginPhase::AuthenticationBlocked);
    }
    assert!(!format!("{hello:?}").contains("profile_id"));
    Ok(())
}

#[test]
fn decode_failure_and_valid_unexpected_packets_preserve_initial_gate() -> Result<(), LoginError> {
    let mut gate = LoginGate::new(LIMITS)?;
    for (id, bytes) in [
        (0, &[1, b'a'][..]),
        (3, &[0][..]),
        (99, &[][..]),
        (0, &[255, 255, 255, 255, 15][..]),
    ] {
        assert!(matches!(
            gate.receive(id, bytes),
            Err(LoginGateError::Codec(_))
        ));
        assert_eq!(gate.phase(), LoginPhase::AwaitHello);
    }
    assert_eq!(gate.receive(3, &[]), Err(LoginGateError::UnexpectedPacket));
    assert_eq!(
        gate.receive(1, &[0, 0]),
        Err(LoginGateError::UnexpectedPacket)
    );
    assert_eq!(gate.phase(), LoginPhase::AwaitHello);
    Ok(())
}

#[test]
fn logical_close_is_terminal_and_invalid_constructor_is_rejected() -> Result<(), LoginError> {
    assert!(matches!(
        LoginGate::new(LoginLimits {
            maximum_payload_bytes: 0,
            ..LIMITS
        }),
        Err(LoginError::InvalidLimits)
    ));
    let mut gate = LoginGate::new(LIMITS)?;
    gate.close();
    gate.close();
    assert_eq!(gate.phase(), LoginPhase::Closed);
    assert_eq!(gate.receive(3, &[]), Err(LoginGateError::Closed));
    Ok(())
}
