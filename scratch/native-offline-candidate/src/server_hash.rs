//! Original signed-hex rendering of20 supplied SHA1 digest bytes, informed by
//! finite M63 parent-relayed numeric facts. No digest/provider/authentication proof.
const CAPACITY: usize = 41;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerHashError {
    Encoding,
}
/// Bounded rendered text only; no service response, admission or crypto verdict.
/// Construction remains crate-private, and Debug never prints digest contents.
pub struct ServerHash {
    bytes: [u8; CAPACITY],
    length: usize,
}
impl core::fmt::Debug for ServerHash {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ServerHash { content: [redacted] }")
    }
}
impl ServerHash {
    pub fn as_str(&self) -> Result<&str, ServerHashError> {
        core::str::from_utf8(&self.bytes[..self.length]).map_err(|_| ServerHashError::Encoding)
    }
}
/// Signed big-endian two's-complement magnitude, lowercase, without padding.
/// The input is borrowed unchanged. This helper does not compute a SHA1 digest.
pub(crate) fn format_signed_sha1(digest: &[u8; 20]) -> Result<ServerHash, ServerHashError> {
    let negative = digest[0] & 0x80 != 0;
    let mut magnitude = *digest;
    if negative {
        let mut carry = 1_u16;
        for byte in magnitude.iter_mut().rev() {
            let sum = u16::from(!*byte) + carry;
            *byte = sum as u8;
            carry = sum >> 8;
        }
    }
    let mut output = ServerHash {
        bytes: [0; CAPACITY],
        length: 0,
    };
    if negative {
        output.bytes[0] = b'-';
        output.length = 1;
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut started = false;
    for byte in magnitude {
        for nibble in [byte >> 4, byte & 15] {
            if started || nibble != 0 {
                output.bytes[output.length] = HEX[usize::from(nibble)];
                output.length += 1;
                started = true;
            }
        }
    }
    if !started {
        output.bytes[output.length] = b'0';
        output.length += 1;
    }
    output.as_str()?;
    Ok(output)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn text(digest: &[u8; 20]) -> Result<String, ServerHashError> {
        Ok(format_signed_sha1(digest)?.as_str()?.to_owned())
    }
    #[test]
    fn four_parent_relayed_numeric_anchors_have_exact_minimal_spelling()
    -> Result<(), ServerHashError> {
        assert_eq!(text(&[0; 20])?, "0");
        let mut low = [0; 20];
        low[19] = 0x80;
        assert_eq!(text(&low)?, "80");
        assert_eq!(text(&[0xff; 20])?, "-1");
        let mut minimum = [0; 20];
        minimum[0] = 0x80;
        assert_eq!(text(&minimum)?, format!("-8{}", "0".repeat(39)));
        Ok(())
    }
    #[test]
    fn every_positive_bit_uses_independent_hex_place_value() -> Result<(), ServerHashError> {
        for bit in 0..159 {
            let mut digest = [0; 20];
            digest[19 - bit / 8] = 1 << (bit % 8);
            let digit = b"1248"[bit % 4] as char;
            assert_eq!(text(&digest)?, format!("{digit}{}", "0".repeat(bit / 4)));
        }
        let mut largest = [0xff; 20];
        largest[0] = 0x7f;
        assert_eq!(text(&largest)?, format!("7{}", "f".repeat(39)));
        Ok(())
    }
    #[test]
    fn negative_byte_boundaries_carry_without_leading_padding() -> Result<(), ServerHashError> {
        // -256^n has n trailing zero bytes and remaining bytes ff. This derives
        // its expected place value independently of the formatter's complement.
        for n in 0..20 {
            let mut digest = [0xff; 20];
            digest[20 - n..].fill(0);
            assert_eq!(text(&digest)?, format!("-1{}", "0".repeat(2 * n)));
        }
        for (last, expected) in [
            (0xff, "-1"),
            (0xfe, "-2"),
            (0xf0, "-10"),
            (0x80, "-80"),
            (0x01, "-ff"),
            (0, "-100"),
        ] {
            let mut digest = [0xff; 20];
            digest[19] = last;
            assert_eq!(text(&digest)?, expected);
        }
        Ok(())
    }
    #[test]
    fn all_low_byte_values_preserve_input_and_canonical_output() -> Result<(), ServerHashError> {
        for byte in 0..=u8::MAX {
            let mut positive = [0; 20];
            positive[19] = byte;
            let original = positive;
            assert_eq!(text(&positive)?, format!("{byte:x}"));
            assert_eq!(positive, original);
            let mut negative = [0xff; 20];
            negative[19] = byte;
            let original = negative;
            assert_eq!(text(&negative)?, format!("-{:x}", 256 - u16::from(byte)));
            assert_eq!(negative, original);
        }
        Ok(())
    }
    #[test]
    fn private_tail_and_debug_do_not_expose_or_pad_text() -> Result<(), ServerHashError> {
        for digest in [[0; 20], [0xff; 20], [0x80; 20], [0x7f; 20]] {
            let value = format_signed_sha1(&digest)?;
            let rendered = value.as_str()?;
            assert!((1..=41).contains(&rendered.len()));
            assert_eq!(rendered.len(), value.length);
            assert!(value.bytes[value.length..].iter().all(|byte| *byte == 0));
            let digits = rendered.strip_prefix('-').unwrap_or(rendered);
            assert!(!digits.is_empty());
            assert!(
                digits
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            );
            assert!(digits == "0" || !digits.starts_with('0'));
            assert_ne!(rendered, "-0");
            assert_eq!(format!("{value:?}"), "ServerHash { content: [redacted] }");
        }
        Ok(())
    }
}
