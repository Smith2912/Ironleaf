//! Bounded original candidate Join payload policy. No admission, authenticated
//! identity, dimension membership, spawn acceptance or geometry proof follows.
use ironleaf_wire::{
    WireError,
    primitive::{decode_varint, encode_varint},
};
pub const MAXIMUM_PAYLOAD_BYTES: usize = 1024;
pub const MAXIMUM_DIMENSIONS: usize = 4;
pub const MAXIMUM_IDENTIFIER_BYTES: usize = 128;
#[derive(Debug, Clone, Copy)]
pub struct JoinLimits {
    pub maximum_payload_bytes: usize,
    pub maximum_dimensions: usize,
    pub maximum_identifier_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinError {
    InvalidLimits,
    PayloadLimit,
    DimensionCount,
    DuplicateDimension,
    IdentifierLimit,
    Identifier,
    PlayerId,
    Players,
    Radius,
    Mode,
    Holder,
    Cooldown,
    Boolean,
    NonCanonical,
    TrailingPayload,
    AllocationCapacity,
    Wire(WireError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathGlobalPos<'a> {
    pub dimension_key: &'a str,
    pub packed_position: i64,
}
impl<'a> DeathGlobalPos<'a> {
    /// Checked packed representation only; dimension grammar and membership are
    /// validated separately by the codec and the caller's game-data context.
    pub fn from_coordinates(
        dimension_key: &'a str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<Self, crate::packed_position::PackedPositionError> {
        Ok(Self {
            dimension_key,
            packed_position: crate::packed_position::pack(x, y, z)?,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommonSpawnInfo<'a> {
    pub dimension_type: i32,
    pub dimension_key: &'a str,
    pub seed: i64,
    pub current_mode: u8,
    pub previous_mode: Option<u8>,
    pub debug: bool,
    pub flat: bool,
    pub last_death: Option<DeathGlobalPos<'a>>,
    pub portal_cooldown: i32,
    pub sea_level: i32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinFields<'a> {
    pub player_id: i32,
    pub hardcore: bool,
    pub maximum_players: i32,
    pub chunk_radius: i32,
    pub simulation_distance: i32,
    pub reduced_debug_info: bool,
    pub show_death_screen: bool,
    pub limited_crafting: bool,
    pub spawn: CommonSpawnInfo<'a>,
    pub online_mode: bool,
    pub secure_chat: bool,
}
#[derive(Debug, Clone, Copy)]
pub struct JoinInput<'a> {
    pub dimensions: &'a [&'a str],
    pub fields: JoinFields<'a>,
}
/// Private fixed borrowed storage; no partially parsed result escapes errors.
#[derive(Debug)]
pub struct DecodedJoin<'a> {
    dimensions: [&'a str; MAXIMUM_DIMENSIONS],
    count: usize,
    fields: JoinFields<'a>,
}
impl DecodedJoin<'_> {
    pub fn dimensions(&self) -> &[&str] {
        &self.dimensions[..self.count]
    }
    pub fn fields(&self) -> JoinFields<'_> {
        self.fields
    }
    pub fn as_input(&self) -> JoinInput<'_> {
        JoinInput {
            dimensions: self.dimensions(),
            fields: self.fields(),
        }
    }
}
fn policy(limits: JoinLimits) -> Result<(), JoinError> {
    if limits.maximum_payload_bytes > MAXIMUM_PAYLOAD_BYTES
        || limits.maximum_dimensions > MAXIMUM_DIMENSIONS
        || limits.maximum_identifier_bytes > MAXIMUM_IDENTIFIER_BYTES
    {
        return Err(JoinError::InvalidLimits);
    }
    Ok(())
}
fn identifier(value: &str, limits: JoinLimits) -> Result<(), JoinError> {
    if value.len() > limits.maximum_identifier_bytes {
        return Err(JoinError::IdentifierLimit);
    }
    let (namespace, path) = value.split_once(':').ok_or(JoinError::Identifier)?;
    if namespace.is_empty()
        || path.is_empty()
        || !namespace
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
        || !path
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_./-".contains(&b))
    {
        return Err(JoinError::Identifier);
    }
    Ok(())
}
fn fields(value: JoinFields<'_>, limits: JoinLimits) -> Result<(), JoinError> {
    if value.player_id < 0 {
        return Err(JoinError::PlayerId);
    }
    if !(1..=64).contains(&value.maximum_players) {
        return Err(JoinError::Players);
    }
    if !(0..=32).contains(&value.chunk_radius) || !(0..=32).contains(&value.simulation_distance) {
        return Err(JoinError::Radius);
    }
    let spawn = value.spawn;
    if spawn.dimension_type < 0 {
        return Err(JoinError::Holder);
    }
    if spawn.current_mode > 3 || spawn.previous_mode.is_some_and(|mode| mode > 3) {
        return Err(JoinError::Mode);
    }
    if spawn.portal_cooldown < 0 {
        return Err(JoinError::Cooldown);
    }
    identifier(spawn.dimension_key, limits)?;
    if let Some(death) = spawn.last_death {
        identifier(death.dimension_key, limits)?;
    }
    Ok(())
}
struct Sink<'a> {
    output: Option<&'a mut Vec<u8>>,
    length: usize,
    maximum: usize,
}
impl Sink<'_> {
    fn bytes(&mut self, bytes: &[u8]) -> Result<(), JoinError> {
        let length = self
            .length
            .checked_add(bytes.len())
            .ok_or(JoinError::PayloadLimit)?;
        if length > self.maximum {
            return Err(JoinError::PayloadLimit);
        }
        if let Some(output) = self.output.as_mut() {
            output.extend_from_slice(bytes);
        }
        self.length = length;
        Ok(())
    }
    fn int(&mut self, value: i32) -> Result<(), JoinError> {
        let (bytes, length) = encode_varint(value);
        self.bytes(&bytes[..length])
    }
    fn boolean(&mut self, value: bool) -> Result<(), JoinError> {
        self.bytes(&[u8::from(value)])
    }
    fn text(&mut self, value: &str) -> Result<(), JoinError> {
        self.int(value.len() as i32)?;
        self.bytes(value.as_bytes())
    }
}
fn render(input: JoinInput<'_>, sink: &mut Sink<'_>) -> Result<(), JoinError> {
    let f = input.fields;
    let s = f.spawn;
    sink.bytes(&f.player_id.to_be_bytes())?;
    sink.boolean(f.hardcore)?;
    sink.int(input.dimensions.len() as i32)?;
    for key in input.dimensions {
        sink.text(key)?;
    }
    sink.int(f.maximum_players)?;
    sink.int(f.chunk_radius)?;
    sink.int(f.simulation_distance)?;
    sink.boolean(f.reduced_debug_info)?;
    sink.boolean(f.show_death_screen)?;
    sink.boolean(f.limited_crafting)?;
    sink.int(s.dimension_type)?;
    sink.text(s.dimension_key)?;
    sink.bytes(&s.seed.to_be_bytes())?;
    sink.int(i32::from(s.current_mode))?;
    sink.int(s.previous_mode.map_or(0, |mode| i32::from(mode) + 1))?;
    sink.boolean(s.debug)?;
    sink.boolean(s.flat)?;
    sink.boolean(s.last_death.is_some())?;
    if let Some(death) = s.last_death {
        sink.text(death.dimension_key)?;
        sink.bytes(&death.packed_position.to_be_bytes())?;
    }
    sink.int(s.portal_cooldown)?;
    sink.int(s.sea_level)?;
    sink.boolean(f.online_mode)?;
    sink.boolean(f.secure_chat)
}
/// Full dimensions/scalars/text and exact byte preflight before one reservation.
/// Dimension count1..4, identifier grammar and scalar caps are original policy.
pub fn encode_join(input: JoinInput<'_>, limits: JoinLimits) -> Result<Vec<u8>, JoinError> {
    policy(limits)?;
    if input.dimensions.is_empty() || input.dimensions.len() > limits.maximum_dimensions {
        return Err(JoinError::DimensionCount);
    }
    for key in input.dimensions {
        identifier(key, limits)?;
    }
    for (index, key) in input.dimensions.iter().enumerate() {
        if input.dimensions[..index].contains(key) {
            return Err(JoinError::DuplicateDimension);
        }
    }
    fields(input.fields, limits)?;
    let mut count = Sink {
        output: None,
        length: 0,
        maximum: limits.maximum_payload_bytes,
    };
    render(input, &mut count)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(count.length)
        .map_err(|_| JoinError::AllocationCapacity)?;
    render(
        input,
        &mut Sink {
            output: Some(&mut output),
            length: 0,
            maximum: limits.maximum_payload_bytes,
        },
    )?;
    Ok(output)
}
struct Reader<'a> {
    input: &'a [u8],
}
impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], JoinError> {
        let value = self
            .input
            .get(..count)
            .ok_or(JoinError::Wire(WireError::Incomplete))?;
        self.input = &self.input[count..];
        Ok(value)
    }
    fn int(&mut self) -> Result<i32, JoinError> {
        let (value, count) = decode_varint(self.input).map_err(JoinError::Wire)?;
        let (bytes, length) = encode_varint(value);
        if count != length || self.input[..count] != bytes[..length] {
            return Err(JoinError::NonCanonical);
        }
        self.input = &self.input[count..];
        Ok(value)
    }
    fn boolean(&mut self) -> Result<bool, JoinError> {
        match self.take(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(JoinError::Boolean),
        }
    }
    fn text(&mut self, limits: JoinLimits) -> Result<&'a str, JoinError> {
        let length = self.int()?;
        if length < 0 || length as usize > limits.maximum_identifier_bytes {
            return Err(JoinError::IdentifierLimit);
        }
        let bytes = self.take(length as usize)?;
        let value = core::str::from_utf8(bytes).map_err(|_| JoinError::Identifier)?;
        identifier(value, limits)?;
        Ok(value)
    }
    fn i32(&mut self) -> Result<i32, JoinError> {
        let bytes = self.take(4)?;
        let mut raw = [0; 4];
        raw.copy_from_slice(bytes);
        Ok(i32::from_be_bytes(raw))
    }
    fn i64(&mut self) -> Result<i64, JoinError> {
        let bytes = self.take(8)?;
        let mut raw = [0; 8];
        raw.copy_from_slice(bytes);
        Ok(i64::from_be_bytes(raw))
    }
}
/// Full borrowed fixed-dimension decoding. Packed death positions and signed sea
/// level are preserved; geometry, dimension membership and admission are external.
pub fn decode_join(payload: &[u8], limits: JoinLimits) -> Result<DecodedJoin<'_>, JoinError> {
    policy(limits)?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(JoinError::PayloadLimit);
    }
    let mut r = Reader { input: payload };
    let player_id = r.i32()?;
    let hardcore = r.boolean()?;
    let count = r.int()?;
    if count <= 0 || count as usize > limits.maximum_dimensions {
        return Err(JoinError::DimensionCount);
    }
    let mut dimensions = [""; MAXIMUM_DIMENSIONS];
    for index in 0..count as usize {
        let key = r.text(limits)?;
        if dimensions[..index].contains(&key) {
            return Err(JoinError::DuplicateDimension);
        }
        dimensions[index] = key;
    }
    let maximum_players = r.int()?;
    let chunk_radius = r.int()?;
    let simulation_distance = r.int()?;
    let reduced_debug_info = r.boolean()?;
    let show_death_screen = r.boolean()?;
    let limited_crafting = r.boolean()?;
    let dimension_type = r.int()?;
    let dimension_key = r.text(limits)?;
    let seed = r.i64()?;
    let current = r.int()?;
    let previous = r.int()?;
    if !(0..=3).contains(&current) || !(0..=4).contains(&previous) {
        return Err(JoinError::Mode);
    }
    let debug = r.boolean()?;
    let flat = r.boolean()?;
    let last_death = if r.boolean()? {
        Some(DeathGlobalPos {
            dimension_key: r.text(limits)?,
            packed_position: r.i64()?,
        })
    } else {
        None
    };
    let portal_cooldown = r.int()?;
    let sea_level = r.int()?;
    let online_mode = r.boolean()?;
    let secure_chat = r.boolean()?;
    let result = JoinFields {
        player_id,
        hardcore,
        maximum_players,
        chunk_radius,
        simulation_distance,
        reduced_debug_info,
        show_death_screen,
        limited_crafting,
        spawn: CommonSpawnInfo {
            dimension_type,
            dimension_key,
            seed,
            current_mode: current as u8,
            previous_mode: if previous == 0 {
                None
            } else {
                Some((previous - 1) as u8)
            },
            debug,
            flat,
            last_death,
            portal_cooldown,
            sea_level,
        },
        online_mode,
        secure_chat,
    };
    fields(result, limits)?;
    if !r.input.is_empty() {
        return Err(JoinError::TrailingPayload);
    }
    Ok(DecodedJoin {
        dimensions,
        count: count as usize,
        fields: result,
    })
}
const _: () = assert!(core::mem::size_of::<DecodedJoin<'static>>() <= 256);
