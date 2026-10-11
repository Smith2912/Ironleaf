//! Original codecs for finite parent-relayed protocol777 level setup facts.
//! Canonical encodings, finite scalars and stated bounds are original strict
//! policy, not proof of reference decoder leniency, startup order or authority.
//! Duplicate direct clock IDs are refused as an original uniqueness policy;
//! source map iteration does not establish a canonical clock order.
use ironleaf_wire::{
    WireError,
    primitive::{Reader, decode_varint, encode_varint},
};
pub const MAXIMUM_PAYLOAD_BYTES: usize = 256;
pub const MAXIMUM_CLOCKS: usize = 4;
#[derive(Debug, Clone, Copy)]
pub struct LevelLimits {
    pub maximum_payload_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelError {
    InvalidLimits,
    PayloadLimit,
    UnknownPacketId(i32),
    Difficulty,
    Boolean,
    Scalar,
    NegativeInteger,
    Identifier,
    ClockCount,
    DuplicateClock,
    NonCanonical,
    VarLong,
    TrailingPayload,
    Wire(WireError),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldClock {
    pub id: i32,
    pub total_ticks: i64,
    pub partial_ticks: f32,
    pub rate: f32,
}
const EMPTY_CLOCK: WorldClock = WorldClock {
    id: 0,
    total_ticks: 0,
    partial_ticks: 0.0,
    rate: 0.0,
};
/// Fixed caller-selected clock entries; no implicit holder offset or sorting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockList {
    entries: [WorldClock; MAXIMUM_CLOCKS],
    count: usize,
}
impl ClockList {
    pub fn new(entries: &[WorldClock]) -> Result<Self, LevelError> {
        if entries.len() > MAXIMUM_CLOCKS {
            return Err(LevelError::ClockCount);
        }
        unique_clocks(entries)?;
        let mut result = Self {
            entries: [EMPTY_CLOCK; MAXIMUM_CLOCKS],
            count: entries.len(),
        };
        for (target, source) in result.entries.iter_mut().zip(entries) {
            *target = *source;
        }
        Ok(result)
    }
    pub fn entries(&self) -> &[WorldClock] {
        &self.entries[..self.count]
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    pub center_x: f64,
    pub center_z: f64,
    pub current_size: f64,
    pub target_size: f64,
    /// Remaining interpolation duration in ticks, not milliseconds.
    pub remaining_ticks: i64,
    pub absolute_maximum: i32,
    pub warning_blocks: i32,
    pub warning_ticks: i32,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LevelSetup<'a> {
    Difficulty {
        difficulty: u8,
        locked: bool,
    },
    Border(Border),
    DefaultSpawn {
        dimension: &'a str,
        packed_position: i64,
        yaw: f32,
        pitch: f32,
    },
    Clocks {
        game_time: i64,
        clocks: ClockList,
    },
    TickRate {
        rate: f32,
        frozen: bool,
    },
    TickSteps(i32),
}
impl LevelSetup<'_> {
    pub fn id(&self) -> i32 {
        match self {
            Self::Difficulty { .. } => 0x0a,
            Self::Border(_) => 0x2c,
            Self::DefaultSpawn { .. } => 0x63,
            Self::Clocks { .. } => 0x73,
            Self::TickRate { .. } => 0x82,
            Self::TickSteps(_) => 0x83,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelPayload {
    bytes: [u8; MAXIMUM_PAYLOAD_BYTES],
    length: usize,
}
impl LevelPayload {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    fn append(&mut self, bytes: &[u8]) {
        let end = self.length + bytes.len();
        self.bytes[self.length..end].copy_from_slice(bytes);
        self.length = end;
    }
    fn int(&mut self, value: i32) {
        let (raw, n) = encode_varint(value);
        self.append(&raw[..n]);
    }
    fn long(&mut self, value: i64) {
        let (raw, n) = encode_long(value);
        self.append(&raw[..n]);
    }
}
fn encode_long(value: i64) -> ([u8; 10], usize) {
    let mut raw = [0; 10];
    let mut bits = value as u64;
    let mut n = 0;
    loop {
        let group = (bits & 0x7f) as u8;
        bits >>= 7;
        raw[n] = group | if bits == 0 { 0 } else { 0x80 };
        n += 1;
        if bits == 0 {
            return (raw, n);
        }
    }
}
fn policy(limits: LevelLimits, n: usize) -> Result<(), LevelError> {
    if !(1..=MAXIMUM_PAYLOAD_BYTES).contains(&limits.maximum_payload_bytes) {
        return Err(LevelError::InvalidLimits);
    }
    if n > limits.maximum_payload_bytes {
        return Err(LevelError::PayloadLimit);
    }
    Ok(())
}
fn nonnegative(value: i32) -> Result<(), LevelError> {
    if value < 0 {
        Err(LevelError::NegativeInteger)
    } else {
        Ok(())
    }
}
fn finite(value: f32) -> Result<(), LevelError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(LevelError::Scalar)
    }
}
fn rate(value: f32) -> Result<(), LevelError> {
    finite(value)?;
    if value < 0.0 {
        Err(LevelError::Scalar)
    } else {
        Ok(())
    }
}
fn identifier(value: &str) -> Result<(), LevelError> {
    if value.len() > 128 {
        return Err(LevelError::Identifier);
    }
    let (namespace, path) = value.split_once(':').ok_or(LevelError::Identifier)?;
    if namespace.is_empty()
        || path.is_empty()
        || !namespace
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
        || !path
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_./-".contains(&b))
    {
        return Err(LevelError::Identifier);
    }
    Ok(())
}
fn unique_clocks(entries: &[WorldClock]) -> Result<(), LevelError> {
    for (index, entry) in entries.iter().enumerate() {
        if entries[..index].iter().any(|prior| prior.id == entry.id) {
            return Err(LevelError::DuplicateClock);
        }
    }
    Ok(())
}
fn validate(value: &LevelSetup<'_>) -> Result<usize, LevelError> {
    Ok(match *value {
        LevelSetup::Difficulty { difficulty, .. } => {
            if difficulty > 3 {
                return Err(LevelError::Difficulty);
            }
            2
        }
        LevelSetup::Border(b) => {
            if !b.center_x.is_finite()
                || !b.center_z.is_finite()
                || !b.current_size.is_finite()
                || !b.target_size.is_finite()
                || b.current_size < 0.0
                || b.target_size < 0.0
            {
                return Err(LevelError::Scalar);
            }
            if b.remaining_ticks < 0 {
                return Err(LevelError::NegativeInteger);
            }
            nonnegative(b.absolute_maximum)?;
            nonnegative(b.warning_blocks)?;
            nonnegative(b.warning_ticks)?;
            32 + encode_long(b.remaining_ticks).1
                + encode_varint(b.absolute_maximum).1
                + encode_varint(b.warning_blocks).1
                + encode_varint(b.warning_ticks).1
        }
        LevelSetup::DefaultSpawn {
            dimension,
            yaw,
            pitch,
            ..
        } => {
            identifier(dimension)?;
            finite(yaw)?;
            finite(pitch)?;
            encode_varint(dimension.len() as i32).1 + dimension.len() + 16
        }
        LevelSetup::Clocks { clocks, .. } => {
            unique_clocks(clocks.entries())?;
            let mut length = 9;
            for clock in clocks.entries() {
                nonnegative(clock.id)?;
                finite(clock.partial_ticks)?;
                rate(clock.rate)?;
                length += encode_varint(clock.id).1 + encode_long(clock.total_ticks).1 + 8;
            }
            length
        }
        LevelSetup::TickRate { rate: value, .. } => {
            rate(value)?;
            5
        }
        LevelSetup::TickSteps(value) => {
            nonnegative(value)?;
            encode_varint(value).1
        }
    })
}
pub fn encode_level(
    value: &LevelSetup<'_>,
    limits: LevelLimits,
) -> Result<LevelPayload, LevelError> {
    policy(limits, 0)?;
    policy(limits, validate(value)?)?;
    let mut output = LevelPayload {
        bytes: [0; MAXIMUM_PAYLOAD_BYTES],
        length: 0,
    };
    match *value {
        LevelSetup::Difficulty { difficulty, locked } => {
            output.int(i32::from(difficulty));
            output.append(&[u8::from(locked)]);
        }
        LevelSetup::Border(b) => {
            for v in [b.center_x, b.center_z, b.current_size, b.target_size] {
                output.append(&v.to_be_bytes());
            }
            output.long(b.remaining_ticks);
            output.int(b.absolute_maximum);
            output.int(b.warning_blocks);
            output.int(b.warning_ticks);
        }
        LevelSetup::DefaultSpawn {
            dimension,
            packed_position,
            yaw,
            pitch,
        } => {
            output.int(dimension.len() as i32);
            output.append(dimension.as_bytes());
            output.append(&packed_position.to_be_bytes());
            output.append(&yaw.to_be_bytes());
            output.append(&pitch.to_be_bytes());
        }
        LevelSetup::Clocks { game_time, clocks } => {
            output.append(&game_time.to_be_bytes());
            output.int(clocks.count as i32);
            for c in clocks.entries() {
                output.int(c.id);
                output.long(c.total_ticks);
                output.append(&c.partial_ticks.to_be_bytes());
                output.append(&c.rate.to_be_bytes());
            }
        }
        LevelSetup::TickRate { rate, frozen } => {
            output.append(&rate.to_be_bytes());
            output.append(&[u8::from(frozen)]);
        }
        LevelSetup::TickSteps(value) => output.int(value),
    }
    Ok(output)
}
fn int(reader: &mut Reader<'_>) -> Result<i32, LevelError> {
    let raw = reader.remaining();
    let (value, n) = decode_varint(raw).map_err(LevelError::Wire)?;
    let (canonical, count) = encode_varint(value);
    if n != count || raw[..n] != canonical[..count] {
        return Err(LevelError::NonCanonical);
    }
    reader.take(n, 5).map_err(LevelError::Wire)?;
    Ok(value)
}
fn long(reader: &mut Reader<'_>) -> Result<i64, LevelError> {
    let raw = reader.remaining();
    let mut bits = 0_u64;
    for index in 0..10 {
        let byte = *raw
            .get(index)
            .ok_or(LevelError::Wire(WireError::Incomplete))?;
        if index == 9 && byte & 0xfe != 0 {
            return Err(LevelError::VarLong);
        }
        bits |= u64::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            let value = bits as i64;
            let (canonical, n) = encode_long(value);
            if n != index + 1 || raw[..n] != canonical[..n] {
                return Err(LevelError::NonCanonical);
            }
            reader.take(n, 10).map_err(LevelError::Wire)?;
            return Ok(value);
        }
    }
    Err(LevelError::VarLong)
}
fn float(reader: &mut Reader<'_>) -> Result<f32, LevelError> {
    let b = reader.take(4, 4).map_err(LevelError::Wire)?;
    Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}
fn double(reader: &mut Reader<'_>) -> Result<f64, LevelError> {
    let b = reader.take(8, 8).map_err(LevelError::Wire)?;
    let mut raw = [0; 8];
    raw.copy_from_slice(b);
    Ok(f64::from_be_bytes(raw))
}
fn boolean(reader: &mut Reader<'_>) -> Result<bool, LevelError> {
    match reader.take(1, 1).map_err(LevelError::Wire)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(LevelError::Boolean),
    }
}
pub fn decode_level<'a>(
    id: i32,
    payload: &'a [u8],
    limits: LevelLimits,
) -> Result<LevelSetup<'a>, LevelError> {
    policy(limits, payload.len())?;
    let mut r = Reader::new(payload);
    let value = match id {
        0x0a => {
            let difficulty = int(&mut r)?;
            if !(0..=3).contains(&difficulty) {
                return Err(LevelError::Difficulty);
            }
            LevelSetup::Difficulty {
                difficulty: difficulty as u8,
                locked: boolean(&mut r)?,
            }
        }
        0x2c => LevelSetup::Border(Border {
            center_x: double(&mut r)?,
            center_z: double(&mut r)?,
            current_size: double(&mut r)?,
            target_size: double(&mut r)?,
            remaining_ticks: long(&mut r)?,
            absolute_maximum: int(&mut r)?,
            warning_blocks: int(&mut r)?,
            warning_ticks: int(&mut r)?,
        }),
        0x63 => {
            let n = usize::try_from(int(&mut r)?).map_err(|_| LevelError::Identifier)?;
            let raw = r.take(n, 128).map_err(LevelError::Wire)?;
            let dimension = core::str::from_utf8(raw).map_err(|_| LevelError::Identifier)?;
            LevelSetup::DefaultSpawn {
                dimension,
                packed_position: r.i64_be().map_err(LevelError::Wire)?,
                yaw: float(&mut r)?,
                pitch: float(&mut r)?,
            }
        }
        0x73 => {
            let game_time = r.i64_be().map_err(LevelError::Wire)?;
            let count = usize::try_from(int(&mut r)?).map_err(|_| LevelError::ClockCount)?;
            if count > MAXIMUM_CLOCKS {
                return Err(LevelError::ClockCount);
            }
            let mut clocks = ClockList {
                entries: [EMPTY_CLOCK; MAXIMUM_CLOCKS],
                count,
            };
            for entry in &mut clocks.entries[..count] {
                *entry = WorldClock {
                    id: int(&mut r)?,
                    total_ticks: long(&mut r)?,
                    partial_ticks: float(&mut r)?,
                    rate: float(&mut r)?,
                };
            }
            LevelSetup::Clocks { game_time, clocks }
        }
        0x82 => LevelSetup::TickRate {
            rate: float(&mut r)?,
            frozen: boolean(&mut r)?,
        },
        0x83 => LevelSetup::TickSteps(int(&mut r)?),
        _ => return Err(LevelError::UnknownPacketId(id)),
    };
    if !r.remaining().is_empty() {
        return Err(LevelError::TrailingPayload);
    }
    validate(&value)?;
    Ok(value)
}
