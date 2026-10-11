//! Source-only original candidate transport. No engine, authentication parser,
//! live service invocation or receiver qualification is supplied by this crate.
#![forbid(unsafe_code)]
pub mod auth_destination;
pub mod session_response_body;
pub mod transport;
