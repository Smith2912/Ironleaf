//! Membership configuration only. UUID bytes, names and this policy never prove
//! authentication; the production caller must retain its actual sealed owner.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct UuidAllowlist {
    uuid: Option<[u8; 16]>,
}
impl core::fmt::Debug for UuidAllowlist {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UuidAllowlist")
            .field("configured", &self.uuid.is_some())
            .finish()
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipError {
    InvalidUuid,
    NilUuid,
}
impl UuidAllowlist {
    /// First private slice allows exactly one configured UUID. Empty denies all.
    pub fn single(value: &str) -> Result<Self, MembershipError> {
        if value.len() != 36 || !value.is_ascii() {
            return Err(MembershipError::InvalidUuid);
        }
        let mut bytes = [0u8; 16];
        let mut n = 0;
        for (i, b) in value.bytes().enumerate() {
            if [8, 13, 18, 23].contains(&i) {
                if b != b'-' {
                    return Err(MembershipError::InvalidUuid);
                }
                continue;
            }
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return Err(MembershipError::InvalidUuid),
            };
            bytes[n / 2] = (bytes[n / 2] << 4) | digit;
            n += 1;
        }
        if bytes == [0; 16] {
            return Err(MembershipError::NilUuid);
        }
        Ok(Self { uuid: Some(bytes) })
    }
    pub fn contains(&self, uuid: &[u8; 16]) -> bool {
        self.uuid.as_ref() == Some(uuid)
    }
    pub fn is_empty(&self) -> bool {
        self.uuid.is_none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_single_membership_and_empty_denial_are_not_authentication()
    -> Result<(), MembershipError> {
        let policy = UuidAllowlist::single("01010101-0101-0101-0101-010101010101")?;
        assert!(policy.contains(&[1; 16]));
        assert!(!policy.contains(&[2; 16]));
        assert!(!UuidAllowlist::default().contains(&[1; 16]));
        assert!(!policy.is_empty());
        Ok(())
    }
    #[test]
    fn malformed_multiple_nil_and_whitespace_inputs_fail_closed() {
        for text in [
            "",
            "00000000-0000-0000-0000-000000000000",
            "01010101010101010101010101010101",
            "01010101-0101-0101-0101-01010101010g",
            "01010101-0101-0101-0101-010101010101 ",
            "01010101-0101-0101-0101-010101010101,02020202-0202-0202-0202-020202020202",
        ] {
            assert!(UuidAllowlist::single(text).is_err());
        }
    }
}
