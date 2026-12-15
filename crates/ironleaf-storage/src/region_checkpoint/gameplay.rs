//! Optional, bounded ILRG v3 section after the existing timer, tick and
//! survey sections. Player entries follow the enclosing checkpoint's UUID
//! order. Absence is distinct from an explicit zero remaining absorption.
use super::*;
use ironleaf_sim::{combat_effects::EffectId, game_rules::GameRuleMap};
use ironleaf_world::vanilla_generator::DECORATION_VERSION;

pub(super) const MAGIC: &[u8; 4] = b"ILS1";
const MAX_BYTES: usize = 8192;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredWorldSettings {
    pub difficulty: u8,
    pub difficulty_locked: bool,
    pub rules: GameRuleMap,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoredPlayerGameplay {
    /// Multiplayer game mode, 0 Survival through 3 Spectator.
    pub mode: u8,
    pub absorption: f32,
}

pub(super) fn validate_player(player: &StoredPlayerV3) -> Result<(), RegionCheckpointError> {
    let Some(g) = player.gameplay else {
        return Ok(());
    };
    let cap = player
        .effects
        .iter()
        .filter(|eff| eff.effect_id == EffectId::ABSORPTION.0 && eff.duration_ticks != 0)
        .map(|eff| eff.amplifier.saturating_add(1))
        .max()
        .unwrap_or(0);
    if g.mode > 3 || !(0.0..=4.0 * f32::from(cap)).contains(&g.absorption) {
        return Err(RegionCheckpointError::InvalidTag);
    }
    Ok(())
}

pub(super) fn write(
    payload: &mut Vec<u8>,
    cp: &RegionCheckpointV3,
) -> Result<(), RegionCheckpointError> {
    if cp.settings.is_none() && cp.players.iter().all(|p| p.gameplay.is_none()) {
        return Ok(());
    }
    // Item counts and keys come from the same finite schema used by commands.
    // Named fields make adding a defaulted rule independent of sort order.
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.push(u8::from(cp.settings.is_some()));
    if let Some(settings) = &cp.settings {
        out.push(settings.difficulty);
        out.push(u8::from(settings.difficulty_locked));
        push_u16(
            &mut out,
            u16::try_from(settings.rules.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?,
        );
        for (name, value) in settings.rules.all_pairs() {
            push_str_v3(&mut out, &name)?;
            push_str_v3(&mut out, &value)?;
        }
    }
    push_u16(
        &mut out,
        u16::try_from(cp.players.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?,
    );
    for player in &cp.players {
        out.push(u8::from(player.gameplay.is_some()));
        if let Some(g) = player.gameplay {
            out.push(g.mode);
            push_u32(&mut out, g.absorption.to_bits());
        }
    }
    out.extend_from_slice(DECORATION_VERSION);
    if out.len() > MAX_BYTES
        || payload.len().saturating_add(out.len()) > MAX_REGION_CHECKPOINT_BYTES
    {
        return Err(RegionCheckpointError::ByteLimit);
    }
    payload.extend_from_slice(&out);
    Ok(())
}

pub(super) fn read(
    reader: &mut Reader<'_>,
    players: &mut [StoredPlayerV3],
) -> Result<Option<StoredWorldSettings>, RegionCheckpointError> {
    if reader.remaining().len() > MAX_BYTES {
        return Err(RegionCheckpointError::ByteLimit);
    }
    if reader.take(4, 4)? != MAGIC {
        return Err(RegionCheckpointError::InvalidTag);
    }
    let settings = if read_bool_v3(reader)? {
        let difficulty = read_u8(reader)?;
        let difficulty_locked = read_bool_v3(reader)?;
        let n = usize::from(read_u16(reader)?);
        let mut rules = GameRuleMap::new();
        if difficulty > 3 || n > rules.len() {
            return Err(RegionCheckpointError::InvalidTag);
        }
        let mut previous = String::new();
        for _ in 0..n {
            let name = read_str_v3(reader)?;
            let value = read_str_v3(reader)?;
            if name <= previous
                || name.strip_prefix("minecraft:") != Some(GameRuleMap::canonical_key(&name))
                || rules.set(&name, &value).as_deref() != Ok(value.as_str())
            {
                return Err(RegionCheckpointError::InvalidTag);
            }
            previous = name;
        }
        Some(StoredWorldSettings {
            difficulty,
            difficulty_locked,
            rules,
        })
    } else {
        None
    };
    if usize::from(read_u16(reader)?) != players.len() {
        return Err(RegionCheckpointError::InvalidTag);
    }
    for player in players {
        if read_bool_v3(reader)? {
            player.gameplay = Some(StoredPlayerGameplay {
                mode: read_u8(reader)?,
                absorption: read_f32(reader)?,
            });
            validate_player(player)?;
        }
    }
    // A missing marker is the legacy delta-only format. Reject an
    // unfamiliar generator before replaying edits or opening a writer.
    if !reader.remaining().is_empty() && reader.take(4, 4)? != DECORATION_VERSION {
        return Err(RegionCheckpointError::InvalidTag);
    }
    Ok(settings)
}
