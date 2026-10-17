//! Original bounded protocol777 Play settings entry point. The versioned fact
//! contract is in docs/JAVA_26_3_PLAY_SETTINGS_20261017.md. Shared body parsing
//! retains the original Configuration enum/string/Boolean policies.
use crate::configuration::{ClientInformation, ConfigurationError, ConfigurationLimits};

pub const PACKET_ID: i32 = 0x0e;
// Conservative original operator cap for the finite fields, not a wire limit.
pub const MAXIMUM_PAYLOAD_BYTES: usize = 96;

pub fn decode(payload: &[u8]) -> Result<ClientInformation<'_>, ConfigurationError> {
    crate::configuration::decode_client_information(
        payload,
        ConfigurationLimits {
            maximum_payload_bytes: MAXIMUM_PAYLOAD_BYTES,
            maximum_rest_bytes: 0,
            maximum_cookie_bytes: 0,
            maximum_list_entries: 0,
        },
    )
}
