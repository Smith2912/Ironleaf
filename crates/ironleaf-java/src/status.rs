use ironleaf_wire::frame::FrameLimits;
use ironleaf_wire::{
    WireError,
    primitive::{StringLimits, encode_varint},
};

/// Structured application status; no untrusted raw JSON or invented player sample.
#[derive(Debug, Clone, Copy)]
pub struct StatusInfo<'a> {
    pub description: &'a str,
    pub version_name: &'a str,
    pub online: u32,
    pub maximum: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusError {
    InvalidCounts,
    Wire(WireError),
}

impl From<WireError> for StatusError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

fn check_text(text: &str, limits: StringLimits) -> Result<(), WireError> {
    if text.len() > limits.maximum_bytes {
        return Err(WireError::LimitExceeded);
    }
    let mut available = limits.maximum_utf16_units;
    for ch in text.chars() {
        available = available
            .checked_sub(ch.len_utf16())
            .ok_or(WireError::LimitExceeded)?;
    }
    Ok(())
}

struct JsonBuilder {
    text: Option<String>,
    limits: StringLimits,
    units: usize,
    length: usize,
}

impl JsonBuilder {
    fn append(&mut self, text: &str) -> Result<(), WireError> {
        let length = self
            .length
            .checked_add(text.len())
            .ok_or(WireError::LimitExceeded)?;
        if length > self.limits.maximum_bytes {
            return Err(WireError::LimitExceeded);
        }
        let mut available = self
            .limits
            .maximum_utf16_units
            .checked_sub(self.units)
            .ok_or(WireError::LimitExceeded)?;
        for ch in text.chars() {
            available = available
                .checked_sub(ch.len_utf16())
                .ok_or(WireError::LimitExceeded)?;
        }
        if let Some(output) = self.text.as_mut() {
            output.push_str(text);
        }
        self.units = self.limits.maximum_utf16_units - available;
        self.length = length;
        Ok(())
    }

    fn quoted(&mut self, text: &str) -> Result<(), WireError> {
        self.append("\"")?;
        for ch in text.chars() {
            match ch {
                '"' => self.append("\\\"")?,
                '\\' => self.append("\\\\")?,
                '\u{0}'..='\u{1f}' => {
                    const HEX: &[u8; 16] = b"0123456789abcdef";
                    let code = ch as usize;
                    let escape = [b'\\', b'u', b'0', b'0', HEX[code >> 4], HEX[code & 15]];
                    // The fixed escape consists entirely of ASCII.
                    let escaped =
                        core::str::from_utf8(&escape).map_err(|_| WireError::InvalidUtf8)?;
                    self.append(escaped)?;
                }
                _ => {
                    let mut bytes = [0; 4];
                    self.append(ch.encode_utf8(&mut bytes))?;
                }
            }
        }
        self.append("\"")
    }

    fn unsigned(&mut self, mut value: u32) -> Result<(), WireError> {
        let mut bytes = [b'0'; 10];
        let mut start = bytes.len();
        loop {
            start -= 1;
            bytes[start] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        let digits = core::str::from_utf8(&bytes[start..]).map_err(|_| WireError::InvalidUtf8)?;
        self.append(digits)
    }
}

fn render(
    json: &mut JsonBuilder,
    info: StatusInfo<'_>,
    protocol_number: i32,
) -> Result<(), WireError> {
    json.append("{\"version\":{\"name\":")?;
    json.quoted(info.version_name)?;
    json.append(",\"protocol\":")?;
    json.unsigned(protocol_number as u32)?;
    json.append("},\"players\":{\"max\":")?;
    json.unsigned(info.maximum)?;
    json.append(",\"online\":")?;
    json.unsigned(info.online)?;
    json.append(",\"sample\":[]},\"description\":{\"text\":")?;
    json.quoted(info.description)?;
    json.append("}}")?;
    Ok(())
}

/// Produces a bounded JSON string payload with a VarInt byte-length prefix.
/// The caller's supplied protocol number is reported without claiming support.
pub fn encode_status_payload(
    info: StatusInfo<'_>,
    protocol_number: i32,
    limits: StringLimits,
) -> Result<Vec<u8>, StatusError> {
    encode_payload(info, protocol_number, limits, None)
}

pub(crate) fn encode_status_payload_for_frame(
    info: StatusInfo<'_>,
    protocol_number: i32,
    limits: StringLimits,
    id: i32,
    frame: FrameLimits,
) -> Result<Vec<u8>, StatusError> {
    encode_payload(info, protocol_number, limits, Some((id, frame)))
}

fn encode_payload(
    info: StatusInfo<'_>,
    protocol_number: i32,
    limits: StringLimits,
    frame: Option<(i32, FrameLimits)>,
) -> Result<Vec<u8>, StatusError> {
    if info.online > info.maximum || protocol_number < 0 {
        return Err(StatusError::InvalidCounts);
    }
    check_text(info.description, limits)?;
    check_text(info.version_name, limits)?;
    let mut json = JsonBuilder {
        text: None,
        limits,
        units: 0,
        length: 0,
    };
    // Count escaped output before allocating; a second identical pass fills one
    // reservation, avoiding repeated growth per character.
    render(&mut json, info, protocol_number)?;
    let length = i32::try_from(json.length).map_err(|_| WireError::LimitExceeded)?;
    let (prefix, prefix_length) = encode_varint(length);
    let total = prefix_length
        .checked_add(json.length)
        .ok_or(WireError::LimitExceeded)?;
    if let Some((id, frame)) = frame {
        if id < 0 {
            return Err(WireError::InvalidPacketId.into());
        }
        let (_, id_length) = encode_varint(id);
        let body = id_length
            .checked_add(total)
            .ok_or(WireError::LimitExceeded)?;
        if body > frame.maximum_body_bytes {
            return Err(WireError::LimitExceeded.into());
        }
        let body = i32::try_from(body).map_err(|_| WireError::LimitExceeded)?;
        let (_, frame_prefix_length) = encode_varint(body);
        if frame_prefix_length > frame.maximum_length_prefix_bytes.min(5) {
            return Err(WireError::LimitExceeded.into());
        }
    }
    let mut text = String::new();
    text.try_reserve_exact(json.length)
        .map_err(|_| WireError::AllocationFailed)?;
    let mut writer = JsonBuilder {
        text: Some(text),
        limits,
        units: 0,
        length: 0,
    };
    render(&mut writer, info, protocol_number)?;
    let text = writer.text.ok_or(WireError::AllocationFailed)?;
    let mut payload = Vec::new();
    payload
        .try_reserve_exact(total)
        .map_err(|_| WireError::AllocationFailed)?;
    payload.extend_from_slice(&prefix[..prefix_length]);
    payload.extend_from_slice(text.as_bytes());
    Ok(payload)
}
