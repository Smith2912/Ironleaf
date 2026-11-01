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

/// The variant describes caller claims only. No value authenticates an origin.
#[derive(Debug, Clone, Copy)]
pub enum DirectProvenance {
    Unobserved,
    /// Claims the v2 schema's untrusted-child, block-registry, post-update,
    /// all-direct-holders context. The hash is also just a caller claim.
    UntrustedChildBlockPostUpdateAll {
        reference_sha256: [u8; 32],
    },
}

/// A caller-supplied reference-artifact hash is a claim, not authentication.
#[derive(Debug, Clone, Copy)]
pub enum DirectClaim<'a> {
    Unobserved,
    Unsupported,
    Observed {
        entries: &'a [DirectBlockClaim<'a>],
        provenance: DirectProvenance,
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
pub struct ToolResultClaim {
    pub state: StateRole,
    pub speed_bits: u32,
    pub correct_for_drops: bool,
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
    /// Caller-supplied finite results; omitted means unobserved, never derived.
    pub results: Option<&'a [ToolResultClaim]>,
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
    UnobservedSelector,
    ProvenanceClaim,
    UnobservedRule,
    ResultMismatch,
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

fn state_role_name(role: StateRole) -> &'static str {
    match role {
        StateRole::Air => "air",
        StateRole::Log => "log",
        StateRole::Stone => "stone",
        StateRole::Cobblestone => "cobblestone",
        StateRole::Planks => "planks",
        StateRole::CraftingTable => "crafting_table",
        StateRole::ProtectedBedrock => "protected_bedrock",
    }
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
    if let Some(results) = input.results {
        if results.len() != StateRole::ALL.len()
            || results
                .iter()
                .zip(StateRole::ALL)
                .any(|(row, role)| row.state != role || !valid_speed(row.speed_bits))
        {
            return Err(EncodeV2Error::ResultMismatch);
        }
    }

    let mut out = SyntheticToolV2Bytes {
        bytes: [0; MAX_V2_BYTES],
        length: 0,
    };
    out.append(b"ironleaf-synthetic-tool-rules-v2\0{\"target\":\"26.3/777/5023\",\"item_key\":")?;
    out.string(input.item_key)?;
    out.append(b",\"role\":")?;
    out.string(match input.role {
        ItemRole::WoodenPickaxe => "wooden_pickaxe",
        ItemRole::StonePickaxe => "stone_pickaxe",
        _ => return Err(EncodeV2Error::Role),
    })?;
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
                out.append(b"{\"role\":")?;
                out.string(state_role_name(row.role))?;
                out.append(b",\"key\":")?;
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
                out.append(b"{\"selector\":{\"kind\":\"tag\",\"status\":\"observed\",\"key\":")?;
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
                provenance,
            }) => {
                out.append(b"{\"selector\":{\"kind\":\"direct\",\"status\":\"observed\",\"tag\":null,\"provenance\":")?;
                match provenance {
                    DirectProvenance::Unobserved => out.append(b"{\"status\":\"unobserved\"}")?,
                    DirectProvenance::UntrustedChildBlockPostUpdateAll { reference_sha256 } => {
                        out.append(b"{\"type\":\"untrusted_child_claim\",\"registry\":\"minecraft:block\",\"boundary\":\"post_update\",\"enumeration\":\"all_direct_holders\",\"reference_inner_sha256\":")?;
                        out.hash(Some(reference_sha256))?;
                        out.append(b"}")?;
                    }
                }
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
            out.append(b"{\"role\":")?;
            out.string(state_role_name(member.state))?;
            out.append(b",\"membership\":")?;
            out.string(match member.membership {
                Membership::Unknown => "unknown",
                Membership::Member => "member",
                Membership::NotMember => "not-member",
            })?;
            out.append(b"}")?;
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
    out.append(b"],\"results\":")?;
    match input.results {
        None => out.append(b"null")?,
        Some(results) => {
            out.append(b"[")?;
            for (index, row) in results.iter().enumerate() {
                if index > 0 {
                    out.append(b",")?;
                }
                out.append(b"{\"role\":")?;
                out.string(state_role_name(row.state))?;
                out.append(b",\"speed_bits\":")?;
                out.string(&format!("{:08x}", row.speed_bits))?;
                out.append(if row.correct_for_drops {
                    b",\"correct_for_drops\":true}"
                } else {
                    b",\"correct_for_drops\":false}"
                })?;
            }
            out.append(b"]")?;
        }
    }
    out.append(b"}")?;
    Ok(out)
}

/// Already-parsed caller claims, not a JSON parser or a validated receipt.
/// `Observed` expresses only what the caller says its input contained.
#[derive(Debug, Clone, Copy)]
pub enum ParsedObservation {
    Observed,
    Unobserved,
    Unsupported,
}

#[derive(Debug, Clone, Copy)]
pub enum ParsedHolderKind {
    Reference,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub enum ParsedBinding {
    Bound,
    Unbound,
}

#[derive(Debug, Clone, Copy)]
pub struct ParsedDirectEntry<'a> {
    pub holder: ParsedHolderKind,
    pub binding: ParsedBinding,
    pub key: &'a str,
    pub id: i32,
    pub reverse_key: &'a str,
    pub reverse_id: i32,
}

/// Explicit schema provenance shape; neither variant authenticates an origin.
#[derive(Debug, Clone, Copy)]
pub enum ParsedDirectProvenance {
    UntrustedChildBlockPostUpdateAll { reference_inner_sha256: [u8; 32] },
    OtherOrUnobserved,
}

/// Schema-shaped selector claim. It does not assert provenance, parse bytes,
/// enforce a policy, or establish that the source was an actual receipt.
#[derive(Debug, Clone, Copy)]
pub enum ParsedSelector<'a> {
    Tag {
        status: ParsedObservation,
        key: &'a str,
    },
    Direct {
        status: ParsedObservation,
        tag_absent: bool,
        provenance: ParsedDirectProvenance,
        entries: &'a [ParsedDirectEntry<'a>],
    },
}

#[derive(Debug, Clone, Copy)]
pub struct ParsedRule<'a> {
    pub selector: ParsedSelector<'a>,
    pub memberships: &'a [MembershipClaim],
    pub speed: OptionalClaim<u32>,
    pub correct_for_drops: OptionalClaim<bool>,
}

#[derive(Debug, Clone, Copy)]
pub struct ParsedTool<'a> {
    pub target: &'a str,
    pub role: ItemRole,
    pub item_key: &'a str,
    pub default_speed_bits: u32,
    pub damage_per_block: u32,
    pub can_destroy_in_creative: bool,
    /// Exactly seven explicit identities are required for this adapter.
    pub selected_blocks: &'a [SelectedBlockClaim<'a>],
    /// Caller-supplied comparison value; it is not independently authenticated.
    pub expected_reference_inner_sha256: [u8; 32],
    pub rules: &'a [ParsedRule<'a>],
    pub results: &'a [ToolResultClaim],
}

/// Adapt schema-shaped claims into the separately versioned synthetic encoder.
///
/// INTEROP NOT PROVEN: this does not parse the Python v2 receipt, validate its
/// policy/context/cleanup, compare with the original seven-item v1 stream, or
/// establish source/registry provenance. Hash equality compares only caller
/// claims. Success remains `SyntheticUnqualified` and cannot enable a factory.
pub fn encode_parsed_tool_claim_v2(
    input: ParsedTool<'_>,
) -> Result<SyntheticToolV2Bytes, EncodeV2Error> {
    if input.rules.len() > MAX_V2_RULES {
        return Err(EncodeV2Error::Limit);
    }
    validate_selected(input.selected_blocks)?;
    let mut owned_entries: Vec<Vec<DirectBlockClaim<'_>>> = Vec::with_capacity(input.rules.len());
    for rule in input.rules {
        if rule.memberships.len() != StateRole::ALL.len()
            || rule
                .memberships
                .iter()
                .any(|row| matches!(row.membership, Membership::Unknown))
        {
            return Err(EncodeV2Error::MembershipOrder);
        }
        if matches!(rule.speed, OptionalClaim::Unknown)
            || matches!(rule.correct_for_drops, OptionalClaim::Unknown)
        {
            return Err(EncodeV2Error::UnobservedRule);
        }
        let mut entries = Vec::new();
        match rule.selector {
            ParsedSelector::Tag {
                status: ParsedObservation::Observed,
                ..
            } => {}
            ParsedSelector::Direct {
                status: ParsedObservation::Observed,
                tag_absent: true,
                provenance:
                    ParsedDirectProvenance::UntrustedChildBlockPostUpdateAll {
                        reference_inner_sha256: hash,
                    },
                entries: parsed,
            } => {
                if hash != input.expected_reference_inner_sha256 {
                    return Err(EncodeV2Error::ProvenanceClaim);
                }
                if parsed.len() > MAX_DIRECT_ENTRIES {
                    return Err(EncodeV2Error::Limit);
                }
                for entry in parsed {
                    if !matches!(entry.holder, ParsedHolderKind::Reference)
                        || !matches!(entry.binding, ParsedBinding::Bound)
                    {
                        return Err(EncodeV2Error::DirectIdentity);
                    }
                    entries.push(DirectBlockClaim {
                        key: entry.key,
                        id: entry.id,
                        reverse_key: entry.reverse_key,
                        reverse_id: entry.reverse_id,
                    });
                }
            }
            _ => return Err(EncodeV2Error::UnobservedSelector),
        }
        owned_entries.push(entries);
    }
    let mut rules = Vec::with_capacity(input.rules.len());
    for (rule, entries) in input.rules.iter().zip(&owned_entries) {
        let selector = match rule.selector {
            ParsedSelector::Tag { key, .. } => SelectorV2::Tag { key },
            ParsedSelector::Direct {
                provenance:
                    ParsedDirectProvenance::UntrustedChildBlockPostUpdateAll {
                        reference_inner_sha256,
                    },
                ..
            } => SelectorV2::Direct(DirectClaim::Observed {
                entries,
                provenance: DirectProvenance::UntrustedChildBlockPostUpdateAll {
                    reference_sha256: reference_inner_sha256,
                },
            }),
            ParsedSelector::Direct { .. } => return Err(EncodeV2Error::ProvenanceClaim),
        };
        rules.push(RuleV2 {
            selector,
            memberships: rule.memberships,
            speed: rule.speed,
            correct_for_drops: rule.correct_for_drops,
        });
    }
    if input.results.len() != StateRole::ALL.len() {
        return Err(EncodeV2Error::ResultMismatch);
    }
    for (index, (result, role)) in input.results.iter().zip(StateRole::ALL).enumerate() {
        if result.state != role {
            return Err(EncodeV2Error::ResultMismatch);
        }
        let mut speed = input.default_speed_bits;
        let mut drops = false;
        let (mut speed_found, mut drop_found) = (false, false);
        for rule in input.rules {
            if matches!(rule.memberships[index].membership, Membership::Member) {
                if !speed_found {
                    if let OptionalClaim::Present(value) = rule.speed {
                        speed = value;
                        speed_found = true;
                    }
                }
                if !drop_found {
                    if let OptionalClaim::Present(value) = rule.correct_for_drops {
                        drops = value;
                        drop_found = true;
                    }
                }
            }
        }
        if result.speed_bits != speed || result.correct_for_drops != drops {
            return Err(EncodeV2Error::ResultMismatch);
        }
    }
    encode_synthetic_tool_v2(SyntheticToolV2 {
        target: input.target,
        role: input.role,
        item_key: input.item_key,
        default_speed_bits: input.default_speed_bits,
        damage_per_block: input.damage_per_block,
        can_destroy_in_creative: input.can_destroy_in_creative,
        rules: &rules,
        selected_blocks: Some(input.selected_blocks),
        results: Some(input.results),
    })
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
            results: None,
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

    fn parsed_input<'a>(
        rules: &'a [ParsedRule<'a>],
        targets: &'a [SelectedBlockClaim<'a>],
        hash: [u8; 32],
    ) -> ParsedTool<'a> {
        ParsedTool {
            target: "26.3/777/5023",
            role: ItemRole::WoodenPickaxe,
            item_key: ItemRole::WoodenPickaxe.key(),
            default_speed_bits: 1.0f32.to_bits(),
            damage_per_block: 1,
            can_destroy_in_creative: false,
            selected_blocks: targets,
            expected_reference_inner_sha256: hash,
            rules,
            results: &[],
        }
    }

    fn parsed_rule<'a>(
        selector: ParsedSelector<'a>,
        memberships: &'a [MembershipClaim],
    ) -> ParsedRule<'a> {
        ParsedRule {
            selector,
            memberships,
            speed: OptionalClaim::Absent,
            correct_for_drops: OptionalClaim::Present(true),
        }
    }

    #[test]
    fn empty_rule_body_has_stable_v2_domain_and_unqualified_status() -> Result<(), String> {
        let result = encode_synthetic_tool_v2(item(&[])).map_err(|e| format!("{e:?}"))?;
        assert_eq!(result.status(), ToolRuleStatus::SyntheticUnqualified);
        assert_eq!(result.canonical_bytes(), b"ironleaf-synthetic-tool-rules-v2\0{\"target\":\"26.3/777/5023\",\"item_key\":\"minecraft:stone_pickaxe\",\"role\":\"stone_pickaxe\",\"default_speed_bits\":\"3f800000\",\"damage_per_block\":1,\"creative\":false,\"selected\":null,\"rules\":[],\"results\":null}");
        Ok(())
    }

    #[test]
    fn observed_order_and_keyless_direct_are_preserved() -> Result<(), String> {
        let m = members();
        let entries = [direct("minecraft:stone", 2), direct("minecraft:air", 0)];
        let rules = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &entries,
                provenance: DirectProvenance::Unobserved,
            }),
            &m,
        )];
        let out = encode_synthetic_tool_v2(item(&rules)).map_err(|e| format!("{e:?}"))?;
        let text = std::str::from_utf8(out.canonical_bytes()).map_err(|e| e.to_string())?;
        assert!(text.contains(
            "\"kind\":\"direct\",\"status\":\"observed\",\"tag\":null,\"provenance\":{\"status\":\"unobserved\"}"
        ));
        assert!(text.find("\"key\":\"minecraft:stone\"") < text.find("\"key\":\"minecraft:air\""));
        assert!(!text.contains("selector_key"));
        Ok(())
    }

    #[test]
    fn empty_unobserved_and_unsupported_are_distinct() -> Result<(), String> {
        let m = members();
        let empty = [rule(
            SelectorV2::Direct(DirectClaim::Observed {
                entries: &[],
                provenance: DirectProvenance::Unobserved,
            }),
            &m,
        )];
        let unknown = [rule(SelectorV2::Direct(DirectClaim::Unobserved), &m)];
        let unsupported = [rule(SelectorV2::Direct(DirectClaim::Unsupported), &m)];
        let a = encode_synthetic_tool_v2(item(&empty)).map_err(|e| format!("{e:?}"))?;
        let b = encode_synthetic_tool_v2(item(&unknown)).map_err(|e| format!("{e:?}"))?;
        let c = encode_synthetic_tool_v2(item(&unsupported)).map_err(|e| format!("{e:?}"))?;
        assert_ne!(a.canonical_bytes(), b.canonical_bytes());
        assert_ne!(b.canonical_bytes(), c.canonical_bytes());
        assert!(
            std::str::from_utf8(a.canonical_bytes())
                .map_err(|e| e.to_string())?
                .contains("\"entries\":[]")
        );
        Ok(())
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
                provenance: DirectProvenance::Unobserved,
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
                provenance: DirectProvenance::Unobserved,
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
                provenance: DirectProvenance::Unobserved,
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
                provenance: DirectProvenance::Unobserved,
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
                provenance: DirectProvenance::Unobserved,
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
                provenance: DirectProvenance::Unobserved,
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

    #[test]
    fn parsed_adapter_rejects_unobserved_and_unknown_claims() {
        let targets = selected();
        let mut memberships = members();
        let parsed = [parsed_rule(
            ParsedSelector::Direct {
                status: ParsedObservation::Unobserved,
                tag_absent: true,
                provenance: ParsedDirectProvenance::OtherOrUnobserved,
                entries: &[],
            },
            &memberships,
        )];
        assert_eq!(
            encode_parsed_tool_claim_v2(parsed_input(&parsed, &targets, [0xaa; 32])).err(),
            Some(EncodeV2Error::MembershipOrder)
        );
        for member in &mut memberships {
            member.membership = Membership::NotMember;
        }
        let parsed = [parsed_rule(
            ParsedSelector::Direct {
                status: ParsedObservation::Unobserved,
                tag_absent: true,
                provenance: ParsedDirectProvenance::OtherOrUnobserved,
                entries: &[],
            },
            &memberships,
        )];
        assert_eq!(
            encode_parsed_tool_claim_v2(parsed_input(&parsed, &targets, [0xaa; 32])).err(),
            Some(EncodeV2Error::UnobservedSelector)
        );
    }

    #[test]
    fn parsed_adapter_refuses_wrong_hash_unbound_and_direct_membership() {
        let targets = selected();
        let mut memberships = members();
        for member in &mut memberships {
            member.membership = Membership::NotMember;
        }
        memberships[2].membership = Membership::Member;
        let mut entries = [ParsedDirectEntry {
            holder: ParsedHolderKind::Reference,
            binding: ParsedBinding::Bound,
            key: "minecraft:stone",
            id: 2,
            reverse_key: "minecraft:stone",
            reverse_id: 2,
        }];
        let rules = [parsed_rule(
            ParsedSelector::Direct {
                status: ParsedObservation::Observed,
                tag_absent: true,
                provenance: ParsedDirectProvenance::UntrustedChildBlockPostUpdateAll {
                    reference_inner_sha256: [0xaa; 32],
                },
                entries: &entries,
            },
            &memberships,
        )];
        assert_eq!(
            encode_parsed_tool_claim_v2(parsed_input(&rules, &targets, [0xbb; 32])).err(),
            Some(EncodeV2Error::ProvenanceClaim)
        );
        entries[0].binding = ParsedBinding::Unbound;
        let rules = [parsed_rule(
            ParsedSelector::Direct {
                status: ParsedObservation::Observed,
                tag_absent: true,
                provenance: ParsedDirectProvenance::UntrustedChildBlockPostUpdateAll {
                    reference_inner_sha256: [0xaa; 32],
                },
                entries: &entries,
            },
            &memberships,
        )];
        assert_eq!(
            encode_parsed_tool_claim_v2(parsed_input(&rules, &targets, [0xaa; 32])).err(),
            Some(EncodeV2Error::DirectIdentity)
        );
    }

    /// The adjacent fixture is separately checked by the Python script against
    /// the actual v2 parser. It remains invented and never conveys authority.
    #[test]
    fn parsed_synthetic_receipt_fixture_converts_without_inference() -> Result<(), String> {
        let text = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/synthetic_receipt_v2_direct.txt"
        ));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 42);
        fn field<'a>(line: &'a str, name: &str) -> Result<&'a str, String> {
            let (key, value) = line
                .split_once('|')
                .ok_or_else(|| "fixture field".to_string())?;
            assert_eq!(key, name);
            Ok(value)
        }
        fn state(name: &str) -> Result<StateRole, String> {
            StateRole::ALL
                .into_iter()
                .find(|role| state_role_name(*role) == name)
                .ok_or_else(|| "fixture state role".to_string())
        }
        fn boolean(value: &str) -> Result<bool, String> {
            match value {
                "true" => Ok(true),
                "false" => Ok(false),
                _ => Err("fixture boolean".to_string()),
            }
        }
        fn observed(value: &str) -> Result<ParsedObservation, String> {
            match value {
                "observed" => Ok(ParsedObservation::Observed),
                "unobserved" => Ok(ParsedObservation::Unobserved),
                "unsupported" => Ok(ParsedObservation::Unsupported),
                _ => Err("fixture observation".to_string()),
            }
        }
        fn optional_speed(fields: &[&str], index: &str) -> Result<OptionalClaim<u32>, String> {
            assert_eq!((fields[0], fields[1]), ("speed", index));
            match fields[2] {
                "present" if fields.len() == 4 => Ok(OptionalClaim::Present(
                    u32::from_str_radix(fields[3], 16).map_err(|e| e.to_string())?,
                )),
                "absent" if fields.len() == 3 => Ok(OptionalClaim::Absent),
                "unobserved" if fields.len() == 3 => Ok(OptionalClaim::Unknown),
                _ => Err("fixture speed".to_string()),
            }
        }
        fn optional_drops(fields: &[&str], index: &str) -> Result<OptionalClaim<bool>, String> {
            assert_eq!((fields[0], fields[1]), ("drops", index));
            match fields[2] {
                "present" if fields.len() == 4 => Ok(OptionalClaim::Present(boolean(fields[3])?)),
                "absent" if fields.len() == 3 => Ok(OptionalClaim::Absent),
                "unobserved" if fields.len() == 3 => Ok(OptionalClaim::Unknown),
                _ => Err("fixture drops".to_string()),
            }
        }
        let target = field(lines[0], "target")?;
        let item_role = match field(lines[1], "role")? {
            "wooden_pickaxe" => ItemRole::WoodenPickaxe,
            "stone_pickaxe" => ItemRole::StonePickaxe,
            _ => return Err("fixture item role".to_string()),
        };
        let item_key = field(lines[2], "item_key")?;
        let default_speed_bits = u32::from_str_radix(field(lines[3], "default_speed_bits")?, 16)
            .map_err(|e| e.to_string())?;
        let damage_per_block = field(lines[4], "damage_per_block")?
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())?;
        let creative = boolean(field(lines[5], "creative")?)?;
        let mut selected_claims = Vec::new();
        for (i, role) in StateRole::ALL.into_iter().enumerate() {
            let fields: Vec<_> = lines[6 + i].split('|').collect();
            assert_eq!(fields.len(), 4);
            assert_eq!((fields[0], state(fields[1])?), ("selected", role));
            selected_claims.push(SelectedBlockClaim {
                role,
                key: fields[2],
                id: fields[3]
                    .parse()
                    .map_err(|e: std::num::ParseIntError| e.to_string())?,
            });
        }
        let tag: Vec<_> = lines[13].split('|').collect();
        assert_eq!(&tag[..3], &["rule", "0", "tag"]);
        let tag_status = observed(tag[3])?;
        let mut tag_memberships = Vec::new();
        for (i, role) in StateRole::ALL.into_iter().enumerate() {
            let fields: Vec<_> = lines[14 + i].split('|').collect();
            assert_eq!(
                (fields[0], fields[1], state(fields[2])?),
                ("membership", "0", role)
            );
            tag_memberships.push(MembershipClaim {
                state: role,
                membership: if boolean(fields[3])? {
                    Membership::Member
                } else {
                    Membership::NotMember
                },
            });
        }
        let speed: Vec<_> = lines[21].split('|').collect();
        let tag_speed = optional_speed(&speed, "0")?;
        let tag_drops: Vec<_> = lines[22].split('|').collect();
        let tag_drops = optional_drops(&tag_drops, "0")?;
        let direct: Vec<_> = lines[23].split('|').collect();
        assert_eq!(&direct[..3], &["rule", "1", "direct"]);
        let direct_status = observed(direct[3])?;
        let tag_absent = match direct[4] {
            "absent" => true,
            _ => false,
        };
        let provenance: Vec<_> = lines[24].split('|').collect();
        assert_eq!(
            &provenance[..6],
            &[
                "provenance",
                "1",
                "untrusted_child_claim",
                "minecraft:block",
                "post_update",
                "all_direct_holders"
            ]
        );
        assert_eq!(provenance[6].len(), 64);
        let mut reference = [0u8; 32];
        for (i, pair) in provenance[6].as_bytes().chunks_exact(2).enumerate() {
            reference[i] =
                u8::from_str_radix(std::str::from_utf8(pair).map_err(|e| e.to_string())?, 16)
                    .map_err(|e| e.to_string())?;
        }
        let entry: Vec<_> = lines[25].split('|').collect();
        assert_eq!(&entry[..4], &["entry", "1", "reference", "bound"]);
        let entries = [ParsedDirectEntry {
            holder: ParsedHolderKind::Reference,
            binding: ParsedBinding::Bound,
            key: entry[4],
            id: entry[5]
                .parse()
                .map_err(|e: std::num::ParseIntError| e.to_string())?,
            reverse_key: entry[6],
            reverse_id: entry[7]
                .parse()
                .map_err(|e: std::num::ParseIntError| e.to_string())?,
        }];
        let mut memberships = Vec::new();
        for (i, role) in StateRole::ALL.into_iter().enumerate() {
            let fields: Vec<_> = lines[26 + i].split('|').collect();
            assert_eq!(
                (fields[0], fields[1], state(fields[2])?),
                ("membership", "1", role)
            );
            memberships.push(MembershipClaim {
                state: role,
                membership: if boolean(fields[3])? {
                    Membership::Member
                } else {
                    Membership::NotMember
                },
            });
        }
        let direct_speed: Vec<_> = lines[33].split('|').collect();
        let direct_speed = optional_speed(&direct_speed, "1")?;
        let drops: Vec<_> = lines[34].split('|').collect();
        let direct_drops = optional_drops(&drops, "1")?;
        let rules = [
            ParsedRule {
                selector: ParsedSelector::Tag {
                    status: tag_status,
                    key: tag[4],
                },
                memberships: &tag_memberships,
                speed: tag_speed,
                correct_for_drops: tag_drops,
            },
            ParsedRule {
                selector: ParsedSelector::Direct {
                    status: direct_status,
                    tag_absent,
                    provenance: ParsedDirectProvenance::UntrustedChildBlockPostUpdateAll {
                        reference_inner_sha256: reference,
                    },
                    entries: &entries,
                },
                memberships: &memberships,
                speed: direct_speed,
                correct_for_drops: direct_drops,
            },
        ];
        let mut results = Vec::new();
        for (i, role) in StateRole::ALL.into_iter().enumerate() {
            let fields: Vec<_> = lines[35 + i].split('|').collect();
            assert_eq!((fields[0], state(fields[1])?), ("result", role));
            results.push(ToolResultClaim {
                state: role,
                speed_bits: u32::from_str_radix(fields[2], 16).map_err(|e| e.to_string())?,
                correct_for_drops: boolean(fields[3])?,
            });
        }
        let input = ParsedTool {
            target,
            role: item_role,
            item_key,
            default_speed_bits,
            damage_per_block,
            can_destroy_in_creative: creative,
            selected_blocks: &selected_claims,
            expected_reference_inner_sha256: reference,
            rules: &rules,
            results: &results,
        };
        let encoded = encode_parsed_tool_claim_v2(input).map_err(|e| format!("{e:?}"))?;
        assert_eq!(encoded.status(), ToolRuleStatus::SyntheticUnqualified);
        let bytes = std::str::from_utf8(encoded.canonical_bytes()).map_err(|e| e.to_string())?;
        let tag_position = bytes
            .find(&format!(
                "\"kind\":\"tag\",\"status\":\"observed\",\"key\":\"{}\"",
                tag[4]
            ))
            .ok_or_else(|| "missing encoded tag".to_string())?;
        let direct_position = bytes
            .find("\"kind\":\"direct\",\"status\":\"observed\",\"tag\":null")
            .ok_or_else(|| "missing encoded direct selector".to_string())?;
        assert!(tag_position < direct_position);
        let tag_bytes = &bytes[tag_position..direct_position];
        let direct_bytes = &bytes[direct_position..];
        for (index, role) in StateRole::ALL.into_iter().enumerate() {
            let selected = &selected_claims[index];
            assert!(bytes.contains(&format!(
                "{{\"role\":\"{}\",\"key\":\"{}\",\"id\":{}}}",
                state_role_name(role),
                selected.key,
                selected.id
            )));
            for (rule_bytes, row) in [
                (tag_bytes, tag_memberships[index]),
                (direct_bytes, memberships[index]),
            ] {
                let membership = match row.membership {
                    Membership::Unknown => "unknown",
                    Membership::Member => "member",
                    Membership::NotMember => "not-member",
                };
                assert!(rule_bytes.contains(&format!(
                    "{{\"role\":\"{}\",\"membership\":\"{}\"}}",
                    state_role_name(role),
                    membership
                )));
            }
            let result = results[index];
            assert!(bytes.contains(&format!(
                "{{\"role\":\"{}\",\"speed_bits\":\"{:08x}\",\"correct_for_drops\":{}}}",
                state_role_name(role),
                result.speed_bits,
                result.correct_for_drops
            )));
        }
        assert!(bytes.contains(provenance[6]));
        assert!(bytes.contains(&format!(
            "\"key\":\"{}\",\"id\":{},\"reverse_key\":\"{}\",\"reverse_id\":{}",
            entry[4], entry[5], entry[6], entry[7]
        )));
        assert!(bytes.contains("\"speed\":{\"presence\":\"present\",\"bits\":\"40000000\"}"));
        assert!(bytes.contains("{\"role\":\"stone\",\"membership\":\"member\"}"));
        assert!(bytes.contains("\"speed\":{\"presence\":\"absent\",\"bits\":null}"));
        assert!(bytes.contains("\"correct_for_drops\":{\"presence\":\"present\",\"value\":true}"));
        assert!(bytes.contains("\"correct_for_drops\":{\"presence\":\"absent\",\"value\":null}"));
        let mut wrong_results = results.clone();
        wrong_results[2].correct_for_drops = false;
        let wrong = ParsedTool {
            results: &wrong_results,
            ..input
        };
        assert_eq!(
            encode_parsed_tool_claim_v2(wrong).err(),
            Some(EncodeV2Error::ResultMismatch)
        );
        let mut unknown_rule = rules;
        unknown_rule[0].speed = OptionalClaim::Unknown;
        let unknown = ParsedTool {
            rules: &unknown_rule,
            ..input
        };
        assert_eq!(
            encode_parsed_tool_claim_v2(unknown).err(),
            Some(EncodeV2Error::UnobservedRule)
        );
        let mut unsupported_rule = rules;
        unsupported_rule[1].selector = ParsedSelector::Direct {
            status: ParsedObservation::Unsupported,
            tag_absent: true,
            provenance: ParsedDirectProvenance::OtherOrUnobserved,
            entries: &[],
        };
        let unsupported = ParsedTool {
            rules: &unsupported_rule,
            ..input
        };
        assert_eq!(
            encode_parsed_tool_claim_v2(unsupported).err(),
            Some(EncodeV2Error::UnobservedSelector)
        );
        let mut tagged_direct = rules;
        tagged_direct[1].selector = ParsedSelector::Direct {
            status: ParsedObservation::Observed,
            tag_absent: false,
            provenance: ParsedDirectProvenance::UntrustedChildBlockPostUpdateAll {
                reference_inner_sha256: reference,
            },
            entries: &entries,
        };
        let forged_tag = ParsedTool {
            rules: &tagged_direct,
            ..input
        };
        assert_eq!(
            encode_parsed_tool_claim_v2(forged_tag).err(),
            Some(EncodeV2Error::UnobservedSelector)
        );
        Ok(())
    }
}
