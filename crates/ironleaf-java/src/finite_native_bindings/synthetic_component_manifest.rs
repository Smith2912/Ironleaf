//! Original bounded encoding of synthetic effective-component claims only.
//! No JSON parser, hash, provenance check, native eligibility or authority is
//! supplied. Unknown facts and arbitrary digest claims remain unqualified.
use super::{ITEM_COUNT, ItemRole};

pub const MAX_COMPONENT_BYTES: usize = 4096;
const POLICY: &str = "empty-default-or-single-damage-no-removals";
const DAMAGE_KEY: &str = "minecraft:damage";
const DAMAGE_ENCODING: &str = "nonnegative-canonical-varint";

/// Unknown and absent are distinct from a present zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentFact {
    Unknown,
    Absent,
    Present(u32),
}

#[derive(Debug, Clone, Copy)]
pub struct EffectiveItemClaim<'a> {
    pub role: ItemRole,
    pub key: &'a str,
    pub max_stack_size: ComponentFact,
    pub max_damage: ComponentFact,
    pub damage: ComponentFact,
    pub default_baseline: Option<[u8; 32]>,
    pub rule_semantics: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Copy)]
pub struct SyntheticComponentInput<'a> {
    pub version: &'a str,
    pub protocol: i32,
    pub data_version: i32,
    /// Exactly seven rows, already in ItemRole::ALL order. These are claims,
    /// never substituted from source-declared expectations by this encoder.
    pub items: &'a [EffectiveItemClaim<'a>],
    /// Optional caller claim. The consumer's ID3 expectation and independent
    /// qualification are outside this leaf. Negative wire words are refused.
    pub observed_damage_id: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentEncodeError {
    Target,
    Count,
    RoleOrder,
    Key,
    NegativeDamageId,
    Capacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentStatus {
    SyntheticUnqualified,
}

#[derive(Debug)]
pub struct SyntheticComponentBytes {
    bytes: [u8; MAX_COMPONENT_BYTES],
    length: usize,
}
impl SyntheticComponentBytes {
    pub fn status(&self) -> ComponentStatus {
        ComponentStatus::SyntheticUnqualified
    }
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    fn append(&mut self, bytes: &[u8]) -> Result<(), ComponentEncodeError> {
        let end = self
            .length
            .checked_add(bytes.len())
            .ok_or(ComponentEncodeError::Capacity)?;
        self.bytes
            .get_mut(self.length..end)
            .ok_or(ComponentEncodeError::Capacity)?
            .copy_from_slice(bytes);
        self.length = end;
        Ok(())
    }
    fn string(&mut self, text: &str) -> Result<(), ComponentEncodeError> {
        self.append(
            &u32::try_from(text.len())
                .map_err(|_| ComponentEncodeError::Capacity)?
                .to_be_bytes(),
        )?;
        self.append(text.as_bytes())
    }
    fn fact(&mut self, fact: ComponentFact) -> Result<(), ComponentEncodeError> {
        match fact {
            ComponentFact::Unknown => self.append(&[0]),
            ComponentFact::Absent => self.append(&[1]),
            ComponentFact::Present(value) => {
                self.append(&[2])?;
                self.append(&value.to_be_bytes())
            }
        }
    }
    fn digest(&mut self, digest: Option<[u8; 32]>) -> Result<(), ComponentEncodeError> {
        match digest {
            None => self.append(&[0]),
            Some(value) => {
                self.append(&[1])?;
                self.append(&value)
            }
        }
    }
}

/// Structural encoding only. All u32 facts, including native-ineligible values,
/// are representable for synthetic/draft comparisons. A digest, observed-ID
/// claim or successful encoding never establishes that an item is playable.
pub fn encode_synthetic_components(
    input: SyntheticComponentInput<'_>,
) -> Result<SyntheticComponentBytes, ComponentEncodeError> {
    if input.version != "26.3" || input.protocol != 777 || input.data_version != 5023 {
        return Err(ComponentEncodeError::Target);
    }
    if input.items.len() != ITEM_COUNT {
        return Err(ComponentEncodeError::Count);
    }
    for (row, role) in input.items.iter().zip(ItemRole::ALL) {
        if row.role != role {
            return Err(ComponentEncodeError::RoleOrder);
        }
        if row.key != role.key() {
            return Err(ComponentEncodeError::Key);
        }
    }
    if input.observed_damage_id.is_some_and(|value| value < 0) {
        return Err(ComponentEncodeError::NegativeDamageId);
    }
    let mut output = SyntheticComponentBytes {
        bytes: [0; MAX_COMPONENT_BYTES],
        length: 0,
    };
    output.append(b"Ironleaf/selected-item-components/v1\0")?;
    output.append(&input.protocol.to_be_bytes())?;
    output.append(&input.data_version.to_be_bytes())?;
    output.string(input.version)?;
    for row in input.items {
        output.string(row.key)?;
        for fact in [row.max_stack_size, row.max_damage, row.damage] {
            output.fact(fact)?;
        }
        output.digest(row.default_baseline)?;
        output.digest(row.rule_semantics)?;
    }
    for field in [POLICY, DAMAGE_KEY, DAMAGE_ENCODING] {
        output.string(field)?;
    }
    match input.observed_damage_id {
        None => output.append(&[0])?,
        Some(value) => {
            output.append(&[1])?;
            output.append(&value.to_be_bytes())?;
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    // Entire fixture is invented original data, not a native component dataset.
    fn rows() -> [EffectiveItemClaim<'static>; 7] {
        [
            EffectiveItemClaim {
                role: ItemRole::Log,
                key: "minecraft:oak_log",
                max_stack_size: ComponentFact::Present(64),
                max_damage: ComponentFact::Absent,
                damage: ComponentFact::Unknown,
                default_baseline: None,
                rule_semantics: Some([
                    21, 228, 178, 54, 126, 89, 34, 23, 145, 29, 218, 164, 42, 142, 13, 170, 237,
                    45, 254, 86, 111, 188, 145, 40, 99, 58, 236, 237, 225, 123, 5, 141,
                ]),
            },
            EffectiveItemClaim {
                role: ItemRole::Planks,
                key: "minecraft:oak_planks",
                max_stack_size: ComponentFact::Present(64),
                max_damage: ComponentFact::Absent,
                damage: ComponentFact::Absent,
                default_baseline: Some([
                    60, 1, 129, 147, 199, 51, 7, 234, 58, 93, 103, 22, 94, 200, 220, 135, 198, 198,
                    191, 29, 204, 126, 80, 71, 109, 139, 43, 174, 16, 225, 31, 119,
                ]),
                rule_semantics: Some([
                    66, 142, 155, 219, 223, 79, 145, 219, 159, 186, 97, 2, 137, 86, 49, 138, 176,
                    156, 191, 250, 241, 36, 92, 145, 143, 151, 136, 21, 124, 201, 130, 37,
                ]),
            },
            EffectiveItemClaim {
                role: ItemRole::Stick,
                key: "minecraft:stick",
                max_stack_size: ComponentFact::Present(64),
                max_damage: ComponentFact::Absent,
                damage: ComponentFact::Absent,
                default_baseline: Some([
                    88, 136, 2, 215, 60, 32, 16, 90, 159, 8, 144, 112, 81, 168, 114, 233, 122, 9,
                    114, 6, 24, 55, 206, 182, 145, 109, 59, 112, 163, 111, 84, 253,
                ]),
                rule_semantics: Some([
                    209, 92, 224, 232, 205, 184, 110, 39, 76, 59, 126, 179, 252, 90, 155, 159, 23,
                    236, 93, 209, 88, 164, 210, 197, 96, 32, 118, 249, 242, 93, 63, 73,
                ]),
            },
            EffectiveItemClaim {
                role: ItemRole::CraftingTable,
                key: "minecraft:crafting_table",
                max_stack_size: ComponentFact::Present(64),
                max_damage: ComponentFact::Absent,
                damage: ComponentFact::Absent,
                default_baseline: Some([
                    96, 70, 119, 242, 36, 130, 199, 126, 237, 20, 5, 19, 181, 13, 117, 26, 171,
                    191, 22, 109, 41, 161, 86, 215, 6, 231, 22, 43, 116, 53, 75, 68,
                ]),
                rule_semantics: Some([
                    74, 141, 31, 15, 123, 73, 70, 131, 64, 2, 1, 210, 168, 249, 14, 132, 221, 36,
                    9, 183, 141, 115, 182, 192, 192, 27, 130, 111, 60, 224, 104, 213,
                ]),
            },
            EffectiveItemClaim {
                role: ItemRole::Cobblestone,
                key: "minecraft:cobblestone",
                max_stack_size: ComponentFact::Present(64),
                max_damage: ComponentFact::Absent,
                damage: ComponentFact::Absent,
                default_baseline: Some([
                    120, 246, 81, 166, 114, 227, 236, 64, 106, 118, 182, 215, 74, 29, 52, 11, 134,
                    240, 166, 96, 127, 9, 131, 123, 37, 43, 31, 30, 161, 58, 186, 192,
                ]),
                rule_semantics: Some([
                    3, 126, 162, 224, 230, 6, 186, 241, 27, 105, 133, 15, 210, 234, 97, 9, 228, 97,
                    255, 75, 170, 41, 98, 216, 179, 194, 93, 232, 100, 28, 202, 221,
                ]),
            },
            EffectiveItemClaim {
                role: ItemRole::WoodenPickaxe,
                key: "minecraft:wooden_pickaxe",
                max_stack_size: ComponentFact::Present(1),
                max_damage: ComponentFact::Present(59),
                damage: ComponentFact::Present(0),
                default_baseline: Some([
                    125, 9, 40, 196, 152, 115, 171, 234, 28, 174, 86, 94, 24, 94, 229, 115, 173,
                    116, 202, 58, 204, 110, 214, 106, 20, 83, 41, 83, 143, 190, 228, 184,
                ]),
                rule_semantics: Some([
                    12, 68, 158, 138, 242, 199, 166, 113, 56, 203, 182, 46, 142, 190, 178, 97, 86,
                    27, 77, 107, 192, 80, 87, 66, 212, 226, 103, 102, 3, 194, 144, 235,
                ]),
            },
            EffectiveItemClaim {
                role: ItemRole::StonePickaxe,
                key: "minecraft:stone_pickaxe",
                max_stack_size: ComponentFact::Present(1),
                max_damage: ComponentFact::Present(131),
                damage: ComponentFact::Present(0),
                default_baseline: Some([
                    52, 180, 87, 142, 93, 55, 59, 70, 151, 30, 40, 91, 150, 52, 169, 223, 104, 30,
                    233, 234, 203, 82, 28, 152, 96, 35, 214, 114, 74, 138, 239, 254,
                ]),
                rule_semantics: Some([
                    165, 220, 45, 168, 201, 207, 162, 33, 128, 62, 24, 150, 211, 180, 146, 218,
                    171, 65, 27, 23, 110, 198, 251, 225, 54, 22, 115, 147, 95, 238, 152, 161,
                ]),
            },
        ]
    }
    fn input<'a>(items: &'a [EffectiveItemClaim<'a>]) -> SyntheticComponentInput<'a> {
        SyntheticComponentInput {
            version: "26.3",
            protocol: 777,
            data_version: 5023,
            items,
            observed_damage_id: Some(3),
        }
    }
    const GOLDEN: &str = "49726f6e6c6561662f73656c65637465642d6974656d2d636f6d706f6e656e74732f763100000003090000139f0000000432362e33000000116d696e6563726166743a6f616b5f6c6f6702000000400100000115e4b2367e592217911ddaa42a8e0daaed2dfe566fbc9128633aecede17b058d000000146d696e6563726166743a6f616b5f706c616e6b7302000000400101013c018193c73307ea3a5d67165ec8dc87c6c6bf1dcc7e50476d8b2bae10e11f7701428e9bdbdf4f91db9fba61028956318ab09cbffaf1245c918f9788157cc982250000000f6d696e6563726166743a737469636b0200000040010101588802d73c20105a9f08907051a872e97a0972061837ceb6916d3b70a36f54fd01d15ce0e8cdb86e274c3b7eb3fc5a9b9f17ec5dd158a4d2c5602076f9f25d3f49000000186d696e6563726166743a6372616674696e675f7461626c650200000040010101604677f22482c77eed140513b50d751aabbf166d29a156d706e7162b74354b44014a8d1f0f7b494683400201d2a8f90e84dd2409b78d73b6c0c01b826f3ce068d5000000156d696e6563726166743a636f62626c6573746f6e65020000004001010178f651a672e3ec406a76b6d74a1d340b86f0a6607f09837b252b1f1ea13abac001037ea2e0e606baf11b69850fd2ea6109e461ff4baa2962d8b3c25de8641ccadd000000186d696e6563726166743a776f6f64656e5f7069636b6178650200000001020000003b0200000000017d0928c49873abea1cae565e185ee573ad74ca3acc6ed66a145329538fbee4b8010c449e8af2c7a67138cbb62e8ebeb261561b4d6bc0505742d4e2676603c290eb000000176d696e6563726166743a73746f6e655f7069636b6178650200000001020000008302000000000134b4578e5d373b46971e285b9634a9df681ee9eacb521c986023d6724a8aeffe01a5dc2da8c9cfa221803e1896d3b492daab411b176ec6fbe1361673935fee98a10000002a656d7074792d64656661756c742d6f722d73696e676c652d64616d6167652d6e6f2d72656d6f76616c73000000106d696e6563726166743a64616d6167650000001c6e6f6e6e656761746976652d63616e6f6e6963616c2d766172696e740100000003";
    #[test]
    fn complete_mixed_tag_vector_is_exact_and_unqualified() -> Result<(), ComponentEncodeError> {
        let rows = rows();
        let bytes = encode_synthetic_components(input(&rows))?;
        let expected: Vec<u8> = GOLDEN
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                let d = |v: u8| if v <= b'9' { v - b'0' } else { v - b'a' + 10 };
                d(pair[0]) * 16 + d(pair[1])
            })
            .collect();
        assert_eq!(bytes.canonical_bytes(), expected);
        assert_eq!(bytes.canonical_bytes().len(), 823);
        assert_eq!(bytes.status(), ComponentStatus::SyntheticUnqualified);
        Ok(())
    }
    #[test]
    fn missing_extra_duplicate_and_reordered_rows_refuse() {
        let mut rows = rows();
        assert_eq!(
            encode_synthetic_components(input(&rows[..6])).err(),
            Some(ComponentEncodeError::Count)
        );
        let extra = [rows[0]; 8];
        assert_eq!(
            encode_synthetic_components(input(&extra)).err(),
            Some(ComponentEncodeError::Count)
        );
        rows[1] = rows[0];
        assert_eq!(
            encode_synthetic_components(input(&rows)).err(),
            Some(ComponentEncodeError::RoleOrder)
        );
        let mut rows = self::rows();
        rows.swap(0, 1);
        assert_eq!(
            encode_synthetic_components(input(&rows)).err(),
            Some(ComponentEncodeError::RoleOrder)
        );
    }
    #[test]
    fn wrong_target_key_and_negative_wire_identity_refuse() {
        let rows = rows();
        let mut i = input(&rows);
        i.protocol = 778;
        assert_eq!(
            encode_synthetic_components(i).err(),
            Some(ComponentEncodeError::Target)
        );
        let mut i = input(&rows);
        i.data_version = 0;
        assert_eq!(
            encode_synthetic_components(i).err(),
            Some(ComponentEncodeError::Target)
        );
        let mut i = input(&rows);
        i.version = "26.4";
        assert_eq!(
            encode_synthetic_components(i).err(),
            Some(ComponentEncodeError::Target)
        );
        let mut i = input(&rows);
        i.observed_damage_id = Some(-1);
        assert_eq!(
            encode_synthetic_components(i).err(),
            Some(ComponentEncodeError::NegativeDamageId)
        );
        let mut rows = self::rows();
        rows[0].key = "minecraft:stone";
        assert_eq!(
            encode_synthetic_components(input(&rows)).err(),
            Some(ComponentEncodeError::Key)
        );
    }
    #[test]
    fn unknown_absent_zero_and_nonzero_are_distinct() -> Result<(), ComponentEncodeError> {
        let mut rows = rows();
        let mut results = Vec::new();
        for fact in [
            ComponentFact::Unknown,
            ComponentFact::Absent,
            ComponentFact::Present(0),
            ComponentFact::Present(1),
        ] {
            rows[0].damage = fact;
            results.push(encode_synthetic_components(input(&rows))?);
        }
        for (i, a) in results.iter().enumerate() {
            for b in &results[..i] {
                assert_ne!(a.canonical_bytes(), b.canonical_bytes());
            }
        }
        Ok(())
    }
    #[test]
    fn null_zero_and_nonzero_digest_claims_are_distinct_unqualified()
    -> Result<(), ComponentEncodeError> {
        let mut rows = rows();
        let mut results = Vec::new();
        for digest in [None, Some([0; 32]), Some([255; 32])] {
            rows[0].default_baseline = digest;
            let result = encode_synthetic_components(input(&rows))?;
            assert_eq!(result.status(), ComponentStatus::SyntheticUnqualified);
            results.push(result);
        }
        assert_ne!(results[0].canonical_bytes(), results[1].canonical_bytes());
        assert_ne!(results[1].canonical_bytes(), results[2].canonical_bytes());
        rows[0].rule_semantics = None;
        let changed = encode_synthetic_components(input(&rows))?;
        assert_ne!(changed.canonical_bytes(), results[2].canonical_bytes());
        Ok(())
    }
    #[test]
    fn optional_wire_claim_and_non_native_scalar_do_not_qualify() -> Result<(), ComponentEncodeError>
    {
        let mut rows = rows();
        rows[6].max_damage = ComponentFact::Present(u32::MAX);
        rows[6].max_stack_size = ComponentFact::Present(0);
        let mut results = Vec::new();
        for id in [None, Some(0), Some(3), Some(i32::MAX)] {
            let mut i = input(&rows);
            i.observed_damage_id = id;
            let result = encode_synthetic_components(i)?;
            assert_eq!(result.status(), ComponentStatus::SyntheticUnqualified);
            assert!(result.canonical_bytes().len() <= MAX_COMPONENT_BYTES);
            results.push(result);
        }
        for (i, a) in results.iter().enumerate() {
            for b in &results[..i] {
                assert_ne!(a.canonical_bytes(), b.canonical_bytes());
            }
        }
        Ok(())
    }
    #[test]
    fn maximum_typed_shape_is_bounded_and_repeatable() -> Result<(), ComponentEncodeError> {
        let mut rows = rows();
        for row in &mut rows {
            row.max_stack_size = ComponentFact::Present(u32::MAX);
            row.max_damage = ComponentFact::Present(u32::MAX);
            row.damage = ComponentFact::Present(u32::MAX);
            row.default_baseline = Some([255; 32]);
            row.rule_semantics = Some([255; 32]);
        }
        let a = encode_synthetic_components(input(&rows))?;
        let b = encode_synthetic_components(input(&rows))?;
        assert!(a.canonical_bytes().len() <= MAX_COMPONENT_BYTES);
        assert_eq!(a.canonical_bytes(), b.canonical_bytes());
        Ok(())
    }
}
