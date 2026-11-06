// Synthetic model/arm tests only. No authenticated session is constructed.
use super::*;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
static NEXT: AtomicU64 = AtomicU64::new(1);

fn fixture() -> Result<
    (
        super::super::ResidentSurvivalSession,
        [u8; 16],
        ironleaf_session_policy::SessionPolicy,
    ),
    String,
> {
    let (owner, policy) = super::super::saved_stamp_tests::fixture()?;
    let identity = policy.input.identity;
    let session_policy = owner.policy();
    let root = std::env::temp_dir().join(format!(
        "ironleaf-arm-custody-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&root).map_err(|e| format!("{e:?}"))?;
    let store = super::super::HostStore::open(
        &root,
        ironleaf_storage::RecordLimits {
            maximum_bytes: 1_048_576,
            maximum_entries: 4096,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let resident = super::super::ResidentSurvivalSession::adopt_initial(
        store,
        owner,
        policy,
        Instant::now() + Duration::from_secs(20),
    )
    .map_err(|e| format!("{e:?}"))?;
    Ok((resident, identity, session_policy))
}

#[test]
fn early_arm_refusals_retain_original_reserved_attempt() -> Result<(), String> {
    let (mut resident, identity, profile) = fixture()?;
    let (_receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(20));
    let state = arm.state().clone();
    resident
        .reserve_release_arm(&arm)
        .map_err(|e| format!("{e:?}"))?;
    let wrong = [identity[0] ^ 1; 16];
    let failure = match resident.borrow_arm_after_authentication(wrong, profile, Some(arm)) {
        Err(e) => e,
        Ok(_) => return Err("wrong identity accepted".into()),
    };
    assert!(matches!(failure.error(), AE::Identity));
    assert_eq!(
        failure.stage(),
        ResidentArmFailureStage::Unprojected { attached: false }
    );
    assert!(crate::controlled_resident_loop::blocks_user(&state));
    assert!(!crate::controlled_resident_loop::authority_allowed(&state));
    match failure._custody.as_ref() {
        Some(ResidentArmFailureCustody::Unprojected {
            _arm: Some(arm), ..
        }) => assert!(std::sync::Arc::ptr_eq(arm.state(), &state)),
        _ => return Err("lost arm".into()),
    }
    drop(failure);
    Ok(())
}

#[test]
fn attached_check_refusal_retains_real_authority_and_arm() -> Result<(), String> {
    let (mut resident, identity, profile) = fixture()?;
    let (_receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(20));
    let state = arm.state().clone();
    resident
        .reserve_release_arm(&arm)
        .map_err(|e| format!("{e:?}"))?;
    // Corrupt the private fixture policy after reservation, forcing the real
    // post-projection owner/source check to refuse after ATTACHED.
    resident.parts.policy.input.source_budget.wood += 1;
    let failure = match resident.borrow_arm_after_authentication(identity, profile, Some(arm)) {
        Err(e) => e,
        Ok(_) => return Err("corrupt policy accepted".into()),
    };
    assert_eq!(failure.stage(), ResidentArmFailureStage::Projected);
    assert!(crate::controlled_resident_loop::authority_allowed(&state));
    match failure._custody.as_ref() {
        Some(ResidentArmFailureCustody::Projected { _authority }) => {
            assert!(
                _authority
                    .release_arm
                    .as_ref()
                    .is_some_and(|arm| std::sync::Arc::ptr_eq(arm.state(), &state))
            );
            assert!(!*_authority.checkpoint.frozen);
        }
        _ => return Err("lost authority".into()),
    }
    drop(failure);
    assert!(!crate::controlled_resident_loop::authority_allowed(&state));
    Ok(())
}

#[test]
fn wrong_pointer_and_failed_attach_keep_exact_arm() -> Result<(), String> {
    let (mut resident, identity, profile) = fixture()?;
    let (_first_receiver, first) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(20));
    let (_second_receiver, second) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(20));
    resident
        .reserve_release_arm(&first)
        .map_err(|e| format!("{e:?}"))?;
    let second_state = second.state().clone();
    let failure = match resident.borrow_arm_after_authentication(identity, profile, Some(second)) {
        Err(e) => e,
        Ok(_) => return Err("wrong arm accepted".into()),
    };
    assert!(matches!(failure.error(), AE::Policy));
    assert_eq!(
        failure.stage(),
        ResidentArmFailureStage::Unprojected { attached: false }
    );
    assert!(!crate::controlled_resident_loop::authority_allowed(
        &second_state
    ));
    match failure._custody.as_ref() {
        Some(ResidentArmFailureCustody::Unprojected {
            _arm: Some(arm), ..
        }) => assert!(std::sync::Arc::ptr_eq(arm.state(), &second_state)),
        _ => return Err("lost wrong arm".into()),
    }
    drop(failure);
    let first_state = first.state().clone();
    assert!(first.attach());
    let failure = match resident.borrow_arm_after_authentication(identity, profile, Some(first)) {
        Err(e) => e,
        Ok(_) => return Err("already attached arm accepted".into()),
    };
    assert!(matches!(failure.error(), AE::Policy));
    assert_eq!(
        failure.stage(),
        ResidentArmFailureStage::Unprojected { attached: false }
    );
    assert!(crate::controlled_resident_loop::authority_allowed(
        &first_state
    ));
    match failure._custody.as_ref() {
        Some(ResidentArmFailureCustody::Unprojected {
            _arm: Some(arm), ..
        }) => assert!(std::sync::Arc::ptr_eq(arm.state(), &first_state)),
        _ => return Err("lost already attached arm".into()),
    }
    drop(failure);
    Ok(())
}

#[test]
fn successful_attachment_uses_same_arm_and_real_mutation_guard() -> Result<(), String> {
    let (mut resident, identity, profile) = fixture()?;
    let (_receiver, arm) =
        crate::controlled_resident_loop::test_channel(Instant::now() + Duration::from_secs(20));
    let state = arm.state().clone();
    resident
        .reserve_release_arm(&arm)
        .map_err(|e| format!("{e:?}"))?;
    let authority = match resident.borrow_arm_after_authentication(identity, profile, Some(arm)) {
        Ok(a) => a,
        Err(_) => return Err("attachment refused".into()),
    };
    assert!(crate::controlled_resident_loop::authority_allowed(&state));
    assert!(
        authority
            .release_arm
            .as_ref()
            .is_some_and(|arm| std::sync::Arc::ptr_eq(arm.state(), &state))
    );
    authority.check_mutation().map_err(|e| format!("{e:?}"))?;
    assert!(!*authority.checkpoint.frozen);
    drop(authority);
    assert!(!crate::controlled_resident_loop::authority_allowed(&state));
    Ok(())
}
