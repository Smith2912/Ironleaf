//! Scripted connection tests, not native authentication or a client playtest.
use super::*;

fn independent_expected() -> Result<(Vec<u8>, Vec<u8>), String> {
    // A second, separately constructed owner supplies this synthetic test plan.
    // It does not qualify any live pack or resource identity.
    let mut planned = exchange()?;
    let offer = planned.peek_output().ok_or("missing offer")?.to_vec();
    planned.consume_written(offer.len()).map_err(show)?;
    planned
        .receive(&[2, 7, 0])
        .map_err(show)?
        .ok_or("missing reply")?;
    let mut data = Vec::new();
    while let Some(bytes) = planned.peek_output() {
        let chunk = bytes.to_vec();
        data.extend_from_slice(&chunk);
        planned.consume_written(chunk.len()).map_err(show)?;
    }
    Ok((offer, data))
}

fn guarded(
    input: Vec<Vec<u8>>,
    write_cap: usize,
    plan: Option<GuardedConfigurationPlan>,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let transport = Script {
        trace: trace.clone(),
        input: input.into(),
        write_cap,
        bad_write: false,
    };
    let connection = BoundedConnection::new_bounded_guarded(
        transport,
        exchange()?,
        fixture()?,
        Instant::now() + Duration::from_secs(78),
        &[],
        plan,
    )
    .map_err(show)?;
    Ok((connection, trace))
}

#[test]
fn guarded_fragmented_known_packs_and_partial_writes_reach_finish() -> Result<(), String> {
    let (offer, data) = independent_expected()?;
    let expected = [offer.as_slice(), data.as_slice()].concat();
    let plan = GuardedConfigurationPlan::new(offer, data).map_err(show)?;
    let (mut connection, trace) = guarded(vec![vec![2], vec![7, 0], vec![1, 3]], 1, Some(plan))?;
    assert_eq!(
        connection.configuration_plan_mode(),
        ConfigurationPlanMode::GuardedPending
    );
    for _ in 0..512 {
        connection.poll().map_err(show)?;
        if connection.configuration_phase() == ExchangePhase::CandidateComplete {
            break;
        }
    }
    assert_eq!(
        connection.configuration_phase(),
        ExchangePhase::CandidateComplete
    );
    assert_eq!(
        connection.configuration_plan_mode(),
        ConfigurationPlanMode::GuardedMatched
    );
    assert!(trace.borrow().writes.starts_with(&expected));
    Ok(())
}

#[test]
fn guarded_mismatch_closes_before_data_output() -> Result<(), String> {
    let (offer, mut data) = independent_expected()?;
    data[0] ^= 1;
    let plan = GuardedConfigurationPlan::new(offer.clone(), data).map_err(show)?;
    let (mut connection, trace) = guarded(vec![vec![2, 7, 0]], 4096, Some(plan))?;
    let mut refused = false;
    for _ in 0..64 {
        match connection.poll() {
            Err(DiagnosticError::ConfigurationPlanMismatch) => {
                refused = true;
                break;
            }
            Err(error) => return Err(show(error)),
            Ok(_) => {}
        }
    }
    assert!(refused && connection.is_closed());
    assert_eq!(trace.borrow().writes, offer);
    Ok(())
}

#[test]
fn guarded_wrong_offer_and_missing_plan_refuse() -> Result<(), String> {
    let (mut offer, data) = independent_expected()?;
    offer[0] ^= 1;
    let plan = GuardedConfigurationPlan::new(offer, data).map_err(show)?;
    let (mut connection, trace) = guarded(vec![vec![2, 7, 0]], 4096, Some(plan))?;
    for _ in 0..64 {
        match connection.poll() {
            Err(DiagnosticError::Configuration(ExchangeError::InvalidPlan)) => break,
            Err(error) => return Err(show(error)),
            Ok(_) => {}
        }
    }
    assert!(connection.is_closed());
    assert_eq!(trace.borrow().writes, independent_expected()?.0);
    let result = guarded(vec![], 4096, None);
    assert!(result.is_err());
    Ok(())
}

#[test]
fn guarded_early_coalesced_finish_ack_cannot_advance_output() -> Result<(), String> {
    let (offer, data) = independent_expected()?;
    let plan = GuardedConfigurationPlan::new(offer.clone(), data).map_err(show)?;
    let (mut connection, trace) = guarded(vec![vec![2, 7, 0, 1, 3]], 4096, Some(plan))?;
    for _ in 0..64 {
        match connection.poll() {
            Err(DiagnosticError::Configuration(ExchangeError::UnexpectedPacket)) => break,
            Err(error) => return Err(show(error)),
            Ok(_) => {}
        }
    }
    assert!(connection.is_closed());
    assert_eq!(trace.borrow().writes, offer);
    Ok(())
}

#[test]
fn guarded_malformed_pack_response_never_exposes_data() -> Result<(), String> {
    let (offer, data) = independent_expected()?;
    let plan = GuardedConfigurationPlan::new(offer.clone(), data).map_err(show)?;
    // A nonzero pack count without an entry is a malformed response.
    let (mut connection, trace) = guarded(vec![vec![2, 7, 1]], 4096, Some(plan))?;
    let mut refused = false;
    for _ in 0..64 {
        match connection.poll() {
            Err(DiagnosticError::Configuration(_)) => {
                refused = true;
                break;
            }
            Err(error) => return Err(show(error)),
            Ok(_) => {}
        }
    }
    assert!(refused && connection.is_closed());
    assert_eq!(
        connection.configuration_plan_mode(),
        ConfigurationPlanMode::GuardedPending
    );
    assert_eq!(trace.borrow().writes, offer);
    Ok(())
}

#[test]
fn guarded_plan_rejects_oversized_expected_bytes() {
    let too_large = vec![0; MAXIMUM_CONFIGURATION_PLAN_BYTES + 1];
    assert!(matches!(
        GuardedConfigurationPlan::new(too_large, Vec::new()),
        Err(DiagnosticError::ConfigurationPlanUnavailable)
    ));
}
