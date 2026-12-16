use super::*;
use ironleaf_java::{
    multiplayer_packets::{
        ChatTypeBoundWire, ChatTypeHolderWire, FilterMaskWire, MessageSignaturePackedWire,
        PLAYER_INFO_INITIALIZE_CHAT, RemoteChatSession, SignedMessageBodyPackedWire,
    },
    signed_chat::{Acknowledgement, ChatError},
};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or_default()
}

impl MultiplayerWorld {
    pub(super) fn process_chat(
        &mut self,
        eid: i32,
        packet: ServerboundMultiplayer,
    ) -> Result<(), ChatError> {
        self.process_chat_at(eid, packet, now_ms())
    }

    // Only the host supplies the time. The packet's claimed timestamp
    // must still be checked against it by the signature verifier.
    pub(super) fn process_chat_at(
        &mut self,
        eid: i32,
        packet: ServerboundMultiplayer,
        received_ms: i64,
    ) -> Result<(), ChatError> {
        use ServerboundMultiplayer as S;
        let Some(p) = self.players.get_mut(&eid) else {
            return Ok(());
        };
        match packet {
            S::ChatSessionUpdate {
                session_id,
                expires_at_ms,
                public_key,
                key_signature,
            } => {
                let Some(authority) = &self.chat_authority else {
                    return Ok(());
                };
                p.chat.initialize(
                    p.uuid,
                    RemoteChatSession {
                        session_id,
                        expires_at_ms,
                        public_key,
                        key_signature,
                    },
                    authority,
                    received_ms,
                )?;
                let packet = ClientboundMultiplayer::PlayerInfoUpdate {
                    actions: PLAYER_INFO_INITIALIZE_CHAT,
                    entries: vec![p.info_entry()],
                };
                let frame =
                    encode_multiplayer_frame(&packet).map_err(|_| ChatError::InvalidSession)?;
                self.push_frame_to_all(frame);
            }
            S::ChatAck { offset } => p.chat.history.advance(offset)?,
            S::ChatCommandSigned {
                command,
                timestamp_ms,
                salt,
                argument_signatures,
                last_seen_offset: offset,
                last_seen_acknowledged: bits,
                last_seen_checksum: checksum,
            } => {
                let parsed = parse_command(&command);
                let arg = match &parsed {
                    Ok(ParsedCommand::Say { message } | ParsedCommand::Tell { message, .. }) => {
                        Some(message.as_str())
                    }
                    Ok(ParsedCommand::Multiplayer(cmd)) => cmd.message(),
                    _ => None,
                };
                let signature = match argument_signatures.as_slice() {
                    [] => None,
                    [(name, sig)] if name == "message" && arg.is_some() => Some(sig.as_ref()),
                    _ => return Err(ChatError::InvalidSignature),
                };
                p.chat.verify(
                    Acknowledgement {
                        offset,
                        bits,
                        checksum,
                    },
                    arg.map(|s| (s, signature)),
                    timestamp_ms,
                    salt,
                    received_ms,
                )?;
                self.handle_command(eid, &command);
            }
            S::ChatCommand { command } => {
                if p.chat.session().is_some()
                    && match parse_command(&command) {
                        Ok(ParsedCommand::Say { .. } | ParsedCommand::Tell { .. }) => true,
                        Ok(ParsedCommand::Multiplayer(cmd)) => cmd.message().is_some(),
                        _ => false,
                    }
                {
                    return Err(ChatError::InvalidSignature);
                }
                self.handle_command(eid, &command);
            }
            S::Chat {
                message,
                timestamp_ms,
                salt,
                signature,
                last_seen_offset: offset,
                last_seen_acknowledged: bits,
                last_seen_checksum: checksum,
            } => {
                if message.trim().is_empty() || message.chars().any(|c| c.is_control() || c == '§')
                {
                    return Err(ChatError::InvalidSignature);
                }
                let (index, seen) = p.chat.verify(
                    Acknowledgement {
                        offset,
                        bits,
                        checksum,
                    },
                    Some((&message, signature.as_deref())),
                    timestamp_ms,
                    salt,
                    received_ms,
                )?;
                let sender = p.uuid;
                let chat_type = ChatTypeBoundWire {
                    chat_type: ChatTypeHolderWire::Reference(0),
                    name: NbtTextComponent::literal(p.name.clone()),
                    target_name: None,
                };
                let body = SignedMessageBodyPackedWire {
                    content: message,
                    timestamp_millis: timestamp_ms,
                    salt,
                    last_seen: seen
                        .into_iter()
                        .map(|s| MessageSignaturePackedWire::Full(Box::new(s)))
                        .collect(),
                };
                let mut overflow = Vec::new();
                for recipient in self.players.values_mut().filter(|r| {
                    !r.pending_disconnect
                        && r.chat_visibility == multiplayer_packets::ChatVisibilityWire::Full
                }) {
                    let packet = ClientboundMultiplayer::PlayerChat {
                        global_index: recipient.chat_sequence,
                        sender,
                        index,
                        signature: signature.clone(),
                        body: body.clone(),
                        unsigned_content: None,
                        filter_mask: FilterMaskWire::PassThrough,
                        chat_type: chat_type.clone(),
                    };
                    let frame = encode_multiplayer_frame(&packet)
                        .map_err(|_| ChatError::InvalidSignature)?;
                    if signature
                        .as_deref()
                        .is_some_and(|sig| recipient.chat.history.delivered(sig).is_err())
                    {
                        overflow.push(recipient.entity_id);
                        continue;
                    }
                    recipient.push_frame(frame);
                    recipient.chat_sequence = recipient.chat_sequence.wrapping_add(1);
                }
                for id in overflow {
                    self.disconnect_player(id, "Too many unacknowledged messages");
                }
            }
            _ => return Err(ChatError::InvalidSession),
        }
        Ok(())
    }
}
