//! Original opaque body custody fixtures; no HTTP, service or identity validation.
use ironleaf_java::session_response_body::{
    BodyError, SessionResponseBody, SessionResponseBodyLimits,
};

fn limits(bytes: usize, chunks: usize) -> SessionResponseBodyLimits {
    SessionResponseBodyLimits {
        maximum_bytes: bytes,
        maximum_chunks: chunks,
    }
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}

#[test]
fn exact_byte_and_append_caps_include_empty_chunks_and_allow_hard_endpoints() -> Result<(), String>
{
    let mut body = SessionResponseBody::new(limits(8, 3), Some(8)).map_err(show)?;
    body.append(b"abc").map_err(show)?;
    body.append(&[]).map_err(show)?;
    body.append(b"defgh").map_err(show)?;
    assert_eq!(body.finish().map_err(show)?, b"abcdefgh");

    let bytes = vec![0x5a; 65_536];
    let mut body = SessionResponseBody::new(limits(65_536, 1), None).map_err(show)?;
    body.append(&bytes).map_err(show)?;
    assert_eq!(body.finish().map_err(show)?, bytes);

    let mut body = SessionResponseBody::new(limits(1, 1_024), Some(1)).map_err(show)?;
    for _ in 0..1_023 {
        body.append(&[]).map_err(show)?;
    }
    body.append(b"x").map_err(show)?;
    assert_eq!(body.finish().map_err(show)?, b"x");
    Ok(())
}

#[test]
fn absent_or_small_declared_lengths_never_relax_streamed_byte_limit() -> Result<(), String> {
    for declared in [None, Some(0), Some(1), Some(4)] {
        let mut body = SessionResponseBody::new(limits(4, 2), declared).map_err(show)?;
        body.append(b"abc").map_err(show)?;
        assert_eq!(body.append(b"de"), Err(BodyError::BodyLimit));
        assert_eq!(body.append(&[]), Err(BodyError::Refused));
        assert_eq!(body.finish(), Err(BodyError::Refused));
    }
    for declared in [5, 65_537, u64::MAX] {
        assert_eq!(
            SessionResponseBody::new(limits(4, 2), Some(declared)).err(),
            Some(BodyError::BodyLimit)
        );
    }
    Ok(())
}

#[test]
fn consuming_finish_requires_exact_declared_length_without_inventing_a_header() -> Result<(), String>
{
    for (declared, bytes) in [(4, &b"ab"[..]), (1, &b"abc"[..]), (1, &b""[..])] {
        let mut body = SessionResponseBody::new(limits(4, 1), Some(declared)).map_err(show)?;
        body.append(bytes).map_err(show)?;
        assert_eq!(body.finish(), Err(BodyError::LengthMismatch));
    }
    let mut body = SessionResponseBody::new(limits(4, 1), None).map_err(show)?;
    body.append(b"abc").map_err(show)?;
    assert_eq!(body.finish().map_err(show)?, b"abc");
    for declared in [None, Some(0)] {
        assert_eq!(
            SessionResponseBody::new(limits(1, 1), declared)
                .map_err(show)?
                .finish()
                .map_err(show)?,
            b""
        );
    }
    Ok(())
}

#[test]
fn over_chunk_limit_terminally_discards_prior_valid_body_and_cannot_resume() -> Result<(), String> {
    let mut body = SessionResponseBody::new(limits(8, 2), Some(3)).map_err(show)?;
    body.append(b"abc").map_err(show)?;
    body.append(&[]).map_err(show)?;
    assert_eq!(body.append(&[]), Err(BodyError::ChunkLimit));
    assert_eq!(body.append(b"d"), Err(BodyError::Refused));
    assert_eq!(body.append(&[]), Err(BodyError::Refused));
    assert_eq!(body.finish(), Err(BodyError::Refused));

    let mut body = SessionResponseBody::new(limits(1, 1_024), None).map_err(show)?;
    for _ in 0..1_024 {
        body.append(&[]).map_err(show)?;
    }
    assert_eq!(body.append(&[]), Err(BodyError::ChunkLimit));
    assert_eq!(body.finish(), Err(BodyError::Refused));
    Ok(())
}

#[test]
fn invalid_hard_limits_refuse_construction_and_debug_never_exposes_body() -> Result<(), String> {
    for policy in [
        limits(0, 1),
        limits(65_537, 1),
        limits(1, 0),
        limits(1, 1_025),
    ] {
        assert_eq!(
            SessionResponseBody::new(policy, None).err(),
            Some(BodyError::InvalidLimits)
        );
    }
    // This sentinel is fictional ordinary test content, never a credential.
    let bytes = b"fictional-body-sentinel";
    let mut body = SessionResponseBody::new(limits(64, 1), None).map_err(show)?;
    body.append(bytes).map_err(show)?;
    let debug = format!("{body:?}");
    assert!(!debug.contains("fictional-body-sentinel"));
    assert!(!debug.contains(&format!("{bytes:?}")));
    assert_eq!(body.append(&[]), Err(BodyError::ChunkLimit));
    let debug = format!("{body:?}");
    assert!(!debug.contains("fictional-body-sentinel"));
    assert!(!debug.contains(&format!("{bytes:?}")));
    assert_eq!(body.finish(), Err(BodyError::Refused));
    Ok(())
}
