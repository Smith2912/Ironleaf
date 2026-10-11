//! Original bounded byte custody, without HTTP, parsing or session verification.
//!
//! Limits count logical body bytes and append calls, not allocator overhead or
//! elapsed time. Declared length is caller metadata, never a streaming exemption.
use core::fmt;

const MAXIMUM_BYTES: usize = 65_536;
const MAXIMUM_CHUNKS: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionResponseBodyLimits {
    pub maximum_bytes: usize,
    /// Every append call counts, including one with an empty slice.
    pub maximum_chunks: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyError {
    InvalidLimits,
    BodyLimit,
    ChunkLimit,
    AllocationCapacity,
    LengthMismatch,
    Refused,
}

/// Bytes remain private until a successful consuming finish. Append errors
/// permanently refuse the owner and discard its allocation. Discard is not
/// guaranteed secret erasure. This owner establishes no HTTP or identity claim.
pub struct SessionResponseBody {
    limits: SessionResponseBodyLimits,
    declared_length: Option<usize>,
    bytes: Vec<u8>,
    chunks: usize,
    refused: bool,
}

impl fmt::Debug for SessionResponseBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionResponseBody { content: [redacted] }")
    }
}

impl SessionResponseBody {
    /// Validate policy and optional declared length before allocating body data.
    pub fn new(
        limits: SessionResponseBodyLimits,
        declared_length: Option<u64>,
    ) -> Result<Self, BodyError> {
        if !(1..=MAXIMUM_BYTES).contains(&limits.maximum_bytes)
            || !(1..=MAXIMUM_CHUNKS).contains(&limits.maximum_chunks)
        {
            return Err(BodyError::InvalidLimits);
        }
        let declared_length = match declared_length {
            Some(length) => {
                let length = usize::try_from(length).map_err(|_| BodyError::BodyLimit)?;
                if length > limits.maximum_bytes {
                    return Err(BodyError::BodyLimit);
                }
                Some(length)
            }
            None => None,
        };
        Ok(Self {
            limits,
            declared_length,
            bytes: Vec::new(),
            chunks: 0,
            refused: false,
        })
    }

    fn refuse(&mut self, error: BodyError) -> BodyError {
        self.bytes = Vec::new();
        self.refused = true;
        error
    }

    /// Stage one caller-supplied chunk. Any error is terminal, including an
    /// exceeded call limit on an empty chunk. No accumulated bytes are exposed.
    pub fn append(&mut self, chunk: &[u8]) -> Result<(), BodyError> {
        if self.refused {
            return Err(BodyError::Refused);
        }
        let Some(chunks) = self.chunks.checked_add(1) else {
            return Err(self.refuse(BodyError::ChunkLimit));
        };
        if chunks > self.limits.maximum_chunks {
            return Err(self.refuse(BodyError::ChunkLimit));
        }
        let Some(remaining) = self.limits.maximum_bytes.checked_sub(self.bytes.len()) else {
            return Err(self.refuse(BodyError::BodyLimit));
        };
        if chunk.len() > remaining {
            return Err(self.refuse(BodyError::BodyLimit));
        }
        self.bytes
            .try_reserve_exact(chunk.len())
            .map_err(|_| self.refuse(BodyError::AllocationCapacity))?;
        self.bytes.extend_from_slice(chunk);
        self.chunks = chunks;
        Ok(())
    }

    /// Consume the owner, returning bytes only if it has never refused and any
    /// declared length exactly matches the completed body. No HTTP EOF proof or
    /// response validity follows from the caller choosing to finish.
    pub fn finish(self) -> Result<Vec<u8>, BodyError> {
        if self.refused {
            return Err(BodyError::Refused);
        }
        if self
            .declared_length
            .is_some_and(|length| length != self.bytes.len())
        {
            return Err(BodyError::LengthMismatch);
        }
        Ok(self.bytes)
    }
}
