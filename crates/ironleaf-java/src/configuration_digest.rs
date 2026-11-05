//! Versioned comparison commitments only; they do not qualify a reference or peer.
use ironleaf_wire::{
    frame::{FrameLimits, decode_uncompressed},
    primitive::{decode_varint, encode_varint},
};
use ring::digest::{Context, SHA256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionV1 {
    pub packets: u64,
    pub bytes: u64,
    pub digest: [u8; 32],
}
/// Untrusted, separately supplied expected commitments for one core branch.
#[derive(Debug, Clone)]
pub struct DigestPlanV1 {
    pub base_context: [u8; 32],
    pub preamble: SectionV1,
    pub offer: SectionV1,
    pub data: SectionV1,
    pub finish: SectionV1,
    pub pre_offer: [u8; 32],
    pub reply_binding: [u8; 32],
    pub sequence: [u8; 32],
}
fn hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Context::new(&SHA256);
    for part in parts {
        h.update(part);
    }
    let mut out = [0; 32];
    out.copy_from_slice(h.finish().as_ref());
    out
}
fn section(id: u8, context: &[u8; 32], frames: &[u8], packets: u64) -> SectionV1 {
    let stream = hash(&[b"IRONLEAF-REFCFG-FRAMES-v1\0", &[id], frames]);
    let bytes = frames.len() as u64;
    let digest = hash(&[
        b"IRONLEAF-REFCFG-SECTION-v1\0",
        context,
        &[id],
        &packets.to_be_bytes(),
        &bytes.to_be_bytes(),
        &stream,
    ]);
    SectionV1 {
        packets,
        bytes,
        digest,
    }
}
// Decode only full shortest-prefix frames. Input is the exchange's internally
// encoded output; this routine nevertheless refuses malformed framing and order.
fn frame(input: &[u8], limits: FrameLimits) -> Option<(i32, usize)> {
    let p = decode_uncompressed(input, limits).ok()??;
    let (body, n) = decode_varint(input).ok()?;
    let (encoded, size) = encode_varint(body);
    if n != size || input.get(..n)? != &encoded[..size] || p.consumed > 2_097_154 {
        return None;
    }
    Some((p.id, p.consumed))
}
fn split_offer(bytes: &[u8], limits: FrameLimits) -> Option<(&[u8], &[u8])> {
    let (a, n) = frame(bytes, limits)?;
    if a != 1 {
        return None;
    }
    let (b, m) = frame(&bytes[n..], limits)?;
    if b != 0x0d {
        return None;
    }
    let split = n.checked_add(m)?;
    let (c, k) = frame(&bytes[split..], limits)?;
    if c != 0x0f || split.checked_add(k)? != bytes.len() {
        return None;
    }
    Some((&bytes[..split], &bytes[split..]))
}
fn data_count(bytes: &[u8], limits: FrameLimits) -> Option<u64> {
    let mut offset = 0usize;
    let mut count = 0u64;
    let mut tags = false;
    while offset < bytes.len() {
        let (id, n) = frame(&bytes[offset..], limits)?;
        if id == 7 && !tags {
        } else if id == 0x0e && !tags && count >= 1 {
            tags = true;
        } else {
            return None;
        }
        count = count.checked_add(1)?;
        if count > 252 {
            return None;
        }
        offset = offset.checked_add(n)?;
    }
    if !tags || count < 2 {
        return None;
    }
    Some(count)
}
fn reply(base: &[u8; 32]) -> [u8; 32] {
    // L(u32(1) || L(namespace) || L(id) || L(version)).
    let tuple = b"\0\0\0\x01\0\0\0\x09minecraft\0\0\0\x04core\0\0\0\x0426.3";
    hash(&[
        b"IRONLEAF-REFCFG-REPLY-v1\0",
        base,
        &(tuple.len() as u32).to_be_bytes(),
        tuple,
    ])
}
impl DigestPlanV1 {
    pub(crate) fn compare_pre_offer(&self, bytes: &[u8], limits: FrameLimits) -> Option<bool> {
        let (p, o) = split_offer(bytes, limits)?;
        let ps = section(1, &self.base_context, p, 2);
        let os = section(2, &self.base_context, o, 1);
        let total = ps.bytes.checked_add(os.bytes)?;
        let pre = hash(&[
            b"IRONLEAF-REFCFG-PREOFFER-v1\0",
            &self.base_context,
            &ps.digest,
            &os.digest,
            &3u64.to_be_bytes(),
            &total.to_be_bytes(),
        ]);
        Some(ps == self.preamble && os == self.offer && pre == self.pre_offer)
    }
    pub(crate) fn compare_sequence(
        &self,
        offer: &[u8],
        data: &[u8],
        finish: &[u8],
        limits: FrameLimits,
    ) -> Option<bool> {
        if !self.compare_pre_offer(offer, limits)? {
            return Some(false);
        }
        let binding = reply(&self.base_context);
        let count = data_count(data, limits)?;
        let (id, n) = frame(finish, limits)?;
        if id != 3 || n != finish.len() || n != 2 {
            return None;
        }
        let ds = section(3, &binding, data, count);
        let fs = section(4, &binding, finish, 1);
        let bytes = (offer.len() as u64)
            .checked_add(ds.bytes)?
            .checked_add(fs.bytes)?;
        let packets = 3u64.checked_add(count)?.checked_add(1)?;
        if bytes > 8_388_608 || packets > 256 {
            return None;
        }
        let sequence = hash(&[
            b"IRONLEAF-REFCFG-SEQUENCE-v1\0",
            &self.base_context,
            &self.pre_offer,
            &binding,
            &ds.digest,
            &fs.digest,
            &packets.to_be_bytes(),
            &bytes.to_be_bytes(),
        ]);
        Some(
            binding == self.reply_binding
                && ds == self.data
                && fs == self.finish
                && sequence == self.sequence,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hex(s: &str) -> Result<[u8; 32], String> {
        let mut out = [0; 32];
        for (i, value) in out.iter_mut().enumerate() {
            *value = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }
    fn fixture() -> Result<DigestPlanV1, String> {
        Ok(DigestPlanV1 {
            base_context: [0; 32],
            preamble: SectionV1 {
                packets: 2,
                bytes: 5,
                digest: hex("f5fc1478286e8ce1285236898e71abf86842252bead1f4922833a30500bc4a68")?,
            },
            offer: SectionV1 {
                packets: 1,
                bytes: 2,
                digest: hex("4d8e0377046aa1afe4cd6a61740072a6307fc7eda731acefeb1e89daf57ee929")?,
            },
            data: SectionV1 {
                packets: 2,
                bytes: 4,
                digest: hex("18c78a320540fa23891d60173b9a2a47067e1cb73c193004202c2cd8d3db6727")?,
            },
            finish: SectionV1 {
                packets: 1,
                bytes: 2,
                digest: hex("5bbc136e6bb350c366a20dd7bb648d75168d58a3185d55bc8a91c4ca03dd6aa6")?,
            },
            pre_offer: hex("8f9ed4c0b34b2b175f2648ebb8518d590aebbb9447824e3ab4033298451d9e65")?,
            reply_binding: hex("2cf1b028ca209e5fd29f21f550ae54567dbe780b0af03d6b0d379fdbf03523a3")?,
            sequence: hex("2ae49c563efe2d4cc145877085044f8b1bdbd25fefbfa888a1a9ecd93dc52fbb")?,
        })
    }
    #[test]
    fn synthetic_sha256_vector_and_refusals() -> Result<(), String> {
        // Python hashlib-generated metadata for arbitrary synthetic frame bytes;
        // these are not observed reference packets or valid semantic payloads.
        let offer = b"\x02\x01\x00\x01\x0d\x01\x0f";
        let data = b"\x01\x07\x01\x0e";
        let finish = b"\x01\x03";
        let limits = FrameLimits {
            maximum_body_bytes: 100,
            maximum_length_prefix_bytes: 3,
        };
        let plan = fixture()?;
        assert_eq!(plan.compare_pre_offer(offer, limits), Some(true));
        assert_eq!(
            plan.compare_sequence(offer, data, finish, limits),
            Some(true)
        );
        assert_eq!(plan.compare_pre_offer(&offer[..5], limits), None);
        assert_eq!(
            plan.compare_pre_offer(b"\x01\x0d\x02\x01\x00\x01\x0f", limits),
            None
        );
        assert_eq!(
            plan.compare_pre_offer(b"\x82\x00\x01\x00\x01\x0d\x01\x0f", limits),
            None
        );
        assert_eq!(
            plan.compare_sequence(offer, b"\x01\x0e\x01\x07", finish, limits),
            None
        );
        assert_eq!(
            plan.compare_sequence(offer, &data[..3], finish, limits),
            None
        );
        assert_eq!(
            plan.compare_sequence(offer, b"\x02\x07\x00\x01\x0e", finish, limits),
            Some(false)
        );
        assert_eq!(
            plan.compare_sequence(offer, data, b"\x02\x03", limits),
            None
        );
        assert_eq!(
            plan.compare_sequence(offer, data, b"\x01\x04", limits),
            None
        );
        let mut altered = fixture()?;
        altered.base_context[0] = 1;
        assert_eq!(altered.compare_pre_offer(offer, limits), Some(false));
        let mut altered = fixture()?;
        altered.reply_binding[0] ^= 1;
        assert_eq!(
            altered.compare_sequence(offer, data, finish, limits),
            Some(false)
        );
        let mut altered = fixture()?;
        altered.data.packets += 1;
        assert_eq!(
            altered.compare_sequence(offer, data, finish, limits),
            Some(false)
        );
        Ok(())
    }
}
