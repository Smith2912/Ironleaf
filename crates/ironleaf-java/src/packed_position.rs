//! Finite parent-relayed signed X26/Z26/Y12 layout. Checked representation is
//! independent of world/dimension bounds, reach, loaded state or action authority.
pub const MINIMUM_HORIZONTAL: i32 = -33_554_432;
pub const MAXIMUM_HORIZONTAL: i32 = 33_554_431;
pub const MINIMUM_VERTICAL: i32 = -2048;
pub const MAXIMUM_VERTICAL: i32 = 2047;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedPosition {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackedPositionError {
    XRange,
    YRange,
    ZRange,
}
/// Rejects out-of-range coordinates before forming the signed wire value.
pub fn pack(x: i32, y: i32, z: i32) -> Result<i64, PackedPositionError> {
    if !(MINIMUM_HORIZONTAL..=MAXIMUM_HORIZONTAL).contains(&x) {
        return Err(PackedPositionError::XRange);
    }
    if !(MINIMUM_VERTICAL..=MAXIMUM_VERTICAL).contains(&y) {
        return Err(PackedPositionError::YRange);
    }
    if !(MINIMUM_HORIZONTAL..=MAXIMUM_HORIZONTAL).contains(&z) {
        return Err(PackedPositionError::ZRange);
    }
    let x = u64::from(x as u32 & 0x03ff_ffff);
    let z = u64::from(z as u32 & 0x03ff_ffff);
    let y = u64::from(y as u32 & 0x0fff);
    Ok(((x << 38) | (z << 12) | y) as i64)
}
fn signed(value: u32, width: u32) -> i32 {
    ((value << (32 - width)) as i32) >> (32 - width)
}
/// Every i64 has an exact representable coordinate triple; no admission follows.
pub fn unpack(raw: i64) -> PackedPosition {
    let bits = raw as u64;
    PackedPosition {
        x: signed((bits >> 38) as u32, 26),
        y: signed((bits & 0x0fff) as u32, 12),
        z: signed(((bits >> 12) & 0x03ff_ffff) as u32, 26),
    }
}
