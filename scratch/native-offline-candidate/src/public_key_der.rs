//! Pure original fixed RSA SubjectPublicKeyInfo candidate, without native calls.
//! RSA public modulus/exponent syntax: https://www.rfc-editor.org/rfc/rfc8017#appendix-A.1.1
//! SPKI envelope: https://www.rfc-editor.org/rfc/rfc5280#section-4.1.2.7
//! This independently authored standard-format policy supplies no game-format,
//! key-generation, provider, private-key, primality or authentication evidence.
pub const MAXIMUM_PUBLIC_KEY_DER: usize = 294;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicKeyDerError {
    ModulusLength,
    ModulusBits,
}

/// Initialized fixed public-key bytes. No private parameter or general ASN.1 API.
pub struct PublicKeyDer {
    bytes: [u8; MAXIMUM_PUBLIC_KEY_DER],
    length: usize,
}
impl core::fmt::Debug for PublicKeyDer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("PublicKeyDer { content: [redacted] }")
    }
}
impl PublicKeyDer {
    /// Admit only exact1024/2048-bit positive modulus magnitude. The separately
    /// reviewed native getter must verify exponent65537 before calling this.
    pub(crate) fn new(modulus: &[u8]) -> Result<Self, PublicKeyDerError> {
        let prefix: &[u8] = match modulus.len() {
            128 => &[
                0x30, 0x81, 0x9f, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01,
                0x01, 0x01, 0x05, 0x00, 0x03, 0x81, 0x8d, 0x00, 0x30, 0x81, 0x89, 0x02, 0x81, 0x81,
                0x00,
            ],
            256 => &[
                0x30, 0x82, 0x01, 0x22, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d,
                0x01, 0x01, 0x01, 0x05, 0x00, 0x03, 0x82, 0x01, 0x0f, 0x00, 0x30, 0x82, 0x01, 0x0a,
                0x02, 0x82, 0x01, 0x01, 0x00,
            ],
            _ => return Err(PublicKeyDerError::ModulusLength),
        };
        if modulus[0] & 0x80 == 0 {
            return Err(PublicKeyDerError::ModulusBits);
        }
        // All three enclosing DER lengths are fixed by the admitted magnitude.
        // One leading zero prevents a negative INTEGER; no superfluous padding.
        // rsaEncryption's AlgorithmIdentifier includes NULL, BIT STRING uses0
        // unused bits, and exponent65537 is the minimal positive INTEGER010001.
        let mut result = Self {
            bytes: [0; MAXIMUM_PUBLIC_KEY_DER],
            length: 0,
        };
        result.bytes[..prefix.len()].copy_from_slice(prefix);
        let end = prefix.len() + modulus.len();
        result.bytes[prefix.len()..end].copy_from_slice(modulus);
        result.bytes[end..end + 5].copy_from_slice(&[0x02, 0x03, 0x01, 0x00, 0x01]);
        result.length = end + 5;
        Ok(result)
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
const _: () = assert!(core::mem::size_of::<PublicKeyDer>() <= 304);

#[cfg(test)]
mod tests {
    use super::*;
    fn hex(text: &str) -> Result<Vec<u8>, String> {
        text.as_bytes()
            .chunks_exact(2)
            .map(|pair| {
                let text = core::str::from_utf8(pair).map_err(|_| "fixture UTF8")?;
                u8::from_str_radix(text, 16).map_err(|_| "fixture hex".into())
            })
            .collect()
    }
    #[test]
    fn exact_synthetic_spki_literals_preserve_magnitude_and_all_der_lengths() -> Result<(), String>
    {
        // Fictional public magnitudes, not generated keys or reference outputs.
        for (size, prefix, length) in [
            (
                128,
                "30819f300d06092a864886f70d010101050003818d0030818902818100",
                162,
            ),
            (
                256,
                "30820122300d06092a864886f70d01010105000382010f003082010a0282010100",
                294,
            ),
        ] {
            let mut modulus = vec![0x55; size];
            modulus[0] = 0x80;
            modulus[size - 1] = 0x01;
            let key = PublicKeyDer::new(&modulus).map_err(|e| format!("{e:?}"))?;
            let mut expected = hex(prefix)?;
            let offset = expected.len();
            expected.extend_from_slice(&modulus);
            expected.extend_from_slice(&[0x02, 0x03, 0x01, 0x00, 0x01]);
            assert_eq!(key.as_bytes().len(), length);
            assert_eq!(key.as_bytes(), expected);
            assert_eq!(&key.as_bytes()[offset..offset + size], modulus);
            assert!(key.bytes[key.length..].iter().all(|b| *b == 0));
            assert_eq!(format!("{key:?}"), "PublicKeyDer { content: [redacted] }");
        }
        Ok(())
    }
    #[test]
    fn exact_bitlength_guards_precede_fixed_output_and_inputs_are_unchanged() {
        for length in [0, 1, 127, 129, 255, 257, 294, 4096] {
            assert!(matches!(
                PublicKeyDer::new(&vec![0x80; length]),
                Err(PublicKeyDerError::ModulusLength)
            ));
        }
        for size in [128, 256] {
            for first in [0, 1, 0x7f] {
                let mut modulus = vec![0xff; size];
                modulus[0] = first;
                let before = modulus.clone();
                assert!(matches!(
                    PublicKeyDer::new(&modulus),
                    Err(PublicKeyDerError::ModulusBits)
                ));
                assert_eq!(modulus, before);
            }
            for first in [0x80, 0xff] {
                let mut modulus = vec![0; size];
                modulus[0] = first;
                assert!(PublicKeyDer::new(&modulus).is_ok());
            }
        }
    }
}
