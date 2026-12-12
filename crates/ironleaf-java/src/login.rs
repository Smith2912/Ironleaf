//! Borrowed bounded login payload codecs, without framing, authentication or crypto.
use core::fmt;
use ironleaf_wire::{
    WireError,
    primitive::{Reader, StringLimits, encode_varint},
};

pub const PLAYER_NAME_MAX_LENGTH: usize = 16;
pub const PROPERTY_NAME_MAX_LENGTH: usize = 64;
pub const PROPERTY_VALUE_MAX_LENGTH: usize = 32_767;
pub const PROPERTY_SIGNATURE_MAX_LENGTH: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginLimits {
    pub maximum_payload_bytes: usize,
    pub maximum_array_bytes: usize,
    pub maximum_rest_bytes: usize,
}
impl LoginLimits {
    pub fn validate(&self) -> Result<(), LoginError> {
        if self.maximum_payload_bytes == 0
            || self.maximum_payload_bytes > i32::MAX as usize
            || self.maximum_array_bytes > self.maximum_payload_bytes
            || self.maximum_rest_bytes > self.maximum_payload_bytes
        {
            return Err(LoginError::InvalidLimits);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginError {
    InvalidLimits,
    PayloadLimit,
    ArrayLimit,
    RestLimit,
    StringLimit,
    PropertyLimit,
    UnknownPacketId(i32),
    TrailingPayload,
    Wire(WireError),
    AllocationCapacity,
}
impl From<WireError> for LoginError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Property<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub signature: Option<&'a str>,
}
impl fmt::Debug for Property<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Property").finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Properties<'a> {
    entries: [Option<Property<'a>>; 16],
    length: usize,
}
impl fmt::Debug for Properties<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Properties")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}
impl<'a> Properties<'a> {
    pub fn from_slice(properties: &[Property<'a>]) -> Result<Self, LoginError> {
        if properties.len() > 16 {
            return Err(LoginError::PropertyLimit);
        }
        let mut result = Self {
            entries: [None; 16],
            length: properties.len(),
        };
        for (index, &property) in properties.iter().enumerate() {
            result.entries[index] = Some(property);
        }
        Ok(result)
    }
    pub fn len(&self) -> usize {
        self.length
    }
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }
    pub fn get(&self, index: usize) -> Option<Property<'a>> {
        if index >= self.length {
            None
        } else {
            self.entries[index]
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = Property<'a>> + '_ {
        self.entries[..self.length]
            .iter()
            .filter_map(|entry| *entry)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ServerboundLogin<'a> {
    Hello {
        name: &'a str,
        profile_id: [u8; 16],
    },
    Key {
        key_bytes: &'a [u8],
        encrypted_challenge: &'a [u8],
    },
    QueryAnswer {
        transaction_id: i32,
        payload: Option<&'a [u8]>,
    },
    Acknowledged,
    CookieResponse {
        key: &'a str,
        payload: Option<&'a [u8]>,
    },
}
impl ServerboundLogin<'_> {
    pub fn id(&self) -> i32 {
        match self {
            Self::Hello { .. } => 0,
            Self::Key { .. } => 1,
            Self::QueryAnswer { .. } => 2,
            Self::Acknowledged => 3,
            Self::CookieResponse { .. } => 4,
        }
    }
}
impl fmt::Debug for ServerboundLogin<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerboundLogin")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}

// Sixteen inline property descriptors keep decoding bounded and heap-free,
// avoiding allocation/indirection for this intentionally larger variant.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClientboundLogin<'a> {
    Disconnect {
        reason: &'a str,
    },
    Hello {
        server_id: &'a str,
        public_key: &'a [u8],
        challenge: &'a [u8],
        should_authenticate: bool,
    },
    Finished {
        profile_id: [u8; 16],
        name: &'a str,
        properties: Properties<'a>,
        session_id: [u8; 16],
    },
    Compression {
        threshold: i32,
    },
    Query {
        transaction_id: i32,
        identifier: &'a str,
        payload: &'a [u8],
    },
    CookieRequest {
        key: &'a str,
    },
}
impl ClientboundLogin<'_> {
    pub fn id(&self) -> i32 {
        match self {
            Self::Disconnect { .. } => 0,
            Self::Hello { .. } => 1,
            Self::Finished { .. } => 2,
            Self::Compression { .. } => 3,
            Self::Query { .. } => 4,
            Self::CookieRequest { .. } => 5,
        }
    }
}
impl fmt::Debug for ClientboundLogin<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientboundLogin")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}

fn string_limits(units: usize) -> StringLimits {
    StringLimits {
        maximum_bytes: units * 3,
        maximum_utf16_units: units,
    }
}
fn string<'a>(reader: &mut Reader<'a>, units: usize) -> Result<&'a str, LoginError> {
    reader.string_utf8(string_limits(units)).map_err(|error| {
        if error == WireError::LimitExceeded {
            LoginError::StringLimit
        } else {
            LoginError::Wire(error)
        }
    })
}
fn boolean(reader: &mut Reader<'_>) -> Result<bool, LoginError> {
    Ok(reader.take(1, 1)?[0] != 0)
}
fn uuid(reader: &mut Reader<'_>) -> Result<[u8; 16], LoginError> {
    let mut bytes = [0; 16];
    bytes.copy_from_slice(reader.take(16, 16)?);
    Ok(bytes)
}
fn array<'a>(reader: &mut Reader<'a>, maximum: usize) -> Result<&'a [u8], LoginError> {
    let length = usize::try_from(reader.varint()?)
        .map_err(|_| LoginError::Wire(WireError::NegativeLength))?;
    if length > maximum {
        return Err(LoginError::ArrayLimit);
    }
    Ok(reader.take(length, maximum)?)
}
fn rest<'a>(reader: &mut Reader<'a>, maximum: usize) -> Result<&'a [u8], LoginError> {
    let length = reader.remaining().len();
    if length > maximum {
        return Err(LoginError::RestLimit);
    }
    Ok(reader.take(length, maximum)?)
}
fn begin<'a>(payload: &'a [u8], limits: LoginLimits) -> Result<Reader<'a>, LoginError> {
    limits.validate()?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(LoginError::PayloadLimit);
    }
    Ok(Reader::new(payload))
}
fn exact(reader: &Reader<'_>) -> Result<(), LoginError> {
    if reader.remaining().is_empty() {
        Ok(())
    } else {
        Err(LoginError::TrailingPayload)
    }
}

pub fn decode_serverbound<'a>(
    id: i32,
    payload: &'a [u8],
    limits: LoginLimits,
) -> Result<ServerboundLogin<'a>, LoginError> {
    let mut reader = begin(payload, limits)?;
    let packet = match id {
        0 => ServerboundLogin::Hello {
            name: string(&mut reader, PLAYER_NAME_MAX_LENGTH)?,
            profile_id: uuid(&mut reader)?,
        },
        1 => ServerboundLogin::Key {
            key_bytes: array(&mut reader, limits.maximum_array_bytes)?,
            encrypted_challenge: array(&mut reader, limits.maximum_array_bytes)?,
        },
        2 => ServerboundLogin::QueryAnswer {
            transaction_id: reader.varint()?,
            payload: if boolean(&mut reader)? {
                Some(rest(&mut reader, limits.maximum_rest_bytes)?)
            } else {
                None
            },
        },
        3 => ServerboundLogin::Acknowledged,
        4 => ServerboundLogin::CookieResponse {
            key: string(&mut reader, 32_767)?,
            payload: if boolean(&mut reader)? {
                Some(array(&mut reader, limits.maximum_array_bytes.min(5120))?)
            } else {
                None
            },
        },
        _ => return Err(LoginError::UnknownPacketId(id)),
    };
    exact(&reader)?;
    Ok(packet)
}

pub fn decode_clientbound<'a>(
    id: i32,
    payload: &'a [u8],
    limits: LoginLimits,
) -> Result<ClientboundLogin<'a>, LoginError> {
    let mut reader = begin(payload, limits)?;
    let packet = match id {
        0 => ClientboundLogin::Disconnect {
            reason: string(&mut reader, 262_144)?,
        },
        1 => ClientboundLogin::Hello {
            server_id: string(&mut reader, 20)?,
            public_key: array(&mut reader, limits.maximum_array_bytes)?,
            challenge: array(&mut reader, limits.maximum_array_bytes)?,
            should_authenticate: boolean(&mut reader)?,
        },
        2 => {
            let profile_id = uuid(&mut reader)?;
            let name = string(&mut reader, PLAYER_NAME_MAX_LENGTH)?;
            let count = usize::try_from(reader.varint()?)
                .map_err(|_| LoginError::Wire(WireError::NegativeLength))?;
            if count > 16 {
                return Err(LoginError::PropertyLimit);
            }
            let mut properties = Properties {
                entries: [None; 16],
                length: count,
            };
            for index in 0..count {
                properties.entries[index] = Some(Property {
                    name: string(&mut reader, PROPERTY_NAME_MAX_LENGTH)?,
                    value: string(&mut reader, PROPERTY_VALUE_MAX_LENGTH)?,
                    signature: if boolean(&mut reader)? {
                        Some(string(&mut reader, PROPERTY_SIGNATURE_MAX_LENGTH)?)
                    } else {
                        None
                    },
                });
            }
            ClientboundLogin::Finished {
                profile_id,
                name,
                properties,
                session_id: uuid(&mut reader)?,
            }
        }
        3 => ClientboundLogin::Compression {
            threshold: reader.varint()?,
        },
        4 => ClientboundLogin::Query {
            transaction_id: reader.varint()?,
            identifier: string(&mut reader, 32_767)?,
            payload: rest(&mut reader, limits.maximum_rest_bytes)?,
        },
        5 => ClientboundLogin::CookieRequest {
            key: string(&mut reader, 32_767)?,
        },
        _ => return Err(LoginError::UnknownPacketId(id)),
    };
    exact(&reader)?;
    Ok(packet)
}

struct Sink<'a> {
    output: Option<&'a mut Vec<u8>>,
    length: usize,
    maximum: usize,
}
impl Sink<'_> {
    fn bytes(&mut self, bytes: &[u8]) -> Result<(), LoginError> {
        let length = self
            .length
            .checked_add(bytes.len())
            .ok_or(LoginError::PayloadLimit)?;
        if length > self.maximum {
            return Err(LoginError::PayloadLimit);
        }
        if let Some(output) = self.output.as_mut() {
            output.extend_from_slice(bytes);
        }
        self.length = length;
        Ok(())
    }
    fn varint(&mut self, value: i32) -> Result<(), LoginError> {
        let (bytes, length) = encode_varint(value);
        self.bytes(&bytes[..length])
    }
    fn boolean(&mut self, value: bool) -> Result<(), LoginError> {
        self.bytes(&[u8::from(value)])
    }
    fn string(&mut self, text: &str, units: usize) -> Result<(), LoginError> {
        if text.len() > string_limits(units).maximum_bytes {
            return Err(LoginError::StringLimit);
        }
        let mut available = units;
        for character in text.chars() {
            available = available
                .checked_sub(character.len_utf16())
                .ok_or(LoginError::StringLimit)?;
        }
        let length = i32::try_from(text.len()).map_err(|_| LoginError::StringLimit)?;
        self.varint(length)?;
        self.bytes(text.as_bytes())
    }
    fn array(&mut self, bytes: &[u8], maximum: usize) -> Result<(), LoginError> {
        if bytes.len() > maximum {
            return Err(LoginError::ArrayLimit);
        }
        let length = i32::try_from(bytes.len()).map_err(|_| LoginError::ArrayLimit)?;
        self.varint(length)?;
        self.bytes(bytes)
    }
    fn rest(&mut self, bytes: &[u8], maximum: usize) -> Result<(), LoginError> {
        if bytes.len() > maximum {
            return Err(LoginError::RestLimit);
        }
        self.bytes(bytes)
    }
}

fn encode(
    limits: LoginLimits,
    render: impl Fn(&mut Sink<'_>) -> Result<(), LoginError>,
) -> Result<Vec<u8>, LoginError> {
    limits.validate()?;
    let mut count = Sink {
        output: None,
        length: 0,
        maximum: limits.maximum_payload_bytes,
    };
    render(&mut count)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(count.length)
        .map_err(|_| LoginError::AllocationCapacity)?;
    let mut fill = Sink {
        output: Some(&mut output),
        length: 0,
        maximum: limits.maximum_payload_bytes,
    };
    render(&mut fill)?;
    Ok(output)
}

/// Pure payload only: no packet ID or outer frame prefix is included.
pub fn encode_serverbound(
    packet: &ServerboundLogin<'_>,
    limits: LoginLimits,
) -> Result<Vec<u8>, LoginError> {
    encode(limits, |sink| match packet {
        ServerboundLogin::Hello { name, profile_id } => {
            sink.string(name, PLAYER_NAME_MAX_LENGTH)?;
            sink.bytes(profile_id)
        }
        ServerboundLogin::Key {
            key_bytes,
            encrypted_challenge,
        } => {
            sink.array(key_bytes, limits.maximum_array_bytes)?;
            sink.array(encrypted_challenge, limits.maximum_array_bytes)
        }
        ServerboundLogin::QueryAnswer {
            transaction_id,
            payload,
        } => {
            sink.varint(*transaction_id)?;
            sink.boolean(payload.is_some())?;
            if let Some(bytes) = payload {
                sink.rest(bytes, limits.maximum_rest_bytes)?;
            }
            Ok(())
        }
        ServerboundLogin::Acknowledged => Ok(()),
        ServerboundLogin::CookieResponse { key, payload } => {
            sink.string(key, 32_767)?;
            sink.boolean(payload.is_some())?;
            if let Some(bytes) = payload {
                sink.array(bytes, limits.maximum_array_bytes.min(5120))?;
            }
            Ok(())
        }
    })
}

/// Pure payload only: no packet ID or outer frame prefix is included.
pub fn encode_clientbound(
    packet: &ClientboundLogin<'_>,
    limits: LoginLimits,
) -> Result<Vec<u8>, LoginError> {
    encode(limits, |sink| match packet {
        ClientboundLogin::Disconnect { reason } => sink.string(reason, 262_144),
        ClientboundLogin::Hello {
            server_id,
            public_key,
            challenge,
            should_authenticate,
        } => {
            sink.string(server_id, 20)?;
            sink.array(public_key, limits.maximum_array_bytes)?;
            sink.array(challenge, limits.maximum_array_bytes)?;
            sink.boolean(*should_authenticate)
        }
        ClientboundLogin::Finished {
            profile_id,
            name,
            properties,
            session_id,
        } => {
            sink.bytes(profile_id)?;
            sink.string(name, PLAYER_NAME_MAX_LENGTH)?;
            sink.varint(properties.len() as i32)?;
            for property in properties.iter() {
                sink.string(property.name, PROPERTY_NAME_MAX_LENGTH)?;
                sink.string(property.value, PROPERTY_VALUE_MAX_LENGTH)?;
                sink.boolean(property.signature.is_some())?;
                if let Some(signature) = property.signature {
                    sink.string(signature, PROPERTY_SIGNATURE_MAX_LENGTH)?;
                }
            }
            sink.bytes(session_id)
        }
        ClientboundLogin::Compression { threshold } => sink.varint(*threshold),
        ClientboundLogin::Query {
            transaction_id,
            identifier,
            payload,
        } => {
            sink.varint(*transaction_id)?;
            sink.string(identifier, 32_767)?;
            sink.rest(payload, limits.maximum_rest_bytes)
        }
        ClientboundLogin::CookieRequest { key } => sink.string(key, 32_767),
    })
}
