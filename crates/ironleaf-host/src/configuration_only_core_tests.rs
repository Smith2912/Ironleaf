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

#[test]
fn digest_preflight_refusal_retains_fenced_inputs() -> Result<(), String> {
    use ironleaf_java::configuration_digest::{DigestPlanV1, SectionV1};
    let empty = SectionV1 {
        packets: 0,
        bytes: 0,
        digest: [0; 32],
    };
    let plan = DigestPlanV1 {
        base_context: [0; 32],
        preamble: empty,
        offer: empty,
        data: empty,
        finish: empty,
        pre_offer: [0; 32],
        reply_binding: [0; 32],
        sequence: [0; 32],
    };
    let (fence, resolver) = host_terminal_pair();
    let failure = match VacantFencedCore::try_reserve(64 * 1024)
        .map_err(show)?
        .fill(FencedCoreInputs {
            transport: Script,
            configuration: exchange()?,
            policy: SessionPolicy::Diagnostic,
            deadline: Instant::now() + Duration::from_secs(10),
            tail: RetainedLoginTail::new([7; 4096], 1, 3),
            plan: Some(GuardedConfigurationPlan::from_digest(plan)),
            fence,
        })
        .prepare()
    {
        Err(failure) => failure,
        Ok(_) => return Err("invalid digest accepted".into()),
    };
    let retained = failure.slot.as_ref().as_ref().ok_or("lost inputs")?;
    assert!(Arc::ptr_eq(&retained.fence.identity, &resolver.identity));
    assert_eq!(retained.tail.slice().ok_or("lost tail")?, &[7, 7]);
    assert!(retained.plan.is_some());
    Ok(())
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
    let mut core = VacantFencedCore::try_reserve(64 * 1024)
        .map_err(show)?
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
    let reservation = VacantFencedCore::try_reserve(64 * 1024).map_err(show)?;
    let original_core_slot = reservation.core_slot.as_ptr();
    let state = reservation.fill(FencedCoreInputs {
        transport: Script,
        configuration: exchange()?,
        policy: SessionPolicy::Diagnostic,
        deadline: Instant::now() + Duration::from_secs(10),
        tail: RetainedLoginTail::new([5; 4096], 4, 7),
        plan: Some(plan),
        fence,
    });
    let core = state.prepare().map_err(|f| show(f.error()))?;
    assert!(std::ptr::eq(original_core_slot, &*core.core));
    assert_eq!(core.core.input, [5, 5, 5]);
    assert_eq!(core.core.bytes, 3);
    assert!(!core.core.play_started);
    let fence = core.core.terminal_fence.as_ref().ok_or("missing fence")?;
    assert!(Arc::ptr_eq(&fence.identity, &resolver.identity));
    Ok(())
}
#[test]
fn core_storage_refuses_zero_budget_before_input_fill() {
    assert!(VacantFencedCore::<Script>::try_reserve(0).is_err());
}
#[test]
fn core_storage_accounts_both_reserved_owners() -> Result<(), String> {
    let slot = VacantFencedCore::<Script>::try_reserve(64 * 1024).map_err(show)?;
    let core_bytes = slot
        .core_slot
        .capacity()
        .checked_mul(std::mem::size_of::<ConnectionCore<Script>>())
        .ok_or("core overflow")?;
    let build_bytes = slot
        .slot
        .0
        .capacity()
        .checked_mul(std::mem::size_of::<Option<CoreOnlyBuildState<Script>>>())
        .ok_or("build overflow")?;
    assert_eq!(
        slot.reserved_core_bytes(),
        core_bytes.checked_add(build_bytes)
    );
    assert!(
        slot.reserved_core_bytes()
            .is_some_and(|bytes| bytes <= 64 * 1024)
    );
    assert!(VacantFencedCore::<Script>::try_reserve(core_bytes).is_err());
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
        let state = VacantFencedCore::try_reserve(64 * 1024)
            .map_err(show)?
            .fill(FencedCoreInputs {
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
    let state = VacantFencedCore::try_reserve(64 * 1024)
        .map_err(show)?
        .fill(FencedCoreInputs {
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
            let state = VacantFencedCore::try_reserve(64 * 1024)
                .map_err(show)?
                .fill(FencedCoreInputs {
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
            let original_core = &*owner.core as *const _;
            assert_eq!(before_reads, 0);
            assert_eq!(before_writes, 0);
            let frozen = owner.freeze();
            assert!(std::ptr::eq(original_core, &*frozen.core));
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

// Synthetic owner and transport exercise only the fenced configuration core.
mod digest_fenced_tests {
    use super::*;
    use ironleaf_java::{
        configuration::{ClientboundConfiguration, Identifiers},
        configuration_digest::{DigestPlanV1, SectionV1},
    };
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};
    type WrittenBytes = Rc<RefCell<Vec<u8>>>;
    fn core() -> Result<ConfigurationExchange, String> {
        let mut limits = exchange_limits();
        limits.frame.maximum_body_bytes = 4096;
        limits.simple.maximum_payload_bytes = 4096;
        limits.nested.maximum_payload_bytes = 4096;
        limits.nested.maximum_entries = 256;
        limits.nested.maximum_text_bytes = 4096;
        limits.maximum_plan_frames = 35;
        limits.maximum_queued_bytes = 65536;
        let brand =
            CandidateConfigurationPayload::Simple(ClientboundConfiguration::CustomPayload {
                identifier: "minecraft:brand",
                payload: &[4, b'f', b'a', b'k', b'e'],
            });
        let features = CandidateConfigurationPayload::Simple(ClientboundConfiguration::Features(
            Identifiers::from_encoded(&[1, 1, b'f'], 64).map_err(show)?,
        ));
        ConfigurationExchange::new_core_profile_with_preamble(&[brand, features], limits)
            .map_err(show)
    }
    fn digest(parts: &[&[u8]]) -> [u8; 32] {
        let mut context = ring::digest::Context::new(&ring::digest::SHA256);
        for part in parts {
            context.update(part);
        }
        let mut result = [0; 32];
        result.copy_from_slice(context.finish().as_ref());
        result
    }
    fn commitment(id: u8, context: &[u8; 32], frames: &[u8], count: u64) -> SectionV1 {
        let stream = digest(&[b"IRONLEAF-REFCFG-FRAMES-v1\0", &[id], frames]);
        let bytes = frames.len() as u64;
        SectionV1 {
            packets: count,
            bytes,
            digest: digest(&[
                b"IRONLEAF-REFCFG-SECTION-v1\0",
                context,
                &[id],
                &count.to_be_bytes(),
                &bytes.to_be_bytes(),
                &stream,
            ]),
        }
    }
    fn independently_planned() -> Result<(DigestPlanV1, Vec<u8>, Vec<u8>), String> {
        let mut owner = core()?;
        let offer = owner.peek_output().ok_or("missing offer")?.to_vec();
        owner.consume_written(offer.len()).map_err(show)?;
        let mut wire = vec![22, 7];
        wire.extend_from_slice(b"\x01\x09minecraft\x04core\x0426.3");
        owner.receive(&wire).map_err(show)?.ok_or("missing reply")?;
        let data = owner.peek_output().ok_or("missing data")?.to_vec();
        owner.consume_written(data.len()).map_err(show)?;
        let finish = owner.peek_output().ok_or("missing finish")?.to_vec();
        let base = [0; 32];
        let p = commitment(1, &base, &offer[..28], 2);
        let o = commitment(2, &base, &offer[28..], 1);
        let tuples = b"\0\0\0\x01\0\0\0\x09minecraft\0\0\0\x04core\0\0\0\x0426.3";
        let binding = digest(&[
            b"IRONLEAF-REFCFG-REPLY-v1\0",
            &base,
            &(tuples.len() as u32).to_be_bytes(),
            tuples,
        ]);
        let d = commitment(3, &binding, &data, 33);
        let f = commitment(4, &binding, &finish, 1);
        let pre = digest(&[
            b"IRONLEAF-REFCFG-PREOFFER-v1\0",
            &base,
            &p.digest,
            &o.digest,
            &3u64.to_be_bytes(),
            &(offer.len() as u64).to_be_bytes(),
        ]);
        let bytes = (offer.len() + data.len() + finish.len()) as u64;
        let sequence = digest(&[
            b"IRONLEAF-REFCFG-SEQUENCE-v1\0",
            &base,
            &pre,
            &binding,
            &d.digest,
            &f.digest,
            &37u64.to_be_bytes(),
            &bytes.to_be_bytes(),
        ]);
        let plan = DigestPlanV1 {
            base_context: base,
            preamble: p,
            offer: o,
            data: d,
            finish: f,
            pre_offer: pre,
            reply_binding: binding,
            sequence,
        };
        Ok((plan, offer, [data, finish].concat()))
    }

    struct Wire {
        input: VecDeque<Vec<u8>>,
        written: WrittenBytes,
        cap: usize,
    }
    impl CandidateTransport for Wire {
        fn read(&mut self, dst: &mut [u8]) -> Result<ReadResult, TransportFault> {
            let Some(mut bytes) = self.input.pop_front() else {
                return Ok(ReadResult::Pending);
            };
            let n = dst.len().min(bytes.len());
            dst[..n].copy_from_slice(&bytes[..n]);
            bytes.drain(..n);
            if !bytes.is_empty() {
                self.input.push_front(bytes);
            }
            Ok(ReadResult::Bytes(n))
        }
        fn write(&mut self, src: &[u8]) -> Result<WriteResult, TransportFault> {
            let n = self.cap.min(src.len());
            if n == 0 {
                return Ok(WriteResult::Pending);
            }
            self.written.borrow_mut().extend_from_slice(&src[..n]);
            Ok(WriteResult::Bytes(n))
        }
    }
    impl BoundedTransport for Wire {
        fn begin_play(&mut self) -> Result<(), TransportFault> {
            Ok(())
        }
        fn before_action(&mut self) -> Result<(), TransportFault> {
            Ok(())
        }
    }
    fn prepare(
        plan: GuardedConfigurationPlan,
        cap: usize,
    ) -> Result<(ConfigurationOnly<Wire>, WrittenBytes), String> {
        let mut reply = vec![22, 7];
        reply.extend_from_slice(b"\x01\x09minecraft\x04core\x0426.3");
        let input = vec![reply[..1].to_vec(), reply[1..].to_vec(), vec![1, 3]].into();
        let written = Rc::new(RefCell::new(Vec::new()));
        let (fence, _) = host_terminal_pair();
        let result = VacantFencedCore::try_reserve(64 * 1024)
            .map_err(show)?
            .fill(FencedCoreInputs {
                transport: Wire {
                    input,
                    written: written.clone(),
                    cap,
                },
                configuration: core()?,
                policy: SessionPolicy::Railway60,
                deadline: Instant::now() + Duration::from_secs(78),
                tail: RetainedLoginTail::new([0; 4096], 0, 0),
                plan: Some(plan),
                fence,
            })
            .prepare()
            .map_err(|e| show(e.error()))?;
        Ok((result, written))
    }
    #[test]
    fn digest_fenced_fragmented_reply_partial_writes_and_finish_ack() -> Result<(), String> {
        let (plan, offer, data) = independently_planned()?;
        let (mut owner, written) = prepare(GuardedConfigurationPlan::from_digest(plan), 7)?;
        assert_eq!(
            owner.core.configuration_plan_mode,
            ConfigurationPlanMode::DigestPending
        );
        let fence_identity = Arc::clone(
            &owner
                .core
                .terminal_fence
                .as_ref()
                .ok_or("missing fence")?
                .identity,
        );
        assert!(Rc::ptr_eq(
            &owner
                .core
                .transport
                .as_ref()
                .ok_or("missing transport")?
                .written,
            &written
        ));
        let mut held = false;
        for _ in 0..20000 {
            if matches!(owner.poll().map_err(show)?, ConfigurationOnlyProgress::Held) {
                held = true;
                break;
            }
        }
        assert!(held);
        assert_eq!(
            owner.core.configuration_plan_mode,
            ConfigurationPlanMode::DigestMatched
        );
        assert_eq!(
            owner.core.configuration.phase(),
            ExchangePhase::CandidateComplete
        );
        assert!(Arc::ptr_eq(
            &owner
                .core
                .terminal_fence
                .as_ref()
                .ok_or("lost fence")?
                .identity,
            &fence_identity
        ));
        assert!(Rc::ptr_eq(
            &owner
                .core
                .transport
                .as_ref()
                .ok_or("lost transport")?
                .written,
            &written
        ));
        assert_eq!(*written.borrow(), [offer, data].concat());
        assert!(!owner.core.play_started);
        Ok(())
    }
    #[test]
    fn digest_fenced_reply_data_and_finish_mutations_refuse_before_data() -> Result<(), String> {
        let (correct, offer, _) = independently_planned()?;
        for which in 0..5 {
            let mut plan = correct.clone();
            match which {
                0 => plan.reply_binding[0] ^= 1,
                1 => plan.data.digest[0] ^= 1,
                2 => plan.data.packets += 1,
                3 => plan.finish.digest[0] ^= 1,
                _ => plan.finish.bytes -= 1,
            }
            let (mut owner, written) = prepare(GuardedConfigurationPlan::from_digest(plan), 4096)?;
            let mut refused = false;
            for _ in 0..100 {
                match owner.poll() {
                    Err(DiagnosticError::ConfigurationPlanMismatch) => {
                        refused = true;
                        break;
                    }
                    Err(e) => return Err(show(e)),
                    Ok(_) => (),
                }
            }
            assert!(refused);
            assert_eq!(*written.borrow(), offer);
            assert!(owner.core.transport.is_some());
            assert!(!owner.core.play_started);
        }
        Ok(())
    }
    #[test]
    fn digest_fenced_initial_mutation_refuses_before_output() -> Result<(), String> {
        let (mut plan, _, _) = independently_planned()?;
        plan.pre_offer[0] ^= 1;
        assert!(prepare(GuardedConfigurationPlan::from_digest(plan), 7).is_err());
        Ok(())
    }
    #[test]
    fn digest_fenced_deadline_and_bounds_retain_ownership() -> Result<(), String> {
        let (plan, _, _) = independently_planned()?;
        for invalid_tail in [false, true] {
            let (fence, resolver) = host_terminal_pair();
            let written = Rc::new(RefCell::new(Vec::new()));
            let failure = match VacantFencedCore::try_reserve(64 * 1024)
                .map_err(show)?
                .fill(FencedCoreInputs {
                    transport: Wire {
                        input: VecDeque::new(),
                        written: written.clone(),
                        cap: 7,
                    },
                    configuration: core()?,
                    policy: SessionPolicy::Railway60,
                    deadline: if invalid_tail {
                        Instant::now() + Duration::from_secs(10)
                    } else {
                        Instant::now()
                    },
                    tail: if invalid_tail {
                        RetainedLoginTail::new([0; 4096], 8, 4)
                    } else {
                        RetainedLoginTail::new([0; 4096], 0, 0)
                    },
                    plan: Some(GuardedConfigurationPlan::from_digest(plan.clone())),
                    fence,
                })
                .prepare()
            {
                Err(failure) => failure,
                Ok(_) => return Err("invalid inputs accepted".into()),
            };
            assert!(failure.matches_terminal_resolver(&resolver));
            assert!(
                failure
                    .slot
                    .as_ref()
                    .as_ref()
                    .ok_or("lost state")?
                    .transport
                    .is_some()
            );
            assert!(written.borrow().is_empty());
        }
        assert!(
            GuardedConfigurationPlan::new(vec![0; MAXIMUM_CONFIGURATION_PLAN_BYTES + 1], vec![])
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn digest_fenced_expiration_after_partial_output_retains_prefix_and_transport()
    -> Result<(), String> {
        let (plan, offer, _) = independently_planned()?;
        let (mut owner, written) = prepare(GuardedConfigurationPlan::from_digest(plan), 1)?;
        for _ in 0..100 {
            owner.poll().map_err(show)?;
            if !written.borrow().is_empty() {
                break;
            }
        }
        let prefix = written.borrow().clone();
        assert!(!prefix.is_empty() && prefix.len() < offer.len());
        assert_eq!(prefix, offer[..prefix.len()]);
        owner.core.deadline = Instant::now();
        owner.core.play_work_deadline = Instant::now();
        assert!(matches!(owner.poll(), Err(DiagnosticError::Expired)));
        assert_eq!(*written.borrow(), prefix);
        assert!(owner.core.transport.is_some());
        assert!(owner.core.terminal_fence.is_some());
        Ok(())
    }
    #[test]
    fn byte_guard_regression_fenced_matching_and_mismatch() -> Result<(), String> {
        let (_, offer, data) = independently_planned()?;
        for mismatch in [false, true] {
            let mut expected = data.clone();
            if mismatch {
                expected[0] ^= 1;
            }
            let (mut owner, written) = prepare(
                GuardedConfigurationPlan::new(offer.clone(), expected).map_err(show)?,
                4096,
            )?;
            let mut resolved = false;
            for _ in 0..10000 {
                match owner.poll() {
                    Ok(ConfigurationOnlyProgress::Held) if !mismatch => {
                        resolved = true;
                        break;
                    }
                    Err(DiagnosticError::ConfigurationPlanMismatch) if mismatch => {
                        resolved = true;
                        break;
                    }
                    Err(e) => return Err(show(e)),
                    _ => (),
                }
            }
            assert!(resolved);
            assert_eq!(
                *written.borrow(),
                if mismatch {
                    offer.clone()
                } else {
                    [offer.clone(), data.clone()].concat()
                }
            );
        }
        Ok(())
    }
}
