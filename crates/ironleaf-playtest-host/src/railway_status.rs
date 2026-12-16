//! Bounded status-only path. Classification peeks; login bytes stay on their socket.
use ironleaf_java::{
    Phase, SessionError, SessionEvent, StatusInfo,
    candidate::{CandidateLimits, Java26_3StatusCandidate},
};
use ironleaf_wire::{
    frame::{FrameLimits, encode_uncompressed},
    primitive::StringLimits,
    profile::{Target, resolve},
};
use std::io::{ErrorKind, Read, Write};

// Trusted, prevalidated 64x64 owner artwork; compiled into the deployed binary.
const FAVICON: &str = include_str!("../assets/ironleaf-status-icon.base64");
const OUTPUT_JSON_BYTES: usize = 9216;
const OUTPUT_FRAME_LIMITS: FrameLimits = FrameLimits {
    maximum_body_bytes: OUTPUT_JSON_BYTES + 4,
    maximum_length_prefix_bytes: 3,
};

fn branded_response() -> Result<Vec<u8>, &'static str> {
    let payload = ironleaf_java::status::encode_status_payload_with_favicon(
        info(),
        resolve(Target::Java26_3)
            .map_err(|_| "wire profile unavailable")?
            .protocol_number(),
        StringLimits {
            maximum_bytes: OUTPUT_JSON_BYTES,
            maximum_utf16_units: OUTPUT_JSON_BYTES,
        },
        FAVICON,
    )
    .map_err(|_| "branded status JSON exceeded output limit")?;
    encode_uncompressed(0, &payload, OUTPUT_FRAME_LIMITS)
        .map_err(|_| "branded status frame exceeded output limit")
}

pub(crate) const INPUT_BYTES: usize = 1027;
#[cfg(feature = "railway-playtest")]
pub(crate) const MAX_POLLS: usize = 500;
#[cfg(feature = "railway-playtest")]
pub(crate) const PAUSE: std::time::Duration = std::time::Duration::from_millis(10);
#[cfg(feature = "railway-playtest")]
pub(crate) const STATUS_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InitialKind {
    Status,
    Login,
}

fn candidate() -> Result<Java26_3StatusCandidate, &'static str> {
    Java26_3StatusCandidate::new(CandidateLimits {
        maximum_frame_body_bytes: 1024,
        maximum_status_json_bytes: 768,
    })
    .map_err(|_| "status configuration rejected")
}

fn info() -> StatusInfo<'static> {
    StatusInfo {
        description: "Original Ironleaf private playtest - online authentication required",
        version_name: "Ironleaf Java26.3 playtest",
        online: 0,
        maximum: 1,
    }
}

/// Parse only the first complete frame. No name, UUID or address is returned/logged.
/// The existing login owner still validates the original, unconsumed introduction.
pub(crate) fn classify(bytes: &[u8]) -> Result<Option<InitialKind>, &'static str> {
    match candidate()?.receive(bytes, info()) {
        Ok(None) => Ok(None),
        Ok(Some(step)) if matches!(step.event, SessionEvent::Handshake { .. }) => {
            Ok(Some(InitialKind::Status))
        }
        Err(SessionError::UnsupportedLogin) => Ok(Some(InitialKind::Login)),
        Err(SessionError::UnsupportedProtocol { .. }) => {
            Err("initial handshake protocol mismatch; login requires protocol777 (Java26.3)")
        }
        _ => Err("initial handshake malformed or unsupported state"),
    }
}

pub(crate) struct StatusExchange {
    session: Java26_3StatusCandidate,
    input: [u8; INPUT_BYTES],
    used: usize,
    output: Vec<u8>,
    written: usize,
}

impl StatusExchange {
    pub(crate) fn new() -> Result<Self, &'static str> {
        Ok(Self {
            session: candidate()?,
            input: [0; INPUT_BYTES],
            used: 0,
            output: Vec::new(),
            written: 0,
        })
    }

    /// At most one read, write and parsed frame per poll. `true` means complete.
    /// Caller supplies the absolute accept-based deadline and finite poll count.
    pub(crate) fn poll(&mut self, socket: &mut (impl Read + Write)) -> Result<bool, &'static str> {
        if self.written < self.output.len() {
            match socket.write(&self.output[self.written..]) {
                Ok(0) => return Err("status write closed"),
                Ok(n) => self.written += n,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    return Ok(false);
                }
                Err(_) => return Err("status write failed"),
            }
            if self.written < self.output.len() {
                return Ok(false);
            }
            self.output.clear();
            self.written = 0;
        }
        if self.session.phase() == Phase::Closed {
            if self.used != 0 {
                return Err("status trailing input rejected");
            }
            return Ok(true);
        }
        let step = self
            .session
            .receive(&self.input[..self.used], info())
            .map_err(|_| "status packet malformed or out of order")?;
        if let Some(step) = step {
            let consumed = step.consumed;
            let response = match step.event {
                SessionEvent::Handshake { .. } => None,
                // Keep the candidate's original inbound/classification limits. Only the
                // validated status response receives the larger finite output allowance.
                SessionEvent::StatusResponse(_) => Some(branded_response()?),
                SessionEvent::Pong(bytes) => Some(bytes),
            };
            self.input.copy_within(consumed..self.used, 0);
            self.used -= consumed;
            if let Some(bytes) = response {
                self.output = bytes;
            }
            return Ok(false);
        }
        if self.used == self.input.len() {
            return Err("status input capacity exhausted");
        }
        match socket.read(&mut self.input[self.used..]) {
            Ok(0) if self.session.phase() == Phase::AwaitPing && self.used == 0 => Ok(true),
            Ok(0) => Err("status peer closed before request"),
            Ok(n) => {
                self.used += n;
                Ok(false)
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                Ok(false)
            }
            Err(_) => Err("status read failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_wire::{
        frame::{FrameLimits, decode_uncompressed, encode_uncompressed},
        primitive::{Reader, StringLimits, encode_varint},
    };
    use std::io::{self, Cursor};

    fn verify_favicon(json: &str) -> Result<(), String> {
        let uri = json
            .split("\"favicon\":\"")
            .nth(1)
            .and_then(|tail| tail.split('"').next())
            .ok_or("missing favicon field")?;
        let encoded = uri
            .strip_prefix("data:image/png;base64,")
            .ok_or("incorrect favicon MIME type")?;
        assert_eq!(encoded.len() % 4, 0);
        let mut decoded = Vec::new();
        for quartet in encoded.as_bytes().as_chunks::<4>().0 {
            let mut word = 0u32;
            for byte in quartet {
                let value = match byte {
                    b'A'..=b'Z' => byte - b'A',
                    b'a'..=b'z' => byte - b'a' + 26,
                    b'0'..=b'9' => byte - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    b'=' => 0,
                    _ => return Err("invalid base64 alphabet".into()),
                };
                word = (word << 6) | u32::from(value);
            }
            decoded.push((word >> 16) as u8);
            if quartet[2] != b'=' {
                decoded.push((word >> 8) as u8);
            }
            if quartet[3] != b'=' {
                decoded.push(word as u8);
            }
        }
        let icon = include_bytes!("../assets/ironleaf-status-icon.png");
        assert_eq!(decoded.as_slice(), icon.as_slice());
        assert_eq!(&decoded[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&decoded[12..16], b"IHDR");
        assert_eq!(&decoded[16..20], &64u32.to_be_bytes());
        assert_eq!(&decoded[20..24], &64u32.to_be_bytes());
        Ok(())
    }

    fn limits() -> FrameLimits {
        FrameLimits {
            maximum_body_bytes: 1024,
            maximum_length_prefix_bytes: 3,
        }
    }
    fn checked<T>(result: Result<T, impl std::fmt::Debug>) -> Result<T, String> {
        result.map_err(|error| format!("{error:?}"))
    }
    fn handshake(protocol: i32, next: u8) -> Result<Vec<u8>, String> {
        let (number, n) = encode_varint(protocol);
        let mut body = number[..n].to_vec();
        body.extend_from_slice(&[1, b'x', 0x63, 0xdd, next]);
        checked(encode_uncompressed(0, &body, limits()))
    }
    struct Mock {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
        chunk: usize,
        stall: bool,
    }
    impl Read for Mock {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            let n = bytes.len().min(self.chunk);
            self.input.read(&mut bytes[..n])
        }
    }
    impl Write for Mock {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.stall = !self.stall;
            if self.stall {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            let n = bytes.len().min(self.chunk);
            self.output.extend_from_slice(&bytes[..n]);
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn status_and_login_are_distinct_and_bad_protocol_is_actionable() -> Result<(), String> {
        assert_eq!(classify(&handshake(777, 1)?), Ok(Some(InitialKind::Status)));
        assert_eq!(classify(&handshake(777, 2)?), Ok(Some(InitialKind::Login)));
        assert!(
            classify(&handshake(776, 2)?)
                .err()
                .ok_or("expected protocol refusal")?
                .contains("protocol777")
        );
        // Server lists may probe with another protocol; login never gets this exemption.
        assert_eq!(classify(&handshake(776, 1)?), Ok(Some(InitialKind::Status)));
        assert!(classify(&handshake(777, 3)?).is_err());
        let bytes = handshake(777, 1)?;
        for n in 0..bytes.len() {
            assert_eq!(classify(&bytes[..n]), Ok(None));
        }
        assert!(classify(&[0xff, 0xff, 0x7f]).is_err());
        Ok(())
    }

    #[test]
    fn fragmented_and_coalesced_status_requests_return_original_status_and_exact_pong()
    -> Result<(), String> {
        for chunk in [1, INPUT_BYTES] {
            let mut input = handshake(777, 1)?;
            input.extend(checked(encode_uncompressed(0, &[], limits()))?);
            let token = (-123456789_i64).to_be_bytes();
            input.extend(checked(encode_uncompressed(1, &token, limits()))?);
            let mut socket = Mock {
                input: Cursor::new(input),
                output: vec![],
                chunk,
                stall: false,
            };
            let mut exchange = StatusExchange::new()?;
            let mut completed = false;
            // One-byte writes also exercise all icon bytes and WouldBlock retries.
            for _ in 0..20_000 {
                if exchange.poll(&mut socket)? {
                    completed = true;
                    break;
                }
            }
            assert!(completed);
            let status = checked(decode_uncompressed(&socket.output, OUTPUT_FRAME_LIMITS))?
                .ok_or("missing status")?;
            assert_eq!(status.id, 0);
            let mut reader = Reader::new(status.payload);
            let text = checked(reader.string_utf8(StringLimits {
                maximum_bytes: OUTPUT_JSON_BYTES,
                maximum_utf16_units: OUTPUT_JSON_BYTES,
            }))?;
            assert!(text.contains("Original Ironleaf private playtest"));
            assert!(text.contains("\"protocol\":777"));
            assert!(text.contains(&format!("\"favicon\":\"{FAVICON}\"")));
            assert_eq!(text.matches("\"enforcesSecureChat\":false").count(), 1);
            verify_favicon(text)?;
            assert!(!text.contains("Pumpkin"));
            assert!(reader.remaining().is_empty());
            let pong = checked(decode_uncompressed(
                &socket.output[status.consumed..],
                limits(),
            ))?
            .ok_or("missing pong")?;
            assert_eq!(pong.id, 1);
            assert_eq!(pong.payload, token);
            assert_eq!(status.consumed + pong.consumed, socket.output.len());
        }
        Ok(())
    }

    #[test]
    fn malformed_status_payload_and_login_on_status_path_fail_closed() -> Result<(), String> {
        for input in [
            [
                handshake(777, 1)?,
                checked(encode_uncompressed(0, &[9], limits()))?,
            ]
            .concat(),
            handshake(777, 2)?,
            [
                handshake(777, 1)?,
                checked(encode_uncompressed(1, &[0; 7], limits()))?,
            ]
            .concat(),
        ] {
            let mut socket = Mock {
                input: Cursor::new(input),
                output: vec![],
                chunk: INPUT_BYTES,
                stall: false,
            };
            let mut exchange = StatusExchange::new()?;
            let mut refused = false;
            for _ in 0..20 {
                if exchange.poll(&mut socket).is_err() {
                    refused = true;
                    break;
                }
            }
            assert!(refused);
            assert!(socket.output.is_empty());
        }
        Ok(())
    }
}
