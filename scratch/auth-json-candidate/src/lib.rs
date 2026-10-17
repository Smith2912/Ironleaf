//! Isolated original syntax/schema candidates. No HTTP, TLS or authentication.
#![forbid(unsafe_code)]
pub mod binding;
pub mod discovery;
pub mod json;
pub mod profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateError {
    Json(json::JsonError),
    Schema,
    Selection,
    Uuid,
}
impl From<json::JsonError> for CandidateError {
    fn from(value: json::JsonError) -> Self {
        Self::Json(value)
    }
}
