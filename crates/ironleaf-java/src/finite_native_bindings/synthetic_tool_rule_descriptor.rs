//! Original bounded encoding of synthetic tool-rule claims. No rule resolver,
//! parser, hash, effective fact qualification or native authority is provided.
use super::synthetic_baseline_descriptor::SemanticValue;
use super::{ITEM_COUNT, ItemRole, StateRole};

pub const MAX_TOOL_RULE_BYTES: usize = 32768;
#[derive(Debug, Clone, Copy)]
pub enum OptionalClaim<T> {
    Unknown,
    Absent,
    Present(T),
}
#[derive(Debug, Clone, Copy)]
pub enum Membership {
    Unknown,
    Member,
    NotMember,
}
#[derive(Debug, Clone, Copy)]
pub struct MembershipClaim {
    pub state: StateRole,
    pub membership: Membership,
}
#[derive(Debug, Clone, Copy)]
pub enum SelectorKind {
    Tag,
    Direct,
}
#[derive(Debug, Clone, Copy)]
pub struct RuleClaim<'a> {
    pub selector_kind: SelectorKind,
    pub selector_key: &'a str,
    pub memberships: &'a [MembershipClaim],
    pub speed: OptionalClaim<u32>,
    pub correct_for_drops: OptionalClaim<bool>,
}
#[derive(Debug, Clone, Copy)]
pub struct ToolBody<'a> {
    pub rules: &'a [RuleClaim<'a>],
    pub default_speed_bits: u32,
    pub damage_per_block: u32,
    pub can_destroy_in_creative: bool,
}
#[derive(Debug, Clone, Copy)]
pub struct ToolItemClaim<'a> {
    pub role: ItemRole,
    pub item_key: &'a str,
    pub tool: OptionalClaim<ToolBody<'a>>,
    pub accounting_version: &'a str,
    pub accounting_semantics: SemanticValue<'a>,
}
#[derive(Debug, Clone, Copy)]
pub struct SyntheticToolRuleInput<'a> {
    pub target: &'a str,
    pub items: &'a [ToolItemClaim<'a>],
    pub observed_damage_id: Option<i32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolEncodeError {
    Target,
    Count,
    RoleOrder,
    ItemKey,
    SelectorKey,
    MembershipOrder,
    Speed,
    Damage,
    Limit,
    String,
    Integer,
    Depth,
    DuplicateKey,
    Capacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolRuleStatus {
    SyntheticUnqualified,
}
#[derive(Debug)]
pub struct SyntheticToolRuleBytes {
    bytes: [u8; MAX_TOOL_RULE_BYTES],
    length: usize,
}

fn positive_speed(bits: u32) -> Result<(), ToolEncodeError> {
    let value = f32::from_bits(bits);
    if !value.is_finite() || value <= 0.0 {
        return Err(ToolEncodeError::Speed);
    }
    Ok(())
}
fn state_index(state: StateRole) -> usize {
    match state {
        StateRole::Air => 0,
        StateRole::Log => 1,
        StateRole::Stone => 2,
        StateRole::Cobblestone => 3,
        StateRole::Planks => 4,
        StateRole::CraftingTable => 5,
        StateRole::ProtectedBedrock => 6,
    }
}
impl SyntheticToolRuleBytes {
    fn boolean(&mut self, value: bool) -> Result<(), ToolEncodeError> {
        self.append(if value { b"true" } else { b"false" })
    }
    fn optional_bool(&mut self, value: OptionalClaim<bool>) -> Result<(), ToolEncodeError> {
        self.append(b"{\"presence\":")?;
        self.string(
            match value {
                OptionalClaim::Unknown => "unknown",
                OptionalClaim::Absent => "absent",
                OptionalClaim::Present(_) => "present",
            },
            256,
            false,
        )?;
        self.append(b",\"value\":")?;
        match value {
            OptionalClaim::Present(v) => self.boolean(v)?,
            _ => self.append(b"null")?,
        };
        self.append(b"}")
    }
    fn optional_speed(&mut self, value: OptionalClaim<u32>) -> Result<(), ToolEncodeError> {
        self.append(b"{\"f32_bits\":")?;
        match value {
            OptionalClaim::Present(v) => {
                positive_speed(v)?;
                self.string(&format!("{v:08x}"), 8, true)?;
            }
            _ => self.append(b"null")?,
        };
        self.append(b",\"presence\":")?;
        self.string(
            match value {
                OptionalClaim::Unknown => "unknown",
                OptionalClaim::Absent => "absent",
                OptionalClaim::Present(_) => "present",
            },
            256,
            false,
        )?;
        self.append(b"}")
    }
    fn tool(&mut self, body: ToolBody<'_>) -> Result<(), ToolEncodeError> {
        self.append(b"{\"can_destroy_in_creative\":")?;
        self.boolean(body.can_destroy_in_creative)?;
        self.append(b",\"damage_per_block\":")?;
        self.append(body.damage_per_block.to_string().as_bytes())?;
        self.append(b",\"default_speed_f32_bits\":")?;
        self.string(&format!("{:08x}", body.default_speed_bits), 8, true)?;
        self.append(b",\"rules\":[")?;
        for (i, rule) in body.rules.iter().enumerate() {
            if i != 0 {
                self.append(b",")?;
            }
            self.append(b"{\"correct_for_drops\":")?;
            self.optional_bool(rule.correct_for_drops)?;
            self.append(b",\"memberships\":[")?;
            for (j, member) in rule.memberships.iter().enumerate() {
                if j != 0 {
                    self.append(b",")?;
                }
                self.append(b"{\"block_key\":")?;
                self.string(member.state.key(), 64, true)?;
                self.append(b",\"membership\":")?;
                self.string(
                    match member.membership {
                        Membership::Unknown => "unknown",
                        Membership::Member => "member",
                        Membership::NotMember => "not-member",
                    },
                    256,
                    false,
                )?;
                self.append(b"}")?;
            }
            self.append(b"],\"selector_key\":")?;
            self.string(rule.selector_key, 64, true)?;
            self.append(b",\"selector_kind\":")?;
            self.string(
                match rule.selector_kind {
                    SelectorKind::Tag => "tag",
                    SelectorKind::Direct => "direct",
                },
                256,
                false,
            )?;
            self.append(b",\"selector_registry\":\"minecraft:block\",\"speed\":")?;
            self.optional_speed(rule.speed)?;
            self.append(b"}")?;
        }
        self.append(b"]}")
    }
}

/// Structural encoding, not rule evaluation or effective qualification. Partial
/// membership and arbitrary accounting claims remain synthetic and unqualified.
pub fn encode_synthetic_tool_rules(
    input: SyntheticToolRuleInput<'_>,
) -> Result<SyntheticToolRuleBytes, ToolEncodeError> {
    if input.target != "26.3/777/5023" {
        return Err(ToolEncodeError::Target);
    }
    if input.items.len() != ITEM_COUNT {
        return Err(ToolEncodeError::Count);
    }
    if input.observed_damage_id.is_some_and(|v| v < 0) {
        return Err(ToolEncodeError::Damage);
    }
    for (row, role) in input.items.iter().zip(ItemRole::ALL) {
        if row.role != role {
            return Err(ToolEncodeError::RoleOrder);
        }
        if row.item_key != role.key() {
            return Err(ToolEncodeError::ItemKey);
        }
        ascii(row.accounting_version, 256, true)?;
        if let OptionalClaim::Present(body) = row.tool {
            positive_speed(body.default_speed_bits)?;
            if body.damage_per_block > i32::MAX as u32 {
                return Err(ToolEncodeError::Damage);
            }
            if body.rules.len() > 16 {
                return Err(ToolEncodeError::Limit);
            }
            for rule in body.rules {
                if !valid_selector_key(rule.selector_key) {
                    return Err(ToolEncodeError::SelectorKey);
                }
                if let OptionalClaim::Present(bits) = rule.speed {
                    positive_speed(bits)?;
                }
                if rule.memberships.len() > 7 {
                    return Err(ToolEncodeError::Limit);
                }
                for pair in rule.memberships.windows(2) {
                    if state_index(pair[0].state) >= state_index(pair[1].state) {
                        return Err(ToolEncodeError::MembershipOrder);
                    }
                }
            }
        }
    }
    let mut out = SyntheticToolRuleBytes {
        bytes: [0; MAX_TOOL_RULE_BYTES],
        length: 0,
    };
    out.append(b"ironleaf-selected-tool-rules-v1\0{\"effective_claim\":{\"codec\":{\"client_explicit_zero\":\"requires-equivalence-custody-check\",\"damage_value\":\"canonical-nonnegative-varint\",\"damage_wire_id\":")?;
    match input.observed_damage_id {
        None => out.append(b"null")?,
        Some(v) => out.append(v.to_string().as_bytes())?,
    };
    out.append(b",\"patch_order\":\"add-count/remove-count/additions/removals\",\"prediction\":\"crc32c-tag8-le32\",\"removed_components\":\"refuse\",\"server_zero\":\"omit-addition-if-effective-default-zero\",\"unsupported_patch\":\"refuse\",\"version\":\"ironleaf-selected-stack-codec-v1\"},\"items\":[")?;
    for (i, row) in input.items.iter().enumerate() {
        if i != 0 {
            out.append(b",")?;
        }
        out.append(b"{\"accounting_semantics\":")?;
        out.node(row.accounting_semantics, 0)?;
        out.append(b",\"accounting_version\":")?;
        out.string(row.accounting_version, 256, true)?;
        out.append(b",\"item_key\":")?;
        out.string(row.item_key, 64, true)?;
        out.append(b",\"role\":")?;
        out.string(role_name(row.role), 64, true)?;
        out.append(b",\"tool\":")?;
        match row.tool {
            OptionalClaim::Present(body) => out.tool(body)?,
            _ => out.append(b"null")?,
        };
        out.append(b",\"tool_presence\":")?;
        out.string(
            match row.tool {
                OptionalClaim::Unknown => "unknown",
                OptionalClaim::Absent => "absent",
                OptionalClaim::Present(_) => "present",
            },
            256,
            false,
        )?;
        out.append(b"}")?;
    }
    out.append(b"]},\"target\":\"26.3/777/5023\"}")?;
    Ok(out)
}
fn ascii(value: &str, limit: usize, nonempty: bool) -> Result<(), ToolEncodeError> {
    if value.len() > limit
        || (nonempty && value.is_empty())
        || !value.bytes().all(|v| (32..=126).contains(&v))
    {
        return Err(ToolEncodeError::String);
    }
    Ok(())
}
fn valid_selector_key(key: &str) -> bool {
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
fn role_name(role: ItemRole) -> &'static str {
    match role {
        ItemRole::Log => "Log",
        ItemRole::Planks => "Planks",
        ItemRole::Stick => "Stick",
        ItemRole::CraftingTable => "CraftingTable",
        ItemRole::Cobblestone => "Cobblestone",
        ItemRole::WoodenPickaxe => "WoodenPickaxe",
        ItemRole::StonePickaxe => "StonePickaxe",
    }
}
impl SyntheticToolRuleBytes {
    pub fn status(&self) -> ToolRuleStatus {
        ToolRuleStatus::SyntheticUnqualified
    }
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    fn append(&mut self, value: &[u8]) -> Result<(), ToolEncodeError> {
        let end = self
            .length
            .checked_add(value.len())
            .ok_or(ToolEncodeError::Capacity)?;
        self.bytes
            .get_mut(self.length..end)
            .ok_or(ToolEncodeError::Capacity)?
            .copy_from_slice(value);
        self.length = end;
        Ok(())
    }
    fn string(&mut self, value: &str, limit: usize, nonempty: bool) -> Result<(), ToolEncodeError> {
        ascii(value, limit, nonempty)?;
        self.append(b"\"")?;
        for byte in value.bytes() {
            if byte == b'"' || byte == b'\\' {
                self.append(b"\\")?;
            }
            self.append(&[byte])?;
        }
        self.append(b"\"")
    }
    fn node(&mut self, node: SemanticValue<'_>, depth: usize) -> Result<(), ToolEncodeError> {
        match node {
            SemanticValue::Null => self.append(b"null"),
            SemanticValue::Bool(v) => self.append(if v { b"true" } else { b"false" }),
            SemanticValue::Integer(v) => {
                if !(-2147483648..=4294967295).contains(&v) {
                    return Err(ToolEncodeError::Integer);
                }
                self.append(v.to_string().as_bytes())
            }
            SemanticValue::String(v) => self.string(v, 256, false),
            SemanticValue::Array(values) => {
                if depth >= 8 {
                    return Err(ToolEncodeError::Depth);
                }
                if values.len() > 64 {
                    return Err(ToolEncodeError::Limit);
                }
                self.append(b"[")?;
                for (i, value) in values.iter().enumerate() {
                    if i != 0 {
                        self.append(b",")?;
                    }
                    self.node(*value, depth + 1)?;
                }
                self.append(b"]")
            }
            SemanticValue::Object(fields) => {
                if depth >= 8 {
                    return Err(ToolEncodeError::Depth);
                }
                if fields.len() > 32 {
                    return Err(ToolEncodeError::Limit);
                }
                let mut order = [0usize; 32];
                for (i, slot) in order.iter_mut().take(fields.len()).enumerate() {
                    *slot = i;
                }
                for field in fields {
                    ascii(field.key, 64, true)?;
                }
                order[..fields.len()].sort_unstable_by_key(|&i| fields[i].key);
                for pair in order[..fields.len()].windows(2) {
                    if fields[pair[0]].key == fields[pair[1]].key {
                        return Err(ToolEncodeError::DuplicateKey);
                    }
                }
                self.append(b"{")?;
                for (i, &index) in order[..fields.len()].iter().enumerate() {
                    if i != 0 {
                        self.append(b",")?;
                    }
                    self.string(fields[index].key, 64, true)?;
                    self.append(b":")?;
                    self.node(fields[index].value, depth + 1)?;
                }
                self.append(b"}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::synthetic_baseline_descriptor::SemanticField;
    use super::*;
    const ACCOUNTING: [SemanticField<'static>; 1] = [SemanticField {
        key: "supported",
        value: SemanticValue::Bool(false),
    }];
    const UNKNOWN: [MembershipClaim; 1] = [MembershipClaim {
        state: StateRole::Stone,
        membership: Membership::Unknown,
    }];
    const MEMBER: [MembershipClaim; 1] = [MembershipClaim {
        state: StateRole::Stone,
        membership: Membership::Member,
    }];
    const RULES: [RuleClaim<'static>; 2] = [
        RuleClaim {
            selector_kind: SelectorKind::Tag,
            selector_key: "synthetic:deny",
            memberships: &UNKNOWN,
            speed: OptionalClaim::Absent,
            correct_for_drops: OptionalClaim::Present(false),
        },
        RuleClaim {
            selector_kind: SelectorKind::Tag,
            selector_key: "synthetic:mine",
            memberships: &MEMBER,
            speed: OptionalClaim::Present(0x40000000),
            correct_for_drops: OptionalClaim::Present(true),
        },
    ];
    fn body() -> ToolBody<'static> {
        ToolBody {
            rules: &RULES,
            default_speed_bits: 0x3f800000,
            damage_per_block: 1,
            can_destroy_in_creative: true,
        }
    }
    fn rows() -> [ToolItemClaim<'static>; 7] {
        let mut rows = ItemRole::ALL.map(|role| ToolItemClaim {
            role,
            item_key: role.key(),
            tool: OptionalClaim::Unknown,
            accounting_version: "synthetic-only-v1",
            accounting_semantics: SemanticValue::Object(&ACCOUNTING),
        });
        rows[5].tool = OptionalClaim::Present(body());
        rows
    }
    fn input<'a>(items: &'a [ToolItemClaim<'a>]) -> SyntheticToolRuleInput<'a> {
        SyntheticToolRuleInput {
            target: "26.3/777/5023",
            items,
            observed_damage_id: None,
        }
    }
    const GOLDEN: &str = "69726f6e6c6561662d73656c65637465642d746f6f6c2d72756c65732d7631007b226566666563746976655f636c61696d223a7b22636f646563223a7b22636c69656e745f6578706c696369745f7a65726f223a2272657175697265732d6571756976616c656e63652d637573746f64792d636865636b222c2264616d6167655f76616c7565223a2263616e6f6e6963616c2d6e6f6e6e656761746976652d766172696e74222c2264616d6167655f776972655f6964223a6e756c6c2c2270617463685f6f72646572223a226164642d636f756e742f72656d6f76652d636f756e742f6164646974696f6e732f72656d6f76616c73222c2270726564696374696f6e223a226372633332632d746167382d6c653332222c2272656d6f7665645f636f6d706f6e656e7473223a22726566757365222c227365727665725f7a65726f223a226f6d69742d6164646974696f6e2d69662d6566666563746976652d64656661756c742d7a65726f222c22756e737570706f727465645f7061746368223a22726566757365222c2276657273696f6e223a2269726f6e6c6561662d73656c65637465642d737461636b2d636f6465632d7631227d2c226974656d73223a5b7b226163636f756e74696e675f73656d616e74696373223a7b22737570706f72746564223a66616c73657d2c226163636f756e74696e675f76657273696f6e223a2273796e7468657469632d6f6e6c792d7631222c226974656d5f6b6579223a226d696e6563726166743a6f616b5f6c6f67222c22726f6c65223a224c6f67222c22746f6f6c223a6e756c6c2c22746f6f6c5f70726573656e6365223a22756e6b6e6f776e227d2c7b226163636f756e74696e675f73656d616e74696373223a7b22737570706f72746564223a66616c73657d2c226163636f756e74696e675f76657273696f6e223a2273796e7468657469632d6f6e6c792d7631222c226974656d5f6b6579223a226d696e6563726166743a6f616b5f706c616e6b73222c22726f6c65223a22506c616e6b73222c22746f6f6c223a6e756c6c2c22746f6f6c5f70726573656e6365223a22756e6b6e6f776e227d2c7b226163636f756e74696e675f73656d616e74696373223a7b22737570706f72746564223a66616c73657d2c226163636f756e74696e675f76657273696f6e223a2273796e7468657469632d6f6e6c792d7631222c226974656d5f6b6579223a226d696e6563726166743a737469636b222c22726f6c65223a22537469636b222c22746f6f6c223a6e756c6c2c22746f6f6c5f70726573656e6365223a22756e6b6e6f776e227d2c7b226163636f756e74696e675f73656d616e74696373223a7b22737570706f72746564223a66616c73657d2c226163636f756e74696e675f76657273696f6e223a2273796e7468657469632d6f6e6c792d7631222c226974656d5f6b6579223a226d696e6563726166743a6372616674696e675f7461626c65222c22726f6c65223a224372616674696e675461626c65222c22746f6f6c223a6e756c6c2c22746f6f6c5f70726573656e6365223a22756e6b6e6f776e227d2c7b226163636f756e74696e675f73656d616e74696373223a7b22737570706f72746564223a66616c73657d2c226163636f756e74696e675f76657273696f6e223a2273796e7468657469632d6f6e6c792d7631222c226974656d5f6b6579223a226d696e6563726166743a636f62626c6573746f6e65222c22726f6c65223a22436f62626c6573746f6e65222c22746f6f6c223a6e756c6c2c22746f6f6c5f70726573656e6365223a22756e6b6e6f776e227d2c7b226163636f756e74696e675f73656d616e74696373223a7b22737570706f72746564223a66616c73657d2c226163636f756e74696e675f76657273696f6e223a2273796e7468657469632d6f6e6c792d7631222c226974656d5f6b6579223a226d696e6563726166743a776f6f64656e5f7069636b617865222c22726f6c65223a22576f6f64656e5069636b617865222c22746f6f6c223a7b2263616e5f64657374726f795f696e5f6372656174697665223a747275652c2264616d6167655f7065725f626c6f636b223a312c2264656661756c745f73706565645f6633325f62697473223a223366383030303030222c2272756c6573223a5b7b22636f72726563745f666f725f64726f7073223a7b2270726573656e6365223a2270726573656e74222c2276616c7565223a66616c73657d2c226d656d6265727368697073223a5b7b22626c6f636b5f6b6579223a226d696e6563726166743a73746f6e65222c226d656d62657273686970223a22756e6b6e6f776e227d5d2c2273656c6563746f725f6b6579223a2273796e7468657469633a64656e79222c2273656c6563746f725f6b696e64223a22746167222c2273656c6563746f725f7265676973747279223a226d696e6563726166743a626c6f636b222c227370656564223a7b226633325f62697473223a6e756c6c2c2270726573656e6365223a22616273656e74227d7d2c7b22636f72726563745f666f725f64726f7073223a7b2270726573656e6365223a2270726573656e74222c2276616c7565223a747275657d2c226d656d6265727368697073223a5b7b22626c6f636b5f6b6579223a226d696e6563726166743a73746f6e65222c226d656d62657273686970223a226d656d626572227d5d2c2273656c6563746f725f6b6579223a2273796e7468657469633a6d696e65222c2273656c6563746f725f6b696e64223a22746167222c2273656c6563746f725f7265676973747279223a226d696e6563726166743a626c6f636b222c227370656564223a7b226633325f62697473223a223430303030303030222c2270726573656e6365223a2270726573656e74227d7d5d7d2c22746f6f6c5f70726573656e6365223a2270726573656e74227d2c7b226163636f756e74696e675f73656d616e74696373223a7b22737570706f72746564223a66616c73657d2c226163636f756e74696e675f76657273696f6e223a2273796e7468657469632d6f6e6c792d7631222c226974656d5f6b6579223a226d696e6563726166743a73746f6e655f7069636b617865222c22726f6c65223a2253746f6e655069636b617865222c22746f6f6c223a6e756c6c2c22746f6f6c5f70726573656e6365223a22756e6b6e6f776e227d5d7d2c22746172676574223a2232362e332f3737372f35303233227d";
    #[test]
    fn exact_full_tool_vector_remains_unqualified() -> Result<(), ToolEncodeError> {
        let rows = rows();
        let out = encode_synthetic_tool_rules(input(&rows))?;
        let expected: Vec<u8> = GOLDEN
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                let d = |v: u8| if v <= b'9' { v - b'0' } else { v - b'a' + 10 };
                d(p[0]) * 16 + d(p[1])
            })
            .collect();
        assert_eq!(out.canonical_bytes(), expected);
        assert_eq!(out.canonical_bytes().len(), 2355);
        assert_eq!(out.status(), ToolRuleStatus::SyntheticUnqualified);
        Ok(())
    }
    #[test]
    fn wrong_target_count_role_key_and_negative_damage_refuse() {
        let rows = rows();
        let mut i = input(&rows);
        i.target = "wrong";
        assert_eq!(
            encode_synthetic_tool_rules(i).err(),
            Some(ToolEncodeError::Target)
        );
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows[..6])).err(),
            Some(ToolEncodeError::Count)
        );
        let mut i = input(&rows);
        i.observed_damage_id = Some(-1);
        assert_eq!(
            encode_synthetic_tool_rules(i).err(),
            Some(ToolEncodeError::Damage)
        );
        let mut rows = rows;
        rows.swap(0, 1);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::RoleOrder)
        );
        let mut rows = self::rows();
        rows[0].item_key = "minecraft:stick";
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::ItemKey)
        );
    }
    #[test]
    fn speed_bits_reject_zero_negative_nan_and_infinity() -> Result<(), ToolEncodeError> {
        for bits in [
            0, 0x80000000, 0xbf800000, 0x7f800000, 0xff800000, 0x7fc00000,
        ] {
            let mut rows = rows();
            let mut b = body();
            b.default_speed_bits = bits;
            rows[5].tool = OptionalClaim::Present(b);
            assert_eq!(
                encode_synthetic_tool_rules(input(&rows)).err(),
                Some(ToolEncodeError::Speed)
            );
            let mut rules = RULES;
            rules[1].speed = OptionalClaim::Present(bits);
            let mut b = body();
            b.rules = &rules;
            rows[5].tool = OptionalClaim::Present(b);
            assert_eq!(
                encode_synthetic_tool_rules(input(&rows)).err(),
                Some(ToolEncodeError::Speed)
            );
        }
        for bits in [1, 0x3f800000, 0x7f7fffff] {
            let mut rows = rows();
            let mut b = body();
            b.default_speed_bits = bits;
            rows[5].tool = OptionalClaim::Present(b);
            assert_eq!(
                encode_synthetic_tool_rules(input(&rows))?.status(),
                ToolRuleStatus::SyntheticUnqualified
            );
        }
        Ok(())
    }
    #[test]
    fn membership_order_duplicates_and_rule_count_are_bounded() {
        let members = [MEMBER[0]; 2];
        let mut rules = RULES;
        rules[0].memberships = &members;
        let mut b = body();
        b.rules = &rules;
        let mut rows = rows();
        rows[5].tool = OptionalClaim::Present(b);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::MembershipOrder)
        );
        let members = [
            MembershipClaim {
                state: StateRole::Stone,
                membership: Membership::Member,
            },
            MembershipClaim {
                state: StateRole::Air,
                membership: Membership::NotMember,
            },
        ];
        let mut rules = RULES;
        rules[0].memberships = &members;
        let mut b = body();
        b.rules = &rules;
        rows[5].tool = OptionalClaim::Present(b);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::MembershipOrder)
        );
        let rules = [RULES[0]; 17];
        let mut b = body();
        b.rules = &rules;
        rows[5].tool = OptionalClaim::Present(b);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::Limit)
        );
    }
    #[test]
    fn rule_order_and_optional_false_absent_unknown_are_distinct() -> Result<(), ToolEncodeError> {
        let rows = rows();
        let before = encode_synthetic_tool_rules(input(&rows))?;
        let reversed = [RULES[1], RULES[0]];
        let mut b = body();
        b.rules = &reversed;
        let mut changed = rows;
        changed[5].tool = OptionalClaim::Present(b);
        assert_ne!(
            before.canonical_bytes(),
            encode_synthetic_tool_rules(input(&changed))?.canonical_bytes()
        );
        let mut outputs = Vec::new();
        for claim in [
            OptionalClaim::Unknown,
            OptionalClaim::Absent,
            OptionalClaim::Present(false),
            OptionalClaim::Present(true),
        ] {
            let mut rules = RULES;
            rules[0].correct_for_drops = claim;
            let mut b = body();
            b.rules = &rules;
            let mut rows = self::rows();
            rows[5].tool = OptionalClaim::Present(b);
            outputs.push(encode_synthetic_tool_rules(input(&rows))?);
        }
        for (i, a) in outputs.iter().enumerate() {
            for b in &outputs[..i] {
                assert_ne!(a.canonical_bytes(), b.canonical_bytes());
            }
        }
        Ok(())
    }
    #[test]
    fn unknown_membership_tool_presence_and_optional_identity_never_qualify()
    -> Result<(), ToolEncodeError> {
        let mut outputs = Vec::new();
        for claim in [
            Membership::Unknown,
            Membership::Member,
            Membership::NotMember,
        ] {
            let members = [MembershipClaim {
                state: StateRole::Stone,
                membership: claim,
            }];
            let mut rules = RULES;
            rules[0].memberships = &members;
            let mut b = body();
            b.rules = &rules;
            let mut rows = rows();
            rows[5].tool = OptionalClaim::Present(b);
            let out = encode_synthetic_tool_rules(input(&rows))?;
            assert_eq!(out.status(), ToolRuleStatus::SyntheticUnqualified);
            outputs.push(out);
        }
        assert_ne!(outputs[0].canonical_bytes(), outputs[1].canonical_bytes());
        assert_ne!(outputs[0].canonical_bytes(), outputs[2].canonical_bytes());
        let mut rows = rows();
        let unknown = encode_synthetic_tool_rules(input(&rows))?;
        rows[0].tool = OptionalClaim::Absent;
        assert_ne!(
            unknown.canonical_bytes(),
            encode_synthetic_tool_rules(input(&rows))?.canonical_bytes()
        );
        let mut i = input(&rows);
        i.observed_damage_id = Some(3);
        let a = encode_synthetic_tool_rules(i)?;
        i.observed_damage_id = Some(i32::MAX);
        let b = encode_synthetic_tool_rules(i)?;
        assert_ne!(a.canonical_bytes(), b.canonical_bytes());
        assert_eq!(b.status(), ToolRuleStatus::SyntheticUnqualified);
        Ok(())
    }
    #[test]
    fn selector_and_damage_domains_refuse() {
        let mut rules = RULES;
        rules[0].selector_key = "bad:key:extra";
        let mut b = body();
        b.rules = &rules;
        let mut rows = rows();
        rows[5].tool = OptionalClaim::Present(b);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::SelectorKey)
        );
        let mut b = body();
        b.damage_per_block = u32::MAX;
        rows[5].tool = OptionalClaim::Present(b);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::Damage)
        );
    }
    #[test]
    fn accounting_canonical_escaping_sorting_and_duplicates() -> Result<(), ToolEncodeError> {
        let fields = [SemanticField {
            key: "q\"\\",
            value: SemanticValue::String("v\"\\"),
        }];
        let mut out = SyntheticToolRuleBytes {
            bytes: [0; MAX_TOOL_RULE_BYTES],
            length: 0,
        };
        out.node(SemanticValue::Object(&fields), 0)?;
        assert_eq!(out.canonical_bytes(), br#"{"q\"\\":"v\"\\"}"#);
        let fields = [
            SemanticField {
                key: "z",
                value: SemanticValue::Integer(-1),
            },
            SemanticField {
                key: "a",
                value: SemanticValue::Null,
            },
        ];
        let mut out = SyntheticToolRuleBytes {
            bytes: [0; MAX_TOOL_RULE_BYTES],
            length: 0,
        };
        out.node(SemanticValue::Object(&fields), 0)?;
        assert_eq!(out.canonical_bytes(), br#"{"a":null,"z":-1}"#);
        let fields = [fields[0]; 2];
        let mut rows = rows();
        rows[0].accounting_semantics = SemanticValue::Object(&fields);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::DuplicateKey)
        );
        Ok(())
    }
    #[test]
    fn accounting_depth_eight_nine_and_capacity_are_bounded() -> Result<(), ToolEncodeError> {
        let a0 = [SemanticValue::Null];
        let a1 = [SemanticValue::Array(&a0)];
        let a2 = [SemanticValue::Array(&a1)];
        let a3 = [SemanticValue::Array(&a2)];
        let a4 = [SemanticValue::Array(&a3)];
        let a5 = [SemanticValue::Array(&a4)];
        let a6 = [SemanticValue::Array(&a5)];
        let a7 = [SemanticValue::Array(&a6)];
        let a8 = [SemanticValue::Array(&a7)];
        let mut rows = rows();
        rows[0].accounting_semantics = SemanticValue::Array(&a7);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows))?.status(),
            ToolRuleStatus::SyntheticUnqualified
        );
        rows[0].accounting_semantics = SemanticValue::Array(&a8);
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::Depth)
        );
        let members = StateRole::ALL.map(|state| MembershipClaim {
            state,
            membership: Membership::Unknown,
        });
        let rule = RuleClaim {
            memberships: &members,
            ..RULES[0]
        };
        let rules = [rule; 16];
        let b = ToolBody {
            rules: &rules,
            ..body()
        };
        let mut rows = self::rows();
        for row in &mut rows {
            row.tool = OptionalClaim::Present(b);
        }
        assert_eq!(
            encode_synthetic_tool_rules(input(&rows)).err(),
            Some(ToolEncodeError::Capacity)
        );
        Ok(())
    }
}
