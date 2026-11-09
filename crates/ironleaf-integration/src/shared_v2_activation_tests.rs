// Actual model producer against isolated stored V2. Frames and ACKs are
// model-simulated; no native authentication, socket completion or client proof.
type ModelPlayFixture = (
    PathBuf,
    SharedAlphaOwner,
    [Option<SharedResidentPermit>; 2],
    crate::survival_projection::FiniteSurvivalBindings,
);
type ModelPlayFixtureWithHeld = (ModelPlayFixture, [Option<SharedV2LoadingHandle>; 2]);

pub(super) fn model_play_fixture(ready: usize) -> Result<ModelPlayFixture, String> {
    model_play_fixture_collectible(ready, true)
}

pub(super) fn model_play_fixture_collectible(
    ready: usize,
    collectible: bool,
) -> Result<ModelPlayFixture, String> {
    let (fixture, _held) = model_play_fixture_with_held(ready, collectible)?;
    Ok(fixture)
}

/// Retain the actual originally issued loading handles for membership tests;
/// never reconstruct one from a saved player key or a Ready flag.
pub(super) fn model_play_fixture_with_held(
    ready: usize,
    collectible: bool,
) -> Result<ModelPlayFixtureWithHeld, String> {
    let mut saved = guarded_initial_plan_tests::fixture_for_plan()?;
    let value = saved.record.playable.actors.entries[0].inventory[9]
        .take()
        .ok_or("table stack")?;
    if saved.record.playable.actors.entries[0].inventory[1].is_some() {
        return Err("occupied fixture slot".into());
    }
    saved.record.playable.actors.entries[0].inventory[1] = Some(value);
    model_play_fixture_with_seed(ready, collectible, saved)
}

/// Initialize a validated finite seed through the same actual store/loader path.
/// This supports capacity/activation scenarios without minting replacement handles.
pub(super) fn model_play_fixture_with_seed(
    ready: usize,
    collectible: bool,
    saved: SharedAlphaRecordV2,
) -> Result<ModelPlayFixtureWithHeld, String> {
    if !(1..=2).contains(&ready) {
        return Err("fixture ready count".into());
    }
    let root = temp_root()?;
    let bindings =
        guarded_initial_plan_tests::bindings(&saved, [201, 202, 203, 204, 205, 206, 207])?;
    let base_policy = shared_motion_policy(&saved)?;
    let policy = if collectible {
        base_policy
    } else {
        use crate::fractional_survival::{
            ControlledBreakability, ControlledMiningCell, ControlledMiningPolicy,
        };
        let cell = ControlledMiningCell::new(ControlledBreakability::Break, false, 2, 3, 0)
            .map_err(|e| format!("{e:?}"))?;
        ControlledMiningPolicy::new(base_policy.profile(), [[cell; 4]; 5], 10, 40)
            .map_err(|e| format!("{e:?}"))?
    };
    // Bind this explicit validated seed before initialization, as the original
    // capacity fixture does. The ordinary bridge helper binds its own fixed
    // seed and cannot admit a different material budget.
    let mut shared = input(root.clone());
    shared.binding.source = saved.record.ledger.source;
    let bundle = open_fresh_v2(SharedV2Inputs {
        shared,
        policy: saved.policy.clone(),
    })
    .map_err(|error| format!("{error:?}"))?
    .initialize(saved)
    .map_err(|error| format!("{error:?}"))?;
    let (mut owner, issuer) =
        SharedAlphaOwner::resume_v2_loading(bundle, policy).map_err(|_| "resume")?;
    let mut handles = [None, None];
    for (index, target) in handles.iter_mut().enumerate() {
        *target = Some(
            owner
                .reserve_v2_loading_peer(
                    &issuer,
                    guarded_initial_plan_tests::declaration(
                        owner.players[index].identity,
                        i32::try_from(index + 1).map_err(|e| format!("{e:?}"))?,
                    ),
                )
                .map_err(|e| format!("{e:?}"))?,
        );
    }
    let mut permits = [None, None];
    for (index, handle) in handles.iter_mut().enumerate().take(ready) {
        let source = handle.as_ref().ok_or("missing handle")?;
        let mut receipt = Some({
            let mut guard = owner
                .prepare_v2_loading_guard(source)
                .map_err(|e| format!("{e:?}"))?;
            guard
                .prepare_initial_plan(
                    &bindings,
                    guarded_initial_plan_tests::limits(),
                    guarded_initial_plan_tests::credits(&bindings),
                )
                .map_err(|e| format!("{e:?}"))?
                .commit_model()
        });
        // Physical host completion is covered separately, never inferred here.
        owner
            .observe_v2_loading_output(source, &mut receipt)
            .map_err(|e| format!("{e:?}"))?;
        assert!(receipt.is_none());
        assert!(
            owner
                .observe_v2_loading_output(source, &mut receipt)
                .is_err()
        );
        let pending = owner.players[index]
            .v2_loading_permit
            .as_ref()
            .ok_or("loading")?
            .correction()
            .pending()
            .ok_or("pending correction")?;
        let rotation = pending.rotation();
        let ack = ironleaf_java::teleport::TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: rotation[0],
            pitch: rotation[1],
        };
        assert!(owner.activate_v2_play(handle).is_err());
        let source = handle.as_ref().ok_or("retained handle")?;
        owner
            .accept_v2_loading_correction(source, ack)
            .map_err(|e| format!("{e:?}"))?;
        assert!(owner.accept_v2_loading_correction(source, ack).is_err());
        owner
            .record_v2_loading_batch(source, 1.0)
            .map_err(|e| format!("{e:?}"))?;
        owner
            .record_v2_loaded(source)
            .map_err(|e| format!("{e:?}"))?;
        permits[index] = Some(
            owner
                .activate_v2_play(handle)
                .map_err(|e| format!("{e:?}"))?,
        );
        assert!(handle.is_none());
    }
    Ok(((root, owner, permits, bindings), handles))
}

#[test]
fn actual_model_loading_receipt_ack_batch_loaded_gate_play() -> Result<(), String> {
    let (root, owner, permits, _) = model_play_fixture(2)?;
    for permit in permits.iter().flatten() {
        owner.v2_play_motion(permit).map_err(|e| format!("{e:?}"))?;
    }
    assert_eq!(owner.mode, OwnerMode::V2Operational);
    drop((owner, permits));
    remove_fixture(&root)
}

#[test]
fn actual_model_retirement_checkpoint_reopens_complete_v2_state() -> Result<(), String> {
    // Model/storage evidence only: concrete native close is a separate C gate.
    let (root, mut owner, mut permits, _) = model_play_fixture(2)?;
    let first = permits[0].as_ref().ok_or("first permit")?;
    let second = permits[1].as_ref().ok_or("second permit")?;
    let mut committed = Some(
        owner
            .prepare_v2_group_motion(&[first, second], [SharedGroupMotionInput::default(); 2])
            .map_err(|e| format!("{e:?}"))?
            .prepare_outputs([None; 2])
            .map_err(|e| format!("{e:?}"))?
            .commit(),
    );
    owner
        .finish_v2_group_motion(&mut committed)
        .map_err(|e| format!("{e:?}"))?;
    assert!(committed.is_none());
    let expected = owner
        .prepare_v2_checkpoint_capture()
        .map_err(|e| format!("{e:?}"))?
        .proposed()
        .clone();
    assert!(
        owner
            .prepare_v2_checkpoint_capture()
            .map_err(|e| format!("{e:?}"))?
            .commit()
            .is_err()
    );
    owner
        .retire_v2_drained_model(&mut permits)
        .map_err(|e| format!("{e:?}"))?;
    assert!(permits.iter().all(Option::is_none));
    owner
        .prepare_v2_checkpoint_capture()
        .map_err(|e| format!("{e:?}"))?
        .commit()
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(owner.generation(), 2);
    assert_eq!(owner.retained_v2_record(), Some(&expected));
    drop(owner);
    // Exact isolated fixture writer marker only, as in the existing tests.
    fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| format!("{e:?}"))?;
    let inputs = SharedV2Inputs {
        shared: input(root.clone()),
        policy: expected.policy.clone(),
    };
    let reopened = open_resume_v2(inputs, 2).map_err(|e| format!("{e:?}"))?;
    assert_eq!(reopened.record(), &expected);
    drop(reopened);
    remove_fixture(&root)
}
