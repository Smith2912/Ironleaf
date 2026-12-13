#![forbid(unsafe_code)]

use ironleaf_java::{
    configuration_exchange::{ConfigurationExchange, ExchangeError, ExchangeLimits, ExchangePhase},
    configuration_nested::{ClientboundNested, decode_clientbound},
};
use ironleaf_nbt::{
    RootMode,
    views::{ValueView, view_exact},
};
use ironleaf_wire::frame::{
    decode_compressed, decode_uncompressed, encode_compressed, encode_uncompressed,
};

const CORE: &[u8] = b"\x01\x09minecraft\x04core\x0426.3";

fn exchange(
    limits: ExchangeLimits,
    threshold: Option<usize>,
) -> Result<ConfigurationExchange, ExchangeError> {
    let mut owner =
        ConfigurationExchange::new_core_profile(limits)?.with_full_vanilla_runtime_additions()?;
    if let Some(t) = threshold {
        owner = owner.with_compression_threshold(t)?;
    }
    owner.consume_written(owner.output_plan().offer_bytes)?;
    Ok(owner)
}

fn frame(id: i32, payload: &[u8], threshold: Option<usize>) -> Result<Vec<u8>, ExchangeError> {
    let limits = ExchangeLimits::vanilla_full().frame;
    match threshold {
        None => encode_uncompressed(id, payload, limits),
        Some(t) => encode_compressed(id, payload, t, limits),
    }
    .map_err(ExchangeError::Wire)
}

fn transcript(
    packs: &[u8],
    threshold: Option<usize>,
) -> Result<Vec<(i32, Vec<u8>)>, ExchangeError> {
    let limits = ExchangeLimits::vanilla_full();
    let mut owner = exchange(limits, threshold)?;
    let reply = frame(7, packs, threshold)?;
    assert!(owner.receive(&reply[..reply.len() - 1])?.is_none());
    assert_eq!(owner.phase(), ExchangePhase::AwaitKnownPacks);
    if threshold == Some(256) {
        assert_eq!(owner.receive_consumed(&reply)?, Some(reply.len()));
    } else {
        assert_eq!(
            owner
                .receive(&reply)?
                .ok_or(ExchangeError::InvalidPlan)?
                .consumed,
            reply.len()
        );
    }
    let mut packets = vec![];
    let mut rest = owner.peek_output().ok_or(ExchangeError::NoOutput)?;
    let length = rest.len();
    assert_eq!(length, owner.output_plan().data_bytes);
    while !rest.is_empty() {
        let (id, body, n) = if let Some(t) = threshold {
            let pkt = decode_compressed(rest, t, limits.frame)
                .map_err(ExchangeError::Wire)?
                .ok_or(ExchangeError::InvalidPlan)?;
            (pkt.id, pkt.payload.into_owned(), pkt.consumed)
        } else {
            let pkt = decode_uncompressed(rest, limits.frame)
                .map_err(ExchangeError::Wire)?
                .ok_or(ExchangeError::InvalidPlan)?;
            (pkt.id, pkt.payload.to_vec(), pkt.consumed)
        };
        packets.push((id, body));
        rest = &rest[n..];
    }
    let ack = frame(3, &[], threshold)?;
    owner.consume_written(length - 1)?;
    assert_eq!(
        owner.receive_consumed(&ack),
        Err(ExchangeError::UnexpectedPacket)
    );
    owner.consume_written(1)?;
    assert_eq!(owner.peek_output(), Some(ack.as_slice()));
    owner.consume_written(ack.len())?;
    assert_eq!(owner.receive_consumed(&ack)?, Some(ack.len()));
    assert_eq!(owner.phase(), ExchangePhase::CandidateComplete);
    Ok(packets)
}

#[test]
fn rejected_core_inlines_every_registry_without_changing_ids_or_tags() -> Result<(), ExchangeError>
{
    let limits = ExchangeLimits::vanilla_full().nested;
    let accepted = transcript(CORE, None)?;
    let fallback = transcript(&[0], None)?;
    assert_eq!(fallback, transcript(&[0], Some(256))?);
    assert_eq!(
        fallback,
        transcript(b"\x01\x09minecraft\x04core\x0426.2", Some(0))?
    );
    assert_eq!(accepted.len(), 33);
    assert_eq!(fallback.len(), 33);
    assert_eq!(fallback[32], accepted[32]);
    assert_eq!(fallback[32].0, 0x0e);
    let ClientboundNested::Tags(groups) =
        decode_clientbound(0x0e, &fallback[32].1, limits).map_err(ExchangeError::Nested)?
    else {
        return Err(ExchangeError::InvalidPlan);
    };
    assert_eq!(groups.len(), 15);
    let mut poi = std::collections::BTreeMap::new();
    for group in groups.iter() {
        let group = group.map_err(ExchangeError::Nested)?;
        if group.registry == "minecraft:point_of_interest_type" {
            for tag in group.tags.iter() {
                let tag = tag.map_err(ExchangeError::Nested)?;
                let ids = tag
                    .entries
                    .iter()
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(ExchangeError::Nested)?;
                assert!(poi.insert(tag.name, ids).is_none());
            }
        }
    }
    assert_eq!(poi.len(), 3);
    assert_eq!(poi["minecraft:bee_home"], [15, 16]);
    assert_eq!(poi["minecraft:village"], (0..15).collect::<Vec<_>>());
    assert_eq!(
        poi["minecraft:acquirable_job_site"],
        (0..13).collect::<Vec<_>>()
    );
    let mut count = 0;
    for ((id, plain), (other_id, inline)) in accepted[..32].iter().zip(&fallback) {
        assert_eq!((*id, *other_id), (7, 7));
        let decode = |bytes| decode_clientbound(7, bytes, limits).map_err(ExchangeError::Nested);
        let ClientboundNested::RegistryData { registry, entries } = decode(plain)? else {
            return Err(ExchangeError::InvalidPlan);
        };
        let ClientboundNested::RegistryData {
            registry: other,
            entries: values,
        } = decode(inline)?
        else {
            return Err(ExchangeError::InvalidPlan);
        };
        assert_eq!(registry, other);
        assert_eq!(entries.len(), values.len());
        for (entry, value) in entries.iter().zip(values.iter()) {
            let entry = entry.map_err(ExchangeError::Nested)?;
            let value = value.map_err(ExchangeError::Nested)?;
            assert_eq!(entry.name, value.name);
            assert!(entry.value.is_none());
            let bytes = value
                .value
                .ok_or(ExchangeError::MissingRegistryValue)?
                .bytes();
            let root = view_exact(bytes, RootMode::UnnamedNetwork, limits.nbt)
                .map_err(|_| ExchangeError::InvalidPlan)?;
            match (registry, root.value) {
                ("minecraft:block_transformer", ValueView::List(list)) => assert!(!list.is_empty()),
                ("minecraft:world_clock", ValueView::Compound(_)) => assert_eq!(bytes, [10, 0]),
                (_, ValueView::Compound(fields)) => {
                    assert!(fields.entries().next().is_some());
                    let field = |k: &[u8]| {
                        fields
                            .find_unique(k)
                            .map_err(|_| ExchangeError::InvalidPlan)
                    };
                    match (registry, value.name) {
                        ("minecraft:dimension_type", dimension) => {
                            let skylight = match dimension {
                                "minecraft:overworld" | "minecraft:overworld_caves" => 1,
                                "minecraft:the_nether" | "minecraft:the_end" => 0,
                                _ => return Err(ExchangeError::InvalidPlan),
                            };
                            assert_eq!(
                                field(b"has_skylight")?,
                                Some(ValueView::Byte(skylight)),
                                "{dimension}"
                            );
                            if dimension == "minecraft:overworld" {
                                assert_eq!(field(b"min_y")?, Some(ValueView::Int(-64)));
                                assert_eq!(field(b"height")?, Some(ValueView::Int(384)));
                            }
                        }
                        ("minecraft:worldgen/biome", "minecraft:plains") => assert_eq!(
                            field(b"temperature")?,
                            Some(ValueView::FloatBits(0.8_f32.to_bits()))
                        ),
                        ("minecraft:damage_type", "minecraft:player_attack") => {
                            assert_eq!(field(b"message_id")?, Some(ValueView::String(b"player")))
                        }
                        ("minecraft:enchantment", "minecraft:sharpness") => {
                            assert_eq!(field(b"max_level")?, Some(ValueView::Int(5)))
                        }
                        _ => {}
                    }
                }
                _ => return Err(ExchangeError::InvalidPlan),
            }
            count += 1;
        }
    }
    assert_eq!(count, 432);
    Ok(())
}

#[test]
fn fallback_failure_never_exposes_elided_values() -> Result<(), ExchangeError> {
    let mut limits = ExchangeLimits::vanilla_full();
    limits.maximum_queued_bytes = exchange(limits, None)?.output_plan().total_bytes;
    let mut owner = exchange(limits, None)?;
    assert_eq!(
        owner.receive_consumed(&frame(7, &[0], None)?),
        Err(ExchangeError::QueueLimit)
    );
    assert_eq!(owner.phase(), ExchangePhase::AwaitKnownPacks);
    assert_eq!(owner.accepted_frames(), 0);
    assert!(owner.peek_output().is_none());
    let valid = frame(7, CORE, None)?;
    assert_eq!(owner.receive_consumed(&valid)?, Some(valid.len()));
    Ok(())
}
