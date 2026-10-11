//! Candidate GET transport only. GET is an original candidate, not established
//! Authlib method evidence. No public URL, method, proxy or client override.
//! Dropping this future cancels its Rust custody, not necessarily native DNS work.
use crate::{
    auth_destination::ValidatedVerifyDestination,
    session_response_body::{SessionResponseBody, SessionResponseBodyLimits},
};
use reqwest::{
    Client, Response,
    header::{CONTENT_ENCODING, CONTENT_LENGTH, HeaderMap, TRANSFER_ENCODING},
};
use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

pub const DISCOVERY_URI: &str = "https://discovery.minecraftservices.com/minecraft/client";
const MAXIMUM_HEAD_BYTES: usize = 8192;
const MAXIMUM_HEADERS: usize = 32;
const MAXIMUM_ATTEMPTS: usize = 8;
static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
static CLIENT: OnceLock<Result<Client, TransportError>> = OnceLock::new();
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportError {
    Client,
    Capacity,
    Cancelled,
    Deadline,
    Request,
    Head,
    Body,
    Query,
}
/// Cooperative flag checked before and after each await. It does not wake an
/// in-flight request or promise immediate cancellation; callers may drop futures.
#[derive(Clone, Default)]
pub struct Cancellation {
    cancelled: Arc<AtomicBool>,
}
impl Cancellation {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}
struct Permit;
impl Permit {
    fn acquire() -> Result<Self, TransportError> {
        // Finite contention allowance; refusal never increments the live count.
        let mut count = ATTEMPTS.load(Ordering::Acquire);
        for _ in 0..16 {
            if count >= MAXIMUM_ATTEMPTS {
                return Err(TransportError::Capacity);
            }
            match ATTEMPTS.compare_exchange(count, count + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Ok(Self),
                Err(actual) => count = actual,
            }
        }
        Err(TransportError::Capacity)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        ATTEMPTS.fetch_sub(1, Ordering::AcqRel);
    }
}
pub struct CandidateTransport {
    client: Client,
}
impl core::fmt::Debug for CandidateTransport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CandidateTransport { content: [redacted] }")
    }
}
/// Complete bounded bytes; no account/profile/destination schema is asserted.
pub struct UntrustedBody {
    bytes: Vec<u8>,
    _permit: Permit,
    start: Instant,
    cancellation: Cancellation,
}
impl UntrustedBody {
    /// Recheck the original deadline/cancellation whenever bytes are borrowed.
    /// The permit remains owned until drop even after deadline/cancellation.
    pub fn as_bytes(&self) -> Result<&[u8], TransportError> {
        check(self.start, &self.cancellation)?;
        Ok(&self.bytes)
    }
}
impl core::fmt::Debug for UntrustedBody {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("UntrustedBody { content: [redacted] }")
    }
}
impl CandidateTransport {
    /// Constructs policy only; does not send a request. Default certificate and
    /// hostname checks remain enabled. Runtime/roots/TLS/DNS require qualification.
    pub fn new() -> Result<Self, TransportError> {
        let shared = CLIENT.get_or_init(|| {
            Client::builder()
                .https_only(true)
                .http1_only()
                .http1_max_headers(MAXIMUM_HEADERS)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .no_gzip()
                .no_brotli()
                .no_zstd()
                .no_deflate()
                .timeout(Duration::from_secs(10))
                .connect_timeout(Duration::from_secs(2))
                .read_timeout(Duration::from_secs(2))
                .pool_max_idle_per_host(0)
                .build()
                .map_err(|_| TransportError::Client)
        });
        let client = shared.as_ref().map_err(|error| *error)?.clone();
        Ok(Self { client })
    }
    /// Candidate GET to one fixed dated discovery route. Explicit caller polling
    /// is the only execution entry: there is no executable or automatic invocation.
    pub async fn discovery_candidate(
        &self,
        cancellation: Cancellation,
    ) -> Result<UntrustedBody, TransportError> {
        self.fetch(DISCOVERY_URI, None, cancellation).await
    }
    /// The selector checks caller assertions, not discovery provenance. This
    /// candidate cannot authenticate identity or create any production admission.
    /// Query is constructed only by the bounded original form builder. No
    /// account request is authorized by this source-only handoff.
    pub async fn verification_candidate(
        &self,
        destination: &ValidatedVerifyDestination,
        requested_name: &str,
        digest: &str,
        ip: Option<&str>,
        cancellation: Cancellation,
    ) -> Result<UntrustedBody, TransportError> {
        let bytes = crate::auth_destination::build_query(
            requested_name,
            digest,
            ip,
            crate::auth_destination::MAXIMUM_QUERY_BYTES,
        )
        .map_err(|_| TransportError::Query)?;
        let query = core::str::from_utf8(&bytes).map_err(|_| TransportError::Query)?;
        self.fetch(destination.uri(), Some(query), cancellation)
            .await
    }
    async fn fetch(
        &self,
        uri: &str,
        query: Option<&str>,
        cancellation: Cancellation,
    ) -> Result<UntrustedBody, TransportError> {
        let permit = Permit::acquire()?;
        let start = Instant::now();
        check(start, &cancellation)?;
        let mut url = reqwest::Url::parse(uri).map_err(|_| TransportError::Request)?;
        url.set_query(query);
        let expected = url.clone();
        let mut response = self
            .client
            .get(url)
            .header("Accept-Encoding", "identity")
            .send()
            .await
            .map_err(|_| TransportError::Request)?;
        check(start, &cancellation)?;
        if response.status() != reqwest::StatusCode::OK || response.url() != &expected {
            return Err(TransportError::Head);
        }
        let declared = validate_head(response.headers())?;
        let bytes = collect(&mut response, declared, start, &cancellation).await?;
        check(start, &cancellation)?;
        Ok(UntrustedBody {
            bytes,
            _permit: permit,
            start,
            cancellation,
        })
    }
}
fn check(start: Instant, cancellation: &Cancellation) -> Result<(), TransportError> {
    if cancellation.cancelled.load(Ordering::Acquire) {
        return Err(TransportError::Cancelled);
    }
    if start.elapsed() >= Duration::from_secs(10) {
        return Err(TransportError::Deadline);
    }
    Ok(())
}
/// Library-normalized headers only: this cannot prove raw framing/duplicate
/// normalization before reqwest. Logical checks follow library allocation.
fn validate_head(headers: &HeaderMap) -> Result<Option<u64>, TransportError> {
    let mut bytes = 0_usize;
    if headers.len() > MAXIMUM_HEADERS {
        return Err(TransportError::Head);
    }
    for (name, value) in headers {
        bytes = bytes
            .checked_add(name.as_str().len())
            .and_then(|n| n.checked_add(value.as_bytes().len()))
            .ok_or(TransportError::Head)?;
        if bytes > MAXIMUM_HEAD_BYTES {
            return Err(TransportError::Head);
        }
    }
    if headers.contains_key(CONTENT_ENCODING) || headers.contains_key(TRANSFER_ENCODING) {
        return Err(TransportError::Head);
    }
    let mut values = headers.get_all(CONTENT_LENGTH).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(TransportError::Head);
    }
    let raw = value.as_bytes();
    if raw.is_empty()
        || raw.len() > 20
        || raw.iter().any(|b| !b.is_ascii_digit())
        || (raw.len() > 1 && raw[0] == b'0')
    {
        return Err(TransportError::Head);
    }
    let mut length = 0_u64;
    for byte in raw {
        length = length
            .checked_mul(10)
            .and_then(|n| n.checked_add(u64::from(*byte - b'0')))
            .ok_or(TransportError::Head)?;
    }
    if length > 65536 {
        return Err(TransportError::Head);
    }
    Ok(Some(length))
}
async fn collect(
    response: &mut Response,
    declared: Option<u64>,
    start: Instant,
    cancellation: &Cancellation,
) -> Result<Vec<u8>, TransportError> {
    let mut collector = SessionResponseBody::new(
        SessionResponseBodyLimits {
            maximum_bytes: 65536,
            maximum_chunks: 1024,
        },
        declared,
    )
    .map_err(|_| TransportError::Body)?;
    loop {
        check(start, cancellation)?;
        let chunk = response.chunk().await.map_err(|_| TransportError::Body)?;
        check(start, cancellation)?;
        let Some(chunk) = chunk else {
            break;
        };
        collector.append(&chunk).map_err(|_| TransportError::Body)?;
    }
    collector.finish().map_err(|_| TransportError::Body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderName, HeaderValue};

    // Source fixtures only. The receiver must run these serially because one
    // fixture deliberately exercises the process-wide request/body permit pool.
    #[test]
    fn normalized_head_rejects_ambiguous_length_and_encodings() -> Result<(), String> {
        let mut headers = HeaderMap::new();
        assert_eq!(validate_head(&headers), Ok(None));
        headers.insert(CONTENT_LENGTH, HeaderValue::from_static("65536"));
        assert_eq!(validate_head(&headers), Ok(Some(65536)));
        for text in [
            "65537",
            "00",
            "01",
            "+1",
            "-1",
            "1,1",
            "18446744073709551616",
        ] {
            headers.insert(
                CONTENT_LENGTH,
                HeaderValue::from_str(text).map_err(|_| "fixture header")?,
            );
            assert_eq!(validate_head(&headers), Err(TransportError::Head));
        }
        headers.insert(CONTENT_LENGTH, HeaderValue::from_static("0"));
        assert_eq!(validate_head(&headers), Ok(Some(0)));
        headers.append(CONTENT_LENGTH, HeaderValue::from_static("0"));
        assert_eq!(validate_head(&headers), Err(TransportError::Head));
        for name in [CONTENT_ENCODING, TRANSFER_ENCODING] {
            let mut one = HeaderMap::new();
            one.insert(name, HeaderValue::from_static("identity"));
            assert_eq!(validate_head(&one), Err(TransportError::Head));
        }
        Ok(())
    }

    #[test]
    fn normalized_head_exact_logical_byte_and_value_caps() -> Result<(), String> {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x",
            HeaderValue::from_bytes(&vec![b'a'; 8191]).map_err(|_| "fixture header")?,
        );
        assert_eq!(validate_head(&headers), Ok(None));
        headers.insert(
            "x",
            HeaderValue::from_bytes(&vec![b'a'; 8192]).map_err(|_| "fixture header")?,
        );
        assert_eq!(validate_head(&headers), Err(TransportError::Head));
        headers.clear();
        for index in 0..32 {
            let name = HeaderName::from_bytes(format!("x-{index}").as_bytes())
                .map_err(|_| "fixture name")?;
            headers.insert(name, HeaderValue::from_static("a"));
        }
        assert_eq!(validate_head(&headers), Ok(None));
        headers.insert("x-extra", HeaderValue::from_static("a"));
        assert_eq!(validate_head(&headers), Err(TransportError::Head));
        Ok(())
    }

    #[test]
    fn returned_body_retains_permit_after_cancellation_and_expiry() -> Result<(), String> {
        let cancellation = Cancellation::default();
        let mut body = UntrustedBody {
            bytes: b"{}".to_vec(),
            _permit: Permit::acquire().map_err(|_| "fixture permit")?,
            start: Instant::now(),
            cancellation: cancellation.clone(),
        };
        let mut held = Vec::new();
        for _ in 1..MAXIMUM_ATTEMPTS {
            held.push(Permit::acquire().map_err(|_| "fixture permit")?);
        }
        assert!(matches!(Permit::acquire(), Err(TransportError::Capacity)));
        assert_eq!(body.as_bytes(), Ok(&b"{}"[..]));
        body.start = Instant::now()
            .checked_sub(Duration::from_secs(11))
            .ok_or("fixture clock")?;
        assert_eq!(body.as_bytes(), Err(TransportError::Deadline));
        assert!(matches!(Permit::acquire(), Err(TransportError::Capacity)));
        cancellation.cancel();
        assert_eq!(body.as_bytes(), Err(TransportError::Cancelled));
        assert!(matches!(Permit::acquire(), Err(TransportError::Capacity)));
        drop(body);
        let replacement = Permit::acquire().map_err(|_| "released permit")?;
        assert!(matches!(Permit::acquire(), Err(TransportError::Capacity)));
        drop(replacement);
        drop(held);
        Ok(())
    }

    #[test]
    fn bounded_collector_requires_complete_length_and_counts_empty_calls() -> Result<(), String> {
        let limits = SessionResponseBodyLimits {
            maximum_bytes: 2,
            maximum_chunks: 2,
        };
        let mut exact =
            SessionResponseBody::new(limits, Some(2)).map_err(|_| "fixture collector")?;
        exact.append(b"{}").map_err(|_| "fixture append")?;
        assert_eq!(exact.finish().map_err(|_| "fixture finish")?, b"{}");
        assert!(SessionResponseBody::new(limits, Some(3)).is_err());
        let mut short =
            SessionResponseBody::new(limits, Some(2)).map_err(|_| "fixture collector")?;
        short.append(b"{").map_err(|_| "fixture append")?;
        assert!(short.finish().is_err());
        let mut calls = SessionResponseBody::new(limits, None).map_err(|_| "fixture collector")?;
        calls.append(b"").map_err(|_| "fixture append")?;
        calls.append(b"").map_err(|_| "fixture append")?;
        assert!(calls.append(b"").is_err());
        assert!(calls.finish().is_err());
        let mut excess = SessionResponseBody::new(limits, None).map_err(|_| "fixture collector")?;
        assert!(excess.append(b"abc").is_err());
        assert!(excess.finish().is_err());
        Ok(())
    }
}
