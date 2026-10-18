//! Candidate GET transport only; bundled Authlib GET was parent-confirmed.
//! No public URL, method, proxy or client override.
//! Dropping this future cancels its Rust custody, not necessarily native DNS work.
use crate::{
    auth_destination::ValidatedVerifyDestination,
    session_response_body::{SessionResponseBody, SessionResponseBodyLimits},
};
use ironleaf_attempt_budget_candidate::BudgetError;
use ironleaf_attempt_budget_candidate::SessionBudget;
pub use ironleaf_attempt_budget_candidate::{AttemptBudget, Cancellation};
use reqwest::{
    Client, Response,
    header::{CONTENT_ENCODING, CONTENT_LENGTH, HeaderMap, TRANSFER_ENCODING},
};
use std::{
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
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
    Timeout,
    Connect,
    HttpStatus(u16),
    UnexpectedDestination,
    Head,
    ContentEncoding,
    TransferEncoding,
    FramingConflict,
    Body,
    Query,
}
impl TransportError {
    /// Fixed labels only. Never expose reqwest errors, URLs, queries or bodies.
    pub fn diagnostic_code(self) -> &'static str {
        match self {
            Self::Client => "client-setup",
            Self::Capacity => "capacity",
            Self::Cancelled => "cancelled",
            Self::Deadline => "deadline",
            Self::Request => "request",
            Self::Timeout => "request-timeout",
            Self::Connect => "connect-dns-or-tls",
            Self::HttpStatus(_) => "http-status",
            Self::UnexpectedDestination => "unexpected-destination",
            Self::Head => "response-head",
            Self::ContentEncoding => "response-content-encoding",
            Self::TransferEncoding => "response-transfer-encoding",
            Self::FramingConflict => "response-framing-conflict",
            Self::Body => "response-body",
            Self::Query => "query",
        }
    }
}

fn response_policy(status: reqwest::StatusCode, same_url: bool) -> Result<(), TransportError> {
    if status != reqwest::StatusCode::OK {
        return Err(TransportError::HttpStatus(status.as_u16()));
    }
    if !same_url {
        return Err(TransportError::UnexpectedDestination);
    }
    Ok(())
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
    budget: AttemptBudget,
}
impl UntrustedBody {
    /// Recheck the original deadline/cancellation whenever bytes are borrowed.
    /// The permit remains owned until drop even after deadline/cancellation.
    pub fn as_bytes(&self) -> Result<&[u8], TransportError> {
        self.budget.check().map_err(budget_error)?;
        Ok(&self.bytes)
    }
}
impl core::fmt::Debug for UntrustedBody {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("UntrustedBody { content: [redacted] }")
    }
}
fn build_client() -> Result<Client, TransportError> {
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
}

impl CandidateTransport {
    /// Constructs policy only; does not send a request. Default certificate and
    /// hostname checks remain enabled. Runtime/roots/TLS/DNS require qualification.
    pub fn new() -> Result<Self, TransportError> {
        let shared = CLIENT.get_or_init(build_client);
        let client = shared.as_ref().map_err(|error| *error)?.clone();
        Ok(Self { client })
    }
    /// Candidate GET to one fixed dated discovery route. Explicit caller polling
    /// is the only execution entry: there is no executable or automatic invocation.
    pub async fn discovery_candidate(
        &self,
        budget: &AttemptBudget,
    ) -> Result<UntrustedBody, TransportError> {
        fetch(&self.client, DISCOVERY_URI, None, budget).await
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
        budget: &AttemptBudget,
    ) -> Result<UntrustedBody, TransportError> {
        let bytes = crate::auth_destination::build_query(
            requested_name,
            digest,
            ip,
            crate::auth_destination::MAXIMUM_QUERY_BYTES,
        )
        .map_err(|_| TransportError::Query)?;
        let query = core::str::from_utf8(&bytes).map_err(|_| TransportError::Query)?;
        fetch(&self.client, destination.uri(), Some(query), budget).await
    }
}
async fn fetch(
    client: &Client,
    uri: &str,
    query: Option<&str>,
    budget: &AttemptBudget,
) -> Result<UntrustedBody, TransportError> {
    budget.check().map_err(budget_error)?;
    let permit = Permit::acquire()?;
    budget.check().map_err(budget_error)?;
    let mut url = reqwest::Url::parse(uri).map_err(|_| TransportError::Request)?;
    url.set_query(query);
    let expected = url.clone();
    let send = client
        .get(url)
        .timeout(budget.remaining().map_err(budget_error)?)
        .header("Accept-Encoding", "identity")
        .send();
    let mut response = budget
        .supervise(send)
        .await
        .map_err(budget_error)?
        .map_err(|error| {
            if error.is_timeout() {
                TransportError::Timeout
            } else if error.is_connect() {
                TransportError::Connect
            } else {
                TransportError::Request
            }
        })?;
    budget.check().map_err(budget_error)?;
    response_policy(response.status(), response.url() == &expected)?;
    let declared = validate_head(response.headers())?;
    let bytes = collect(&mut response, declared, budget).await?;
    budget.check().map_err(budget_error)?;
    Ok(UntrustedBody {
        bytes,
        _permit: permit,
        budget: budget.clone(),
    })
}
/// One fresh private client, exactly one discovery followed by one verification.
/// No clone, URL override, retry or request entry exists after consumption. A
/// failed/dropped operation burns this owner's sequence and cannot mint completion.
pub struct AuthAttemptTransport {
    client: Client,
    budget: AttemptBudget,
    sequence: AuthSequence,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthSequence {
    Fresh,
    DiscoveryComplete,
    VerificationComplete,
    Burned,
}
impl AuthSequence {
    fn begin(&mut self, expected: Self) -> Result<(), TransportError> {
        if *self != expected {
            *self = Self::Burned;
            return Err(TransportError::Request);
        }
        *self = Self::Burned;
        Ok(())
    }
}
impl AuthAttemptTransport {
    pub fn new(budget: &AttemptBudget) -> Result<Self, TransportError> {
        budget.check().map_err(budget_error)?;
        let client = build_client()?;
        budget.check().map_err(budget_error)?;
        Ok(Self {
            client,
            budget: budget.clone(),
            sequence: AuthSequence::Fresh,
        })
    }
    pub async fn discovery(&mut self) -> Result<UntrustedBody, TransportError> {
        self.sequence.begin(AuthSequence::Fresh)?;
        let body = fetch(&self.client, DISCOVERY_URI, None, &self.budget).await?;
        self.budget.check().map_err(budget_error)?;
        self.sequence = AuthSequence::DiscoveryComplete;
        Ok(body)
    }
    pub async fn verification(
        &mut self,
        destination: &ValidatedVerifyDestination,
        requested_name: &str,
        digest: &str,
    ) -> Result<UntrustedBody, TransportError> {
        self.sequence.begin(AuthSequence::DiscoveryComplete)?;
        let bytes = crate::auth_destination::build_query(
            requested_name,
            digest,
            None,
            crate::auth_destination::MAXIMUM_QUERY_BYTES,
        )
        .map_err(|_| TransportError::Query)?;
        let query = core::str::from_utf8(&bytes).map_err(|_| TransportError::Query)?;
        let body = fetch(&self.client, destination.uri(), Some(query), &self.budget).await?;
        self.budget.check().map_err(budget_error)?;
        self.sequence = AuthSequence::VerificationComplete;
        Ok(body)
    }
    /// Mint only after this fresh owner's two actual fixed-route requests completed
    /// status/URL/head checks and full EOF collection. Their default GAI jobs were
    /// awaited before TCP/TLS; pool-zero prevents detached connection racing.
    /// This does not attest dispatcher shutdown, native NSS/global cleanup or host
    /// resource-domain emptiness. Residual work stays charged to the same worker.
    pub fn complete(mut self) -> Result<CompletedAuthRequests, TransportError> {
        self.sequence.begin(AuthSequence::VerificationComplete)?;
        self.budget.check().map_err(budget_error)?;
        let Self { client, budget, .. } = self;
        drop(client);
        budget.check().map_err(budget_error)?;
        Ok(CompletedAuthRequests { budget })
    }
}
impl core::fmt::Debug for AuthAttemptTransport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("AuthAttemptTransport { content: [redacted] }")
    }
}
/// Opaque successful per-attempt request custody, never a host cleanup receipt.
/// Cannot be copied, forged from a boolean, or obtained by the shared diagnostics.
///
/// ```compile_fail
/// use ironleaf_auth_dependency_review::transport::CompletedAuthRequests;
/// fn forge(existing: CompletedAuthRequests) { let _ = CompletedAuthRequests { ..existing }; }
/// ```
pub struct CompletedAuthRequests {
    budget: AttemptBudget,
}
impl CompletedAuthRequests {
    pub fn check(&self) -> Result<(), TransportError> {
        self.budget.check().map_err(budget_error)
    }
    /// Consume the original cancellation into a caller-predeclared whole budget.
    /// This primitive does not attest when that deadline was declared.
    pub fn into_session(
        self,
        whole_deadline: std::time::Instant,
    ) -> Result<CompletedSessionRequests, TransportError> {
        self.into_session_with_policy(
            whole_deadline,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
        )
    }
    pub fn into_session_with_policy(
        self,
        whole_deadline: std::time::Instant,
        policy: ironleaf_session_policy::SessionPolicy,
    ) -> Result<CompletedSessionRequests, TransportError> {
        self.check()?;
        let auth_deadline = self.budget.deadline();
        let budget = self
            .budget
            .into_session_with_policy(whole_deadline, policy)
            .map_err(budget_error)?;
        budget.check().map_err(budget_error)?;
        if std::time::Instant::now() >= auth_deadline {
            return Err(TransportError::Deadline);
        }
        Ok(CompletedSessionRequests {
            budget,
            auth_deadline,
        })
    }
    pub fn auth_deadline(&self) -> Result<std::time::Instant, TransportError> {
        self.check()?;
        Ok(self.budget.deadline())
    }
}
impl core::fmt::Debug for CompletedAuthRequests {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CompletedAuthRequests { content: [redacted] }")
    }
}

/// Consumed actual request completion, preserving cancellation for the bounded
/// whole lifetime. It remains inseparable from its private construction path.
pub struct CompletedSessionRequests {
    budget: SessionBudget,
    auth_deadline: std::time::Instant,
}
impl CompletedSessionRequests {
    pub fn check(&self) -> Result<(), TransportError> {
        self.budget.check().map_err(budget_error)
    }
    pub fn auth_deadline(&self) -> std::time::Instant {
        self.auth_deadline
    }
    pub fn whole_deadline(&self) -> std::time::Instant {
        self.budget.deadline()
    }
}
impl core::fmt::Debug for CompletedSessionRequests {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CompletedSessionRequests { content: [redacted] }")
    }
}

fn budget_error(error: BudgetError) -> TransportError {
    match error {
        BudgetError::Cancelled => TransportError::Cancelled,
        BudgetError::Deadline | BudgetError::InvalidDeadline => TransportError::Deadline,
    }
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
    if headers.contains_key(CONTENT_ENCODING) {
        return Err(TransportError::ContentEncoding);
    }
    let mut transfer = headers.get_all(TRANSFER_ENCODING).iter();
    if let Some(value) = transfer.next() {
        if headers.contains_key(CONTENT_LENGTH) {
            return Err(TransportError::FramingConflict);
        }
        let mut coding = value.as_bytes();
        while matches!(coding.first(), Some(b' ' | b'\t')) {
            coding = &coding[1..];
        }
        while matches!(coding.last(), Some(b' ' | b'\t')) {
            coding = &coding[..coding.len() - 1];
        }
        if transfer.next().is_some() || !coding.eq_ignore_ascii_case(b"chunked") {
            return Err(TransportError::TransferEncoding);
        }
        // Only HTTP/1 chunk framing, decoded by Hyper before Response::chunk.
        // No compression, Content-Length override, unbounded body or partial EOF.
        return Ok(None);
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
    budget: &AttemptBudget,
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
        budget.check().map_err(budget_error)?;
        let chunk = budget
            .supervise(response.chunk())
            .await
            .map_err(budget_error)?
            .map_err(|_| TransportError::Body)?;
        budget.check().map_err(budget_error)?;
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
    use std::time::Instant;

    #[test]
    fn normalized_single_chunked_framing_is_accepted_without_claimed_length() {
        let mut headers = HeaderMap::new();
        headers.insert(TRANSFER_ENCODING, HeaderValue::from_static("chunked"));
        assert_eq!(validate_head(&headers), Ok(None));
    }

    #[test]
    fn normalized_chunked_framing_keeps_encoding_and_ambiguity_refusals() -> Result<(), String> {
        for value in ["chunked", "Chunked", " \tCHUNKED\t "] {
            let mut headers = HeaderMap::new();
            headers.insert(
                TRANSFER_ENCODING,
                HeaderValue::from_str(value).map_err(|_| "fixture header")?,
            );
            assert_eq!(validate_head(&headers), Ok(None));
            headers.insert(CONTENT_LENGTH, HeaderValue::from_static("0"));
            assert_eq!(
                validate_head(&headers),
                Err(TransportError::FramingConflict)
            );
        }
        for value in [
            "",
            "identity",
            "gzip",
            "gzip, chunked",
            "chunked, gzip",
            "chunked, chunked",
            "chunked;foo=bar",
            "chunked,",
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(
                TRANSFER_ENCODING,
                HeaderValue::from_str(value).map_err(|_| "fixture header")?,
            );
            assert_eq!(
                validate_head(&headers),
                Err(TransportError::TransferEncoding)
            );
        }
        let mut headers = HeaderMap::new();
        headers.append(TRANSFER_ENCODING, HeaderValue::from_static("chunked"));
        headers.append(TRANSFER_ENCODING, HeaderValue::from_static("chunked"));
        assert_eq!(
            validate_head(&headers),
            Err(TransportError::TransferEncoding)
        );
        headers.remove(TRANSFER_ENCODING);
        headers.insert(TRANSFER_ENCODING, HeaderValue::from_static("chunked"));
        for value in ["identity", "gzip", "br"] {
            headers.insert(CONTENT_ENCODING, HeaderValue::from_static(value));
            assert_eq!(
                validate_head(&headers),
                Err(TransportError::ContentEncoding)
            );
        }
        Ok(())
    }

    /// Private HTTP-only fixture exercises real Reqwest/Hyper framing. Production
    /// clients remain fixed HTTPS-only; no override/public constructor is added.
    fn loopback_fetch(wire: Vec<u8>) -> Result<Result<Vec<u8>, TransportError>, String> {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };
        let client = Client::builder()
            .http1_only()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(1))
            .read_timeout(Duration::from_secs(1))
            .pool_max_idle_per_host(0)
            .build()
            .map_err(|_| "fixture client")?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "fixture runtime")?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "fixture bind")?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "fixture listener")?;
        let address = listener.local_addr().map_err(|_| "fixture address")?;
        let worker = thread::Builder::new()
            .name("framing-fixture".into())
            .spawn(move || -> Result<(), String> {
                let deadline = Instant::now() + Duration::from_secs(2);
                let mut stream = loop {
                    if Instant::now() >= deadline {
                        return Err("fixture accept deadline".into());
                    }
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5))
                        }
                        Err(_) => return Err("fixture accept".into()),
                    }
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(1)))
                    .map_err(|_| "fixture read limit")?;
                stream
                    .set_write_timeout(Some(Duration::from_secs(1)))
                    .map_err(|_| "fixture write limit")?;
                let mut request = [0; 4096];
                let mut used = 0;
                while !request[..used].windows(4).any(|s| s == b"\r\n\r\n") {
                    if used == request.len() || Instant::now() >= deadline {
                        return Err("fixture request bound".into());
                    }
                    let n = stream
                        .read(&mut request[used..])
                        .map_err(|_| "fixture request read")?;
                    if n == 0 {
                        return Err("fixture request closed".into());
                    }
                    used += n;
                }
                stream
                    .write_all(&wire)
                    .map_err(|_| "fixture response write")?;
                Ok(())
            })
            .map_err(|_| "fixture thread")?;
        let result = (|| {
            let budget = AttemptBudget::new(
                Instant::now() + Duration::from_secs(2),
                Cancellation::default(),
            )
            .map_err(|_| "fixture budget")?;
            let fetched =
                runtime.block_on(fetch(&client, &format!("http://{address}/"), None, &budget));
            Ok(fetched.and_then(|body| body.as_bytes().map(|bytes| bytes.to_vec())))
        })();
        worker.join().map_err(|_| "fixture thread failed")??;
        result
    }

    #[test]
    fn actual_hyper_chunked_body_requires_complete_framing_and_preserves_body_limit()
    -> Result<(), String> {
        let head = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
        assert_eq!(
            loopback_fetch([head.as_slice(), b"2\r\n{}\r\n0\r\n\r\n"].concat())?,
            Ok(b"{}".to_vec())
        );
        for body in [
            b"2\r\n{".as_slice(),
            b"Z\r\n{}\r\n0\r\n\r\n",
            b"2\r\n{}\r\n",
        ] {
            assert_eq!(
                loopback_fetch([head.as_slice(), body].concat())?,
                Err(TransportError::Body)
            );
        }
        let mut too_large = head.to_vec();
        too_large.extend_from_slice(b"10001\r\n");
        too_large.extend_from_slice(&vec![b'x'; 65537]);
        too_large.extend_from_slice(b"\r\n0\r\n\r\n");
        assert_eq!(loopback_fetch(too_large)?, Err(TransportError::Body));
        assert_eq!(loopback_fetch(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\nConnection: close\r\n\r\n2\r\n{}\r\n0\r\n\r\n".to_vec())?,Err(TransportError::FramingConflict));
        Ok(())
    }

    #[test]
    fn response_diagnostics_preserve_exact_success_status_and_destination_guards()
    -> Result<(), String> {
        assert_eq!(response_policy(reqwest::StatusCode::OK, true), Ok(()));
        assert_eq!(
            response_policy(reqwest::StatusCode::OK, false),
            Err(TransportError::UnexpectedDestination)
        );
        for code in [204, 301, 302, 400, 401, 403, 404, 429, 500, 503] {
            let status = reqwest::StatusCode::from_u16(code).map_err(|_| "fixture status")?;
            assert_eq!(
                response_policy(status, true),
                Err(TransportError::HttpStatus(code))
            );
            assert_eq!(
                response_policy(status, false),
                Err(TransportError::HttpStatus(code))
            );
        }
        Ok(())
    }

    // Source fixtures only. The receiver must run these serially because one
    // fixture deliberately exercises the process-wide request/body permit pool.
    #[test]
    fn owned_auth_sequence_burns_partial_failed_and_repeated_roles() -> Result<(), TransportError> {
        let mut sequence = AuthSequence::Fresh;
        assert!(sequence.begin(AuthSequence::DiscoveryComplete).is_err());
        assert!(sequence == AuthSequence::Burned);
        assert!(sequence.begin(AuthSequence::Fresh).is_err());
        let mut sequence = AuthSequence::Fresh;
        sequence.begin(AuthSequence::Fresh)?;
        // Dropped/failed discovery leaves Burned before any await begins.
        assert!(sequence.begin(AuthSequence::DiscoveryComplete).is_err());
        let mut sequence = AuthSequence::DiscoveryComplete;
        assert!(sequence.begin(AuthSequence::Fresh).is_err());
        let mut sequence = AuthSequence::DiscoveryComplete;
        sequence.begin(AuthSequence::DiscoveryComplete)?;
        // Dropped/failed verification cannot be consumed or retried.
        assert!(sequence.begin(AuthSequence::VerificationComplete).is_err());
        assert!(sequence.begin(AuthSequence::DiscoveryComplete).is_err());
        let mut sequence = AuthSequence::VerificationComplete;
        sequence.begin(AuthSequence::VerificationComplete)?;
        assert!(sequence.begin(AuthSequence::VerificationComplete).is_err());
        Ok(())
    }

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
        for (name, error) in [
            (CONTENT_ENCODING, TransportError::ContentEncoding),
            (TRANSFER_ENCODING, TransportError::TransferEncoding),
        ] {
            let mut one = HeaderMap::new();
            one.insert(name, HeaderValue::from_static("identity"));
            assert_eq!(validate_head(&one), Err(error));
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
    fn returned_body_retains_permit_after_cancellation() -> Result<(), String> {
        let cancellation = Cancellation::default();
        let body = UntrustedBody {
            bytes: b"{}".to_vec(),
            _permit: Permit::acquire().map_err(|_| "fixture permit")?,
            budget: AttemptBudget::new(
                Instant::now() + Duration::from_secs(2),
                cancellation.clone(),
            )
            .map_err(|_| "fixture budget")?,
        };
        let mut held = Vec::new();
        for _ in 1..MAXIMUM_ATTEMPTS {
            held.push(Permit::acquire().map_err(|_| "fixture permit")?);
        }
        assert!(matches!(Permit::acquire(), Err(TransportError::Capacity)));
        assert_eq!(body.as_bytes(), Ok(&b"{}"[..]));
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
