//! Shared furnace migration for disk chunks and block entity updates.
use super::{nbt::Fields, *};
use crate::region_checkpoint::{MAX_REGION_V3_BLOB_BYTES, StoredFurnaceV3};
use ironleaf_nbt::RootMode::UnnamedNetwork;

/// Preserve recipes and unrecognized fields, preferring current timers over
/// legacy shorts. An active furnace supplies authoritative timers and slots.
pub fn normalize(c: &mut Compound, active: Option<&StoredFurnaceV3>) -> Result<()> {
    let legacy_burn = c.number("BurnTime", 0)?;
    for (key, old, value) in [
        (
            "lit_time_remaining",
            legacy_burn,
            active.map(|f| f.burn_time),
        ),
        (
            "lit_total_time",
            legacy_burn,
            active.map(|f| f.burn_duration),
        ),
        (
            "cooking_time_spent",
            c.number("CookTime", 0)?,
            active.map(|f| f.cook_progress),
        ),
        (
            "cooking_total_time",
            c.number("CookTimeTotal", 200)?,
            active.map(|f| f.cook_total),
        ),
    ] {
        let n = match value {
            Some(v) => i32::from(v),
            None => c.number(key, old)?,
        };
        c.insert(key.into(), Tag::Int(n));
    }
    for key in ["BurnTime", "CookTime", "CookTimeTotal"] {
        c.remove(key);
    }
    let speed = c.real("speed_multiplier", 1.0)?;
    c.insert("speed_multiplier".into(), Tag::Float(speed));
    c.entry("RecipesUsed".to_owned())
        .or_insert_with(|| Tag::Compound(Compound::new()))
        .compound()?;
    if let Some(f) = active {
        let id = match f.blast_or_smoker {
            0 => "furnace",
            1 => "blast_furnace",
            2 => "smoker",
            _ => return Err(Error::Actor),
        };
        c.insert("id".into(), Tag::String(format!("minecraft:{id}")));
        for (key, n) in [("x", f.pos.x), ("y", f.pos.y), ("z", f.pos.z)] {
            c.insert(key.into(), Tag::Int(n));
        }
        c.insert(
            "Items".into(),
            actors::inventory(&[f.input.clone(), f.fuel.clone(), f.output.clone()])?,
        );
    }
    Ok(())
}

pub fn network(bytes: &[u8], active: Option<&StoredFurnaceV3>) -> Result<Vec<u8>> {
    if bytes.len() > MAX_REGION_V3_BLOB_BYTES {
        return Err(Error::Limit);
    }
    let mut c = nbt::decode(bytes, UnnamedNetwork)?;
    normalize(&mut c, active)?;
    let payload = nbt::encode(&c, UnnamedNetwork)?;
    if payload.len() > MAX_REGION_V3_BLOB_BYTES {
        return Err(Error::Limit);
    }
    Ok(payload)
}
