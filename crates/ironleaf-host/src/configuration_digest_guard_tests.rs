//! Synthetic scripted transport checks only; no reference or client qualification.
use super::*;
use ironleaf_java::{
    configuration::{ClientboundConfiguration, Identifiers},
    configuration_digest::{DigestPlanV1, SectionV1},
};

fn hex(s: &str) -> Result<[u8; 32], String> {
    let mut result = [0; 32];
    for (i, b) in result.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(result)
}
fn plan() -> Result<DigestPlanV1, String> {
    let zero = SectionV1 {
        packets: 0,
        bytes: 0,
        digest: [0; 32],
    };
    Ok(DigestPlanV1 {
        base_context: [0; 32],
        preamble: SectionV1 {
            packets: 2,
            bytes: 28,
            digest: hex("90331639096a6b7a7057c582a9590d4e72d25060bf1a7f756e64b6b998d81dcd")?,
        },
        offer: SectionV1 {
            packets: 1,
            bytes: 23,
            digest: hex("94559f7d1b097d7e4cf6bb7f4d35438b5fba986de4a818e1228ec66fbb2a2be4")?,
        },
        data: zero,
        finish: zero,
        pre_offer: hex("11961887c586e50545d2eb2f1ec3d88f4abbe53e12c914cb5732dccf93f1fbbf")?,
        reply_binding: [0; 32],
        sequence: [0; 32],
    })
}
fn core() -> Result<ConfigurationExchange, String> {
    let mut limits = exchange_limits();
    limits.frame.maximum_body_bytes = 4096;
    limits.simple.maximum_payload_bytes = 4096;
    limits.nested.maximum_payload_bytes = 4096;
    limits.nested.maximum_entries = 256;
    limits.nested.maximum_text_bytes = 4096;
    limits.maximum_plan_frames = 35;
    limits.maximum_queued_bytes = 65536;
    let brand = CandidateConfigurationPayload::Simple(ClientboundConfiguration::CustomPayload {
        identifier: "minecraft:brand",
        payload: &[4, b'f', b'a', b'k', b'e'],
    });
    let features = CandidateConfigurationPayload::Simple(ClientboundConfiguration::Features(
        Identifiers::from_encoded(&[1, 1, b'f'], 64).map_err(show)?,
    ));
    ConfigurationExchange::new_core_profile_with_preamble(&[brand, features], limits).map_err(show)
}
fn transport(trace: Rc<RefCell<Trace>>, input: Vec<Vec<u8>>, cap: usize) -> Script {
    Script {
        trace,
        input: input.into(),
        write_cap: cap,
        bad_write: false,
    }
}
#[test]
fn initial_mismatch_and_absent_preamble_never_write() -> Result<(), String> {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let mut bad = plan()?;
    bad.pre_offer[0] ^= 1;
    let result = BoundedConnection::new_bounded_digest_guarded(
        transport(trace.clone(), vec![], 1),
        core()?,
        fixture()?,
        Instant::now() + Duration::from_secs(78),
        &[],
        Some(bad),
    );
    assert!(result.is_err());
    assert!(trace.borrow().writes.is_empty());
    let result = BoundedConnection::new_bounded_digest_guarded(
        transport(trace.clone(), vec![], 1),
        exchange()?,
        fixture()?,
        Instant::now() + Duration::from_secs(78),
        &[],
        Some(plan()?),
    );
    assert!(result.is_err());
    assert!(trace.borrow().writes.is_empty());
    Ok(())
}
#[test]
fn fragmented_reply_and_partial_writes_refuse_mismatched_data_before_exposure() -> Result<(), String>
{
    let trace = Rc::new(RefCell::new(Trace::default()));
    let reply = b"\x01\x09minecraft\x04core\x0426.3";
    let mut wire = vec![22, 7];
    wire.extend_from_slice(reply);
    let input = vec![wire[..1].to_vec(), wire[1..].to_vec()];
    let mut connection = BoundedConnection::new_bounded_digest_guarded(
        transport(trace.clone(), input, 1),
        core()?,
        fixture()?,
        Instant::now() + Duration::from_secs(78),
        &[],
        Some(plan()?),
    )
    .map_err(show)?;
    let mut refused = false;
    for _ in 0..1024 {
        match connection.poll() {
            Err(DiagnosticError::ConfigurationPlanMismatch) => {
                refused = true;
                break;
            }
            Err(e) => return Err(show(e)),
            Ok(_) => (),
        }
    }
    assert!(refused && connection.is_closed());
    assert_eq!(trace.borrow().writes.len(), 51);
    Ok(())
}

// A separate synthetic owner supplies the expected bytes; the test computes the
// commitments independently and never treats them as a reference observation.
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
fn reply_fragments() -> Vec<Vec<u8>> {
    let mut wire = vec![22, 7];
    wire.extend_from_slice(b"\x01\x09minecraft\x04core\x0426.3");
    vec![wire[..1].to_vec(), wire[1..].to_vec(), vec![1, 3]]
}
#[test]
fn matching_plan_fragmented_reply_and_partial_writes_reach_finish() -> Result<(), String> {
    let (plan, offer, data) = independently_planned()?;
    let expected = [offer, data].concat();
    let trace = Rc::new(RefCell::new(Trace::default()));
    let mut connection = BoundedConnection::new_bounded_digest_guarded(
        transport(trace.clone(), reply_fragments(), 7),
        core()?,
        fixture()?,
        Instant::now() + Duration::from_secs(78),
        &[],
        Some(plan),
    )
    .map_err(show)?;
    for _ in 0..20000 {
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
        ConfigurationPlanMode::DigestMatched
    );
    assert_eq!(trace.borrow().writes, expected);
    Ok(())
}
#[test]
fn reply_bound_commitment_mutations_refuse_before_any_data() -> Result<(), String> {
    let (correct, offer, _) = independently_planned()?;
    let mut variants = Vec::new();
    let mut p = correct.clone();
    p.reply_binding[0] ^= 1;
    variants.push(p);
    let mut p = correct.clone();
    p.data.digest[0] ^= 1;
    variants.push(p);
    let mut p = correct.clone();
    p.data.packets += 1;
    variants.push(p);
    let mut p = correct.clone();
    p.finish.digest[0] ^= 1;
    variants.push(p);
    let mut p = correct;
    p.finish.bytes -= 1;
    variants.push(p);
    for plan in variants {
        let trace = Rc::new(RefCell::new(Trace::default()));
        let mut connection = BoundedConnection::new_bounded_digest_guarded(
            transport(trace.clone(), reply_fragments(), 4096),
            core()?,
            fixture()?,
            Instant::now() + Duration::from_secs(78),
            &[],
            Some(plan),
        )
        .map_err(show)?;
        let mut refused = false;
        for _ in 0..100 {
            match connection.poll() {
                Err(DiagnosticError::ConfigurationPlanMismatch) => {
                    refused = true;
                    break;
                }
                Err(e) => return Err(show(e)),
                Ok(_) => (),
            }
        }
        assert!(refused && connection.is_closed());
        assert_eq!(trace.borrow().writes, offer);
    }
    Ok(())
}

struct FailureAfterOffer {
    script: Script,
    fail: Rc<std::cell::Cell<bool>>,
}
impl CandidateTransport for FailureAfterOffer {
    fn read(&mut self, dst: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.script.read(dst)
    }
    fn write(&mut self, src: &[u8]) -> Result<WriteResult, TransportFault> {
        if self.fail.get() {
            Err(TransportFault)
        } else {
            self.script.write(src)
        }
    }
}
impl BoundedTransport for FailureAfterOffer {
    fn stage_shutdown(&mut self, frame: &[u8]) -> Result<(), TransportFault> {
        self.script.stage_shutdown(frame)
    }
    fn write_shutdown(&mut self, src: &[u8]) -> Result<WriteResult, TransportFault> {
        self.script.write_shutdown(src)
    }
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        self.script.begin_play()
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        self.script.before_action()
    }
}
#[test]
fn failed_output_after_offer_never_reports_data_delivery() -> Result<(), String> {
    let (plan, offer, _) = independently_planned()?;
    let trace = Rc::new(RefCell::new(Trace::default()));
    let fail = Rc::new(std::cell::Cell::new(false));
    let script = transport(trace.clone(), reply_fragments(), 1);
    let mut connection = BoundedConnection::new_bounded_digest_guarded(
        FailureAfterOffer {
            script,
            fail: fail.clone(),
        },
        core()?,
        fixture()?,
        Instant::now() + Duration::from_secs(78),
        &[],
        Some(plan),
    )
    .map_err(show)?;
    for _ in 0..1000 {
        if trace.borrow().writes.len() == offer.len() {
            break;
        }
        connection.poll().map_err(show)?;
    }
    assert_eq!(trace.borrow().writes, offer);
    fail.set(true);
    let mut failed = false;
    for _ in 0..100 {
        if connection.poll().is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed && connection.is_closed());
    assert_eq!(trace.borrow().writes, offer);
    Ok(())
}

#[test]
fn malformed_and_truncated_actual_replies_never_expose_data() -> Result<(), String> {
    let (expected, offer, _) = independently_planned()?;
    for response in [vec![2, 7, 1], vec![22, 7, 1]] {
        let trace = Rc::new(RefCell::new(Trace::default()));
        trace.borrow_mut().eof_when_idle = true;
        let mut connection = BoundedConnection::new_bounded_digest_guarded(
            transport(trace.clone(), vec![response], 4096),
            core()?,
            fixture()?,
            Instant::now() + Duration::from_secs(78),
            &[],
            Some(expected.clone()),
        )
        .map_err(show)?;
        let mut refused = false;
        for _ in 0..100 {
            if connection.poll().is_err() {
                refused = true;
                break;
            }
        }
        assert!(refused && connection.is_closed());
        assert_eq!(trace.borrow().writes, offer);
    }
    Ok(())
}

#[test]
fn failure_after_partial_data_retains_only_the_written_prefix() -> Result<(), String> {
    let (plan, offer, data_and_finish) = independently_planned()?;
    let full = [offer.clone(), data_and_finish].concat();
    let trace = Rc::new(RefCell::new(Trace::default()));
    let fail = Rc::new(std::cell::Cell::new(false));
    let script = transport(trace.clone(), reply_fragments(), 1);
    let mut connection = BoundedConnection::new_bounded_digest_guarded(
        FailureAfterOffer {
            script,
            fail: fail.clone(),
        },
        core()?,
        fixture()?,
        Instant::now() + Duration::from_secs(78),
        &[],
        Some(plan),
    )
    .map_err(show)?;
    for _ in 0..10000 {
        if trace.borrow().writes.len() > offer.len() {
            break;
        }
        connection.poll().map_err(show)?;
    }
    let prefix = trace.borrow().writes.clone();
    assert!(prefix.len() > offer.len() && prefix.len() < full.len());
    assert_eq!(prefix, full[..prefix.len()]);
    fail.set(true);
    let mut failed = false;
    for _ in 0..100 {
        if connection.poll().is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed && connection.is_closed());
    assert_eq!(trace.borrow().writes, prefix);
    Ok(())
}
