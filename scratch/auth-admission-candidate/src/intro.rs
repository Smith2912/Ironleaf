//! Private bounded same-stream claims parser. It supplies no authenticated identity.
use ironleaf_java::login::{self, LoginLimits, ServerboundLogin};
use ironleaf_wire::{
    frame::{self, FrameLimits},
    primitive::{Reader, StringLimits, encode_varint},
};
const INPUT: usize = 8192;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelloStep {
    Pending,
    Parsed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IntroError {
    Closed,
    Capacity,
    Malformed,
    Protocol,
    State,
    Name,
    NotReady,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Handshake,
    Hello,
    Ready,
    Closed,
}
pub(crate) struct Prelude {
    bytes: [u8; INPUT],
    length: usize,
    name: [u8; 48],
    name_len: usize,
    phase: Phase,
}
pub(crate) struct PreludeReady {
    bytes: [u8; INPUT],
    length: usize,
    name: [u8; 48],
    name_len: usize,
}
fn framing(body: usize) -> FrameLimits {
    FrameLimits {
        maximum_body_bytes: body,
        maximum_length_prefix_bytes: 3,
    }
}
fn integer(reader: &mut Reader<'_>) -> Result<i32, IntroError> {
    let before = reader.remaining();
    let value = reader.varint().map_err(|_| IntroError::Malformed)?;
    let count = before.len() - reader.remaining().len();
    let (bytes, n) = encode_varint(value);
    if count != n || before[..count] != bytes[..n] {
        return Err(IntroError::Malformed);
    }
    Ok(value)
}
fn canonical_frame(
    input: &[u8],
    id: i32,
    payload: &[u8],
    limits: FrameLimits,
) -> Result<(), IntroError> {
    let bytes =
        frame::encode_uncompressed(id, payload, limits).map_err(|_| IntroError::Malformed)?;
    if bytes != input {
        return Err(IntroError::Malformed);
    }
    Ok(())
}
impl Prelude {
    pub(crate) fn new() -> Self {
        Self {
            bytes: [0; INPUT],
            length: 0,
            name: [0; 48],
            name_len: 0,
            phase: Phase::Handshake,
        }
    }
    pub(crate) fn ready(&self) -> bool {
        self.phase == Phase::Ready
    }
    pub(crate) fn room(&self) -> usize {
        INPUT - self.length
    }
    pub(crate) fn receive(&mut self, bytes: &[u8]) -> Result<HelloStep, IntroError> {
        if matches!(self.phase, Phase::Closed | Phase::Ready) {
            return Err(IntroError::Closed);
        }
        let result = (|| {
            if bytes.len() > self.room() {
                return Err(IntroError::Capacity);
            }
            self.bytes[self.length..self.length + bytes.len()].copy_from_slice(bytes);
            self.length += bytes.len();
            // At most the handshake and Hello are interpreted. Everything after
            // Hello, including KEY framing/encrypted tail, remains untouched.
            for _ in 0..2 {
                let limits = if self.phase == Phase::Handshake {
                    framing(1024)
                } else {
                    framing(128)
                };
                let Some(packet) = frame::decode_uncompressed(&self.bytes[..self.length], limits)
                    .map_err(|_| IntroError::Malformed)?
                else {
                    return Ok(HelloStep::Pending);
                };
                if packet.id != 0 {
                    return Err(IntroError::State);
                }
                if self.phase == Phase::Handshake {
                    let mut reader = Reader::new(packet.payload);
                    if integer(&mut reader)? != 777 {
                        return Err(IntroError::Protocol);
                    }
                    let before = reader.remaining();
                    let address = reader
                        .string_utf8(StringLimits {
                            maximum_bytes: 765,
                            maximum_utf16_units: 255,
                        })
                        .map_err(|_| IntroError::Malformed)?;
                    let (prefix, n) = encode_varint(
                        i32::try_from(address.len()).map_err(|_| IntroError::Malformed)?,
                    );
                    if before[..n] != prefix[..n] {
                        return Err(IntroError::Malformed);
                    }
                    reader.u16_be().map_err(|_| IntroError::Malformed)?;
                    if integer(&mut reader)? != 2 {
                        return Err(IntroError::State);
                    }
                    if !reader.remaining().is_empty() {
                        return Err(IntroError::Malformed);
                    }
                    canonical_frame(&self.bytes[..packet.consumed], 0, packet.payload, limits)?;
                    self.phase = Phase::Hello;
                } else {
                    let limits = LoginLimits {
                        maximum_payload_bytes: 127,
                        maximum_array_bytes: 0,
                        maximum_rest_bytes: 0,
                    };
                    let hello = login::decode_serverbound(packet.id, packet.payload, limits)
                        .map_err(|_| IntroError::Malformed)?;
                    let ServerboundLogin::Hello { name, .. } = hello else {
                        return Err(IntroError::State);
                    };
                    if name.is_empty() || name.len() > 48 || name.encode_utf16().count() > 16 {
                        return Err(IntroError::Name);
                    }
                    let canonical = login::encode_serverbound(&hello, limits)
                        .map_err(|_| IntroError::Malformed)?;
                    canonical_frame(&self.bytes[..packet.consumed], 0, &canonical, framing(128))?;
                    self.name[..name.len()].copy_from_slice(name.as_bytes());
                    self.name_len = name.len();
                    // The Hello UUID is a peer claim; it is neither retained nor
                    // compared with the later actual service result.
                    self.phase = Phase::Ready;
                }
                let used = packet.consumed;
                self.bytes.copy_within(used..self.length, 0);
                self.bytes[self.length - used..self.length].fill(0);
                self.length -= used;
                if self.ready() {
                    return Ok(HelloStep::Parsed);
                }
            }
            Ok(HelloStep::Pending)
        })();
        if result.is_err() {
            self.close();
        }
        result
    }
    pub(crate) fn take_ready(&mut self) -> Result<PreludeReady, IntroError> {
        if !self.ready() {
            return Err(IntroError::NotReady);
        }
        let ready = PreludeReady {
            bytes: self.bytes,
            length: self.length,
            name: self.name,
            name_len: self.name_len,
        };
        self.close();
        Ok(ready)
    }
    fn close(&mut self) {
        self.phase = Phase::Closed;
        self.bytes.fill(0);
        self.length = 0;
        self.name.fill(0);
        self.name_len = 0;
    }
}
impl Drop for Prelude {
    fn drop(&mut self) {
        self.close();
    }
}
impl PreludeReady {
    pub(crate) fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..self.name_len]).unwrap_or("")
    }
    pub(crate) fn tail(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
impl Drop for PreludeReady {
    fn drop(&mut self) {
        self.bytes.fill(0);
        self.name.fill(0);
    }
}
#[cfg(test)]
#[path = "intro_tests.rs"]
mod tests;
