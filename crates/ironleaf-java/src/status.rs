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

/// Optional status response metadata fields beyond the minimal `StatusInfo`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatusOptions<'a> {
    pub favicon: Option<&'a str>,
    pub enforces_secure_chat: Option<bool>,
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
    options: StatusOptions<'_>,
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
    json.append("}")?;
    if let Some(favicon) = options.favicon {
        json.append(",\"favicon\":")?;
        json.quoted(favicon)?;
    }
    if let Some(enforces_secure_chat) = options.enforces_secure_chat {
        json.append(if enforces_secure_chat {
            ",\"enforcesSecureChat\":true"
        } else {
            ",\"enforcesSecureChat\":false"
        })?;
    }
    json.append("}")?;
    Ok(())
}

// Protocol 777 accepts unsigned chat. Online authentication alone does not
// imply signed chat enforcement. Explicit options can still omit or override it.
fn server_options(protocol: i32) -> StatusOptions<'static> {
    StatusOptions {
        favicon: None,
        enforces_secure_chat: (protocol == 777).then_some(false),
    }
}

/// Produces a bounded JSON string payload with a VarInt byte-length prefix.
/// The caller's supplied protocol number is reported without claiming support.
pub fn encode_status_payload(
    info: StatusInfo<'_>,
    protocol_number: i32,
    limits: StringLimits,
) -> Result<Vec<u8>, StatusError> {
    encode_payload(
        info,
        protocol_number,
        limits,
        server_options(protocol_number),
        None,
    )
}

/// Produces bounded status JSON containing the caller's PNG data URI.
/// The caller owns PNG validation; this encoder escapes and bounds every byte.
/// Existing callers remain icon-free unless they explicitly select this API.
pub fn encode_status_payload_with_favicon(
    info: StatusInfo<'_>,
    protocol_number: i32,
    limits: StringLimits,
    favicon: &str,
) -> Result<Vec<u8>, StatusError> {
    encode_payload(
        info,
        protocol_number,
        limits,
        StatusOptions {
            favicon: Some(favicon),
            ..server_options(protocol_number)
        },
        None,
    )
}

/// Produces bounded status JSON with optional `favicon` and `"enforcesSecureChat"`.
pub fn encode_status_payload_with_options(
    info: StatusInfo<'_>,
    protocol_number: i32,
    limits: StringLimits,
    options: StatusOptions<'_>,
) -> Result<Vec<u8>, StatusError> {
    encode_payload(info, protocol_number, limits, options, None)
}

pub(crate) fn encode_status_payload_for_frame(
    info: StatusInfo<'_>,
    protocol_number: i32,
    limits: StringLimits,
    id: i32,
    frame: FrameLimits,
) -> Result<Vec<u8>, StatusError> {
    encode_payload(
        info,
        protocol_number,
        limits,
        server_options(protocol_number),
        Some((id, frame)),
    )
}

fn encode_payload(
    info: StatusInfo<'_>,
    protocol_number: i32,
    limits: StringLimits,
    options: StatusOptions<'_>,
    frame: Option<(i32, FrameLimits)>,
) -> Result<Vec<u8>, StatusError> {
    if info.online > info.maximum || protocol_number < 0 {
        return Err(StatusError::InvalidCounts);
    }
    check_text(info.description, limits)?;
    check_text(info.version_name, limits)?;
    if let Some(favicon) = options.favicon {
        check_text(favicon, limits)?;
    }
    let mut json = JsonBuilder {
        text: None,
        limits,
        units: 0,
        length: 0,
    };
    // Count escaped output before allocating; a second identical pass fills one
    // reservation, avoiding repeated growth per character.
    render(&mut json, info, protocol_number, options)?;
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
    render(&mut writer, info, protocol_number, options)?;
    let text = writer.text.ok_or(WireError::AllocationFailed)?;
    let mut payload = Vec::new();
    payload
        .try_reserve_exact(total)
        .map_err(|_| WireError::AllocationFailed)?;
    payload.extend_from_slice(&prefix[..prefix_length]);
    payload.extend_from_slice(text.as_bytes());
    Ok(payload)
}

#[cfg(test)]
mod favicon_tests {
    use super::*;
    use ironleaf_wire::primitive::Reader;

    #[test]
    fn explicit_favicon_is_escaped_and_counted_before_allocation() -> Result<(), String> {
        let info = StatusInfo {
            description: "Ironleaf",
            version_name: "original",
            online: 0,
            maximum: 1,
        };
        let limits = StringLimits {
            maximum_bytes: 1024,
            maximum_utf16_units: 1024,
        };
        let favicon = "data:image/png;base64,\"\\\n";
        let payload = encode_status_payload_with_favicon(info, 777, limits, favicon)
            .map_err(|error| format!("{error:?}"))?;
        let mut reader = Reader::new(&payload);
        let json = reader
            .string_utf8(limits)
            .map_err(|error| format!("{error:?}"))?;
        assert!(reader.remaining().is_empty());
        assert!(json.ends_with(
            "\"favicon\":\"data:image/png;base64,\\\"\\\\\\u000a\",\"enforcesSecureChat\":false}"
        ));
        let exact = StringLimits {
            maximum_bytes: json.len(),
            maximum_utf16_units: json.len(),
        };
        assert_eq!(
            encode_status_payload_with_favicon(info, 777, exact, favicon),
            Ok(payload.clone())
        );
        for too_small in [
            StringLimits {
                maximum_bytes: json.len() - 1,
                ..exact
            },
            StringLimits {
                maximum_utf16_units: json.len() - 1,
                ..exact
            },
        ] {
            assert_eq!(
                encode_status_payload_with_favicon(info, 777, too_small, favicon),
                Err(StatusError::Wire(WireError::LimitExceeded))
            );
        }
        let plain =
            encode_status_payload(info, 777, limits).map_err(|error| format!("{error:?}"))?;
        let mut reader = Reader::new(&plain);
        assert!(
            !reader
                .string_utf8(limits)
                .map_err(|error| format!("{error:?}"))?
                .contains("favicon")
        );

        let secure_true = encode_status_payload_with_options(
            info,
            777,
            limits,
            StatusOptions {
                favicon: None,
                enforces_secure_chat: Some(true),
            },
        )
        .map_err(|error| format!("{error:?}"))?;
        let mut reader = Reader::new(&secure_true);
        let json_true = reader
            .string_utf8(limits)
            .map_err(|error| format!("{error:?}"))?;
        assert!(json_true.ends_with(",\"enforcesSecureChat\":true}"));

        let secure_false = encode_status_payload_with_options(
            info,
            777,
            limits,
            StatusOptions {
                favicon: Some("data:image/png;base64,AA=="),
                enforces_secure_chat: Some(false),
            },
        )
        .map_err(|error| format!("{error:?}"))?;
        let mut reader = Reader::new(&secure_false);
        let json_false = reader
            .string_utf8(limits)
            .map_err(|error| format!("{error:?}"))?;
        assert!(
            json_false.ends_with(
                "\"favicon\":\"data:image/png;base64,AA==\",\"enforcesSecureChat\":false}"
            )
        );
        Ok(())
    }
}
