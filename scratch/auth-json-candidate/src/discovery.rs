//! Strict original schema/allow-selection candidate; no discovery authenticity.
use crate::{
    CandidateError,
    json::{self, Document, JsonLimits, Kind},
};
const VERIFY_URI: &str = "https://sessionserver.mojang.com/session/minecraft/hasJoined";
#[derive(Debug)]
pub struct SelectedVerify {
    _private: (),
}
impl SelectedVerify {
    pub fn uri(&self) -> &'static str {
        VERIFY_URI
    }
}
fn endpoints(document: &Document, map: usize) -> Result<(), CandidateError> {
    if !matches!(document.node(map).kind, Kind::Object) {
        return Err(CandidateError::Schema);
    }
    let mut endpoint = document.node(map).first;
    while let Some(index) = endpoint {
        document.fields_with_optional(index, &[], &["uri", "validUris"])?;
        let uri = document.optional_field(index, "uri")?;
        let valid = document.optional_field(index, "validUris")?;
        if uri.is_none() && valid.is_none() {
            return Err(CandidateError::Schema);
        }
        if let Some(index) = uri {
            document.string(index)?;
        }
        if let Some(valid) = valid {
            if !matches!(document.node(valid).kind, Kind::Array) {
                return Err(CandidateError::Schema);
            }
            let mut uri = document.node(valid).first;
            while let Some(index) = uri {
                document.string(index)?;
                uri = document.node(index).next;
            }
        }
        endpoint = document.node(index).next;
    }
    Ok(())
}
/// Outer prod/minecraft identity and all five endpoint families are mandatory.
/// Nested product and signaling are optional. If present, both are validated.
/// Endpoint descriptors have uri, validUris, or both.
/// Unknown/duplicate keys and malformed types refuse. Only verify.uri selects
/// the exact pinned HTTPS endpoint; validUris is never a fallback or authority.
pub fn parse_discovery(input: &[u8], limits: JsonLimits) -> Result<SelectedVerify, CandidateError> {
    let document = json::parse(input, limits)?;
    document.fields(0, &["environment", "product", "discovery"])?;
    if document.string(document.field(0, "environment")?)? != "prod"
        || document.string(document.field(0, "product")?)? != "minecraft"
    {
        return Err(CandidateError::Selection);
    }
    let discovery = document.field(0, "discovery")?;
    document.fields_with_optional(
        discovery,
        &[
            "authentication",
            "session",
            "player",
            "profiles",
            "telemetry",
        ],
        &["product", "signaling"],
    )?;
    if let Some(product) = document.optional_field(discovery, "product")? {
        if document.string(product)? != "minecraft" {
            return Err(CandidateError::Selection);
        }
    }
    for family in [
        "authentication",
        "session",
        "player",
        "profiles",
        "telemetry",
    ] {
        let holder = document.field(discovery, family)?;
        document.fields(holder, &["endpoints"])?;
        endpoints(&document, document.field(holder, "endpoints")?)?;
    }
    if let Some(signaling) = document.optional_field(discovery, "signaling")? {
        document.fields(signaling, &["endpoints"])?;
        endpoints(&document, document.field(signaling, "endpoints")?)?;
    }
    let session = document.field(discovery, "session")?;
    let verify = document.field(document.field(session, "endpoints")?, "verify")?;
    if document.string(document.field(verify, "uri")?)? != VERIFY_URI {
        return Err(CandidateError::Selection);
    }
    Ok(SelectedVerify { _private: () })
}
