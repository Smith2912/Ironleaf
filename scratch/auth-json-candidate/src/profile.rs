//! Bounded original hasJoined syntax candidate, never a provider verdict.
//! Parent relay informs both property forms and known actions. Unknown fields,
//! nonobject property elements and explicit null signatures are strict refusals.
use crate::{
    CandidateError,
    json::{self, Document, JsonError, JsonLimits, Kind},
};
const MAXIMUM_PROPERTIES: usize = 16;
const MAXIMUM_ACTIONS: usize = 16;
pub struct ProfileProperty {
    name: String,
    value: String,
    signature: Option<String>,
}
impl ProfileProperty {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn value(&self) -> &str {
        &self.value
    }
    pub fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }
}
impl core::fmt::Debug for ProfileProperty {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ProfileProperty { content: [redacted] }")
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileAction {
    ForcedNameChange,
    UsingBannedSkin,
}
pub struct ParsedProfile {
    uuid: [u8; 16],
    properties: Vec<ProfileProperty>,
    actions: Vec<ProfileAction>,
    returned_name: Option<String>,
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
    pub fn properties(&self) -> &[ProfileProperty] {
        &self.properties
    }
    pub fn actions(&self) -> &[ProfileAction] {
        &self.actions
    }
    /// Returned metadata only, never a requested-name match or fallback.
    pub fn returned_name(&self) -> Option<&str> {
        self.returned_name.as_deref()
    }
}
fn uuid(text: &str) -> Result<[u8; 16], CandidateError> {
    if ![32, 36].contains(&text.len()) {
        return Err(CandidateError::Uuid);
    }
    let mut result = [0; 16];
    let mut nibble = 0;
    for (index, byte) in text.bytes().enumerate() {
        if text.len() == 36 && [8, 13, 18, 23].contains(&index) {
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
fn fields(document: &Document, parent: usize, allowed: &[&str]) -> Result<(), CandidateError> {
    if !matches!(document.node(parent).kind, Kind::Object) {
        return Err(CandidateError::Schema);
    }
    let mut child = document.node(parent).first;
    while let Some(index) = child {
        if !allowed.contains(&document.key(index)?) {
            return Err(CandidateError::Schema);
        }
        child = document.node(index).next;
    }
    Ok(())
}
fn optional(
    document: &Document,
    parent: usize,
    key: &str,
) -> Result<Option<usize>, CandidateError> {
    let mut child = document.node(parent).first;
    while let Some(index) = child {
        if document.key(index)? == key {
            return Ok(Some(index));
        }
        child = document.node(index).next;
    }
    Ok(None)
}
fn bounded(text: &str, bytes: usize, units: usize) -> Result<(), CandidateError> {
    if text.len() > bytes || text.encode_utf16().count() > units {
        Err(CandidateError::Schema)
    } else {
        Ok(())
    }
}
fn copy(text: &str) -> Result<String, CandidateError> {
    let mut result = String::new();
    result
        .try_reserve_exact(text.len())
        .map_err(|_| JsonError::AllocationCapacity)?;
    result.push_str(text);
    Ok(result)
}
fn properties(
    document: &Document,
    parent: usize,
    mut visit: impl FnMut(&str, &str, Option<&str>) -> Result<(), CandidateError>,
) -> Result<usize, CandidateError> {
    let mut count = 0;
    let mut entry = |name: &str, value: &str, signature: Option<&str>| {
        count += 1;
        if count > MAXIMUM_PROPERTIES {
            return Err(CandidateError::Schema);
        }
        bounded(name, 256, 64)?;
        bounded(value, 4096, 4096)?;
        if let Some(signature) = signature {
            bounded(signature, 4096, 1024)?;
        }
        visit(name, value, signature)
    };
    let node = document.node(parent);
    match node.kind {
        Kind::Null => {}
        Kind::Object => {
            let mut member = node.first;
            while let Some(index) = member {
                let name = document.key(index)?;
                bounded(name, 256, 64)?;
                let list = document.node(index);
                if !matches!(list.kind, Kind::Array) {
                    return Err(CandidateError::Schema);
                }
                let mut value = list.first;
                while let Some(index) = value {
                    entry(name, document.string(index)?, None)?;
                    value = document.node(index).next;
                }
                member = document.node(index).next;
            }
        }
        Kind::Array => {
            let mut item = node.first;
            while let Some(index) = item {
                fields(document, index, &["name", "value", "signature"])?;
                let name = document.string(document.field(index, "name")?)?;
                let value = document.string(document.field(index, "value")?)?;
                let signature = optional(document, index, "signature")?
                    .map(|index| document.string(index))
                    .transpose()?;
                entry(name, value, signature)?;
                item = document.node(index).next;
            }
        }
        _ => return Err(CandidateError::Schema),
    }
    Ok(count)
}
fn actions(
    document: &Document,
    parent: usize,
    mut visit: impl FnMut(ProfileAction) -> Result<(), CandidateError>,
) -> Result<usize, CandidateError> {
    let node = document.node(parent);
    if !matches!(node.kind, Kind::Array) {
        return Err(CandidateError::Schema);
    }
    let mut item = node.first;
    let mut count = 0;
    while let Some(index) = item {
        count += 1;
        if count > MAXIMUM_ACTIONS {
            return Err(CandidateError::Schema);
        }
        document.fields(index, &["type"])?;
        let action = match document.string(document.field(index, "type")?)? {
            "FORCED_NAME_CHANGE" => ProfileAction::ForcedNameChange,
            "USING_BANNED_SKIN" => ProfileAction::UsingBannedSkin,
            _ => return Err(CandidateError::Schema),
        };
        visit(action)?;
        item = document.node(index).next;
    }
    Ok(count)
}
/// Mandatory id/properties/profileActions, optional returned name. Lowercase UUID
/// accepts compact32/canonical36. Preserve ordered repeated properties/actions.
/// Unknown keys/types, duplicate decoded object keys, nonobject property elements
/// and null signatures refuse. No Gson coercion, textures/signature check or ban.
/// Names <=64UTF16/256UTF8, signatures <=1024UTF16/4096UTF8, properties/actions<=16.
/// Value4096byte limit is stricter than relayed wire32767. JSON decoded<=8192.
/// Complete semantic preflight precedes all fallible output allocation. String
/// copies bounded by decoded bytes plus <=16 repeated256byte object names plus48
/// returned-name bytes (conservative overcount); logical caps are not RSS bounds.
pub fn parse_profile(input: &[u8], limits: JsonLimits) -> Result<ParsedProfile, CandidateError> {
    let document = json::parse(input, limits)?;
    fields(
        &document,
        0,
        &["id", "properties", "profileActions", "name"],
    )?;
    let uuid = uuid(document.string(document.field(0, "id")?)?)?;
    let property_node = document.field(0, "properties")?;
    let action_node = document.field(0, "profileActions")?;
    let name = optional(&document, 0, "name")?
        .map(|index| document.string(index))
        .transpose()?;
    if let Some(name) = name {
        bounded(name, 48, 16)?;
        if name.is_empty() {
            return Err(CandidateError::Schema);
        }
    }
    let property_count = properties(&document, property_node, |_, _, _| Ok(()))?;
    let action_count = actions(&document, action_node, |_| Ok(()))?;
    let mut output_properties = Vec::new();
    output_properties
        .try_reserve_exact(property_count)
        .map_err(|_| JsonError::AllocationCapacity)?;
    let mut output_actions = Vec::new();
    output_actions
        .try_reserve_exact(action_count)
        .map_err(|_| JsonError::AllocationCapacity)?;
    properties(&document, property_node, |name, value, signature| {
        output_properties.push(ProfileProperty {
            name: copy(name)?,
            value: copy(value)?,
            signature: signature.map(copy).transpose()?,
        });
        Ok(())
    })?;
    actions(&document, action_node, |action| {
        output_actions.push(action);
        Ok(())
    })?;
    Ok(ParsedProfile {
        uuid,
        properties: output_properties,
        actions: output_actions,
        returned_name: name.map(copy).transpose()?,
    })
}
