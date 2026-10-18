//! Private original mock bodies are test-only; never a public provenance input.
use super::*;
use std::{cell::Cell, rc::Rc, time::Duration};
const PROFILE: &[u8] =
    br#"{"id":"ffffffff-ffff-ffff-ffff-ffffffffffff","properties":null,"profileActions":[]}"#;
const DISCOVERY: &[u8] = br#"{"environment":"prod","product":"minecraft","discovery":{"product":"minecraft","authentication":{"endpoints":{}},"session":{"endpoints":{"verify":{"uri":"https://sessionserver.mojang.com/session/minecraft/hasJoined","validUris":[]}}},"player":{"endpoints":{}},"profiles":{"endpoints":{}},"telemetry":{"endpoints":{}}}}"#;
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(2)
}
fn body(
    stamp: Stamp,
    role: Role,
    bytes: &[u8],
    held: &Rc<Cell<usize>>,
    cancelled: &Rc<Cell<bool>>,
) -> Body {
    held.set(held.get() + 1);
    Body {
        content: Content::Mock(MockBody {
            bytes: bytes.to_vec(),
            deadline: deadline(),
            cancelled: cancelled.clone(),
            held: held.clone(),
            cancel_on_drop: false,
        }),
        stamp,
        role,
    }
}
fn controls() -> (Rc<Cell<usize>>, Rc<Cell<bool>>) {
    (Rc::new(Cell::new(0)), Rc::new(Cell::new(false)))
}
fn complete<'a>(
    owner: &'a mut ServiceOwner,
    name: &str,
    held: &Rc<Cell<usize>>,
    cancel: &Rc<Cell<bool>>,
) -> Result<AdmissionBlocked<'a>, ServiceError> {
    let mut attempt = owner.begin(name, "-1", deadline())?;
    attempt.accept_discovery(body(
        attempt.stamp,
        Role::Discovery,
        DISCOVERY,
        held,
        cancel,
    ))?;
    attempt.accept_verify(body(attempt.stamp, Role::Verify, PROFILE, held, cancel))?;
    attempt.finish()
}
#[test]
fn complete_candidate_retains_both_bodies_and_always_blocks_admission() -> Result<(), ServiceError>
{
    let (held, cancel) = controls();
    let mut owner = ServiceOwner::new();
    {
        let candidate = complete(&mut owner, "First", &held, &cancel)?;
        assert_eq!(held.get(), 2);
        assert_eq!(
            candidate.admission(),
            AdmissionBlock::QualificationIncomplete
        );
        assert_eq!(candidate.candidate_uuid()?, [255; 16]);
        assert_eq!(candidate.requested_name()?, "First");
        assert_eq!(
            format!("{candidate:?}"),
            "AdmissionBlocked { content: [redacted] }"
        );
    }
    assert_eq!(held.get(), 0);
    assert_eq!(owner.attempts(), 1);
    owner.reconnect()?;
    assert_eq!(owner.generation(), 2);
    assert_eq!(owner.attempts(), 0);
    Ok(())
}

#[test]
fn current_public_discovery_flows_through_sealed_attempt_without_granting_mock_session()
-> Result<(), ServiceError> {
    let current =
        include_bytes!("../../auth-json-candidate/tests/fixtures/discovery-prod-20261018.json");
    let (held, cancel) = controls();
    let mut owner = ServiceOwner::new();
    let mut attempt = owner.begin("First", "-1", deadline())?;
    attempt.accept_discovery(body(
        attempt.stamp,
        Role::Discovery,
        current,
        &held,
        &cancel,
    ))?;
    assert_eq!(held.get(), 1);
    attempt.accept_verify(body(attempt.stamp, Role::Verify, PROFILE, &held, &cancel))?;
    let candidate = attempt.finish()?;
    assert_eq!(
        candidate.admission(),
        AdmissionBlock::QualificationIncomplete
    );
    assert_eq!(candidate.candidate_uuid()?, [255; 16]);
    let released = candidate.release()?;
    assert_eq!(held.get(), 0);
    assert!(matches!(
        released.into_session(deadline()),
        Err(ServiceError::Refused)
    ));
    Ok(())
}
#[test]
fn discovery_or_profile_syntax_failure_never_produces_a_candidate() -> Result<(), ServiceError> {
    for invalid in [b"{}".as_slice(), b"null", b"[", b"{\"id\":0,\"id\":1}"] {
        let (held, cancel) = controls();
        let mut owner = ServiceOwner::new();
        {
            let mut attempt = owner.begin("First", "0", deadline())?;
            assert!(matches!(
                attempt.accept_discovery(body(
                    attempt.stamp,
                    Role::Discovery,
                    invalid,
                    &held,
                    &cancel
                )),
                Err(ServiceError::Candidate(_))
            ));
            assert_eq!(held.get(), 0);
        }
        assert_eq!(owner.attempts(), 1);
        {
            let mut attempt = owner.begin("First", "0", deadline())?;
            attempt.accept_discovery(body(
                attempt.stamp,
                Role::Discovery,
                DISCOVERY,
                &held,
                &cancel,
            ))?;
            attempt.accept_verify(body(attempt.stamp, Role::Verify, invalid, &held, &cancel))?;
            assert!(matches!(
                attempt.finish(),
                Err(ServiceError::Binding(BindingError::Candidate(_)))
            ));
            assert!(matches!(attempt.finish(), Err(ServiceError::Refused)));
            assert_eq!(held.get(), 2);
        }
        assert_eq!(held.get(), 0);
        assert_eq!(owner.attempts(), 2);
    }
    Ok(())
}
#[test]
fn wrong_attempt_generation_role_or_request_values_refuse_without_staging()
-> Result<(), ServiceError> {
    let (held, cancel) = controls();
    let mut owner = ServiceOwner::new();
    {
        let mut attempt = owner.begin("First", "-1", deadline())?;
        for field in 0..4 {
            let mut stamp = attempt.stamp;
            match field {
                0 => stamp.attempt += 1,
                1 => stamp.generation += 1,
                2 => stamp.values.name[0] = b'X',
                _ => stamp.values.hash[1] = b'2',
            }
            assert_eq!(
                attempt.accept_discovery(body(stamp, Role::Discovery, DISCOVERY, &held, &cancel)),
                Err(ServiceError::Mismatch)
            );
            assert_eq!(held.get(), 0);
            assert!(attempt.discovery.is_none());
        }
        assert_eq!(
            attempt.accept_discovery(body(attempt.stamp, Role::Verify, DISCOVERY, &held, &cancel)),
            Err(ServiceError::Mismatch)
        );
        attempt.accept_discovery(body(
            attempt.stamp,
            Role::Discovery,
            DISCOVERY,
            &held,
            &cancel,
        ))?;
        let mut stamp = attempt.stamp;
        stamp.attempt += 1;
        assert_eq!(
            attempt.accept_verify(body(stamp, Role::Verify, PROFILE, &held, &cancel)),
            Err(ServiceError::Mismatch)
        );
        assert_eq!(held.get(), 1);
        assert!(attempt.verify.is_none());
    }
    assert_eq!(held.get(), 0);
    Ok(())
}
#[test]
fn duplicate_or_out_of_order_receipts_never_replace_retained_custody() -> Result<(), ServiceError> {
    let (held, cancel) = controls();
    let mut owner = ServiceOwner::new();
    {
        let mut attempt = owner.begin("First", "0", deadline())?;
        assert_eq!(
            attempt.accept_verify(body(attempt.stamp, Role::Verify, PROFILE, &held, &cancel)),
            Err(ServiceError::State)
        );
        attempt.accept_discovery(body(
            attempt.stamp,
            Role::Discovery,
            DISCOVERY,
            &held,
            &cancel,
        ))?;
        assert_eq!(
            attempt.accept_discovery(body(attempt.stamp, Role::Discovery, b"{}", &held, &cancel)),
            Err(ServiceError::Refused)
        );
        assert_eq!(held.get(), 1);
        attempt.accept_verify(body(attempt.stamp, Role::Verify, PROFILE, &held, &cancel))?;
        assert_eq!(
            attempt.accept_verify(body(attempt.stamp, Role::Verify, b"{}", &held, &cancel)),
            Err(ServiceError::Refused)
        );
        let candidate = attempt.finish()?;
        assert!(matches!(attempt.finish(), Err(ServiceError::Refused)));
        assert_eq!(held.get(), 2);
        candidate.discard();
        assert_eq!(held.get(), 0);
    }
    Ok(())
}
#[test]
fn dropped_attempt_and_cancelled_or_expired_candidate_release_only_on_drop()
-> Result<(), ServiceError> {
    let (held, cancel) = controls();
    let mut owner = ServiceOwner::new();
    {
        let mut attempt = owner.begin("First", "0", deadline())?;
        attempt.accept_discovery(body(
            attempt.stamp,
            Role::Discovery,
            DISCOVERY,
            &held,
            &cancel,
        ))?;
        assert_eq!(held.get(), 1);
    }
    assert_eq!(held.get(), 0);
    assert_eq!(owner.attempts(), 1);
    {
        let candidate = complete(&mut owner, "First", &held, &cancel)?;
        cancel.set(true);
        assert_eq!(candidate.candidate_uuid(), Err(ServiceError::Cancelled));
        assert_eq!(candidate.requested_name(), Err(ServiceError::Cancelled));
        assert_eq!(held.get(), 2);
    }
    assert_eq!(held.get(), 0);
    cancel.set(false);
    {
        let mut candidate = complete(&mut owner, "First", &held, &cancel)?;
        candidate.receipt.deadline = Instant::now();
        assert_eq!(candidate.candidate_uuid(), Err(ServiceError::Expired));
        assert_eq!(held.get(), 2);
    }
    assert_eq!(held.get(), 0);
    Ok(())
}
#[test]
fn each_held_body_is_rechecked_before_finish_and_after_receipt() -> Result<(), ServiceError> {
    for role in [Role::Discovery, Role::Verify] {
        let (held, cancel) = controls();
        let mut owner = ServiceOwner::new();
        {
            let mut attempt = owner.begin("First", "0", deadline())?;
            attempt.accept_discovery(body(
                attempt.stamp,
                Role::Discovery,
                DISCOVERY,
                &held,
                &cancel,
            ))?;
            attempt.accept_verify(body(attempt.stamp, Role::Verify, PROFILE, &held, &cancel))?;
            let target = if role == Role::Discovery {
                attempt.discovery.as_mut()
            } else {
                attempt.verify.as_mut()
            }
            .ok_or(ServiceError::State)?;
            match &mut target.content {
                Content::Mock(body) => body.deadline = Instant::now(),
                #[cfg(feature = "http")]
                Content::Http(_) => return Err(ServiceError::State),
            }
            assert!(matches!(attempt.finish(), Err(ServiceError::Expired)));
            assert_eq!(held.get(), 2);
        }
        assert_eq!(held.get(), 0);
        {
            let mut candidate = complete(&mut owner, "First", &held, &cancel)?;
            let target = &mut candidate.receipt.bodies[if role == Role::Discovery { 0 } else { 1 }];
            match &mut target.content {
                Content::Mock(body) => body.deadline = Instant::now(),
                #[cfg(feature = "http")]
                Content::Http(_) => return Err(ServiceError::State),
            }
            assert_eq!(candidate.requested_name(), Err(ServiceError::Expired));
            assert_eq!(held.get(), 2);
        }
        assert_eq!(held.get(), 0);
    }
    Ok(())
}
#[test]
fn invalid_request_inputs_do_not_burn_and_independent_owner_names_do_not_mix()
-> Result<(), ServiceError> {
    let mut owner = ServiceOwner::new();
    for (name, hash) in [
        ("", "0"),
        ("First", "-0"),
        ("First", "00"),
        ("First", "A"),
        ("First", "-"),
    ] {
        assert!(matches!(
            owner.begin(name, hash, deadline()),
            Err(ServiceError::Input)
        ));
    }
    assert!(matches!(
        owner.begin("First", "0", Instant::now()),
        Err(ServiceError::Binding(BindingError::Deadline))
    ));
    assert_eq!(owner.attempts(), 0);
    let (held, cancel) = controls();
    let mut other = ServiceOwner::new();
    {
        let first = complete(&mut owner, "First", &held, &cancel)?;
        let second = complete(&mut other, "Second", &held, &cancel)?;
        assert_eq!(first.candidate_uuid()?, second.candidate_uuid()?);
        assert_eq!(first.requested_name()?, "First");
        assert_eq!(second.requested_name()?, "Second");
        assert_eq!(held.get(), 4);
    }
    assert_eq!(held.get(), 0);
    assert_eq!(owner.attempts(), 1);
    assert_eq!(other.attempts(), 1);
    Ok(())
}

#[test]
fn sealed_profile_metadata_and_service_counters_recheck_retained_receipts()
-> Result<(), ServiceError> {
    let mut owner = ServiceOwner::new();
    let (held, cancelled) = controls();
    let mut attempt = owner.begin("First", "0", deadline())?;
    attempt.accept_discovery(body(
        attempt.stamp,
        Role::Discovery,
        DISCOVERY,
        &held,
        &cancelled,
    ))?;
    let profile = br#"{"id":"0123456789abcdef0123456789abcdef","name":"First","properties":[{"name":"textures","value":"synthetic","signature":"unverified"}],"profileActions":[{"type":"FORCED_NAME_CHANGE"}]}"#;
    attempt.accept_verify(body(
        attempt.stamp,
        Role::Verify,
        profile,
        &held,
        &cancelled,
    ))?;
    let result = attempt.finish()?;
    assert_eq!((result.generation()?, result.attempt()?), (1, 1));
    assert_eq!(result.returned_name()?, Some("First"));
    assert_eq!(result.properties()?[0].signature(), Some("unverified"));
    assert_eq!(result.actions()?, [ProfileAction::ForcedNameChange]);
    assert_eq!(result.admission(), AdmissionBlock::QualificationIncomplete);
    cancelled.set(true);
    assert_eq!(result.generation(), Err(ServiceError::Cancelled));
    assert_eq!(result.attempt(), Err(ServiceError::Cancelled));
    assert_eq!(result.returned_name(), Err(ServiceError::Cancelled));
    assert!(matches!(result.properties(), Err(ServiceError::Cancelled)));
    assert_eq!(result.actions(), Err(ServiceError::Cancelled));
    assert_eq!(held.get(), 2);
    result.discard();
    assert_eq!(held.get(), 0);
    Ok(())
}

#[test]
fn consuming_release_drops_bodies_but_keeps_sealed_binding_and_auth_freshness()
-> Result<(), ServiceError> {
    let (held, cancel) = controls();
    let mut owner = ServiceOwner::new();
    let candidate = complete(&mut owner, "First", &held, &cancel)?;
    let original_deadline = candidate.receipt.deadline;
    assert_eq!(held.get(), 2);
    let mut released = candidate.release()?;
    assert_eq!(held.get(), 0);
    assert_eq!(released.auth_deadline()?, original_deadline);
    assert_eq!(released.signed_hash()?, "-1");
    assert_eq!(released.candidate_uuid()?, [255; 16]);
    assert_eq!(released.requested_name()?, "First");
    assert_eq!((released.generation()?, released.attempt()?), (1, 1));
    assert_eq!(released.returned_name()?, None);
    assert!(released.properties()?.is_empty());
    assert!(released.actions()?.is_empty());
    assert_eq!(
        released.admission(),
        AdmissionBlock::QualificationIncomplete
    );
    assert_eq!(
        format!("{released:?}"),
        "AuthWorkComplete { content: [redacted] }"
    );
    cancel.set(true);
    assert_eq!(released.candidate_uuid(), Err(ServiceError::Cancelled));
    assert_eq!(released.requested_name(), Err(ServiceError::Cancelled));
    assert_eq!(released.auth_deadline(), Err(ServiceError::Cancelled));
    assert_eq!(released.generation(), Err(ServiceError::Cancelled));
    assert_eq!(released.attempt(), Err(ServiceError::Cancelled));
    assert_eq!(released.returned_name(), Err(ServiceError::Cancelled));
    assert!(matches!(
        released.properties(),
        Err(ServiceError::Cancelled)
    ));
    assert_eq!(released.actions(), Err(ServiceError::Cancelled));
    cancel.set(false);
    released.deadline = Instant::now();
    assert_eq!(released.candidate_uuid(), Err(ServiceError::Expired));
    released.discard();
    assert_eq!(owner.attempts(), 1);
    Ok(())
}

#[test]
fn consuming_release_refuses_expiry_cancellation_and_missing_lifetime() -> Result<(), ServiceError>
{
    for condition in 0..3 {
        let (held, cancel) = controls();
        let mut owner = ServiceOwner::new();
        let mut candidate = complete(&mut owner, "First", &held, &cancel)?;
        let expected = match condition {
            0 => {
                candidate.receipt.deadline = Instant::now();
                ServiceError::Expired
            }
            1 => {
                cancel.set(true);
                ServiceError::Cancelled
            }
            _ => {
                candidate.receipt.lifetime = None;
                ServiceError::State
            }
        };
        assert!(matches!(candidate.release(), Err(error) if error == expected));
        assert_eq!(held.get(), 0);
        assert_eq!(owner.attempts(), 1);
    }
    Ok(())
}

#[test]
fn consuming_release_rechecks_cancellation_after_bodies_drop() -> Result<(), ServiceError> {
    let (held, cancel) = controls();
    let mut owner = ServiceOwner::new();
    let mut candidate = complete(&mut owner, "First", &held, &cancel)?;
    match &mut candidate.receipt.bodies[0].content {
        Content::Mock(body) => body.cancel_on_drop = true,
        #[cfg(feature = "http")]
        Content::Http(_) => return Err(ServiceError::State),
    }
    assert!(!cancel.get());
    assert!(matches!(candidate.release(), Err(ServiceError::Cancelled)));
    assert_eq!(held.get(), 0);
    assert!(cancel.get());
    assert_eq!(owner.attempts(), 1);
    Ok(())
}

#[cfg(feature = "http")]
#[test]
fn pure_mock_release_cannot_mint_session_custody() -> Result<(), ServiceError> {
    let (held, cancel) = controls();
    let mut owner = ServiceOwner::new();
    let released = complete(&mut owner, "First", &held, &cancel)?.release()?;
    assert_eq!(held.get(), 0);
    assert!(matches!(
        released.into_session(deadline()),
        Err(ServiceError::Refused)
    ));
    assert_eq!(owner.attempts(), 1);
    Ok(())
}
