//! Versioned structural encoding of caller-supplied synthetic tool claims.
//!
//! This is not a parser for reference observations, a registry resolver, or an
//! authority. Even an `Observed` variant is an untrusted caller claim. The v1
//! encoder and its byte domain remain unchanged.

use super::synthetic_tool_rule_descriptor::{
    Membership, MembershipClaim, OptionalClaim, ToolRuleStatus,
};
use super::{ItemRole, StateRole};

pub const MAX_V2_BYTES: usize = 32768;
pub const MAX_V2_RULES: usize = 64;
pub const MAX_DIRECT_ENTRIES: usize = 64;

/// A caller's claim that a bound block reference round-tripped. No part of this
/// type establishes that the reference, key, ID or registry is genuine.
#[derive(Debug, Clone, Copy)]
pub struct DirectBlockClaim<'a> {
    pub key: &'a str,
    pub id: i32,
    pub reverse_key: &'a str,
    pub reverse_id: i32,
}

/// A caller-supplied reference-artifact hash is a claim, not authentication.
#[derive(Debug, Clone, Copy)]
pub enum DirectClaim<'a> {
    Unobserved,
    Unsupported,
    Observed {
        entries: &'a [DirectBlockClaim<'a>],
        reference_sha256: Option<[u8; 32]>,
    },
}

#[derive(Debug, Clone, Copy)]
pub enum SelectorV2<'a> {
    Tag {
        key: &'a str,
    },
    /// A direct set has no tag key. An observed empty slice differs from an
    /// unobserved or unsupported set.
    Direct(DirectClaim<'a>),
}

#[derive(Debug, Clone, Copy)]
pub struct RuleV2<'a> {
    pub selector: SelectorV2<'a>,
    /// All seven roles must be present, in canonical order. Unknown remains
    /// unknown; this encoder never derives a membership from an ID.
    pub memberships: &'a [MembershipClaim],
    pub speed: OptionalClaim<u32>,
    pub correct_for_drops: OptionalClaim<bool>,
}

/// Optional independent selected-block claims. When supplied, these are
/// checked for structural consistency with observed direct sets. They are
/// caller claims and do not qualify the source or registry.
#[derive(Debug, Clone, Copy)]
pub struct SelectedBlockClaim<'a> {
    pub role: StateRole,
    pub key: &'a str,
    pub id: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct SyntheticToolV2<'a> {
    pub target: &'a str,
    pub role: ItemRole,
    pub item_key: &'a str,
    pub default_speed_bits: u32,
    pub damage_per_block: u32,
    pub can_destroy_in_creative: bool,
    pub rules: &'a [RuleV2<'a>],
    pub selected_blocks: Option<&'a [SelectedBlockClaim<'a>]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeV2Error {
    Target,
    Role,
    Key,
    Speed,
    Damage,
    Limit,
    MembershipOrder,
    SelectedIdentity,
    DirectIdentity,
    DirectAlias,
    CrossIdentity,
    MembershipConflict,
    Capacity,
}

#[derive(Debug)]
pub struct SyntheticToolV2Bytes {
    bytes: [u8; MAX_V2_BYTES],
    length: usize,
}

impl SyntheticToolV2Bytes {
    /// Success is structural only and never qualifies a reference observation.
    pub fn status(&self) -> ToolRuleStatus {
        ToolRuleStatus::SyntheticUnqualified
    }
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    fn append(&mut self, bytes: &[u8]) -> Result<(), EncodeV2Error> {
        let end = self
            .length
            .checked_add(bytes.len())
            .ok_or(EncodeV2Error::Capacity)?;
        self.bytes
            .get_mut(self.length..end)
            .ok_or(EncodeV2Error::Capacity)?
            .copy_from_slice(bytes);
        self.length = end;
        Ok(())
    }
    fn string(&mut self, value: &str) -> Result<(), EncodeV2Error> {
        self.append(b"\"")?;
        for byte in value.bytes() {
            if !(32..=126).contains(&byte) {
                return Err(EncodeV2Error::Key);
            }
            if byte == b'\\' || byte == b'\"' {
                self.append(b"\\")?;
            }
            self.append(&[byte])?;
        }
        self.append(b"\"")
    }
    fn integer(&mut self, value: i32) -> Result<(), EncodeV2Error> {
        self.append(value.to_string().as_bytes())
    }
    fn hash(&mut self, value: Option<[u8; 32]>) -> Result<(), EncodeV2Error> {
        match value {
            None => self.append(b"null"),
            Some(hash) => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                self.append(b"\"")?;
                for b in hash {
                    self.append(&[HEX[(b >> 4) as usize], HEX[(b & 15) as usize]])?;
                }
                self.append(b"\"")
            }
        }
    }
}

fn valid_key(key: &str) -> bool {
    if key.len() > 64 {
        return false;
    }
    let Some((namespace, path)) = key.split_once(':') else {
        return false;
    };
    let base = |v: u8| v.is_ascii_lowercase() || v.is_ascii_digit() || b"_.-".contains(&v);
    !namespace.is_empty()
        && !path.is_empty()
        && namespace.bytes().all(base)
        && path.bytes().all(|v| base(v) || v == b'/')
}

fn valid_speed(bits: u32) -> bool {
    let value = f32::from_bits(bits);
    value.is_finite() && value > 0.0
}

fn validate_selected(selected: &[SelectedBlockClaim<'_>]) -> Result<(), EncodeV2Error> {
    if selected.len() != StateRole::ALL.len() {
        return Err(EncodeV2Error::SelectedIdentity);
    }
    for (i, (row, role)) in selected.iter().zip(StateRole::ALL).enumerate() {
        if row.role != role
            || row.key != role.key()
            || row.id < 0
            || selected[..i]
                .iter()
                .any(|old| old.key == row.key || old.id == row.id)
        {
            return Err(EncodeV2Error::SelectedIdentity);
        }
    }
    Ok(())
}

fn validate_rule(
    rule: &RuleV2<'_>,
    selected: Option<&[SelectedBlockClaim<'_>]>,
) -> Result<(), EncodeV2Error> {
    if rule.memberships.len() != StateRole::ALL.len()
        || rule
            .memberships
            .iter()
            .zip(StateRole::ALL)
            .any(|(m, role)| m.state != role)
    {
        return Err(EncodeV2Error::MembershipOrder);
    }
    if let OptionalClaim::Present(bits) = rule.speed {
        if !valid_speed(bits) {
            return Err(EncodeV2Error::Speed);
        }
    }
    match rule.selector {
        SelectorV2::Tag { key } if !valid_key(key) => Err(EncodeV2Error::Key),
        SelectorV2::Direct(DirectClaim::Observed { entries, .. }) => {
            if entries.len() > MAX_DIRECT_ENTRIES {
                return Err(EncodeV2Error::Limit);
            }
            for (i, entry) in entries.iter().enumerate() {
                if !valid_key(entry.key)
                    || entry.id < 0
                    || entry.reverse_key != entry.key
                    || entry.reverse_id != entry.id
                {
                    return Err(EncodeV2Error::DirectIdentity);
                }
                if entries[..i]
                    .iter()
                    .any(|old| old.key == entry.key || old.id == entry.id)
                {
                    return Err(EncodeV2Error::DirectAlias);
                }
            }
            if let Some(selected) = selected {
                for (target, member) in selected.iter().zip(rule.memberships) {
                    for entry in entries {
                        if (entry.key == target.key && entry.id != target.id)
                            || (entry.id == target.id && entry.key != target.key)
                        {
                            return Err(EncodeV2Error::CrossIdentity);
                        }
                    }
                    let listed = entries
                        .iter()
                        .any(|entry| entry.key == target.key && entry.id == target.id);
                    if matches!(
                        (member.membership, listed),
                        (Membership::Member, false) | (Membership::NotMember, true)
                    ) {
                        return Err(EncodeV2Error::MembershipConflict);
                    }
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Encode one finite synthetic pickaxe rule body under a distinct v2 domain.
/// The supplied selected identities, hashes and memberships are not qualified.
pub fn encode_synthetic_tool_v2(
    input: SyntheticToolV2<'_>,
) -> Result<SyntheticToolV2Bytes, EncodeV2Error> {
    if input.target != "26.3/777/5023" {
        return Err(EncodeV2Error::Target);
    }
    if !matches!(input.role, ItemRole::WoodenPickaxe | ItemRole::StonePickaxe)
        || input.item_key != input.role.key()
    {
        return Err(EncodeV2Error::Role);
    }
    if !valid_speed(input.default_speed_bits) {
        return Err(EncodeV2Error::Speed);
    }
    if input.damage_per_block > i32::MAX as u32 {
        return Err(EncodeV2Error::Damage);
    }
    if input.rules.len() > MAX_V2_RULES {
        return Err(EncodeV2Error::Limit);
    }
    if let Some(selected) = input.selected_blocks {
        validate_selected(selected)?;
    }
    for rule in input.rules {
        validate_rule(rule, input.selected_blocks)?;
    }

    let mut out = SyntheticToolV2Bytes {
        bytes: [0; MAX_V2_BYTES],
        length: 0,
    };
    out.append(b"ironleaf-synthetic-tool-rules-v2\0{\"target\":\"26.3/777/5023\",\"item_key\":")?;
    out.string(input.item_key)?;
    out.append(b",\"default_speed_bits\":")?;
    out.string(&format!("{:08x}", input.default_speed_bits))?;
    out.append(b",\"damage_per_block\":")?;
    out.integer(input.damage_per_block as i32)?;
    out.append(if input.can_destroy_in_creative {
        b",\"creative\":true,\"selected\":"
    } else {
        b",\"creative\":false,\"selected\":"
    })?;
    match input.selected_blocks {
        None => out.append(b"null")?,
        Some(rows) => {
            out.append(b"[")?;
            for (i, row) in rows.iter().enumerate() {
                if i > 0 {
                    out.append(b",")?;
                }
                out.append(b"{\"key\":")?;
                out.string(row.key)?;
                out.append(b",\"id\":")?;
                out.integer(row.id)?;
                out.append(b"}")?;
            }
            out.append(b"]")?;
        }
    }
    out.append(b",\"rules\":[")?;
    for (i, rule) in input.rules.iter().enumerate() {
        if i > 0 {
            out.append(b",")?;
        }
        match rule.selector {
            SelectorV2::Tag { key } => {
                out.append(b"{\"selector\":{\"kind\":\"tag\",\"key\":")?;
                out.string(key)?;
                out.append(b"}")?;
            }
            SelectorV2::Direct(DirectClaim::Unobserved) => out.append(
                b"{\"selector\":{\"kind\":\"direct\",\"status\":\"unobserved\",\"tag\":null}",
            )?,
            SelectorV2::Direct(DirectClaim::Unsupported) => out.append(
                b"{\"selector\":{\"kind\":\"direct\",\"status\":\"unsupported\",\"tag\":null}",
            )?,
            SelectorV2::Direct(DirectClaim::Observed {
                entries,
                reference_sha256,
            }) => {
                out.append(b"{\"selector\":{\"kind\":\"direct\",\"status\":\"observed\",\"tag\":null,\"reference_sha256\":")?;
                out.hash(reference_sha256)?;
                out.append(b",\"entries\":[")?;
                for (j, entry) in entries.iter().enumerate() {
                    if j > 0 {
                        out.append(b",")?;
                    }
                    out.append(b"{\"holder\":\"reference\",\"binding\":\"bound\",\"key\":")?;
                    out.string(entry.key)?;
                    out.append(b",\"id\":")?;
                    out.integer(entry.id)?;
                    out.append(b",\"reverse_key\":")?;
                    out.string(entry.reverse_key)?;
                    out.append(b",\"reverse_id\":")?;
                    out.integer(entry.reverse_id)?;
                    out.append(b"}")?;
                }
                out.append(b"]}")?;
            }
        }
        out.append(b",\"memberships\":[")?;
        for (j, member) in rule.memberships.iter().enumerate() {
            if j > 0 {
                out.append(b",")?;
            }
            out.string(match member.membership {
                Membership::Unknown => "unknown",
                Membership::Member => "member",
                Membership::NotMember => "not-member",
            })?;
        }
        out.append(b"],\"speed\":")?;
        match rule.speed {
            OptionalClaim::Unknown => out.append(b"{\"presence\":\"unknown\",\"bits\":null}")?,
            OptionalClaim::Absent => out.append(b"{\"presence\":\"absent\",\"bits\":null}")?,
            OptionalClaim::Present(bits) => {
                out.append(b"{\"presence\":\"present\",\"bits\":")?;
                out.string(&format!("{bits:08x}"))?;
                out.append(b"}")?;
            }
        }
        out.append(b",\"correct_for_drops\":")?;
        match rule.correct_for_drops {
            OptionalClaim::Unknown => out.append(b"{\"presence\":\"unknown\",\"value\":null}")?,
            OptionalClaim::Absent => out.append(b"{\"presence\":\"absent\",\"value\":null}")?,
            OptionalClaim::Present(true) => {
                out.append(b"{\"presence\":\"present\",\"value\":true}")?
            }
            OptionalClaim::Present(false) => {
                out.append(b"{\"presence\":\"present\",\"value\":false}")?
            }
        }
        out.append(b"}")?;
    }
    out.append(b"]}")?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn members() -> [MembershipClaim; 7] {
        StateRole::ALL.map(|state| MembershipClaim {
            state,
            membership: Membership::Unknown,
        })
    }
    fn selected() -> [SelectedBlockClaim<'static>; 7] {
        StateRole::ALL.map(|role| SelectedBlockClaim {
            role,
            key: role.key(),
            id: role.index() as i32,
        })
    }
    fn item<'a>(rules: &'a [RuleV2<'a>]) -> SyntheticToolV2<'a> {
        SyntheticToolV2 {
            target: "26.3/777/5023",
            role: ItemRole::StonePickaxe,
            item_key: ItemRole::StonePickaxe.key(),
            default_speed_bits: 1.0f32.to_bits(),
            damage_per_block: 1,
            can_destroy_in_creative: false,
            rules,
            selected_blocks: None,
        }
    }
    fn rule<'a>(selector: SelectorV2<'a>, memberships: &'a [MembershipClaim]) -> RuleV2<'a> {
        RuleV2 {
            selector,
            memberships,
            speed: OptionalClaim::Absent,
            correct_for_drops: OptionalClaim::Unknown,
        }
    }
    fn direct(key: &'static str, id: i32) -> DirectBlockClaim<'static> {
        DirectBlockClaim {
            key,
            id,
            reverse_key: key,
            reverse_id: id,
        }
    }

    #[test]
    fn empty_rule_body_has_stable_v2_domain_and_unqualified_status() {
        let result = encode_synthetic_tool_v2(item(&[])).expect("synthetic encoding");
        assert_eq!(result.status(), ToolRuleStatus::SyntheticUnqualified);
        assert_eq!(result.canonical_bytes(), b"ironleaf-synthetic-tool-rules-v2\0{\"target\":\"26.3/777/5023\",\"item_key\":\"minecraft:stone_pickaxe\",\"default_speed_bits\":\"3f800000\",\"damage_per_block\":1,\"creative\":false,\"selected\":null,\"rules\":[]}");
    }

    #[test]
    fn observed_order_and_keyless_direct_are_preserved() {
        let m = members();
        let entries = [direct("minecraft:stone", 2), direct("minecraft:air", 0)];
        let rules = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &entries,
                reference_sha256: None,
            }),
            &m,
        )];
        let out = encode_synthetic_tool_v2(item(&rules)).expect("encode");
        let text = std::str::from_utf8(out.canonical_bytes()).expect("ascii");
        assert!(text.contains(
            "\"kind\":\"direct\",\"status\":\"observed\",\"tag\":null,\"reference_sha256\":null"
        ));
        assert!(text.find("\"key\":\"minecraft:stone\"") < text.find("\"key\":\"minecraft:air\""));
        assert!(!text.contains("selector_key"));
    }

    #[test]
    fn empty_unobserved_and_unsupported_are_distinct() {
        let m = members();
        let empty = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &[],
                reference_sha256: None,
            }),
            &m,
        )];
        let unknown = [rule(SelectorV2::Direct(DirectClaim::Unobserved), &m)];
        let unsupported = [rule(SelectorV2::Direct(DirectClaim::Unsupported), &m)];
        let a = encode_synthetic_tool_v2(item(&empty)).expect("empty");
        let b = encode_synthetic_tool_v2(item(&unknown)).expect("unknown");
        let c = encode_synthetic_tool_v2(item(&unsupported)).expect("unsupported");
        assert_ne!(a.canonical_bytes(), b.canonical_bytes());
        assert_ne!(b.canonical_bytes(), c.canonical_bytes());
        assert!(
            std::str::from_utf8(a.canonical_bytes())
                .unwrap()
                .contains("\"entries\":[]")
        );
    }

    #[test]
    fn direct_alias_reverse_and_conflicting_selected_claims_refuse() {
        let mut m = members();
        m[2].membership = Membership::Member;
        let targets = selected();
        let entries = [direct("minecraft:stone", 2)];
        let rules = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &entries,
                reference_sha256: None,
            }),
            &m,
        )];
        let mut input = item(&rules);
        input.selected_blocks = Some(&targets);
        assert!(encode_synthetic_tool_v2(input).is_ok());
        let mut bad = entries;
        bad[0].reverse_id = 7;
        let bad_rules = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &bad,
                reference_sha256: None,
            }),
            &m,
        )];
        assert_eq!(
            encode_synthetic_tool_v2(item(&bad_rules)).err(),
            Some(EncodeV2Error::DirectIdentity)
        );
        let dup = [entries[0], entries[0]];
        let dup_rules = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &dup,
                reference_sha256: None,
            }),
            &m,
        )];
        assert_eq!(
            encode_synthetic_tool_v2(item(&dup_rules)).err(),
            Some(EncodeV2Error::DirectAlias)
        );
        let conflict = [direct("minecraft:stone", 42)];
        let conflict_rules = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &conflict,
                reference_sha256: None,
            }),
            &m,
        )];
        let mut input = item(&conflict_rules);
        input.selected_blocks = Some(&targets);
        assert_eq!(
            encode_synthetic_tool_v2(input).err(),
            Some(EncodeV2Error::CrossIdentity)
        );
        m[2].membership = Membership::NotMember;
        let mismatch_rules = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &entries,
                reference_sha256: None,
            }),
            &m,
        )];
        let mut input = item(&mismatch_rules);
        input.selected_blocks = Some(&targets);
        assert_eq!(
            encode_synthetic_tool_v2(input).err(),
            Some(EncodeV2Error::MembershipConflict)
        );
    }

    #[test]
    fn bounded_claims_and_malformed_keys_refuse() {
        let mut m = members();
        m.swap(0, 1);
        let bad_order = [rule(
            SelectorV2::Tag {
                key: "minecraft:mineable/pickaxe",
            },
            &m,
        )];
        assert_eq!(
            encode_synthetic_tool_v2(item(&bad_order)).err(),
            Some(EncodeV2Error::MembershipOrder)
        );
        let m = members();
        let bad_key = [rule(
            SelectorV2::Tag {
                key: "minecraft:bad:extra",
            },
            &m,
        )];
        assert_eq!(
            encode_synthetic_tool_v2(item(&bad_key)).err(),
            Some(EncodeV2Error::Key)
        );
        let oversized = [direct("synthetic:block", 1); MAX_DIRECT_ENTRIES + 1];
        let over = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &oversized,
                reference_sha256: None,
            }),
            &m,
        )];
        assert_eq!(
            encode_synthetic_tool_v2(item(&over)).err(),
            Some(EncodeV2Error::Limit)
        );
        let over_rules = [rule(SelectorV2::Direct(DirectClaim::Unobserved), &m); MAX_V2_RULES + 1];
        assert_eq!(
            encode_synthetic_tool_v2(item(&over_rules)).err(),
            Some(EncodeV2Error::Limit)
        );
        let mut input = item(&[]);
        input.default_speed_bits = f32::NAN.to_bits();
        assert_eq!(
            encode_synthetic_tool_v2(input).err(),
            Some(EncodeV2Error::Speed)
        );
    }
}
