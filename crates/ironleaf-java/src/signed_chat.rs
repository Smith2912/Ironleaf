//! Per-connection chat authentication. A certificate binds a player to a key,
//! a message binds the key to a session, sequence number and acknowledged history.
use crate::multiplayer_packets::RemoteChatSession;
use ring::signature::{
    RSA_PKCS1_2048_8192_SHA1_FOR_LEGACY_USE_ONLY, RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey,
};
use std::collections::VecDeque;

pub type Signature = [u8; 256];
const WINDOW: usize = 20;
const MAX_PENDING: usize = 4096;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatError {
    InvalidSession,
    Expired,
    InvalidHistory,
    InvalidSignature,
    TooManyPending,
}

#[derive(Clone, Debug, Default)]
pub struct LastSeenMessages {
    // The initial 20 empty positions shift left as the client advances its window.
    window: [Option<Box<Signature>>; WINDOW],
    accepted: u32,
    pending: VecDeque<Box<Signature>>,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Acknowledgement {
    pub offset: i32,
    pub bits: [u8; 3],
    pub checksum: u8,
}
impl LastSeenMessages {
    pub fn delivered(&mut self, signature: &Signature) -> Result<(), ChatError> {
        if self.pending.len() >= MAX_PENDING {
            return Err(ChatError::TooManyPending);
        }
        self.pending.push_back(Box::new(*signature));
        Ok(())
    }
    fn offset(&self, offset: i32) -> Result<usize, ChatError> {
        usize::try_from(offset)
            .ok()
            .filter(|&n| n <= self.pending.len())
            .ok_or(ChatError::InvalidHistory)
    }
    pub fn advance(&mut self, offset: i32) -> Result<(), ChatError> {
        let n = self.offset(offset)?;
        let shift = n.min(WINDOW);
        self.window.rotate_left(shift);
        self.accepted >>= shift;
        for (slot, sig) in self.window[WINDOW - shift..]
            .iter_mut()
            .zip(self.pending.drain(..n).skip(n - shift))
        {
            *slot = Some(sig);
        }
        Ok(())
    }
    // Preview without mutating history. Malformed updates and failed signatures
    // must not consume a pending message or move the signing index.
    fn preview(&self, ack: Acknowledgement) -> Result<(u32, Vec<Signature>), ChatError> {
        let n = self.offset(ack.offset)?;
        let bits = u32::from_le_bytes([ack.bits[0], ack.bits[1], ack.bits[2], 0]);
        if bits >> WINDOW != 0 || (self.accepted >> n.min(WINDOW)) & !bits != 0 {
            return Err(ChatError::InvalidHistory);
        }
        let mut signatures = Vec::new();
        let mut hash = 1u8;
        for i in 0..WINDOW {
            if bits & (1 << i) == 0 {
                continue;
            }
            let sig = if i + n < WINDOW {
                self.window[i + n].as_deref()
            } else {
                self.pending.get(i + n - WINDOW).map(Box::as_ref)
            }
            .ok_or(ChatError::InvalidHistory)?;
            // Low byte of Java's List hash over Arrays.hashCode(byte[]).
            let part = sig
                .iter()
                .fold(1u8, |h, b| h.wrapping_mul(31).wrapping_add(*b));
            hash = hash.wrapping_mul(31).wrapping_add(part);
            signatures.push(*sig);
        }
        if ack.checksum != 0 && ack.checksum != hash.max(1) {
            return Err(ChatError::InvalidHistory);
        }
        Ok((bits, signatures))
    }
}

// DER SubjectPublicKeyInfo for an RSA-2048 key with a three-byte exponent.
// ring consumes the inner PKCS#1 RSAPublicKey.
const SPKI_HEADER: &[u8] = &[
    0x30, 0x82, 1, 0x22, 0x30, 0x0d, 6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 1, 5, 0, 3,
    0x82, 1, 0x0f, 0,
];
#[derive(Debug, Clone, Default)]
pub struct SignedMessageChain {
    session: Option<RemoteChatSession>,
    sender: [u8; 16],
    index: i32,
    last_time: Option<i64>,
    pub history: LastSeenMessages,
}
impl SignedMessageChain {
    pub fn session(&self) -> Option<&RemoteChatSession> {
        self.session.as_ref()
    }
    pub fn initialize(
        &mut self,
        sender: [u8; 16],
        session: RemoteChatSession,
        authority_pkcs1: &[u8],
        now: i64,
    ) -> Result<(), ChatError> {
        if session.expires_at_ms <= now {
            return Err(ChatError::Expired);
        }
        if self.session.as_ref() == Some(&session) && sender == self.sender {
            return Ok(());
        }
        if self.session.as_ref().is_some_and(|old| {
            session.expires_at_ms <= old.expires_at_ms || session.session_id == old.session_id
        }) || session.public_key.len() != 294
            || !session.public_key.starts_with(SPKI_HEADER)
        {
            return Err(ChatError::InvalidSession);
        }
        let data = [
            sender.as_slice(),
            &session.expires_at_ms.to_be_bytes(),
            &session.public_key,
        ]
        .concat();
        UnparsedPublicKey::new(
            &RSA_PKCS1_2048_8192_SHA1_FOR_LEGACY_USE_ONLY,
            authority_pkcs1,
        )
        .verify(&data, &session.key_signature)
        .map_err(|_| ChatError::InvalidSession)?;
        self.sender = sender;
        self.session = Some(session);
        self.index = 0;
        self.last_time = None;
        Ok(())
    }
    pub fn verify(
        &mut self,
        ack: Acknowledgement,
        message: Option<(&str, Option<&Signature>)>,
        timestamp_ms: i64,
        salt: i64,
        now: i64,
    ) -> Result<(i32, Vec<Signature>), ChatError> {
        let (bits, seen) = self.history.preview(ack)?;
        let index = self.index;
        if let Some((content, signature)) = message {
            match (&self.session, signature) {
                (Some(session), Some(sig)) => {
                    if session.expires_at_ms <= now
                        || self.last_time.is_some_and(|t| timestamp_ms < t)
                        || timestamp_ms.abs_diff(now) > 300_000
                    {
                        return Err(ChatError::Expired);
                    }
                    if content.len() > 4096 {
                        return Err(ChatError::InvalidSignature);
                    }
                    let mut data = Vec::with_capacity(64 + content.len() + seen.len() * 256);
                    data.extend(1i32.to_be_bytes());
                    data.extend(index.to_be_bytes());
                    data.extend(self.sender);
                    data.extend(session.session_id);
                    data.extend(salt.to_be_bytes());
                    data.extend(timestamp_ms.div_euclid(1000).to_be_bytes());
                    data.extend((content.len() as i32).to_be_bytes());
                    data.extend(content.as_bytes());
                    data.extend((seen.len() as i32).to_be_bytes());
                    for signature in &seen {
                        data.extend(signature)
                    }
                    UnparsedPublicKey::new(
                        &RSA_PKCS1_2048_8192_SHA256,
                        &session.public_key[SPKI_HEADER.len()..],
                    )
                    .verify(&data, sig)
                    .map_err(|_| ChatError::InvalidSignature)?;
                    self.index = index.checked_add(1).ok_or(ChatError::InvalidSignature)?;
                    self.last_time = Some(timestamp_ms);
                }
                (None, None) => {}
                _ => return Err(ChatError::InvalidSignature),
            }
        }
        self.history.advance(ack.offset)?;
        self.history.accepted = bits;
        for (i, slot) in self.history.window.iter_mut().enumerate() {
            if bits & (1 << i) == 0 {
                *slot = None;
            }
        }
        Ok((index, seen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Original OpenSSL test vectors. Only public keys and signatures are retained.
    #[test]
    fn verifies_authority_sender_content_and_sequence() -> Result<(), ChatError> {
        let mut chain = SignedMessageChain::default();
        let session = RemoteChatSession {
            session_id: [2; 16],
            expires_at_ms: 5_000_000,
            public_key: include_bytes!("signed_chat/player.bin").to_vec(),
            key_signature: include_bytes!("signed_chat/certificate.bin").to_vec(),
        };
        let authority = include_bytes!("signed_chat/authority.bin");
        assert_eq!(
            chain.initialize([3; 16], session.clone(), authority, 0),
            Err(ChatError::InvalidSession)
        );
        assert_eq!(
            chain.initialize([1; 16], session.clone(), authority, 5_000_000),
            Err(ChatError::Expired)
        );
        chain.initialize([1; 16], session.clone(), authority, 0)?;
        let sig = include_bytes!("signed_chat/hello.bin");
        let verify = |chain: &mut SignedMessageChain, text: &str| {
            chain.verify(
                Default::default(),
                Some((text, Some(sig))),
                1_000_000,
                42,
                1_000_000,
            )
        };
        assert_eq!(
            verify(&mut chain, "other"),
            Err(ChatError::InvalidSignature)
        );
        assert_eq!(verify(&mut chain, "hello")?.0, 0);
        chain.initialize([1; 16], session, authority, 0)?;
        assert_eq!(
            verify(&mut chain, "hello"),
            Err(ChatError::InvalidSignature)
        );
        Ok(())
    }

    #[test]
    fn acknowledgements_are_bounded_and_transactional() -> Result<(), ChatError> {
        let mut chain = SignedMessageChain::default();
        chain.history.delivered(&[0; 256])?;
        let mut ack = Acknowledgement {
            offset: 1,
            bits: [0, 0, 8],
            checksum: 32,
        };
        let apply = |c: &mut SignedMessageChain, a| c.verify(a, None, 0, 0, 0);
        assert_eq!(
            apply(&mut chain, Acknowledgement { offset: 2, ..ack }),
            Err(ChatError::InvalidHistory)
        );
        assert_eq!(
            apply(&mut chain, Acknowledgement { checksum: 4, ..ack }),
            Err(ChatError::InvalidHistory)
        );
        assert_eq!(apply(&mut chain, ack)?.1, vec![[0; 256]]);
        assert_eq!(
            apply(&mut chain, Default::default()),
            Err(ChatError::InvalidHistory)
        );
        for i in 0..25 {
            chain.history.delivered(&[i; 256])?;
        }
        chain.history.advance(24)?;
        ack.checksum = 0;
        assert_eq!(apply(&mut chain, ack)?.1, vec![[24; 256]]);
        Ok(())
    }
}
