//! Synthetic resolver-pair checks only: fabricated metadata is not a sealed session.
use super::*;
use ironleaf_host::diagnostic_connection::{
    FencedCoreInputs, GuardedConfigurationPlan, RetainedLoginTail, VacantFencedCore,
    host_terminal_pair,
};
use ironleaf_java::{
    configuration::ConfigurationLimits,
    configuration_exchange::ExchangeLimits,
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
    driver::BoundedTransport,
};
use ironleaf_nbt::NbtLimits;
use ironleaf_session_policy::SessionPolicy;
use std::time::Instant;

struct NoIo;
impl CandidateTransport for NoIo {
    fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
        Err(TransportFault)
    }
    fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
        Err(TransportFault)
    }
}
impl BoundedTransport for NoIo {
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        Err(TransportFault)
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        Err(TransportFault)
    }
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn fixture_exchange() -> Result<ConfigurationExchange, String> {
    let limits = ExchangeLimits {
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
    };
    let packet = configuration_nested::decode_clientbound(
        7,
        &[1, b'r', 1, 1, b'a', 1, 10, 0],
        limits.nested,
    )
    .map_err(show)?;
    ConfigurationExchange::new(&[CandidateConfigurationPayload::Nested(packet)], limits)
        .map_err(show)
}

#[test]
fn native_terminal_requires_actual_matching_fence_and_nonempty_metadata() -> Result<(), String> {
    let (fence, resolver) = host_terminal_pair();
    let (_, foreign_resolver) = host_terminal_pair();
    let core = VacantFencedCore::reserve()
        .fill(FencedCoreInputs {
            transport: NoIo,
            configuration: fixture_exchange()?,
            policy: SessionPolicy::Diagnostic,
            deadline: Instant::now() + Duration::from_secs(10),
            tail: RetainedLoginTail::new([0; 4096], 0, 0),
            plan: Some(GuardedConfigurationPlan::new(vec![], vec![]).map_err(show)?),
            fence,
        })
        .prepare()
        .map_err(|failure| show(failure.error()))?;
    let (_writer, receiver) = native_output_custody::pair();
    let mut custody = TakenNativeCustody {
        receiver,
        resolver,
        generation: Some(7),
        identity: Some([3; 16]),
    };
    assert!(custody.matches_configuration(&core));
    // Pairing alone cannot authenticate a generation or identity value.
    custody.generation = Some(8);
    custody.identity = Some([4; 16]);
    assert!(custody.matches_configuration(&core));
    custody.generation = Some(0);
    assert!(!custody.matches_configuration(&core));
    custody.generation = None;
    assert!(!custody.matches_configuration(&core));
    custody.generation = Some(7);
    custody.identity = None;
    assert!(!custody.matches_configuration(&core));
    custody.identity = Some([3; 16]);
    custody.resolver = foreign_resolver;
    assert!(!custody.matches_configuration(&core));
    Ok(())
}
