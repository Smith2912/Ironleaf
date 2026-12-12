//! Fictional original configuration transcripts, with no socket/auth/game execution.
use ironleaf_java::{
    configuration::{
        self, ClientInformation, ClientboundConfiguration, ConfigurationLimits, Identifiers,
        ServerboundConfiguration,
    },
    configuration_exchange::{
        ConfigurationExchange, ExchangeError, ExchangeEvent, ExchangeLimits, ExchangePhase,
    },
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};
const REGISTRY: &[u8] = &[1, b'r', 1, 1, b'a', 1, 10, 0];
const TAGS: &[u8] = &[1, 1, b'r', 1, 1, b't', 1, 0];
fn limits() -> ExchangeLimits {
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
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn nested(id: i32, bytes: &[u8]) -> Result<CandidateConfigurationPayload<'_>, String> {
    configuration_nested::decode_clientbound(id, bytes, limits().nested)
        .map(CandidateConfigurationPayload::Nested)
        .map_err(show)
}
fn exchange() -> Result<ConfigurationExchange, String> {
    ConfigurationExchange::new(&[nested(7, REGISTRY)?], limits()).map_err(show)
}
fn drain(exchange: &mut ConfigurationExchange) -> Result<Vec<u8>, String> {
    let bytes = exchange.peek_output().ok_or("no output")?.to_vec();
    exchange.consume_written(bytes.len()).map_err(show)?;
    Ok(bytes)
}
fn settings() -> Result<Vec<u8>, String> {
    let packet = ServerboundConfiguration::ClientInformation(ClientInformation {
        language: "en",
        view_distance: 2,
        chat_visibility: 0,
        chat_colors: true,
        model_customization: 0,
        main_hand: 1,
        text_filtering: false,
        allows_listing: true,
        particles: 0,
    });
    let body = configuration::encode_serverbound(&packet, limits().simple).map_err(show)?;
    encode_uncompressed(packet.id(), &body, limits().frame).map_err(show)
}

#[test]
fn exact_empty_offer_declared_data_and_finish_complete_only_after_drain() -> Result<(), String> {
    let mut exchange = exchange()?;
    assert_eq!(exchange.phase(), ExchangePhase::SendingOffer);
    assert_eq!(exchange.peek_output(), Some(&[2, 0x0f, 0][..]));
    assert_eq!(exchange.consume_written(4), Err(ExchangeError::WriteCount));
    exchange.consume_written(2).map_err(show)?;
    assert_eq!(
        exchange.receive(&[2, 7, 0]).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    assert_eq!(exchange.accepted_frames(), 0);
    exchange.consume_written(1).map_err(show)?;
    let step = exchange.receive(&[2, 7, 0]).map_err(show)?.ok_or("reply")?;
    assert!(matches!(step.event, ExchangeEvent::KnownPacksAccepted));
    assert_eq!(step.consumed, 3);
    let expected = [&[9, 7][..], REGISTRY, &[1, 3][..]].concat();
    assert_eq!(exchange.peek_output(), Some(expected.as_slice()));
    exchange.consume_written(expected.len() - 1).map_err(show)?;
    assert_eq!(
        exchange.receive(&[1, 3]).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    exchange.consume_written(1).map_err(show)?;
    assert_eq!(exchange.phase(), ExchangePhase::AwaitFinishAck);
    let finish = exchange.receive(&[1, 3]).map_err(show)?.ok_or("ack")?;
    assert!(matches!(finish.event, ExchangeEvent::FinishAcknowledged));
    assert_eq!(exchange.phase(), ExchangePhase::CandidateComplete);
    assert_eq!(exchange.accepted_frames(), 2);
    assert_eq!(
        exchange.receive(&[1, 3]).err(),
        Some(ExchangeError::Complete)
    );
    assert_eq!(exchange.consume_written(0), Err(ExchangeError::NoOutput));
    Ok(())
}

#[test]
fn incomplete_coalesced_and_selected_pack_inputs_preserve_unaccepted_state() -> Result<(), String> {
    let mut exchange = exchange()?;
    drain(&mut exchange)?;
    for input in [&[][..], &[2][..], &[2, 7][..]] {
        assert!(exchange.receive(input).map_err(show)?.is_none());
        assert_eq!(exchange.accepted_frames(), 0);
    }
    let selected = [8, 7, 1, 1, b'x', 1, b'y', 1, b'z'];
    assert_eq!(
        exchange.receive(&selected).err(),
        Some(ExchangeError::SelectedPacks)
    );
    assert_eq!(
        exchange.receive(&[3, 7, 0, 0]).err(),
        Some(ExchangeError::Simple(
            configuration::ConfigurationError::TrailingPayload
        ))
    );
    assert_eq!(
        exchange.receive(&[1, 3]).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    assert_eq!(exchange.phase(), ExchangePhase::AwaitKnownPacks);
    assert_eq!(exchange.accepted_frames(), 0);
    let coalesced = [2, 7, 0, 1, 3];
    assert_eq!(
        exchange
            .receive(&coalesced)
            .map_err(show)?
            .ok_or("reply")?
            .consumed,
        3
    );
    assert_eq!(exchange.phase(), ExchangePhase::SendingDataAndFinish);
    assert_eq!(
        exchange.receive(&coalesced[3..]).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    drain(&mut exchange)?;
    assert!(exchange.receive(&coalesced[3..]).map_err(show)?.is_some());
    Ok(())
}

#[test]
fn optional_client_information_is_borrowed_nonprogress_and_lifetime_bounded() -> Result<(), String>
{
    let mut policy = limits();
    policy.maximum_inbound_frames = 3;
    let mut exchange = ConfigurationExchange::new(&[nested(7, REGISTRY)?], policy).map_err(show)?;
    drain(&mut exchange)?;
    let input = settings()?;
    let step = exchange.receive(&input).map_err(show)?.ok_or("settings")?;
    let ExchangeEvent::ClientInformation(info) = step.event else {
        return Err("settings event".into());
    };
    assert_eq!(info.language, "en");
    assert!(
        info.language.as_ptr() >= input.as_ptr()
            && info.language.as_ptr() < input.as_ptr().wrapping_add(input.len())
    );
    assert_eq!(exchange.phase(), ExchangePhase::AwaitKnownPacks);
    exchange.receive(&[2, 7, 0]).map_err(show)?;
    drain(&mut exchange)?;
    exchange.receive(&input).map_err(show)?;
    assert_eq!(exchange.phase(), ExchangePhase::AwaitFinishAck);
    assert_eq!(exchange.accepted_frames(), 3);
    assert_eq!(
        exchange.receive(&[1, 3]).err(),
        Some(ExchangeError::InboundLimit)
    );
    assert_eq!(exchange.phase(), ExchangePhase::AwaitFinishAck);
    Ok(())
}

#[test]
fn plan_order_presence_duplicate_names_and_tag_domains_are_explicit_policy() -> Result<(), String> {
    let valid = nested(7, REGISTRY)?;
    let tags = nested(0x0e, TAGS)?;
    let features = CandidateConfigurationPayload::Simple(ClientboundConfiguration::Features(
        Identifiers::from_encoded(&[0], 64).map_err(show)?,
    ));
    assert!(ConfigurationExchange::new(&[features, valid, tags], limits()).is_ok());
    for plan in [
        vec![],
        vec![features],
        vec![tags, valid],
        vec![valid, features],
        vec![valid, tags, valid],
        vec![valid, valid],
    ] {
        assert!(ConfigurationExchange::new(&plan, limits()).is_err());
    }
    let missing = [1, b'r', 1, 1, b'a', 0];
    assert_eq!(
        ConfigurationExchange::new(&[nested(7, &missing)?], limits()).err(),
        Some(ExchangeError::MissingRegistryValue)
    );
    let duplicate = [1, b'r', 2, 1, b'a', 1, 10, 0, 1, b'a', 1, 10, 0];
    assert_eq!(
        ConfigurationExchange::new(&[nested(7, &duplicate)?], limits()).err(),
        Some(ExchangeError::DuplicateName)
    );
    for (bytes, error) in [
        (
            &[1, 1, b'x', 1, 1, b't', 1, 0][..],
            ExchangeError::UnknownTagRegistry,
        ),
        (
            &[1, 1, b'r', 1, 1, b't', 1, 1][..],
            ExchangeError::InvalidTagId,
        ),
        (
            &[1, 1, b'r', 1, 1, b't', 1, 0xff, 0xff, 0xff, 0xff, 0x0f][..],
            ExchangeError::InvalidTagId,
        ),
        (
            &[1, 1, b'r', 2, 1, b't', 0, 1, b't', 0][..],
            ExchangeError::DuplicateName,
        ),
        (
            &[2, 1, b'r', 0, 1, b'r', 0][..],
            ExchangeError::DuplicateName,
        ),
    ] {
        assert_eq!(
            ConfigurationExchange::new(&[valid, nested(0x0e, bytes)?], limits()).err(),
            Some(error)
        );
    }
    Ok(())
}

#[test]
fn exact_aggregate_limits_and_semantic_work_preflight_fail_closed() -> Result<(), String> {
    let plan = [nested(7, REGISTRY)?];
    let mut exact = limits();
    exact.maximum_plan_frames = 1;
    exact.maximum_queued_bytes = 15;
    exact.maximum_inbound_frames = 2;
    assert!(ConfigurationExchange::new(&plan, exact).is_ok());
    exact.maximum_queued_bytes = 14;
    assert_eq!(
        ConfigurationExchange::new(&plan, exact).err(),
        Some(ExchangeError::QueueLimit)
    );
    let mut policy = limits();
    policy.maximum_plan_frames = 0;
    assert_eq!(
        ConfigurationExchange::new(&plan, policy).err(),
        Some(ExchangeError::PlanLimit)
    );
    policy = limits();
    policy.maximum_validation_work = 0;
    assert_eq!(
        ConfigurationExchange::new(&plan, policy).err(),
        Some(ExchangeError::WorkLimit)
    );
    for policy in [
        ExchangeLimits {
            maximum_plan_frames: 65,
            ..limits()
        },
        ExchangeLimits {
            maximum_queued_bytes: 1_048_577,
            ..limits()
        },
        ExchangeLimits {
            maximum_inbound_frames: 65,
            ..limits()
        },
        ExchangeLimits {
            maximum_inbound_frames: 1,
            ..limits()
        },
        ExchangeLimits {
            maximum_validation_work: 1_048_577,
            ..limits()
        },
    ] {
        assert_eq!(
            ConfigurationExchange::new(&plan, policy).err(),
            Some(ExchangeError::InvalidLimits)
        );
    }
    let captured = nested(7, REGISTRY)?;
    let mut current = limits();
    current.nested.maximum_entries = 0;
    assert!(matches!(
        ConfigurationExchange::new(&[captured], current),
        Err(ExchangeError::Nested(_))
    ));
    Ok(())
}

#[test]
fn typed_host_registry_and_tags_flow_through_framing_and_exact_partial_drain() -> Result<(), String>
{
    use ironleaf_java::configuration_frame::decode_candidate_clientbound_configuration_frame;
    use ironleaf_java::configuration_nested::{ClientboundNested, NbtValue, builder::*};
    let value = NbtValue::from_encoded(&[10, 0], limits().nested).map_err(show)?;
    let entries = [RegistryEntryInput {
        name: "entry",
        value,
    }];
    let registry = encode_registry_data(
        RegistryInput {
            registry: "fictional",
            entries: &entries,
        },
        limits().nested,
    )
    .map_err(show)?;
    let tags = [TagInput {
        name: "test",
        entries: &[0],
    }];
    let groups = [TagGroupInput {
        registry: "fictional",
        tags: &tags,
    }];
    let tag_bytes = encode_tags(TagsInput { groups: &groups }, limits().nested).map_err(show)?;
    let mut owner = ConfigurationExchange::new(
        &[nested(7, &registry)?, nested(0x0e, &tag_bytes)?],
        limits(),
    )
    .map_err(show)?;
    assert_eq!(drain(&mut owner)?, [2, 15, 0]);
    owner
        .receive(&[2, 7, 0])
        .map_err(show)?
        .ok_or("known packs")?;
    let expected = owner.peek_output().ok_or("output")?.len();
    assert!(expected < 128);
    let mut written = Vec::new();
    for _ in 0..expected {
        written.push(owner.peek_output().ok_or("remaining")?[0]);
        owner.consume_written(1).map_err(show)?;
    }
    assert_eq!(owner.phase(), ExchangePhase::AwaitFinishAck);
    let mut offset = 0;
    for role in [7, 0x0e, 3] {
        let frame = decode_candidate_clientbound_configuration_frame(
            &written[offset..],
            limits().frame,
            limits().simple,
            limits().nested,
        )
        .map_err(show)?
        .ok_or("decoded output")?;
        match (role, frame.payload) {
            (
                7,
                CandidateConfigurationPayload::Nested(ClientboundNested::RegistryData {
                    registry,
                    entries,
                }),
            ) => {
                assert_eq!(registry, "fictional");
                let entry = entries.iter().next().ok_or("entry")?.map_err(show)?;
                assert_eq!(entry.name, "entry");
                assert_eq!(entry.value.ok_or("present")?.bytes(), [10, 0]);
            }
            (0x0e, CandidateConfigurationPayload::Nested(ClientboundNested::Tags(groups))) => {
                let group = groups.iter().next().ok_or("group")?.map_err(show)?;
                assert_eq!(group.registry, "fictional");
                let tag = group.tags.iter().next().ok_or("tag")?.map_err(show)?;
                assert_eq!(tag.name, "test");
                assert_eq!(tag.entries.iter().next().ok_or("id")?.map_err(show)?, 0);
            }
            (3, CandidateConfigurationPayload::Simple(ClientboundConfiguration::Finish)) => {}
            _ => return Err("unexpected output role".into()),
        }
        offset += frame.consumed;
    }
    assert_eq!(offset, written.len());
    owner.receive(&[1, 3]).map_err(show)?.ok_or("finish ack")?;
    assert_eq!(owner.phase(), ExchangePhase::CandidateComplete);
    Ok(())
}

fn brand() -> CandidateConfigurationPayload<'static> {
    CandidateConfigurationPayload::Simple(ClientboundConfiguration::CustomPayload {
        identifier: "minecraft:brand",
        payload: &[4, b'f', b'a', b'k', b'e'],
    })
}
fn features() -> Result<CandidateConfigurationPayload<'static>, String> {
    Ok(CandidateConfigurationPayload::Simple(
        ClientboundConfiguration::Features(
            Identifiers::from_encoded(&[1, 1, b'f'], 64).map_err(show)?,
        ),
    ))
}

#[test]
fn fictional_32_registry_preamble_plan_has_exact_combined_frame_and_byte_caps() -> Result<(), String>
{
    use ironleaf_java::configuration_frame::decode_candidate_clientbound_configuration_frame;
    use ironleaf_java::configuration_nested::ClientboundNested;
    // Original fictional records, not captured registry contents or numeric IDs.
    let bodies: Vec<Vec<u8>> = (0..32)
        .map(|index| {
            let name = format!("r{index:02}");
            let mut body = vec![3];
            body.extend_from_slice(name.as_bytes());
            body.extend_from_slice(&[1, 1, b'a', 1, 10, 0]);
            body
        })
        .collect();
    let tag_body = [1, 3, b'r', b'0', b'0', 1, 1, b't', 1, 0];
    let mut plan: Vec<_> = bodies
        .iter()
        .map(|body| nested(7, body))
        .collect::<Result<_, _>>()?;
    plan.push(nested(0x0e, &tag_body)?);
    let prefix = [brand(), features()?];
    let mut policy = limits();
    policy.maximum_plan_frames = 35;
    // Brand23 + Features5 + offer3 + 32 registry12 + Tags12 + Finish2.
    policy.maximum_queued_bytes = 429;
    let mut owner =
        ConfigurationExchange::new_with_preamble(&prefix, &plan, policy).map_err(show)?;
    let mut smaller = policy;
    smaller.maximum_plan_frames = 34;
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&prefix, &plan, smaller).err(),
        Some(ExchangeError::PlanLimit)
    );
    smaller = policy;
    smaller.maximum_queued_bytes = 428;
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&prefix, &plan, smaller).err(),
        Some(ExchangeError::QueueLimit)
    );
    let offer = drain(&mut owner)?;
    let mut literal = vec![22, 1, 15];
    literal.extend_from_slice(b"minecraft:brand");
    literal.extend_from_slice(&[4, b'f', b'a', b'k', b'e', 4, 0x0d, 1, 1, b'f', 2, 0x0f, 0]);
    assert_eq!(offer, literal);
    owner.receive(&[2, 7, 0]).map_err(show)?.ok_or("packs")?;
    let output = drain(&mut owner)?;
    assert_eq!(offer.len() + output.len(), 429);
    let mut offset = 0;
    for index in 0..32 {
        let frame = decode_candidate_clientbound_configuration_frame(
            &output[offset..],
            policy.frame,
            policy.simple,
            policy.nested,
        )
        .map_err(show)?
        .ok_or("registry")?;
        match frame.payload {
            CandidateConfigurationPayload::Nested(ClientboundNested::RegistryData {
                registry,
                entries,
            }) => {
                assert_eq!(registry, format!("r{index:02}"));
                assert_eq!(entries.len(), 1);
                let entry = entries.iter().next().ok_or("entry")?.map_err(show)?;
                assert_eq!(entry.name, "a");
                assert_eq!(entry.value.ok_or("present")?.bytes(), [10, 0]);
            }
            _ => return Err("wrong registry role".into()),
        }
        offset += frame.consumed;
    }
    assert_eq!(
        &output[offset..],
        &[11, 0x0e, 1, 3, b'r', b'0', b'0', 1, 1, b't', 1, 0, 1, 3]
    );
    owner.receive(&[1, 3]).map_err(show)?.ok_or("ack")?;
    assert_eq!(owner.phase(), ExchangePhase::CandidateComplete);
    assert_eq!(owner.accepted_frames(), 2);
    Ok(())
}

#[test]
fn both_preamble_orders_require_whole_offer_drain_and_old_new_keeps_features_after_reply()
-> Result<(), String> {
    let registry = nested(7, REGISTRY)?;
    for prefix in [[brand(), features()?], [features()?, brand()]] {
        let mut owner = ConfigurationExchange::new_with_preamble(&prefix, &[registry], limits())
            .map_err(show)?;
        let initial = owner.peek_output().ok_or("offer")?.to_vec();
        assert_eq!(initial.len(), 31);
        assert_eq!(&initial[28..], &[2, 15, 0]);
        assert_eq!(
            initial[1],
            match prefix[0] {
                CandidateConfigurationPayload::Simple(ClientboundConfiguration::Features(_)) => 13,
                _ => 1,
            }
        );
        assert_eq!(owner.consume_written(32), Err(ExchangeError::WriteCount));
        assert_eq!(owner.peek_output(), Some(initial.as_slice()));
        owner.consume_written(28).map_err(show)?;
        assert_eq!(owner.peek_output(), Some(&[2, 15, 0][..]));
        assert_eq!(
            owner.receive(&[2, 7, 0]).err(),
            Some(ExchangeError::UnexpectedPacket)
        );
        assert_eq!(owner.accepted_frames(), 0);
        owner.consume_written(2).map_err(show)?;
        assert_eq!(owner.phase(), ExchangePhase::SendingOffer);
        assert_eq!(
            owner.receive(&[2, 7, 0]).err(),
            Some(ExchangeError::UnexpectedPacket)
        );
        assert_eq!(owner.peek_output(), Some(&[0][..]));
        owner.consume_written(1).map_err(show)?;
        assert_eq!(owner.phase(), ExchangePhase::AwaitKnownPacks);
        owner.receive(&[2, 7, 0]).map_err(show)?.ok_or("packs")?;
        assert_eq!(
            drain(&mut owner)?,
            [&[9, 7][..], REGISTRY, &[1, 3]].concat()
        );
    }
    let mut legacy =
        ConfigurationExchange::new(&[features()?, registry], limits()).map_err(show)?;
    assert_eq!(drain(&mut legacy)?, [2, 15, 0]);
    legacy.receive(&[2, 7, 0]).map_err(show)?.ok_or("packs")?;
    assert_eq!(
        drain(&mut legacy)?,
        [&[4, 13, 1, 1, b'f', 9, 7][..], REGISTRY, &[1, 3]].concat()
    );
    Ok(())
}

#[test]
fn preamble_duplicates_channels_late_roles_and_current_policy_are_refused() -> Result<(), String> {
    let registry = nested(7, REGISTRY)?;
    let tags = nested(14, TAGS)?;
    let other = CandidateConfigurationPayload::Simple(ClientboundConfiguration::CustomPayload {
        identifier: "fictional:other",
        payload: &[],
    });
    let finish = CandidateConfigurationPayload::Simple(ClientboundConfiguration::Finish);
    for prefix in [
        vec![brand(), brand()],
        vec![features()?, features()?],
        vec![brand(), features()?, brand()],
        vec![other],
        vec![registry],
        vec![tags],
        vec![finish],
    ] {
        assert_eq!(
            ConfigurationExchange::new_with_preamble(&prefix, &[registry], limits()).err(),
            Some(ExchangeError::InvalidPlan)
        );
    }
    for plan in [
        vec![brand(), registry],
        vec![registry, brand()],
        vec![registry, features()?],
        vec![features()?, registry],
    ] {
        assert_eq!(
            ConfigurationExchange::new_with_preamble(&[features()?], &plan, limits()).err(),
            Some(ExchangeError::InvalidPlan)
        );
    }
    let captured = features()?;
    let mut policy = limits();
    policy.simple.maximum_list_entries = 0;
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&[captured], &[registry], policy).err(),
        Some(ExchangeError::Simple(
            configuration::ConfigurationError::ListLimit
        ))
    );
    policy = limits();
    policy.simple.maximum_rest_bytes = 4;
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&[brand()], &[registry], policy).err(),
        Some(ExchangeError::Simple(
            configuration::ConfigurationError::RestLimit
        ))
    );
    policy = limits();
    policy.simple.maximum_payload_bytes = 20;
    policy.simple.maximum_rest_bytes = 20;
    policy.simple.maximum_cookie_bytes = 20;
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&[brand()], &[registry], policy).err(),
        Some(ExchangeError::Simple(
            configuration::ConfigurationError::PayloadLimit
        ))
    );
    policy = limits();
    policy.frame.maximum_body_bytes = 21;
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&[brand()], &[registry], policy).err(),
        Some(ExchangeError::Wire(ironleaf_wire::WireError::LimitExceeded))
    );
    policy = limits();
    policy.maximum_validation_work = 0;
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&[brand(), features()?], &[registry], policy)
            .err(),
        Some(ExchangeError::WorkLimit)
    );
    Ok(())
}

#[test]
fn combined_64_caller_frames_are_allowed_but_65_and_policy_overflow_are_refused()
-> Result<(), String> {
    let bodies: Vec<Vec<u8>> = (0..63)
        .map(|index| {
            let name = format!("e{index:03}");
            let mut body = vec![4];
            body.extend_from_slice(name.as_bytes());
            body.push(0);
            body
        })
        .collect();
    let plan: Vec<_> = bodies
        .iter()
        .map(|body| nested(7, body))
        .collect::<Result<_, _>>()?;
    let mut policy = limits();
    policy.maximum_plan_frames = 64;
    assert!(
        ConfigurationExchange::new_with_preamble(&[brand(), features()?], &plan[..62], policy)
            .is_ok()
    );
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&[brand(), features()?], &plan, policy).err(),
        Some(ExchangeError::PlanLimit)
    );
    policy.maximum_plan_frames = 65;
    assert_eq!(
        ConfigurationExchange::new_with_preamble(&[], &[nested(7, REGISTRY)?], policy).err(),
        Some(ExchangeError::InvalidLimits)
    );
    Ok(())
}

#[test]
fn unsupported_inbound_roles_preserve_all_active_phases_counts_and_output() -> Result<(), String> {
    let mut owner =
        ConfigurationExchange::new_with_preamble(&[brand()], &[nested(7, REGISTRY)?], limits())
            .map_err(show)?;
    // Independently authored exact frames, not captured peer requests.
    let refused = [
        vec![4, 1, 1, b'x', 0],                  // CookieResponse absent payload.
        vec![9, 4, 0, 0, 0, 0, 0, 0, 0, 0],      // KeepAlive.
        vec![5, 5, 0, 0, 0, 0],                  // Pong.
        [&[18, 6][..], &[0; 16], &[0]].concat(), // ResourcePackResult.
        vec![1, 9],                              // AcceptConduct.
    ];
    for phase in [
        ExchangePhase::SendingOffer,
        ExchangePhase::AwaitKnownPacks,
        ExchangePhase::SendingDataAndFinish,
        ExchangePhase::AwaitFinishAck,
    ] {
        assert_eq!(owner.phase(), phase);
        let count = owner.accepted_frames();
        let output = owner.peek_output().map(<[u8]>::to_vec);
        for input in &refused {
            assert_eq!(
                owner.receive(input).err(),
                Some(ExchangeError::UnexpectedPacket)
            );
            assert_eq!(owner.phase(), phase);
            assert_eq!(owner.accepted_frames(), count);
            assert_eq!(owner.peek_output(), output.as_deref());
        }
        assert_eq!(
            owner.receive(&[1, 8]).err(),
            Some(ExchangeError::Simple(
                configuration::ConfigurationError::Wire(ironleaf_wire::WireError::Incomplete)
            ))
        );
        assert_eq!(
            owner.receive(&[1, 10]).err(),
            Some(ExchangeError::Simple(
                configuration::ConfigurationError::UnknownPacketId(10)
            ))
        );
        assert!(owner.receive(&[1]).map_err(show)?.is_none());
        assert_eq!(owner.phase(), phase);
        assert_eq!(owner.accepted_frames(), count);
        assert_eq!(owner.peek_output(), output.as_deref());
        match phase {
            ExchangePhase::SendingOffer | ExchangePhase::SendingDataAndFinish => {
                drain(&mut owner)?;
            }
            ExchangePhase::AwaitKnownPacks => {
                owner.receive(&[2, 7, 0]).map_err(show)?.ok_or("packs")?;
            }
            _ => {}
        }
    }
    Ok(())
}

// Fixed-profile inputs are original immutable artifacts, never captured client bytes.
const CORE_ECHO: &[u8] = b"\x01\x09minecraft\x04core\x0426.3";
fn core_limits() -> ExchangeLimits {
    let mut value = limits();
    value.frame.maximum_body_bytes = 4096;
    value.simple.maximum_payload_bytes = 4096;
    value.nested.maximum_payload_bytes = 4096;
    value.nested.maximum_entries = 256;
    value.nested.maximum_text_bytes = 4096;
    value.maximum_plan_frames = 33;
    value.maximum_queued_bytes = 65536;
    value
}
fn core_reply(bytes: &[u8]) -> Result<Vec<u8>, String> {
    encode_uncompressed(7, bytes, core_limits().frame).map_err(show)
}
#[test]
fn fixed_core_echo_releases_32_omitted_registries_and_tags_before_separate_finish()
-> Result<(), String> {
    use ironleaf_java::configuration_nested::ClientboundNested;
    let mut owner = ConfigurationExchange::new_core_profile(core_limits()).map_err(show)?;
    let plan = owner.output_plan();
    let mut offer = vec![22, 15];
    offer.extend_from_slice(CORE_ECHO);
    assert_eq!(owner.peek_output(), Some(offer.as_slice()));
    assert_eq!(plan.offer_bytes, offer.len());
    assert_eq!(plan.finish_bytes, 2);
    assert_eq!(plan.total_bytes, plan.offer_bytes + plan.data_bytes + 2);
    assert_eq!(plan.maximum_cipher_updates(4096).map_err(show)?, 4);
    let reply = core_reply(CORE_ECHO)?;
    assert_eq!(
        owner.receive(&reply).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    owner.consume_written(offer.len() - 1).map_err(show)?;
    assert!(!owner.is_initial_output_boundary());
    assert_eq!(
        owner.receive(&reply).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    owner.consume_written(1).map_err(show)?;
    let step = owner.receive(&reply).map_err(show)?.ok_or("core echo")?;
    assert!(matches!(step.event, ExchangeEvent::KnownPacksAccepted));
    let data = owner.peek_output().ok_or("data")?.to_vec();
    assert_eq!(data.len(), plan.data_bytes);
    let mut rest = data.as_slice();
    let mut registries = 0;
    let mut entries = 0;
    let mut empty = 0;
    let mut tag_groups = 0;
    while !rest.is_empty() {
        let frame = ironleaf_wire::frame::decode_uncompressed(rest, core_limits().frame)
            .map_err(show)?
            .ok_or("frame")?;
        assert!(frame.id == 7 || frame.id == 14);
        match configuration_nested::decode_clientbound(
            frame.id,
            frame.payload,
            core_limits().nested,
        )
        .map_err(show)?
        {
            ClientboundNested::RegistryData { entries: list, .. } => {
                assert_eq!(tag_groups, 0);
                registries += 1;
                entries += list.len();
                empty += usize::from(list.is_empty());
                for entry in list.iter() {
                    assert!(entry.map_err(show)?.value.is_none());
                }
            }
            ClientboundNested::Tags(groups) => {
                assert_eq!(registries, 32);
                tag_groups = groups.len();
                let mut fire = None;
                for group in groups.iter() {
                    let group = group.map_err(show)?;
                    if group.registry == "minecraft:damage_type" {
                        for tag in group.tags.iter() {
                            let tag = tag.map_err(show)?;
                            if tag.name == "minecraft:is_fire" {
                                fire = Some(
                                    tag.entries
                                        .iter()
                                        .collect::<Result<Vec<_>, _>>()
                                        .map_err(show)?,
                                );
                            }
                        }
                    }
                }
                assert_eq!(fire, Some(vec![0, 1, 3, 4, 5]));
                assert!(rest[..frame.consumed].ends_with(&[2, 0xce, 2, 0xd9, 5]));
            }
            _ => return Err("unexpected role in fixed core profile output".to_owned()),
        }
        rest = &rest[frame.consumed..];
    }
    assert_eq!((registries, entries, empty, tag_groups), (32, 108, 9, 7));
    assert_eq!(
        owner.receive(&[1, 3]).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    owner.consume_written(data.len() - 1).map_err(show)?;
    assert_eq!(owner.peek_output(), Some(&data[data.len() - 1..]));
    assert_eq!(owner.consume_written(2), Err(ExchangeError::WriteCount));
    owner.consume_written(1).map_err(show)?;
    assert_eq!(owner.phase(), ExchangePhase::SendingDataAndFinish);
    assert_eq!(owner.peek_output(), Some(&[1, 3][..]));
    assert_eq!(
        owner.receive(&[1, 3]).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    owner.consume_written(1).map_err(show)?;
    assert_eq!(owner.peek_output(), Some(&[3][..]));
    owner.consume_written(1).map_err(show)?;
    assert_eq!(owner.phase(), ExchangePhase::AwaitFinishAck);
    assert!(matches!(
        owner.receive(&[1, 3]).map_err(show)?.ok_or("ACK")?.event,
        ExchangeEvent::FinishAcknowledged
    ));
    assert_eq!(owner.phase(), ExchangePhase::CandidateComplete);
    assert_eq!(owner.accepted_frames(), 2);
    Ok(())
}
#[test]
fn core_empty_extra_duplicate_wrong_version_and_malformed_replies_never_release_data()
-> Result<(), String> {
    let wrong = b"\x01\x09minecraft\x04core\x0426.2";
    let extra = [&[2][..], &CORE_ECHO[1..], &CORE_ECHO[1..]].concat();
    let foreign = b"\x01\x09minecraft\x05other\x0426.3";
    for payload in [
        &[0][..],
        wrong.as_slice(),
        extra.as_slice(),
        foreign.as_slice(),
    ] {
        let mut owner = ConfigurationExchange::new_core_profile(core_limits()).map_err(show)?;
        let offer = owner.peek_output().ok_or("offer")?.len();
        owner.consume_written(offer).map_err(show)?;
        let reply = core_reply(payload)?;
        assert_eq!(
            owner.receive(&reply).err(),
            Some(ExchangeError::Core(
                ironleaf_java::core_profile_preview::CorePreviewError::PackMismatch
            ))
        );
        assert_eq!(owner.phase(), ExchangePhase::AwaitKnownPacks);
        assert_eq!(owner.accepted_frames(), 0);
        assert!(owner.peek_output().is_none());
        let valid = core_reply(CORE_ECHO)?;
        owner.receive(&valid).map_err(show)?.ok_or("valid")?;
        assert_eq!(
            owner.peek_output().ok_or("data")?.len(),
            owner.output_plan().data_bytes
        );
    }
    let mut owner = ConfigurationExchange::new_core_profile(core_limits()).map_err(show)?;
    let offer = owner.peek_output().ok_or("offer")?.len();
    owner.consume_written(offer).map_err(show)?;
    assert!(owner.receive(&[2, 7, 1]).is_err());
    assert_eq!(owner.accepted_frames(), 0);
    assert_eq!(owner.phase(), ExchangePhase::AwaitKnownPacks);
    assert_eq!(
        owner.receive(&[1, 3]).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    Ok(())
}
#[test]
fn core_constructor_aggregate_plan_work_and_current_codec_caps_are_atomic() -> Result<(), String> {
    let owner = ConfigurationExchange::new_core_profile(core_limits()).map_err(show)?;
    let total = owner.output_plan().total_bytes;
    let mut exact = core_limits();
    exact.maximum_queued_bytes = total;
    assert!(ConfigurationExchange::new_core_profile(exact).is_ok());
    exact.maximum_queued_bytes = total - 1;
    assert_eq!(
        ConfigurationExchange::new_core_profile(exact).err(),
        Some(ExchangeError::QueueLimit)
    );
    let mut policy = core_limits();
    policy.maximum_plan_frames = 32;
    assert_eq!(
        ConfigurationExchange::new_core_profile(policy).err(),
        Some(ExchangeError::PlanLimit)
    );
    let mut policy = core_limits();
    policy.maximum_validation_work = 0;
    assert_eq!(
        ConfigurationExchange::new_core_profile(policy).err(),
        Some(ExchangeError::WorkLimit)
    );
    let mut policy = core_limits();
    policy.nested.maximum_entries = 0;
    assert!(ConfigurationExchange::new_core_profile(policy).is_err());
    let mut policy = core_limits();
    policy.simple.maximum_list_entries = 0;
    assert!(ConfigurationExchange::new_core_profile(policy).is_err());
    let mut policy = core_limits();
    policy.frame.maximum_body_bytes = 1;
    assert!(ConfigurationExchange::new_core_profile(policy).is_err());
    assert_eq!(
        owner.output_plan().maximum_cipher_updates(0),
        Err(ExchangeError::InvalidLimits)
    );
    assert_eq!(
        owner.output_plan().maximum_cipher_updates(4097),
        Err(ExchangeError::InvalidLimits)
    );
    Ok(())
}
#[test]
fn core_fragmented_echo_optional_settings_and_fresh_owner_custody_are_bounded() -> Result<(), String>
{
    let mut first = ConfigurationExchange::new_core_profile(core_limits()).map_err(show)?;
    let mut second = ConfigurationExchange::new_core_profile(core_limits()).map_err(show)?;
    let reply = core_reply(CORE_ECHO)?;
    let offer = first.peek_output().ok_or("offer")?.len();
    first.consume_written(offer).map_err(show)?;
    let settings = settings()?;
    assert!(matches!(
        first
            .receive(&settings)
            .map_err(show)?
            .ok_or("settings")?
            .event,
        ExchangeEvent::ClientInformation(_)
    ));
    assert_eq!(first.phase(), ExchangePhase::AwaitKnownPacks);
    for end in 0..reply.len() {
        assert!(first.receive(&reply[..end]).map_err(show)?.is_none());
        assert_eq!(first.accepted_frames(), 1);
    }
    let mut coalesced = reply.clone();
    coalesced.extend_from_slice(&[1, 3]);
    let step = first.receive(&coalesced).map_err(show)?.ok_or("echo")?;
    assert_eq!(step.consumed, reply.len()); // driver classifies trailing data in this phase
    assert_eq!(second.phase(), ExchangePhase::SendingOffer);
    assert!(second.is_initial_output_boundary());
    assert_eq!(
        second.receive(&reply).err(),
        Some(ExchangeError::UnexpectedPacket)
    );
    second.consume_written(1).map_err(show)?;
    assert!(!second.is_initial_output_boundary());
    assert_eq!(first.accepted_frames(), 2);
    assert_eq!(second.accepted_frames(), 0);
    Ok(())
}

#[test]
fn optional_settings_and_opaque_payload_preserve_every_active_phase_and_output()
-> Result<(), String> {
    let mut owner = exchange()?;
    let settings = settings()?;
    let payload =
        encode_uncompressed(2, b"\x0fminecraft:brand\x02il", limits().frame).map_err(show)?;
    for phase in [
        ExchangePhase::SendingOffer,
        ExchangePhase::AwaitKnownPacks,
        ExchangePhase::SendingDataAndFinish,
        ExchangePhase::AwaitFinishAck,
    ] {
        assert_eq!(owner.phase(), phase);
        if owner.peek_output().is_some_and(|bytes| bytes.len() > 1) {
            owner.consume_written(1).map_err(show)?;
        }
        let output = owner.peek_output().map(<[u8]>::to_vec);
        let before = owner.accepted_frames();
        for end in 0..payload.len() {
            assert!(owner.receive(&payload[..end]).map_err(show)?.is_none());
            assert_eq!(owner.accepted_frames(), before);
            assert_eq!(owner.peek_output(), output.as_deref());
        }
        assert!(matches!(
            owner
                .receive(&settings)
                .map_err(show)?
                .ok_or("settings")?
                .event,
            ExchangeEvent::ClientInformation(_)
        ));
        match owner
            .receive(&payload)
            .map_err(show)?
            .ok_or("payload")?
            .event
        {
            ExchangeEvent::CustomPayload {
                identifier,
                payload,
            } => {
                assert_eq!(identifier, "minecraft:brand");
                assert_eq!(payload, b"\x02il");
            }
            _ => return Err("payload event".into()),
        }
        assert_eq!(owner.accepted_frames(), before + 2);
        assert_eq!(owner.phase(), phase);
        assert_eq!(owner.peek_output(), output.as_deref());
        match phase {
            ExchangePhase::SendingOffer | ExchangePhase::SendingDataAndFinish => {
                drain(&mut owner)?;
            }
            ExchangePhase::AwaitKnownPacks => {
                owner.receive(&[2, 7, 0]).map_err(show)?;
            }
            _ => {}
        }
    }
    owner.receive(&[1, 3]).map_err(show)?;
    assert_eq!(owner.receive(&payload).err(), Some(ExchangeError::Complete));
    Ok(())
}

#[test]
fn malformed_custom_payload_is_atomic_and_optional_traffic_exhausts_original_cap()
-> Result<(), String> {
    let mut policy = limits();
    policy.maximum_inbound_frames = 2;
    policy.simple.maximum_rest_bytes = 1;
    let mut owner = ConfigurationExchange::new(&[nested(7, REGISTRY)?], policy).map_err(show)?;
    let output = owner.peek_output().ok_or("offer")?.to_vec();
    for body in [&b"\x01\xff"[..], &b"\x03x"[..], &b"\x01xab"[..]] {
        let packet = encode_uncompressed(2, body, policy.frame).map_err(show)?;
        assert!(owner.receive(&packet).is_err());
        assert_eq!(owner.accepted_frames(), 0);
        assert_eq!(owner.phase(), ExchangePhase::SendingOffer);
        assert_eq!(owner.peek_output(), Some(output.as_slice()));
    }
    let packet = encode_uncompressed(2, b"\x01xa", policy.frame).map_err(show)?;
    owner.receive(&packet).map_err(show)?;
    owner.receive(&packet).map_err(show)?;
    assert_eq!(
        owner.receive(&packet).err(),
        Some(ExchangeError::InboundLimit)
    );
    assert_eq!(owner.accepted_frames(), 2);
    assert_eq!(owner.phase(), ExchangePhase::SendingOffer);
    assert_eq!(owner.peek_output(), Some(output.as_slice()));
    Ok(())
}

#[test]
fn initializer_tags_must_be_paid_before_core_output_allocation() -> Result<(), String> {
    use ironleaf_java::core_profile::CandidateCoreProfile;
    let profile = CandidateCoreProfile::new().map_err(show)?;
    // Exactly the former three-tag policy's work allowance. Before the repair
    // this constructor succeeded; it must now refuse the unpaid initializer set.
    let mut old_work = 0;
    let mut name = |s: &str| {
        old_work += s.len() + 1;
    };
    for r in profile.registries() {
        name(r.registry);
        for entry in r.entries {
            name(entry);
        }
    }
    for tag in profile.timeline_tags() {
        name(tag.registry);
        name(tag.name);
        for entry in tag.entries {
            name(entry);
        }
    }
    for tag in profile.static_tag_bindings() {
        name(tag.registry);
        name(tag.name);
        for member in tag.members {
            name(member.name());
        }
    }
    let mut policy = core_limits();
    policy.maximum_validation_work = old_work;
    assert_eq!(
        ConfigurationExchange::new_core_profile(policy).err(),
        Some(ExchangeError::WorkLimit)
    );
    assert!(ConfigurationExchange::new_core_profile(core_limits()).is_ok());
    Ok(())
}

#[test]
fn planned_output_comparison_requires_negotiated_matching_context_and_is_read_only()
-> Result<(), String> {
    let different = [1, b'r', 1, 1, b'b', 1, 10, 0];
    let mut owner = exchange()?;
    let mut equal = exchange()?;
    let mut unequal =
        ConfigurationExchange::new(&[nested(7, &different)?], limits()).map_err(show)?;
    let offer = owner.peek_output().ok_or("offer")?.to_vec();
    let expected = [&[9, 7][..], REGISTRY, &[1, 3][..]].concat();
    let changed = [&[9, 7][..], &different, &[1, 3][..]].concat();
    assert_eq!(expected.len(), changed.len());
    assert_eq!(
        owner.compare_planned_output(&offer, &expected),
        Err(ExchangeError::UnexpectedPacket)
    );
    for exchange in [&mut owner, &mut equal, &mut unequal] {
        drain(exchange)?;
        assert_eq!(
            exchange.compare_planned_output(&offer, &expected),
            Err(ExchangeError::UnexpectedPacket)
        );
        exchange.receive(&[2, 7, 0]).map_err(show)?.ok_or("packs")?;
    }
    assert_eq!(owner.compare_planned_output(&offer, &expected), Ok(true));
    assert_eq!(equal.compare_planned_output(&offer, &expected), Ok(true));
    assert_eq!(unequal.compare_planned_output(&offer, &expected), Ok(false));
    assert_eq!(owner.compare_planned_output(&offer, &changed), Ok(false));
    owner.consume_written(1).map_err(show)?;
    let before = owner.peek_output().ok_or("partial")?.to_vec();
    let count = owner.accepted_frames();
    assert_eq!(owner.compare_planned_output(&offer, &expected), Ok(true));
    assert_eq!(
        owner.compare_planned_output(&[0], &expected),
        Err(ExchangeError::InvalidPlan)
    );
    let core_offer = ConfigurationExchange::new_core_profile(core_limits())
        .map_err(show)?
        .peek_output()
        .ok_or("core offer")?
        .to_vec();
    assert_eq!(
        owner.compare_planned_output(&core_offer, &expected),
        Err(ExchangeError::InvalidPlan)
    );
    let oversized = vec![0; 1_048_577];
    assert_eq!(
        owner.compare_planned_output(&offer, &oversized),
        Err(ExchangeError::QueueLimit)
    );
    assert_eq!(
        owner.compare_planned_output(&oversized, &expected),
        Err(ExchangeError::QueueLimit)
    );
    assert_eq!(owner.phase(), ExchangePhase::SendingDataAndFinish);
    assert_eq!(owner.accepted_frames(), count);
    assert_eq!(owner.peek_output(), Some(before.as_slice()));
    drain(&mut owner)?;
    assert_eq!(
        owner.compare_planned_output(&offer, &expected),
        Err(ExchangeError::UnexpectedPacket)
    );
    assert_eq!(owner.phase(), ExchangePhase::AwaitFinishAck);
    assert_eq!(owner.accepted_frames(), count);
    assert!(owner.peek_output().is_none());
    Ok(())
}

#[test]
fn planned_core_comparison_keeps_segmented_finish_and_partial_state() -> Result<(), String> {
    let mut owner = ConfigurationExchange::new_core_profile(core_limits()).map_err(show)?;
    let offer = drain(&mut owner)?;
    owner
        .receive(&core_reply(CORE_ECHO)?)
        .map_err(show)?
        .ok_or("packs")?;
    let mut expected = owner.peek_output().ok_or("data")?.to_vec();
    expected.extend_from_slice(&[1, 3]);
    assert_eq!(owner.compare_planned_output(&offer, &expected), Ok(true));
    drain(&mut owner)?;
    assert_eq!(owner.peek_output(), Some(&[1, 3][..]));
    owner.consume_written(1).map_err(show)?;
    assert_eq!(owner.compare_planned_output(&offer, &expected), Ok(true));
    assert_eq!(owner.peek_output(), Some(&[3][..]));
    owner.consume_written(1).map_err(show)?;
    assert_eq!(owner.phase(), ExchangePhase::AwaitFinishAck);
    assert_eq!(
        owner.compare_planned_output(&offer, &expected),
        Err(ExchangeError::UnexpectedPacket)
    );
    Ok(())
}
