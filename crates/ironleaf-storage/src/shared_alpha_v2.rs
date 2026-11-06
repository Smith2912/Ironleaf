//! Explicit isolated-alpha provenance envelope. This codec does not authenticate
//! an operator, qualify native IDs, or authorize a running server.
use crate::shared_alpha_record::{
    SharedAlphaRecord, SurvivalError, SurvivalLimits, decode_shared_alpha_record,
    encode_shared_alpha_record, validate_shared_alpha_record,
};
use ironleaf_sim::player_motion::MotionProfile;

const MAGIC: &[u8; 5] = b"ILA2\x01";
const FIXED: usize =
    5 + 16 + 16 + 4 + 1 + 1 + 4 + 4 + 4 + 2 + 4 + 8 + 1 + 1 + 8 + 32 + 32 + 4 + 1 + 4;
const TICK_BYTES: usize = 16 + 4 + 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlphaWorldPolicyV2 {
    pub world_id: [u8; 16],
    pub policy_id: [u8; 16],
    pub protocol_version: u32,
    pub dimension: AlphaDimensionV2,
    pub biome: AlphaBiomeV2,
    /// Explicit caller-declared scoped IDs; not registry qualification.
    pub dimension_id: i32,
    pub biome_id: i32,
    pub minimum_y: i32,
    pub height: u16,
    pub sea_level: i32,
    /// Exact Join wire field, not an inferred generation seed.
    pub join_seed: i64,
    /// Only the existing original fixed-yard recipe is supported here.
    pub generation_kind: OriginalGenerationV2,
    /// None explicitly means generation seed is unknown, never zero by default.
    pub generation_seed: Option<i64>,
    /// Caller-declared versioned generation settings identity.
    pub generation_settings: [u8; 32],
    /// Exact IEEE-754 bits: jump impulse, gravity, drag, maximum fall speed.
    pub motion_profile_bits: [u64; 4],
    pub scheduler_version: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlphaDimensionV2 {
    Overworld,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlphaBiomeV2 {
    Plains,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalGenerationV2 {
    FixedYardV1,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidentTickV2 {
    pub identity: [u8; 16],
    pub actor_slot: u32,
    pub tick: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedAlphaRecordV2 {
    pub policy: AlphaWorldPolicyV2,
    pub resident_ticks: Vec<ResidentTickV2>,
    pub record: SharedAlphaRecord,
}
#[derive(Debug)]
pub enum AlphaV2Error {
    Format,
    UnsupportedVersion,
    Limit,
    Allocation,
    Policy,
    Identity,
    Tick,
    Record(SurvivalError),
}

impl AlphaWorldPolicyV2 {
    pub fn validate(&self) -> Result<(), AlphaV2Error> {
        let end = self
            .minimum_y
            .checked_add(i32::from(self.height))
            .ok_or(AlphaV2Error::Policy)?;
        if self.world_id == [0; 16]
            || self.policy_id == [0; 16]
            || self.protocol_version == 0
            || self.dimension_id < 0
            || self.biome_id < 0
            || self.height == 0
            || !(self.minimum_y..end).contains(&self.sea_level)
            || self.generation_settings == [0; 32]
            || self.scheduler_version == 0
        {
            return Err(AlphaV2Error::Policy);
        }
        let [jump, gravity, drag, fall] = self.motion_profile_bits.map(f64::from_bits);
        MotionProfile::new(jump, gravity, drag, fall).map_err(|_| AlphaV2Error::Policy)?;
        Ok(())
    }
}

pub fn validate_v2(
    value: &SharedAlphaRecordV2,
    limits: SurvivalLimits,
) -> Result<(), AlphaV2Error> {
    value.policy.validate()?;
    validate_shared_alpha_record(&value.record, limits).map_err(AlphaV2Error::Record)?;
    if value.policy.world_id != value.record.playable.world_id
        || value.resident_ticks.is_empty()
        || value.resident_ticks.len() > 2
        || value.resident_ticks.len() != value.record.playable.identities.len()
    {
        return Err(AlphaV2Error::Identity);
    }
    for (index, (tick, identity)) in value
        .resident_ticks
        .iter()
        .zip(&value.record.playable.identities)
        .enumerate()
    {
        if tick.identity != identity.key
            || tick.actor_slot != identity.slot
            || (index > 0 && value.resident_ticks[index - 1].identity >= tick.identity)
            || !value
                .record
                .playable
                .motions
                .iter()
                .any(|m| m.slot == tick.actor_slot && m.revision == identity.revision)
        {
            return Err(AlphaV2Error::Identity);
        }
        if tick.tick > value.record.ground.tick {
            return Err(AlphaV2Error::Tick);
        }
    }
    Ok(())
}

pub fn encode_v2(
    value: &SharedAlphaRecordV2,
    limits: SurvivalLimits,
) -> Result<Vec<u8>, AlphaV2Error> {
    validate_v2(value, limits)?;
    let inner = encode_shared_alpha_record(&value.record, limits).map_err(AlphaV2Error::Record)?;
    let length = FIXED
        .checked_add(value.resident_ticks.len() * TICK_BYTES)
        .and_then(|n| n.checked_add(inner.len()))
        .ok_or(AlphaV2Error::Limit)?;
    if length > limits.maximum_bytes {
        return Err(AlphaV2Error::Limit);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(length)
        .map_err(|_| AlphaV2Error::Allocation)?;
    let p = &value.policy;
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&p.world_id);
    out.extend_from_slice(&p.policy_id);
    out.extend_from_slice(&p.protocol_version.to_be_bytes());
    out.push(match p.dimension {
        AlphaDimensionV2::Overworld => 1,
    });
    out.push(match p.biome {
        AlphaBiomeV2::Plains => 1,
    });
    out.extend_from_slice(&p.dimension_id.to_be_bytes());
    out.extend_from_slice(&p.biome_id.to_be_bytes());
    out.extend_from_slice(&p.minimum_y.to_be_bytes());
    out.extend_from_slice(&p.height.to_be_bytes());
    out.extend_from_slice(&p.sea_level.to_be_bytes());
    out.extend_from_slice(&p.join_seed.to_be_bytes());
    out.push(match p.generation_kind {
        OriginalGenerationV2::FixedYardV1 => 1,
    });
    out.push(u8::from(p.generation_seed.is_some()));
    out.extend_from_slice(&p.generation_seed.unwrap_or(0).to_be_bytes());
    out.extend_from_slice(&p.generation_settings);
    for bits in p.motion_profile_bits {
        out.extend_from_slice(&bits.to_be_bytes());
    }
    out.extend_from_slice(&p.scheduler_version.to_be_bytes());
    out.push(value.resident_ticks.len() as u8);
    for t in &value.resident_ticks {
        out.extend_from_slice(&t.identity);
        out.extend_from_slice(&t.actor_slot.to_be_bytes());
        out.extend_from_slice(&t.tick.to_be_bytes());
    }
    let inner_len = u32::try_from(inner.len()).map_err(|_| AlphaV2Error::Limit)?;
    out.extend_from_slice(&inner_len.to_be_bytes());
    out.extend_from_slice(&inner);
    Ok(out)
}

struct Reader<'a> {
    bytes: &'a [u8],
}
impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], AlphaV2Error> {
        let (head, tail) = self.bytes.split_at_checked(N).ok_or(AlphaV2Error::Format)?;
        self.bytes = tail;
        head.try_into().map_err(|_| AlphaV2Error::Format)
    }
}
pub fn decode_v2(
    input: &[u8],
    limits: SurvivalLimits,
) -> Result<SharedAlphaRecordV2, AlphaV2Error> {
    if input.len() > limits.maximum_bytes {
        return Err(AlphaV2Error::Limit);
    }
    if !input.starts_with(MAGIC) {
        return Err(AlphaV2Error::UnsupportedVersion);
    }
    let mut r = Reader {
        bytes: &input[MAGIC.len()..],
    };
    let world_id = r.take()?;
    let policy_id = r.take()?;
    let protocol_version = u32::from_be_bytes(r.take()?);
    let dimension = match r.take::<1>()?[0] {
        1 => AlphaDimensionV2::Overworld,
        _ => return Err(AlphaV2Error::Policy),
    };
    let biome = match r.take::<1>()?[0] {
        1 => AlphaBiomeV2::Plains,
        _ => return Err(AlphaV2Error::Policy),
    };
    let dimension_id = i32::from_be_bytes(r.take()?);
    let biome_id = i32::from_be_bytes(r.take()?);
    let minimum_y = i32::from_be_bytes(r.take()?);
    let height = u16::from_be_bytes(r.take()?);
    let sea_level = i32::from_be_bytes(r.take()?);
    let join_seed = i64::from_be_bytes(r.take()?);
    let generation_kind = match r.take::<1>()?[0] {
        1 => OriginalGenerationV2::FixedYardV1,
        _ => return Err(AlphaV2Error::Policy),
    };
    let tag = r.take::<1>()?[0];
    let generation_value = i64::from_be_bytes(r.take()?);
    let generation_seed = match tag {
        0 if generation_value == 0 => None,
        1 => Some(generation_value),
        _ => return Err(AlphaV2Error::Format),
    };
    let generation_settings = r.take()?;
    let mut motion_profile_bits = [0; 4];
    for bits in &mut motion_profile_bits {
        *bits = u64::from_be_bytes(r.take()?);
    }
    let scheduler_version = u32::from_be_bytes(r.take()?);
    let count = r.take::<1>()?[0] as usize;
    if count == 0 || count > 2 {
        return Err(AlphaV2Error::Identity);
    }
    let mut resident_ticks = Vec::new();
    resident_ticks
        .try_reserve_exact(count)
        .map_err(|_| AlphaV2Error::Allocation)?;
    for _ in 0..count {
        resident_ticks.push(ResidentTickV2 {
            identity: r.take()?,
            actor_slot: u32::from_be_bytes(r.take()?),
            tick: u64::from_be_bytes(r.take()?),
        });
    }
    let inner_len = u32::from_be_bytes(r.take()?) as usize;
    if r.bytes.len() != inner_len {
        return Err(AlphaV2Error::Format);
    }
    let record = decode_shared_alpha_record(r.bytes, limits).map_err(AlphaV2Error::Record)?;
    let value = SharedAlphaRecordV2 {
        policy: AlphaWorldPolicyV2 {
            world_id,
            policy_id,
            protocol_version,
            dimension,
            biome,
            dimension_id,
            biome_id,
            minimum_y,
            height,
            sea_level,
            join_seed,
            generation_kind,
            generation_seed,
            generation_settings,
            motion_profile_bits,
            scheduler_version,
        },
        resident_ticks,
        record,
    };
    validate_v2(&value, limits)?;
    Ok(value)
}
