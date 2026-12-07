//! Bounded wire building blocks; no release is supported yet.
pub mod frame;
pub mod primitive;
pub mod profile;
pub mod zlib;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    Incomplete,
    VarIntTooLong,
    VarIntOverflow,
    NegativeLength,
    InvalidUtf8,
    LimitExceeded,
    EmptyFrame,
    InvalidPacketId,
    TruncatedPacketId,
    AllocationFailed,
    InvalidCompressedData,
}
