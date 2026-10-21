//! Finite stock mining-tool profiles with caller-resolved target facts.
//!
//! This original policy has no item IDs, registry catalog or tag closure loader.
//! It covers unmodified material pickaxes, axes, shovels and hoes, and an empty
//! hand. It does not authorize destruction, loot, wear, statistics or creative
//! actions. See the accompanying MINING_TOOL_PROFILE-20261021 handoff for the
//! retained reference facts and remaining compatibility gates.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolFamily {
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Sword,
    Shears,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolTier {
    Wood,
    Stone,
    Copper,
    Iron,
    Diamond,
    Gold,
    Netherite,
}

/// Material facts, independent of any registered item or patched stack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TierProperties {
    pub efficient_speed: f32,
    pub maximum_durability: u32,
}

impl ToolTier {
    pub fn properties(self) -> TierProperties {
        let (efficient_speed, maximum_durability) = match self {
            Self::Wood => (2.0, 59),
            Self::Stone => (4.0, 131),
            Self::Copper => (5.0, 190),
            Self::Iron => (6.0, 250),
            Self::Diamond => (8.0, 1561),
            Self::Gold => (12.0, 32),
            Self::Netherite => (9.0, 2031),
        };
        TierProperties {
            efficient_speed,
            maximum_durability,
        }
    }
}

/// The caller must establish the current stack's component identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentProfile {
    UnmodifiedStock,
    Modified,
    Unresolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldTool {
    /// Empty hand, not an arbitrary item assumed to lack a TOOL component.
    Hand,
    Stock {
        family: ToolFamily,
        tier: ToolTier,
        components: ComponentProfile,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFlag {
    Yes,
    No,
    Unresolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockMiningBehavior {
    Ordinary,
    Exceptional,
    Unresolved,
}

/// Memberships for one target in the effective tags for this family and tier.
///
/// `mineable` refers to that family's efficient-mining tag; `incorrect_for_tier`
/// refers to that material's drop-denial tag. These are independent facts.
/// The caller owns target identity, pack identity and complete tag resolution;
/// this type records a claim, not a certificate that a closure was observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetToolTags {
    pub family: ToolFamily,
    pub tier: ToolTier,
    pub mineable: KnownFlag,
    pub incorrect_for_tier: KnownFlag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningTarget {
    pub behavior: BlockMiningBehavior,
    pub requires_correct_tool: KnownFlag,
    /// Not required for an empty hand. Required for a supported stock tool.
    pub tags: Option<TargetToolTags>,
}

/// Stock component values, not current remaining durability or committed wear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockToolMetadata {
    pub maximum_durability: u32,
    pub component_damage_per_block: u32,
    pub component_allows_creative_destruction: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedMiningTool {
    /// Feed this into the existing mining-rate policy before player modifiers.
    pub base_speed: f32,
    /// TOOL rule result; independent of the target's correct-tool requirement.
    pub correct_for_drops: bool,
    /// Ordinary harvest gate, not a promise of any actual loot.
    pub harvest_eligible: bool,
    pub stock: Option<StockToolMetadata>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolProfileError {
    ExceptionalBlock,
    UnresolvedBlockBehavior,
    UnresolvedToolRequirement,
    UnsupportedFamily(ToolFamily),
    ModifiedComponents,
    UnresolvedComponents,
    MissingTargetTags,
    TagProfileMismatch,
    UnresolvedMineableMembership,
    UnresolvedIncorrectMembership,
}

/// Resolve only the finite ordinary stock profile. All relevant unknowns refuse.
///
/// An incorrect-tier membership denies correct-for-drops without removing the
/// efficient speed supplied by an independent mineable membership. No runtime
/// rule list, registry ordinal, item mapping or tag data is synthesized here.
pub fn resolve_mining_tool(
    held: HeldTool,
    target: MiningTarget,
) -> Result<ResolvedMiningTool, ToolProfileError> {
    match target.behavior {
        BlockMiningBehavior::Ordinary => {}
        BlockMiningBehavior::Exceptional => return Err(ToolProfileError::ExceptionalBlock),
        BlockMiningBehavior::Unresolved => return Err(ToolProfileError::UnresolvedBlockBehavior),
    }
    let requires_correct_tool = match target.requires_correct_tool {
        KnownFlag::Yes => true,
        KnownFlag::No => false,
        KnownFlag::Unresolved => return Err(ToolProfileError::UnresolvedToolRequirement),
    };
    let HeldTool::Stock {
        family,
        tier,
        components,
    } = held
    else {
        return Ok(ResolvedMiningTool {
            base_speed: 1.0,
            correct_for_drops: false,
            harvest_eligible: !requires_correct_tool,
            stock: None,
        });
    };
    if !matches!(
        family,
        ToolFamily::Pickaxe | ToolFamily::Axe | ToolFamily::Shovel | ToolFamily::Hoe
    ) {
        return Err(ToolProfileError::UnsupportedFamily(family));
    }
    match components {
        ComponentProfile::UnmodifiedStock => {}
        ComponentProfile::Modified => return Err(ToolProfileError::ModifiedComponents),
        ComponentProfile::Unresolved => return Err(ToolProfileError::UnresolvedComponents),
    }
    let tags = target.tags.ok_or(ToolProfileError::MissingTargetTags)?;
    if tags.family != family || tags.tier != tier {
        return Err(ToolProfileError::TagProfileMismatch);
    }
    let mineable = match tags.mineable {
        KnownFlag::Yes => true,
        KnownFlag::No => false,
        KnownFlag::Unresolved => return Err(ToolProfileError::UnresolvedMineableMembership),
    };
    let incorrect = match tags.incorrect_for_tier {
        KnownFlag::Yes => true,
        KnownFlag::No => false,
        KnownFlag::Unresolved => return Err(ToolProfileError::UnresolvedIncorrectMembership),
    };
    let material = tier.properties();
    let correct_for_drops = mineable && !incorrect;
    Ok(ResolvedMiningTool {
        base_speed: if mineable {
            material.efficient_speed
        } else {
            1.0
        },
        correct_for_drops,
        harvest_eligible: !requires_correct_tool || correct_for_drops,
        stock: Some(StockToolMetadata {
            maximum_durability: material.maximum_durability,
            component_damage_per_block: 1,
            component_allows_creative_destruction: true,
        }),
    })
}
