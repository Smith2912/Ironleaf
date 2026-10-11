//! Narrow original hasJoined schema candidate, never a provider verdict.
use crate::{
    CandidateError,
    json::{self, JsonLimits, Kind},
};
pub struct ParsedProfile {
    uuid: [u8; 16],
}
impl core::fmt::Debug for ParsedProfile {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ParsedProfile { content: [redacted] }")
    }
}
impl ParsedProfile {
    pub fn uuid(&self) -> [u8; 16] {
        self.uuid
    }
}
fn uuid(text: &str) -> Result<[u8; 16], CandidateError> {
    if text.len() != 36 {
        return Err(CandidateError::Uuid);
    }
    let mut result = [0; 16];
    let mut nibble = 0;
    for (index, byte) in text.bytes().enumerate() {
        if [8, 13, 18, 23].contains(&index) {
            if byte != b'-' {
                return Err(CandidateError::Uuid);
            }
            continue;
        }
        let value = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return Err(CandidateError::Uuid),
        };
        if nibble % 2 == 0 {
            result[nibble / 2] = value << 4;
        } else {
            result[nibble / 2] |= value;
        }
        nibble += 1;
    }
    Ok(result)
}
/// Require canonical lowercase UUID, exactly null properties and empty actions.
/// Null properties -> EMPTY is relayed; array action syntax/empty-only policy and
/// UUID spelling are original strict choices. No property-map schema is guessed.
pub fn parse_profile(input: &[u8], limits: JsonLimits) -> Result<ParsedProfile, CandidateError> {
    let document = json::parse(input, limits)?;
    document.fields(0, &["id", "properties", "profileActions"])?;
    let uuid = uuid(document.string(document.field(0, "id")?)?)?;
    if !matches!(
        document.node(document.field(0, "properties")?).kind,
        Kind::Null
    ) {
        return Err(CandidateError::Schema);
    }
    let actions = document.node(document.field(0, "profileActions")?);
    if !matches!(actions.kind, Kind::Array) || actions.first.is_some() {
        return Err(CandidateError::Schema);
    }
    Ok(ParsedProfile { uuid })
}
