use super::*;
use ironleaf_java::{
    configuration::ConfigurationLimits,
    configuration_exchange::ExchangeLimits,
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
};
use ironleaf_nbt::NbtLimits;
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn exchange_limits() -> ExchangeLimits {
    ExchangeLimits {
        frame: FrameLimits {
            maximum_body_bytes: 1024,
            maximum_length_prefix_bytes: 3,
        },
        simple: ConfigurationLimits {
            maximum_payload_bytes: 1024,
            maximum_rest_bytes: 1024,
            maximum_cookie_bytes: 512,
            maximum_list_entries: 64,
        },
        nested: NestedLimits {
            maximum_payload_bytes: 1024,
            maximum_entries: 64,
            maximum_text_bytes: 512,
            maximum_nbt_bytes: 512,
            maximum_nbt_nodes: 64,
            maximum_work_units: 100000,
            nbt: NbtLimits {
                maximum_bytes: 512,
                maximum_depth: 8,
                maximum_tags: 64,
                maximum_collection_length: 64,
                maximum_string_bytes: 256,
            },
        },
        maximum_plan_frames: 32,
        maximum_queued_bytes: 1024,
        maximum_inbound_frames: 64,
        maximum_validation_work: 1_048_576,
    }
}

pub(crate) fn exchange() -> Result<ConfigurationExchange, String> {
    let packet = configuration_nested::decode_clientbound(
        7,
        &[1, b'r', 1, 1, b'a', 1, 10, 0],
        exchange_limits().nested,
    )
    .map_err(show)?;
    ConfigurationExchange::new(
        &[CandidateConfigurationPayload::Nested(packet)],
        exchange_limits(),
    )
    .map_err(show)
}

struct Script;
impl CandidateTransport for Script {
    fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
        Ok(ReadResult::Pending)
    }
    fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
        Ok(WriteResult::Pending)
    }
}
impl BoundedTransport for Script {
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        Ok(())
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        Ok(())
    }
}
impl ConfigurationTransportObservation for Script {
    type Custody = bool;

    fn observes_live_custody(&self, custody: &bool) -> bool {
        *custody
    }
}

#[test]
fn observation_delegates_to_retained_transport_and_refuses_after_local_stop() -> Result<(), String>
{
    let (fence, _) = host_terminal_pair();
    let plan = GuardedConfigurationPlan::new(vec![], vec![]).map_err(show)?;
    let mut core = VacantFencedCore::reserve()
        .fill(FencedCoreInputs {
            transport: Script,
            configuration: exchange()?,
            policy: SessionPolicy::Diagnostic,
            deadline: Instant::now() + Duration::from_secs(10),
            tail: RetainedLoginTail::new([0; 4096], 0, 0),
            plan: Some(plan),
            fence,
        })
        .prepare()
        .map_err(|failure| show(failure.error()))?;
    assert!(core.observes_live_custody(&true));
    assert!(!core.observes_live_custody(&false));
    core.stop_local();
    assert!(!core.observes_live_custody(&true));
    Ok(())
}
#[test]
fn core_preparation_retains_fence_and_exact_tail_without_io() -> Result<(), String> {
    let (fence, resolver) = host_terminal_pair();
    let plan = GuardedConfigurationPlan::new(vec![], vec![]).map_err(show)?;
    let state = VacantFencedCore::reserve().fill(FencedCoreInputs {
        transport: Script,
        configuration: exchange()?,
        policy: SessionPolicy::Diagnostic,
        deadline: Instant::now() + Duration::from_secs(10),
        tail: RetainedLoginTail::new([5; 4096], 4, 7),
        plan: Some(plan),
        fence,
    });
    let core = state.prepare().map_err(|f| show(f.error()))?;
    assert_eq!(core.core.input, [5, 5, 5]);
    assert_eq!(core.core.bytes, 3);
    assert!(!core.core.play_started);
    let fence = core.core.terminal_fence.as_ref().ok_or("missing fence")?;
    assert!(Arc::ptr_eq(&fence.identity, &resolver.identity));
    Ok(())
}
#[test]
fn invalid_tail_or_missing_plan_retains_actual_inputs() -> Result<(), String> {
    for (tail, plan) in [
        (RetainedLoginTail::new([1; 4096], 8, 4), true),
        (RetainedLoginTail::new([2; 4096], 0, 1), false),
    ] {
        let (fence, resolver) = host_terminal_pair();
        let plan = if plan {
            Some(GuardedConfigurationPlan::new(vec![], vec![]).map_err(show)?)
        } else {
            None
        };
        let state = VacantFencedCore::reserve().fill(FencedCoreInputs {
            transport: Script,
            configuration: exchange()?,
            policy: SessionPolicy::Diagnostic,
            deadline: Instant::now() + Duration::from_secs(10),
            tail,
            plan,
            fence,
        });
        let mut failure = match state.prepare() {
            Err(f) => f,
            Ok(_) => return Err("invalid input accepted".into()),
        };
        assert!(Arc::ptr_eq(
            &failure
                .slot
                .as_ref()
                .as_ref()
                .ok_or("lost state")?
                .fence
                .identity,
            &resolver.identity
        ));
        assert!(
            failure
                .slot
                .as_ref()
                .as_ref()
                .ok_or("lost state")?
                .input
                .is_empty()
        );
        let (_, wrong) = host_terminal_pair();
        assert!(!failure.stop_local(&wrong));
        assert!(failure.stop_local(&resolver));
        assert!(!failure.stop_local(&resolver));
        assert!(failure.matches_terminal_resolver(&resolver));
    }
    Ok(())
}

#[test]
fn core_poll_never_mints_play_and_failure_retains_fence() -> Result<(), String> {
    let (fence, resolver) = host_terminal_pair();
    let plan = GuardedConfigurationPlan::new(vec![], vec![]).map_err(show)?;
    let state = VacantFencedCore::reserve().fill(FencedCoreInputs {
        transport: Script,
        configuration: exchange()?,
        policy: SessionPolicy::Diagnostic,
        deadline: Instant::now() + Duration::from_secs(10),
        tail: RetainedLoginTail::new([0; 4096], 0, 0),
        plan: Some(plan),
        fence,
    });
    let mut core = state.prepare().map_err(|f| show(f.error()))?;
    let _ = core.poll().map_err(show)?;
    assert!(!core.core.play_started);
    assert!(core.matches_terminal_resolver(&resolver));
    core.stop_local();
    assert!(matches!(core.poll(), Err(DiagnosticError::Closed)));
    assert!(core.matches_terminal_resolver(&resolver));
    Ok(())
}

#[test]
fn freeze_retains_exact_core_after_held_or_expired_without_io() -> Result<(), String> {
    use std::{cell::Cell, rc::Rc};
    struct CountingTransport {
        reads: Rc<Cell<usize>>,
        writes: Rc<Cell<usize>>,
        drops: Rc<Cell<usize>>,
    }
    impl CandidateTransport for CountingTransport {
        fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
            self.reads.set(self.reads.get() + 1);
            Ok(ReadResult::Pending)
        }
        fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
            self.writes.set(self.writes.get() + 1);
            Ok(WriteResult::Pending)
        }
    }
    impl BoundedTransport for CountingTransport {
        fn begin_play(&mut self) -> Result<(), TransportFault> {
            Ok(())
        }
        fn before_action(&mut self) -> Result<(), TransportFault> {
            Ok(())
        }
    }
    impl Drop for CountingTransport {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }

    for held in [true, false] {
        let reads = Rc::new(Cell::new(0));
        let writes = Rc::new(Cell::new(0));
        let drops = Rc::new(Cell::new(0));
        {
            let (fence, resolver) = host_terminal_pair();
            let (_, wrong_resolver) = host_terminal_pair();
            let plan = GuardedConfigurationPlan::new(vec![], vec![]).map_err(show)?;
            let state = VacantFencedCore::reserve().fill(FencedCoreInputs {
                transport: CountingTransport {
                    reads: Rc::clone(&reads),
                    writes: Rc::clone(&writes),
                    drops: Rc::clone(&drops),
                },
                configuration: exchange()?,
                policy: SessionPolicy::Diagnostic,
                deadline: Instant::now() + Duration::from_secs(10),
                tail: RetainedLoginTail::new([5; 4096], 4, 7),
                plan: Some(plan),
                fence,
            });
            let mut owner = state.prepare().map_err(|f| show(f.error()))?;
            if held {
                let n = owner.core.configuration.peek_output().ok_or("offer")?.len();
                owner.core.configuration.consume_written(n).map_err(show)?;
                owner
                    .core
                    .configuration
                    .receive(&[2, 7, 0])
                    .map_err(show)?
                    .ok_or("known packs")?;
                let n = owner.core.configuration.peek_output().ok_or("data")?.len();
                owner.core.configuration.consume_written(n).map_err(show)?;
                owner
                    .core
                    .configuration
                    .receive(&[1, 3])
                    .map_err(show)?
                    .ok_or("finish")?;
                assert!(matches!(owner.poll(), Ok(ConfigurationOnlyProgress::Held)));
            } else {
                owner.core.play_work_deadline = Instant::now();
                assert!(matches!(owner.poll(), Err(DiagnosticError::Expired)));
            }
            owner.core.output.extend_from_slice(&[9, 8, 7]);
            owner.core.offset = 1;
            owner.core.last_write_attempt = Some(WriteAttempt {
                source: WriteSource::Frame,
                offset: Some(1),
                offered: 2,
                outcome: WriteOutcome::Unknown,
            });
            let phase = owner.core.configuration.phase();
            let deadline = owner.core.deadline;
            let polls = owner.core.polls;
            let before_reads = reads.get();
            let before_writes = writes.get();
            assert_eq!(before_reads, 0);
            assert_eq!(before_writes, 0);
            let frozen = owner.freeze();
            assert_eq!(reads.get(), before_reads);
            assert_eq!(writes.get(), before_writes);
            assert_eq!(drops.get(), 0);
            assert!(frozen.matches_terminal_resolver(&resolver));
            assert!(!frozen.matches_terminal_resolver(&wrong_resolver));
            assert_eq!(frozen.core.input, [5, 5, 5]);
            assert_eq!(frozen.core.output, [9, 8, 7]);
            assert_eq!(frozen.core.offset, 1);
            assert_eq!(
                frozen.core.last_write_attempt,
                Some(WriteAttempt {
                    source: WriteSource::Frame,
                    offset: Some(1),
                    offered: 2,
                    outcome: WriteOutcome::Unknown,
                })
            );
            assert_eq!(frozen.core.configuration.phase(), phase);
            assert_eq!(frozen.core.deadline, deadline);
            assert_eq!(frozen.core.polls, polls);
            assert!(frozen.core.transport.is_some());
        }
        assert_eq!(drops.get(), 1);
        assert_eq!(reads.get(), 0);
        assert_eq!(writes.get(), 0);
    }
    Ok(())
}
