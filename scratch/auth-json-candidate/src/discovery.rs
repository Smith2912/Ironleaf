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
        document.fields(index, &["uri", "validUris"])?;
        document.string(document.field(index, "uri")?)?;
        let valid = document.field(index, "validUris")?;
        if !matches!(document.node(valid).kind, Kind::Array) {
            return Err(CandidateError::Schema);
        }
        let mut uri = document.node(valid).first;
        while let Some(index) = uri {
            document.string(index)?;
            uri = document.node(index).next;
        }
        endpoint = document.node(index).next;
    }
    Ok(())
}
/// All documented members are mandatory and unknown members refuse. This is
/// original strict policy, not Gson missing/null/default/unknown-key behavior.
pub fn parse_discovery(input: &[u8], limits: JsonLimits) -> Result<SelectedVerify, CandidateError> {
    let document = json::parse(input, limits)?;
    document.fields(0, &["environment", "product", "discovery"])?;
    if document.string(document.field(0, "environment")?)? != "prod"
        || document.string(document.field(0, "product")?)? != "minecraft"
    {
        return Err(CandidateError::Selection);
    }
    let discovery = document.field(0, "discovery")?;
    document.fields(
        discovery,
        &[
            "product",
            "authentication",
            "session",
            "player",
            "profiles",
            "telemetry",
        ],
    )?;
    if document.string(document.field(discovery, "product")?)? != "minecraft" {
        return Err(CandidateError::Selection);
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
    let session = document.field(discovery, "session")?;
    let verify = document.field(document.field(session, "endpoints")?, "verify")?;
    if document.string(document.field(verify, "uri")?)? != VERIFY_URI {
        return Err(CandidateError::Selection);
    }
    Ok(SelectedVerify { _private: () })
}
