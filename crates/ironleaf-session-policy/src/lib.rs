//! Fixed resource intentions, never authentication or admission evidence.
#![forbid(unsafe_code)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SessionPolicy {
    #[default]
    Diagnostic,
    Railway60,
}
impl SessionPolicy {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Diagnostic => "diagnostic",
            Self::Railway60 => "railway60",
        }
    }
    pub const fn whole_seconds(self) -> u64 {
        match self {
            Self::Diagnostic => 30,
            Self::Railway60 => 78,
        }
    }
    pub const fn envelopes(self) -> usize {
        match self {
            Self::Diagnostic => 16,
            Self::Railway60 => 8192,
        }
    }
    pub const fn model_inputs(self) -> u16 {
        match self {
            Self::Diagnostic => 256,
            Self::Railway60 => 8192,
        }
    }
    pub const fn frames(self) -> usize {
        match self {
            Self::Diagnostic => 320,
            Self::Railway60 => 8192,
        }
    }
    pub const fn polls(self) -> usize {
        match self {
            Self::Diagnostic => 4096,
            Self::Railway60 => 16384,
        }
    }
    pub const fn io_bytes(self) -> usize {
        match self {
            Self::Diagnostic => 2 * 1024 * 1024,
            Self::Railway60 => 16 * 1024 * 1024,
        }
    }
    pub const fn cipher_updates(self) -> u32 {
        match self {
            Self::Diagnostic => 64,
            Self::Railway60 => 8192,
        }
    }
    pub const fn cipher_bytes(self) -> u32 {
        match self {
            Self::Diagnostic => 256 * 1024,
            Self::Railway60 => 8 * 1024 * 1024,
        }
    }
    pub const fn keepalives(self) -> u8 {
        match self {
            Self::Diagnostic => 3,
            Self::Railway60 => 8,
        }
    }
}
/// Nanotoken bucket: caller supplies one monotonic origin; no client-clock credit.
#[derive(Debug)]
pub struct FrameRate {
    at: u64,
    credit: u128,
}
impl FrameRate {
    pub fn new(at: u64) -> Self {
        Self {
            at,
            credit: 200_000_000_000,
        }
    }
    pub fn admit(&mut self, now: u64) -> bool {
        if now < self.at {
            return false;
        }
        self.credit = (self.credit + u128::from(now - self.at) * 100).min(200_000_000_000);
        self.at = now;
        if self.credit < 1_000_000_000 {
            return false;
        }
        self.credit -= 1_000_000_000;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rate_exact_burst_refill_and_clock_regression() {
        let mut rate = FrameRate::new(0);
        for _ in 0..200 {
            assert!(rate.admit(0));
        }
        assert!(!rate.admit(0));
        assert!(!rate.admit(9_999_999));
        assert!(rate.admit(10_000_000));
        assert!(!rate.admit(9_999_999));
        for _ in 0..200 {
            assert!(rate.admit(10_000_000_000));
        }
        assert!(!rate.admit(10_000_000_000));
    }
}
