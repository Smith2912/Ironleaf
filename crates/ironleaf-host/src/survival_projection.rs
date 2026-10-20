//! Inactive original finite projection. Complete caller declarations confer no
//! native registry/material-property, transport, mutation or session authority.
use ironleaf_integration::{
    section_projection::{MapLimits, ProjectionError, StateMapping, StateRegistryMap},
    survival_resources::{SurvivalResourceError, SurvivalResourceProfile},
};
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayError, GameplayLimits, GameplayPayload},
    gameplay_inventory::{
        self, ContainerContent, InventoryCodecError, InventoryLimits, InventoryPayload,
        InventoryStack,
    },
    item_entities::{self, EntityCodecError, ItemEntityPacket},
    packed_position::{self, PackedPositionError},
    section_wire::{FiniteBlockCatalogue, SectionError},
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::inventory::{Inventory, InventoryLayout, Stack};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurvivalProjectionError {
    Incomplete,
    Alias,
    NegativeId,
    Air,
    ToolPolicy,
    UnknownItem,
    UnknownState,
    InventoryShape,
    State,
    Allocation,
    Stack(SurvivalResourceError),
    Map(ProjectionError),
    Section(SectionError),
    Inventory(InventoryCodecError),
    Gameplay(GameplayError),
    Entity(EntityCodecError),
    Position(PackedPositionError),
}
#[derive(Debug)]
pub struct FiniteSurvivalBindings {
    profile: SurvivalResourceProfile,
    items: [i32; 7],
    mappings: Vec<StateMapping>,
    map: StateRegistryMap,
    section: FiniteBlockCatalogue,
}
impl FiniteSurvivalBindings {
    /// Items: log/planks/stick/table/cobble/wood pick/stone pick. State entries
    /// must cover exactly the profile's six states and explicit protected set.
    /// The original fixed Overworld renderer keeps its existing wire air0 policy.
    /// All other IDs are complete opaque caller inputs; no native defaults exist.
    pub fn new(
        profile: SurvivalResourceProfile,
        items: [i32; 7],
        states: &[StateMapping],
    ) -> Result<Self, SurvivalProjectionError> {
        if items.iter().any(|&id| id < 0) {
            return Err(SurvivalProjectionError::NegativeId);
        }
        if items
            .iter()
            .enumerate()
            .any(|(i, id)| items[..i].contains(id))
        {
            return Err(SurvivalProjectionError::Alias);
        }
        let rules = profile.rules();
        if [rules.wooden_durability(), rules.stone_durability()]
            .iter()
            .any(|&n| n > i32::MAX as u32 + 1)
        {
            return Err(SurvivalProjectionError::ToolPolicy);
        }
        let protected = profile.protected_solids();
        let length = 6 + protected.iter().flatten().count();
        if states.len() != length {
            return Err(SurvivalProjectionError::Incomplete);
        }
        let model = profile.states();
        for (i, entry) in states.iter().enumerate() {
            if !model.contains(&entry.state) && !protected.contains(&Some(entry.state)) {
                return Err(SurvivalProjectionError::UnknownState);
            }
            if entry.external_id < 0 {
                return Err(SurvivalProjectionError::NegativeId);
            }
            if states[..i]
                .iter()
                .any(|old| old.state == entry.state || old.external_id == entry.external_id)
            {
                return Err(SurvivalProjectionError::Alias);
            }
        }
        if !states
            .iter()
            .any(|e| e.state == model[0] && e.external_id == 0)
        {
            return Err(SurvivalProjectionError::Air);
        }
        let mut ids = [0; 14];
        for (i, entry) in states.iter().enumerate() {
            ids[i] = entry.external_id;
        }
        let section = FiniteBlockCatalogue::new(0, &ids[..length])
            .map_err(SurvivalProjectionError::Section)?;
        let map = StateRegistryMap::new(
            states,
            MapLimits {
                maximum_entries: 14,
            },
        )
        .map_err(SurvivalProjectionError::Map)?;
        let mut mappings = Vec::new();
        mappings
            .try_reserve_exact(length)
            .map_err(|_| SurvivalProjectionError::Allocation)?;
        mappings.extend_from_slice(states);
        Ok(Self {
            profile,
            items,
            mappings,
            map,
            section,
        })
    }
    pub fn profile(&self) -> SurvivalResourceProfile {
        self.profile
    }
    pub fn mappings(&self) -> &[StateMapping] {
        &self.mappings
    }
    pub fn map(&self) -> &StateRegistryMap {
        &self.map
    }
    pub fn section_catalogue(&self) -> &FiniteBlockCatalogue {
        &self.section
    }
    pub fn block_id(&self, state: BlockState) -> Result<i32, SurvivalProjectionError> {
        self.mappings
            .iter()
            .find(|e| e.state == state)
            .map(|e| e.external_id)
            .ok_or(SurvivalProjectionError::UnknownState)
    }
    pub fn stack(&self, stack: Stack) -> Result<InventoryStack, SurvivalProjectionError> {
        self.profile
            .stack_units(stack)
            .map_err(SurvivalProjectionError::Stack)?;
        let p = self.profile.items();
        let ids = [
            p.log,
            p.planks,
            p.stick,
            p.table,
            p.cobblestone,
            p.wooden_pickaxe,
            p.stone_pickaxe,
        ];
        let index = ids
            .iter()
            .position(|&id| id == stack.item())
            .ok_or(SurvivalProjectionError::UnknownItem)?;
        let damage = stack
            .wear()
            .and_then(|w| (w.damage() != 0).then_some(w.damage()));
        Ok(InventoryStack {
            count: u8::try_from(stack.count())
                .map_err(|_| SurvivalProjectionError::InventoryShape)?,
            item_id: self.items[index],
            damage,
        })
    }
    /// Existing player mapping only. Result/equipment cells are left empty;
    /// neither table inputs nor derived recipe output are extra player custody.
    pub fn player_content(
        &self,
        inventory: &Inventory,
        cursor: Option<Stack>,
        state_id: i32,
    ) -> Result<ContainerContent, SurvivalProjectionError> {
        if inventory.slots().len() != 41 || inventory.max_count() != self.profile.stack_limit() {
            return Err(SurvivalProjectionError::InventoryShape);
        }
        if state_id < 0 {
            return Err(SurvivalProjectionError::State);
        }
        let mut slots = [None; 46];
        for (index, value) in inventory.slots().iter().copied().enumerate() {
            let menu = InventoryLayout::player_custody_menu_index(index)
                .map_err(|_| SurvivalProjectionError::InventoryShape)?;
            let menu =
                usize::try_from(menu).map_err(|_| SurvivalProjectionError::InventoryShape)?;
            slots[menu] = value.map(|s| self.stack(s)).transpose()?;
        }
        Ok(ContainerContent {
            state_id,
            slots,
            carried: cursor.map(|s| self.stack(s)).transpose()?,
        })
    }
    pub fn encode_player_content(
        &self,
        inventory: &Inventory,
        cursor: Option<Stack>,
        state_id: i32,
        limits: InventoryLimits,
    ) -> Result<Vec<u8>, SurvivalProjectionError> {
        let content = self.player_content(inventory, cursor, state_id)?;
        gameplay_inventory::encode_inventory_payload(&InventoryPayload::Content(content), limits)
            .map_err(SurvivalProjectionError::Inventory)
    }
    pub fn block_update(
        &self,
        position: BlockPos,
        state: BlockState,
        limits: GameplayLimits,
    ) -> Result<GameplayPayload, SurvivalProjectionError> {
        let packed_position = packed_position::pack(position.x, position.y, position.z)
            .map_err(SurvivalProjectionError::Position)?;
        gameplay::encode_clientbound(
            &ClientboundGameplay::BlockUpdate {
                packed_position,
                state_id: self.block_id(state)?,
            },
            limits,
        )
        .map_err(SurvivalProjectionError::Gameplay)
    }
    pub fn entity_stack(
        &self,
        id: i32,
        stack: Stack,
        maximum_bytes: usize,
    ) -> Result<Vec<u8>, SurvivalProjectionError> {
        item_entities::encode(
            ItemEntityPacket::Stack {
                id,
                stack: self.stack(stack)?,
            },
            maximum_bytes,
        )
        .map_err(SurvivalProjectionError::Entity)
    }
}
