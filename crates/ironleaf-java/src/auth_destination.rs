//! Pure original selection/query policy informed by the finite dated discovery.
//! Matching three caller strings proves no discovery-document provenance, HTTP
//! method, TLS/service response, connection binding or authentication permission.
const VERIFY_URI: &str = "https://sessionserver.mojang.com/session/minecraft/hasJoined";
pub const MAXIMUM_SELECTION_BYTES: usize = 256;
pub const MAXIMUM_QUERY_BYTES: usize = 512;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestinationError {
    SelectionLimit,
    SelectionMismatch,
    InvalidLimits,
    NameLimit,
    Digest,
    IpLimit,
    QueryLimit,
    AllocationCapacity,
}
#[derive(Debug)]
pub struct ValidatedVerifyDestination {
    _private: (),
}
impl ValidatedVerifyDestination {
    pub fn uri(&self) -> &'static str {
        VERIFY_URI
    }
}
/// Exact original allow-selection policy. No normalization or caller override.
/// Every raw length is bounded before any comparison; explicit :443 is refused.
pub fn validate_selection(
    environment: &str,
    product: &str,
    verify_uri: &str,
) -> Result<ValidatedVerifyDestination, DestinationError> {
    if [environment, product, verify_uri]
        .iter()
        .any(|s| s.len() > MAXIMUM_SELECTION_BYTES)
    {
        return Err(DestinationError::SelectionLimit);
    }
    if environment != "prod" || product != "minecraft" || verify_uri != VERIFY_URI {
        return Err(DestinationError::SelectionMismatch);
    }
    Ok(ValidatedVerifyDestination { _private: () })
}
fn form_safe(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._*".contains(&byte)
}
fn encoded_length(value: &str) -> usize {
    value
        .bytes()
        .map(|b| if form_safe(b) || b == b' ' { 1 } else { 3 })
        .sum()
}
fn append_encoded(output: &mut Vec<u8>, value: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for byte in value.bytes() {
        if form_safe(byte) {
            output.push(byte);
        } else if byte == b' ' {
            output.push(b'+');
        } else {
            output.extend_from_slice(&[
                b'%',
                HEX[usize::from(byte >> 4)],
                HEX[usize::from(byte & 15)],
            ]);
        }
    }
}
fn validate_digest(value: &str) -> Result<(), DestinationError> {
    // Preflight bytes before scanning; no number parsing or digest computation.
    if value.is_empty() || value.len() > 41 {
        return Err(DestinationError::Digest);
    }
    let (negative, digits) = match value.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, value),
    };
    if digits.is_empty()
        || digits.len() > 40
        || !digits
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(DestinationError::Digest);
    }
    if digits.starts_with('0') && (negative || digits.len() != 1) {
        return Err(DestinationError::Digest);
    }
    Ok(())
}
/// Original bounded form query from explicit requested username, already rendered
/// signed digest and optional opaque IP input. No Authlib response-name field is
/// inferred. The IP is encoded only, never parsed, resolved or address-qualified.
/// All field and exact-length checks precede the sole fallible output reservation.
pub fn build_query(
    requested_name: &str,
    digest: &str,
    ip: Option<&str>,
    maximum_bytes: usize,
) -> Result<Vec<u8>, DestinationError> {
    if maximum_bytes > MAXIMUM_QUERY_BYTES {
        return Err(DestinationError::InvalidLimits);
    }
    if requested_name.is_empty()
        || requested_name.len() > 48
        || requested_name.encode_utf16().count() > 16
    {
        return Err(DestinationError::NameLimit);
    }
    validate_digest(digest)?;
    if ip.is_some_and(|value| value.is_empty() || value.len() > 64) {
        return Err(DestinationError::IpLimit);
    }
    let size = b"username=".len()
        + encoded_length(requested_name)
        + b"&serverId=".len()
        + encoded_length(digest)
        + ip.map_or(0, |value| b"&ip=".len() + encoded_length(value));
    if size > maximum_bytes {
        return Err(DestinationError::QueryLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| DestinationError::AllocationCapacity)?;
    output.extend_from_slice(b"username=");
    append_encoded(&mut output, requested_name);
    output.extend_from_slice(b"&serverId=");
    append_encoded(&mut output, digest);
    if let Some(ip) = ip {
        output.extend_from_slice(b"&ip=");
        append_encoded(&mut output, ip);
    }
    Ok(output)
}
