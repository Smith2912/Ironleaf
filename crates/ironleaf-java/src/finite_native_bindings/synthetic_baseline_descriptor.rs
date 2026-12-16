//! Original typed synthetic baseline encoding. Catalogue completeness and values
//! are caller claims; no parser, hash, value-schema qualification or native
//! eligibility is supplied. Unknown inherited defaults are never discarded.
use super::{ITEM_COUNT, ItemRole};

pub const MAX_BASELINE_BYTES: usize = 32768;
#[derive(Debug, Clone, Copy)]
pub enum SemanticValue<'a> {
    Null,
    Bool(bool),
    Integer(i64),
    String(&'a str),
    Array(&'a [SemanticValue<'a>]),
    Object(&'a [SemanticField<'a>]),
}
#[derive(Debug, Clone, Copy)]
pub struct SemanticField<'a> {
    pub key: &'a str,
    pub value: SemanticValue<'a>,
}
#[derive(Debug, Clone, Copy)]
pub enum ComponentValue<'a> {
    Unknown,
    Absent,
    Present {
        value_schema: &'a str,
        value: SemanticValue<'a>,
    },
}
#[derive(Debug, Clone, Copy)]
pub struct ComponentClaim<'a> {
    pub key: &'a str,
    pub value: ComponentValue<'a>,
}
#[derive(Debug, Clone, Copy)]
pub enum CatalogueCompleteness {
    Unknown,
    Incomplete,
    Complete,
}
#[derive(Debug, Clone, Copy)]
pub enum UseHandling {
    Supported,
    Refused,
    Unknown,
}
#[derive(Debug, Clone, Copy)]
pub struct UseClaim<'a> {
    pub capability: &'a str,
    pub handling: UseHandling,
    pub boundary: &'a str,
}
#[derive(Debug, Clone, Copy)]
pub struct BaselineItemClaim<'a> {
    pub role: ItemRole,
    pub item_key: &'a str,
    pub completeness: CatalogueCompleteness,
    pub components: &'a [ComponentClaim<'a>],
    pub uses: &'a [UseClaim<'a>],
}
#[derive(Debug, Clone, Copy)]
pub struct SyntheticBaselineInput<'a> {
    pub target: &'a str,
    pub items: &'a [BaselineItemClaim<'a>],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaselineError {
    Target,
    Count,
    RoleOrder,
    ItemKey,
    ComponentKey,
    ComponentOrder,
    UseOrder,
    Limit,
    String,
    Integer,
    Depth,
    DuplicateKey,
    Capacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaselineStatus {
    SyntheticUnqualified,
}
#[derive(Debug)]
pub struct SyntheticBaselineBytes {
    bytes: [u8; MAX_BASELINE_BYTES],
    length: usize,
}

fn ascii(value: &str, limit: usize, nonempty: bool) -> Result<(), BaselineError> {
    if value.len() > limit
        || (nonempty && value.is_empty())
        || !value.bytes().all(|v| (32..=126).contains(&v))
    {
        return Err(BaselineError::String);
    }
    Ok(())
}
fn component_key(key: &str) -> bool {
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
impl SyntheticBaselineBytes {
    pub fn status(&self) -> BaselineStatus {
        BaselineStatus::SyntheticUnqualified
    }
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    fn append(&mut self, value: &[u8]) -> Result<(), BaselineError> {
        let end = self
            .length
            .checked_add(value.len())
            .ok_or(BaselineError::Capacity)?;
        self.bytes
            .get_mut(self.length..end)
            .ok_or(BaselineError::Capacity)?
            .copy_from_slice(value);
        self.length = end;
        Ok(())
    }
    fn string(&mut self, value: &str, limit: usize, nonempty: bool) -> Result<(), BaselineError> {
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
    fn node(&mut self, node: SemanticValue<'_>, depth: usize) -> Result<(), BaselineError> {
        match node {
            SemanticValue::Null => self.append(b"null"),
            SemanticValue::Bool(v) => self.append(if v { b"true" } else { b"false" }),
            SemanticValue::Integer(v) => {
                if !(-2147483648..=4294967295).contains(&v) {
                    return Err(BaselineError::Integer);
                }
                self.append(v.to_string().as_bytes())
            }
            SemanticValue::String(v) => self.string(v, 256, false),
            SemanticValue::Array(values) => {
                if depth >= 8 {
                    return Err(BaselineError::Depth);
                }
                if values.len() > 64 {
                    return Err(BaselineError::Limit);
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
                    return Err(BaselineError::Depth);
                }
                if fields.len() > 32 {
                    return Err(BaselineError::Limit);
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
                        return Err(BaselineError::DuplicateKey);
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

/// Encodes only the fixed target and effective claims. Receipt parsing/depth,
/// provenance and source expectations are outside this typed interface. Failure
/// exposes no partial bytes. A complete catalogue claim still cannot qualify it.
pub fn encode_synthetic_baseline(
    input: SyntheticBaselineInput<'_>,
) -> Result<SyntheticBaselineBytes, BaselineError> {
    if input.target != "26.3/777/5023" {
        return Err(BaselineError::Target);
    }
    if input.items.len() != ITEM_COUNT {
        return Err(BaselineError::Count);
    }
    for (row, role) in input.items.iter().zip(ItemRole::ALL) {
        if row.role != role {
            return Err(BaselineError::RoleOrder);
        }
        if row.item_key != role.key() {
            return Err(BaselineError::ItemKey);
        }
        if row.components.len() > 64 || row.uses.len() > 32 {
            return Err(BaselineError::Limit);
        }
        for (i, component) in row.components.iter().enumerate() {
            if !component_key(component.key) {
                return Err(BaselineError::ComponentKey);
            }
            if i != 0 && row.components[i - 1].key >= component.key {
                return Err(BaselineError::ComponentOrder);
            }
        }
        for (i, usage) in row.uses.iter().enumerate() {
            ascii(usage.capability, 256, false)?;
            ascii(usage.boundary, 256, false)?;
            if i != 0 && row.uses[i - 1].capability >= usage.capability {
                return Err(BaselineError::UseOrder);
            }
        }
    }
    let mut out = SyntheticBaselineBytes {
        bytes: [0; MAX_BASELINE_BYTES],
        length: 0,
    };
    out.append(b"ironleaf-selected-baseline-v1\0{\"effective_claim\":[")?;
    for (i, row) in input.items.iter().enumerate() {
        if i != 0 {
            out.append(b",")?;
        }
        out.append(b"{\"catalogue_completeness\":")?;
        out.string(
            match row.completeness {
                CatalogueCompleteness::Unknown => "unknown",
                CatalogueCompleteness::Incomplete => "incomplete",
                CatalogueCompleteness::Complete => "complete",
            },
            256,
            false,
        )?;
        out.append(b",\"components\":[")?;
        for (j, component) in row.components.iter().enumerate() {
            if j != 0 {
                out.append(b",")?;
            }
            out.append(b"{\"key\":")?;
            out.string(component.key, 64, true)?;
            out.append(b",\"presence\":")?;
            let (presence, schema, value) = match component.value {
                ComponentValue::Unknown => ("unknown", "", SemanticValue::Null),
                ComponentValue::Absent => ("absent", "", SemanticValue::Null),
                ComponentValue::Present {
                    value_schema,
                    value,
                } => {
                    ascii(value_schema, 256, true)?;
                    ("present", value_schema, value)
                }
            };
            out.string(presence, 256, false)?;
            out.append(b",\"semantic_value\":")?;
            out.node(value, 0)?;
            out.append(b",\"value_schema\":")?;
            out.string(schema, 256, false)?;
            out.append(b"}")?;
        }
        out.append(b"],\"item_key\":")?;
        out.string(row.item_key, 64, true)?;
        out.append(b",\"role\":")?;
        out.string(role_name(row.role), 64, true)?;
        out.append(b",\"uses\":[")?;
        for (j, usage) in row.uses.iter().enumerate() {
            if j != 0 {
                out.append(b",")?;
            }
            out.append(b"{\"boundary\":")?;
            out.string(usage.boundary, 256, false)?;
            out.append(b",\"capability\":")?;
            out.string(usage.capability, 256, false)?;
            out.append(b",\"handling\":")?;
            out.string(
                match usage.handling {
                    UseHandling::Supported => "supported",
                    UseHandling::Refused => "refused",
                    UseHandling::Unknown => "unknown",
                },
                256,
                false,
            )?;
            out.append(b"}")?;
        }
        out.append(b"]}")?;
    }
    out.append(b"],\"target\":\"26.3/777/5023\"}")?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIELDS: [SemanticField<'static>; 3] = [
        SemanticField {
            key: "flag",
            value: SemanticValue::Bool(false),
        },
        SemanticField {
            key: "integer",
            value: SemanticValue::Integer(0),
        },
        SemanticField {
            key: "optional",
            value: SemanticValue::Null,
        },
    ];
    const COMPONENTS: [ComponentClaim<'static>; 1] = [ComponentClaim {
        key: "synthetic:fixture",
        value: ComponentValue::Present {
            value_schema: "synthetic-fixture-v1",
            value: SemanticValue::Object(&FIELDS),
        },
    }];
    const USES: [UseClaim<'static>; 1] = [UseClaim {
        capability: "synthetic-only",
        handling: UseHandling::Refused,
        boundary: "no native activation",
    }];
    fn rows() -> [BaselineItemClaim<'static>; 7] {
        ItemRole::ALL.map(|role| BaselineItemClaim {
            role,
            item_key: role.key(),
            completeness: CatalogueCompleteness::Unknown,
            components: &COMPONENTS,
            uses: &USES,
        })
    }
    fn input<'a>(items: &'a [BaselineItemClaim<'a>]) -> SyntheticBaselineInput<'a> {
        SyntheticBaselineInput {
            target: "26.3/777/5023",
            items,
        }
    }
    const GOLDEN: &str = "69726f6e6c6561662d73656c65637465642d626173656c696e652d7631007b226566666563746976655f636c61696d223a5b7b22636174616c6f6775655f636f6d706c6574656e657373223a22756e6b6e6f776e222c22636f6d706f6e656e7473223a5b7b226b6579223a2273796e7468657469633a66697874757265222c2270726573656e6365223a2270726573656e74222c2273656d616e7469635f76616c7565223a7b22666c6167223a66616c73652c22696e7465676572223a302c226f7074696f6e616c223a6e756c6c7d2c2276616c75655f736368656d61223a2273796e7468657469632d666978747572652d7631227d5d2c226974656d5f6b6579223a226d696e6563726166743a6f616b5f6c6f67222c22726f6c65223a224c6f67222c2275736573223a5b7b22626f756e64617279223a226e6f206e61746976652061637469766174696f6e222c226361706162696c697479223a2273796e7468657469632d6f6e6c79222c2268616e646c696e67223a2272656675736564227d5d7d2c7b22636174616c6f6775655f636f6d706c6574656e657373223a22756e6b6e6f776e222c22636f6d706f6e656e7473223a5b7b226b6579223a2273796e7468657469633a66697874757265222c2270726573656e6365223a2270726573656e74222c2273656d616e7469635f76616c7565223a7b22666c6167223a66616c73652c22696e7465676572223a302c226f7074696f6e616c223a6e756c6c7d2c2276616c75655f736368656d61223a2273796e7468657469632d666978747572652d7631227d5d2c226974656d5f6b6579223a226d696e6563726166743a6f616b5f706c616e6b73222c22726f6c65223a22506c616e6b73222c2275736573223a5b7b22626f756e64617279223a226e6f206e61746976652061637469766174696f6e222c226361706162696c697479223a2273796e7468657469632d6f6e6c79222c2268616e646c696e67223a2272656675736564227d5d7d2c7b22636174616c6f6775655f636f6d706c6574656e657373223a22756e6b6e6f776e222c22636f6d706f6e656e7473223a5b7b226b6579223a2273796e7468657469633a66697874757265222c2270726573656e6365223a2270726573656e74222c2273656d616e7469635f76616c7565223a7b22666c6167223a66616c73652c22696e7465676572223a302c226f7074696f6e616c223a6e756c6c7d2c2276616c75655f736368656d61223a2273796e7468657469632d666978747572652d7631227d5d2c226974656d5f6b6579223a226d696e6563726166743a737469636b222c22726f6c65223a22537469636b222c2275736573223a5b7b22626f756e64617279223a226e6f206e61746976652061637469766174696f6e222c226361706162696c697479223a2273796e7468657469632d6f6e6c79222c2268616e646c696e67223a2272656675736564227d5d7d2c7b22636174616c6f6775655f636f6d706c6574656e657373223a22756e6b6e6f776e222c22636f6d706f6e656e7473223a5b7b226b6579223a2273796e7468657469633a66697874757265222c2270726573656e6365223a2270726573656e74222c2273656d616e7469635f76616c7565223a7b22666c6167223a66616c73652c22696e7465676572223a302c226f7074696f6e616c223a6e756c6c7d2c2276616c75655f736368656d61223a2273796e7468657469632d666978747572652d7631227d5d2c226974656d5f6b6579223a226d696e6563726166743a6372616674696e675f7461626c65222c22726f6c65223a224372616674696e675461626c65222c2275736573223a5b7b22626f756e64617279223a226e6f206e61746976652061637469766174696f6e222c226361706162696c697479223a2273796e7468657469632d6f6e6c79222c2268616e646c696e67223a2272656675736564227d5d7d2c7b22636174616c6f6775655f636f6d706c6574656e657373223a22756e6b6e6f776e222c22636f6d706f6e656e7473223a5b7b226b6579223a2273796e7468657469633a66697874757265222c2270726573656e6365223a2270726573656e74222c2273656d616e7469635f76616c7565223a7b22666c6167223a66616c73652c22696e7465676572223a302c226f7074696f6e616c223a6e756c6c7d2c2276616c75655f736368656d61223a2273796e7468657469632d666978747572652d7631227d5d2c226974656d5f6b6579223a226d696e6563726166743a636f62626c6573746f6e65222c22726f6c65223a22436f62626c6573746f6e65222c2275736573223a5b7b22626f756e64617279223a226e6f206e61746976652061637469766174696f6e222c226361706162696c697479223a2273796e7468657469632d6f6e6c79222c2268616e646c696e67223a2272656675736564227d5d7d2c7b22636174616c6f6775655f636f6d706c6574656e657373223a22756e6b6e6f776e222c22636f6d706f6e656e7473223a5b7b226b6579223a2273796e7468657469633a66697874757265222c2270726573656e6365223a2270726573656e74222c2273656d616e7469635f76616c7565223a7b22666c6167223a66616c73652c22696e7465676572223a302c226f7074696f6e616c223a6e756c6c7d2c2276616c75655f736368656d61223a2273796e7468657469632d666978747572652d7631227d5d2c226974656d5f6b6579223a226d696e6563726166743a776f6f64656e5f7069636b617865222c22726f6c65223a22576f6f64656e5069636b617865222c2275736573223a5b7b22626f756e64617279223a226e6f206e61746976652061637469766174696f6e222c226361706162696c697479223a2273796e7468657469632d6f6e6c79222c2268616e646c696e67223a2272656675736564227d5d7d2c7b22636174616c6f6775655f636f6d706c6574656e657373223a22756e6b6e6f776e222c22636f6d706f6e656e7473223a5b7b226b6579223a2273796e7468657469633a66697874757265222c2270726573656e6365223a2270726573656e74222c2273656d616e7469635f76616c7565223a7b22666c6167223a66616c73652c22696e7465676572223a302c226f7074696f6e616c223a6e756c6c7d2c2276616c75655f736368656d61223a2273796e7468657469632d666978747572652d7631227d5d2c226974656d5f6b6579223a226d696e6563726166743a73746f6e655f7069636b617865222c22726f6c65223a2253746f6e655069636b617865222c2275736573223a5b7b22626f756e64617279223a226e6f206e61746976652061637469766174696f6e222c226361706162696c697479223a2273796e7468657469632d6f6e6c79222c2268616e646c696e67223a2272656675736564227d5d7d5d2c22746172676574223a2232362e332f3737372f35303233227d";
    #[test]
    fn full_baseline_vector_matches_and_remains_unqualified() -> Result<(), BaselineError> {
        let rows = rows();
        let out = encode_synthetic_baseline(input(&rows))?;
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
        assert_eq!(out.canonical_bytes().len(), 2516);
        assert_eq!(out.status(), BaselineStatus::SyntheticUnqualified);
        Ok(())
    }
    #[test]
    fn wrong_target_count_roles_and_item_keys_refuse() {
        let rows = rows();
        let mut i = input(&rows);
        i.target = "wrong";
        assert_eq!(
            encode_synthetic_baseline(i).err(),
            Some(BaselineError::Target)
        );
        assert_eq!(
            encode_synthetic_baseline(input(&rows[..6])).err(),
            Some(BaselineError::Count)
        );
        let mut rows = rows;
        rows.swap(0, 1);
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::RoleOrder)
        );
        let mut rows = self::rows();
        rows[0].item_key = "minecraft:stick";
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::ItemKey)
        );
    }
    #[test]
    fn component_and_use_duplicate_or_order_errors_refuse() {
        let mut rows = rows();
        let components = [COMPONENTS[0]; 2];
        rows[0].components = &components;
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::ComponentOrder)
        );
        let mut components = [COMPONENTS[0]; 2];
        components[0].key = "synthetic:z";
        components[1].key = "synthetic:a";
        rows[0].components = &components;
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::ComponentOrder)
        );
        let bad = [ComponentClaim {
            key: "invalid-key",
            value: ComponentValue::Unknown,
        }];
        rows[0].components = &bad;
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::ComponentKey)
        );
        rows[0].components = &COMPONENTS;
        let uses = [USES[0]; 2];
        rows[0].uses = &uses;
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::UseOrder)
        );
    }
    #[test]
    fn semantic_objects_are_sorted_and_duplicate_keys_refuse() -> Result<(), BaselineError> {
        let rows = rows();
        let golden = encode_synthetic_baseline(input(&rows))?;
        let fields = [FIELDS[2], FIELDS[0], FIELDS[1]];
        let components = [ComponentClaim {
            key: "synthetic:fixture",
            value: ComponentValue::Present {
                value_schema: "synthetic-fixture-v1",
                value: SemanticValue::Object(&fields),
            },
        }];
        let changed = rows.map(|mut row| {
            row.components = &components;
            row
        });
        assert_eq!(
            golden.canonical_bytes(),
            encode_synthetic_baseline(input(&changed))?.canonical_bytes()
        );
        let fields = [FIELDS[0], FIELDS[0]];
        let components = [ComponentClaim {
            key: "synthetic:fixture",
            value: ComponentValue::Present {
                value_schema: "synthetic-fixture-v1",
                value: SemanticValue::Object(&fields),
            },
        }];
        let mut rows = self::rows();
        rows[0].components = &components;
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::DuplicateKey)
        );
        Ok(())
    }
    #[test]
    fn depth_eight_is_allowed_and_nine_refused() -> Result<(), BaselineError> {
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
        let components = [ComponentClaim {
            key: "synthetic:fixture",
            value: ComponentValue::Present {
                value_schema: "synthetic-fixture-v1",
                value: SemanticValue::Array(&a7),
            },
        }];
        rows[0].components = &components;
        assert_eq!(
            encode_synthetic_baseline(input(&rows))?.status(),
            BaselineStatus::SyntheticUnqualified
        );
        let components = [ComponentClaim {
            key: "synthetic:fixture",
            value: ComponentValue::Present {
                value_schema: "synthetic-fixture-v1",
                value: SemanticValue::Array(&a8),
            },
        }];
        rows[0].components = &components;
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::Depth)
        );
        Ok(())
    }
    #[test]
    fn semantic_size_ascii_and_integer_boundaries_are_enforced() -> Result<(), BaselineError> {
        for value in [
            SemanticValue::Integer(-2147483648),
            SemanticValue::Integer(4294967295),
            SemanticValue::String("quote\" and slash\\"),
        ] {
            let c = [ComponentClaim {
                key: "synthetic:fixture",
                value: ComponentValue::Present {
                    value_schema: "v1",
                    value,
                },
            }];
            let mut rows = self::rows();
            rows[0].components = &c;
            assert_eq!(
                encode_synthetic_baseline(input(&rows))?.status(),
                BaselineStatus::SyntheticUnqualified
            );
        }
        for (value, error) in [
            (SemanticValue::Integer(-2147483649), BaselineError::Integer),
            (SemanticValue::Integer(4294967296), BaselineError::Integer),
            (SemanticValue::String("\n"), BaselineError::String),
            (SemanticValue::String("\u{e9}"), BaselineError::String),
        ] {
            let c = [ComponentClaim {
                key: "synthetic:fixture",
                value: ComponentValue::Present {
                    value_schema: "v1",
                    value,
                },
            }];
            let mut rows = self::rows();
            rows[0].components = &c;
            assert_eq!(encode_synthetic_baseline(input(&rows)).err(), Some(error));
        }
        let values = [SemanticValue::Null; 65];
        let c = [ComponentClaim {
            key: "synthetic:fixture",
            value: ComponentValue::Present {
                value_schema: "v1",
                value: SemanticValue::Array(&values),
            },
        }];
        let mut rows = self::rows();
        rows[0].components = &c;
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::Limit)
        );
        Ok(())
    }
    #[test]
    fn unknown_absent_present_null_and_complete_claims_never_qualify() -> Result<(), BaselineError>
    {
        let mut outputs = Vec::new();
        for value in [
            ComponentValue::Unknown,
            ComponentValue::Absent,
            ComponentValue::Present {
                value_schema: "synthetic-null-v1",
                value: SemanticValue::Null,
            },
        ] {
            let c = [ComponentClaim {
                key: "synthetic:fixture",
                value,
            }];
            let mut rows = self::rows();
            rows[0].components = &c;
            rows[0].completeness = CatalogueCompleteness::Complete;
            let out = encode_synthetic_baseline(input(&rows))?;
            assert_eq!(out.status(), BaselineStatus::SyntheticUnqualified);
            outputs.push(out);
        }
        for (i, a) in outputs.iter().enumerate() {
            for b in &outputs[..i] {
                assert_ne!(a.canonical_bytes(), b.canonical_bytes());
            }
        }
        Ok(())
    }
    #[test]
    fn total_output_capacity_refuses_without_partial_result() {
        let keys: Vec<String> = (0..64).map(|i| format!("synthetic:entry{i:02}")).collect();
        let long = "x".repeat(256);
        let c: Vec<_> = keys
            .iter()
            .map(|key| ComponentClaim {
                key,
                value: ComponentValue::Present {
                    value_schema: &long,
                    value: SemanticValue::String(&long),
                },
            })
            .collect();
        let mut rows = rows();
        rows[0].components = &c;
        assert_eq!(
            encode_synthetic_baseline(input(&rows)).err(),
            Some(BaselineError::Capacity)
        );
    }
    #[test]
    fn quote_and_backslash_in_object_keys_and_values_have_exact_bytes() -> Result<(), BaselineError>
    {
        let fields = [SemanticField {
            key: "q\"\\",
            value: SemanticValue::String("v\"\\"),
        }];
        let mut out = SyntheticBaselineBytes {
            bytes: [0; MAX_BASELINE_BYTES],
            length: 0,
        };
        out.node(SemanticValue::Object(&fields), 0)?;
        assert_eq!(out.canonical_bytes(), br#"{"q\"\\":"v\"\\"}"#);
        assert_eq!(out.status(), BaselineStatus::SyntheticUnqualified);
        Ok(())
    }
}
