//! Original private state fixtures only; never public admission constructors.
use super::*;
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(5)
}
fn snapshot(owner: &Lifecycle) -> (u64, u64, bool) {
    (owner.generation, owner.attempt, owner.used)
}
#[test]
fn not_ready_or_invalid_deadline_preserves_unused_state() {
    let mut owner = Lifecycle::new();
    let original = snapshot(&owner);
    assert!(matches!(
        owner.begin(false, deadline()),
        Err(StateError::CryptoNotReady)
    ));
    assert_eq!(snapshot(&owner), original);
    for deadline in [Instant::now(), Instant::now() + Duration::from_secs(11)] {
        assert!(matches!(
            owner.begin(true, deadline),
            Err(StateError::InvalidDeadline)
        ));
        assert_eq!(snapshot(&owner), original);
    }
}
#[test]
fn start_burns_before_cancel_drop_and_refuses_all_same_generation_retries() -> Result<(), StateError>
{
    let mut owner = Lifecycle::new();
    {
        let request = owner.begin(true, deadline())?;
        assert_eq!((request.generation(), request.attempt()), (1, 1));
        request.check()?;
        // Cancellation is represented by discarding this private guard. No
        // service/native operation is performed or qualified by the fixture.
    }
    assert_eq!(snapshot(&owner), (1, 1, true));
    assert!(matches!(
        owner.begin(true, deadline()),
        Err(StateError::AlreadyUsed)
    ));
    assert_eq!(snapshot(&owner), (1, 1, true));
    Ok(())
}
#[test]
fn failed_finish_and_expiry_never_restore_attempt_or_produce_bound() -> Result<(), StateError> {
    let mut owner = Lifecycle::new();
    {
        let mut request = owner.begin(true, deadline())?;
        request.deadline = Instant::now();
        assert_eq!(request.check(), Err(StateError::Expired));
        assert!(matches!(request.finish(), Err(StateError::Expired)));
    }
    assert_eq!(snapshot(&owner), (1, 1, true));
    assert!(matches!(
        owner.begin(true, deadline()),
        Err(StateError::AlreadyUsed)
    ));
    Ok(())
}
#[test]
fn bound_checks_absolute_expiry_without_changing_burned_owner() -> Result<(), StateError> {
    let mut owner = Lifecycle::new();
    let absolute = deadline();
    {
        let mut bound = owner.begin(true, absolute)?.finish()?;
        assert_eq!(bound.generation()?, 1);
        assert_eq!(bound.attempt()?, 1);
        assert_eq!(bound.deadline()?, absolute);
        bound.deadline = Instant::now();
        assert_eq!(bound.check(), Err(StateError::Expired));
        assert_eq!(bound.generation(), Err(StateError::Expired));
        assert_eq!(bound.attempt(), Err(StateError::Expired));
        assert_eq!(bound.deadline(), Err(StateError::Expired));
    }
    assert_eq!(snapshot(&owner), (1, 1, true));
    assert!(matches!(
        owner.begin(true, deadline()),
        Err(StateError::AlreadyUsed)
    ));
    Ok(())
}
#[test]
fn reconnect_requires_fresh_root_crypto_preflight_and_preserves_cumulative_attempts()
-> Result<(), StateError> {
    let mut owner = Lifecycle::new();
    {
        let bound = owner.begin(true, deadline())?.finish()?;
        assert_eq!((bound.generation()?, bound.attempt()?), (1, 1));
    }
    assert_eq!(owner.preflight_reconnect()?, 2);
    assert_eq!(snapshot(&owner), (1, 1, true));
    // Actual fresh-crypto construction belongs to root, not this pure fixture.
    owner.reconnect()?;
    assert_eq!(snapshot(&owner), (2, 1, false));
    assert!(matches!(
        owner.begin(false, deadline()),
        Err(StateError::CryptoNotReady)
    ));
    assert_eq!(snapshot(&owner), (2, 1, false));
    {
        let bound = owner.begin(true, deadline())?.finish()?;
        assert_eq!((bound.generation()?, bound.attempt()?), (2, 2));
    }
    assert_eq!(snapshot(&owner), (2, 2, true));
    Ok(())
}
#[test]
fn generation_and_attempt_exhaustion_refuse_without_wrapping_or_mutation() -> Result<(), StateError>
{
    let mut owner = Lifecycle::new();
    owner.generation = u64::MAX;
    owner.used = true;
    let before = snapshot(&owner);
    assert_eq!(owner.preflight_reconnect(), Err(StateError::Exhausted));
    assert_eq!(owner.reconnect(), Err(StateError::Exhausted));
    assert_eq!(snapshot(&owner), before);
    owner.generation = u64::MAX - 1;
    owner.reconnect()?;
    {
        let bound = owner.begin(true, deadline())?.finish()?;
        assert_eq!(bound.generation()?, u64::MAX);
    }
    let before = snapshot(&owner);
    assert_eq!(owner.reconnect(), Err(StateError::Exhausted));
    assert_eq!(snapshot(&owner), before);
    let mut owner = Lifecycle::new();
    owner.attempt = u64::MAX - 1;
    {
        let bound = owner.begin(true, deadline())?.finish()?;
        assert_eq!(bound.attempt()?, u64::MAX);
    }
    let before = snapshot(&owner);
    assert_eq!(owner.preflight_reconnect(), Err(StateError::Exhausted));
    assert_eq!(owner.reconnect(), Err(StateError::Exhausted));
    assert_eq!(snapshot(&owner), before);
    // The private injected unused MAX state also proves checked begin refusal.
    owner.used = false;
    let before = snapshot(&owner);
    assert!(matches!(
        owner.begin(true, deadline()),
        Err(StateError::Exhausted)
    ));
    assert_eq!(snapshot(&owner), before);
    Ok(())
}

#[test]
fn consuming_session_lifecycle_keeps_lineage_and_distinct_immutable_deadlines()
-> Result<(), StateError> {
    let mut owner = Lifecycle::new();
    let auth = Instant::now() + Duration::from_secs(5);
    let whole = Instant::now() + Duration::from_secs(20);
    let bound = owner.begin(true, auth)?.finish()?;
    {
        let mut session = bound.into_session(whole)?;
        assert_eq!((session.generation()?, session.attempt()?), (1, 1));
        assert_eq!((session.auth_deadline(), session.deadline()), (auth, whole));
        // Only test injection alters stored clocks; actual transitions never refresh.
        session.auth_deadline = Instant::now();
        session.check()?;
        session.whole_deadline = Instant::now();
        assert_eq!(session.check(), Err(StateError::Expired));
        assert_eq!(session.generation(), Err(StateError::Expired));
    }
    assert!(matches!(
        owner.begin(true, auth),
        Err(StateError::AlreadyUsed)
    ));
    Ok(())
}

#[test]
fn expired_or_invalid_session_transfer_never_revives_auth() -> Result<(), StateError> {
    for invalid in 0..3 {
        let mut owner = Lifecycle::new();
        let auth = Instant::now() + Duration::from_secs(5);
        let mut bound = owner.begin(true, auth)?.finish()?;
        let whole = match invalid {
            0 => {
                bound.deadline = Instant::now();
                Instant::now() + Duration::from_secs(20)
            }
            1 => auth - Duration::from_secs(1),
            _ => Instant::now() + Duration::from_secs(31),
        };
        assert!(matches!(
            bound.into_session(whole),
            Err(StateError::Expired | StateError::InvalidDeadline)
        ));
        assert!(matches!(
            owner.begin(true, auth),
            Err(StateError::AlreadyUsed)
        ));
    }
    Ok(())
}

#[test]
fn railway_lifecycle_conversion_retains_immutable_lineage_and_no_auth_renewal()
-> Result<(), StateError> {
    let mut owner = Lifecycle::new();
    let now = Instant::now();
    let auth = now + Duration::from_secs(5);
    let whole = now + Duration::from_secs(78);
    let bound = owner.begin(true, auth)?.finish()?;
    let session =
        bound.into_session_with_policy(whole, ironleaf_session_policy::SessionPolicy::Railway60)?;
    assert_eq!((session.generation()?, session.attempt()?), (1, 1));
    assert_eq!((session.auth_deadline(), session.deadline()), (auth, whole));
    Ok(())
}
