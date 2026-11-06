//! Inactive original finite projection. Complete caller declarations confer no
//! native registry/material-property, transport, mutation or session authority.
use crate::controlled_menu_binding::{ControlledMenuPublication, PreparedMenuPublication};
use crate::{
    fractional_survival::{ControlledMenuContext, ControlledSnapshot, PreparedControlledInventory},
    section_projection::{MapLimits, ProjectionError, StateMapping, StateRegistryMap},
    survival_resources::{SurvivalResourceError, SurvivalResourceProfile},
};
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayError, GameplayLimits, GameplayPayload},
    gameplay_inventory::{
        self, ContainerContent, ContainerContentEnvelope, InventoryCodecError, InventoryLimits,
        InventoryPayload, InventoryStack,
    },
    item_entities::{self, EntityCodecError, ItemEntityPacket},
    packed_position::{self, PackedPositionError},
    section_wire::{FiniteBlockCatalogue, SectionError},
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::{
    crafting::MatchedRecipe,
    crafting_grid::OwnedTableInputs,
    inventory::{Inventory, InventoryLayout, Stack},
};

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
    ProfileMismatch,
    MenuContext,
    Preview,
    PublicationStamp,
    PublicationKind,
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
/// Semantic layout only. It carries no native menu number or send authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledMenuKind {
    Player,
    Table,
    /// Withdrawal-only retained inputs after reconnect; no recipe result.
    Recovery,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledMenuRole {
    Result,
    PlayerInput(usize),
    TableInput(usize),
    UnsupportedArmor(usize),
    Storage(usize),
    Hotbar(usize),
    Offhand,
}
/// Read-only projection values, not custody. The values carry no container/state
/// identity; explicit staging below uses caller-bound metadata and a separate
/// codec. The existing player encoder stays separate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlledMenuProjection {
    kind: ControlledMenuKind,
    slots: [Option<InventoryStack>; 46],
    cursor: Option<InventoryStack>,
}
impl ControlledMenuProjection {
    pub fn kind(&self) -> ControlledMenuKind {
        self.kind
    }
    pub fn slots(&self) -> &[Option<InventoryStack>; 46] {
        &self.slots
    }
    pub fn cursor(&self) -> Option<InventoryStack> {
        self.cursor
    }
    /// Indices in Storage/Hotbar identify original player backing slots;
    /// input indices identify the corresponding row-major grid cell.
    pub fn role(&self, slot: usize) -> Option<ControlledMenuRole> {
        use ControlledMenuRole as R;
        match (self.kind, slot) {
            (_, 0) => Some(R::Result),
            (ControlledMenuKind::Player, 1..=4) => Some(R::PlayerInput(slot - 1)),
            (ControlledMenuKind::Player, 5..=8) => Some(R::UnsupportedArmor(slot - 5)),
            (ControlledMenuKind::Player, 9..=35) => Some(R::Storage(slot)),
            (ControlledMenuKind::Player, 36..=44) => Some(R::Hotbar(slot - 36)),
            (ControlledMenuKind::Player, 45) => Some(R::Offhand),
            (ControlledMenuKind::Table | ControlledMenuKind::Recovery, 1..=9) => {
                Some(R::TableInput(slot - 1))
            }
            (ControlledMenuKind::Table | ControlledMenuKind::Recovery, 10..=36) => {
                Some(R::Storage(slot - 1))
            }
            (ControlledMenuKind::Table | ControlledMenuKind::Recovery, 37..=45) => {
                Some(R::Hotbar(slot - 37))
            }
            _ => None,
        }
    }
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
    pub(crate) fn wire_items(&self) -> [i32; 7] {
        self.items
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
    /// Borrow the current authoritative owner. Result display is derived by
    /// its preview accessor, never supplied by the caller or counted as custody.
    pub fn project_current(
        &self,
        view: &ControlledSnapshot<'_>,
    ) -> Result<ControlledMenuProjection, SurvivalProjectionError> {
        if view.config().profile() != self.profile {
            return Err(SurvivalProjectionError::ProfileMismatch);
        }
        self.project_menu(
            view.actor().inventory,
            view.menu().cursor(),
            view.table(),
            view.context(),
            view.recipe_preview()
                .map_err(|_| SurvivalProjectionError::Preview)?,
        )
    }
    /// Borrow the actual prepared candidate through encoding/admission. The
    /// guard's consumed-recipe report is deliberately not a result preview.
    pub fn project_prepared(
        &self,
        candidate: &PreparedControlledInventory<'_>,
    ) -> Result<ControlledMenuProjection, SurvivalProjectionError> {
        // This existing immutable snapshot supplies the rendering profile;
        // policy/transaction authority remains with the complete owner guard.
        if candidate.resource_snapshot().profile != self.profile {
            return Err(SurvivalProjectionError::ProfileMismatch);
        }
        self.project_menu(
            candidate.inventory(),
            candidate.cursor(),
            candidate.table(),
            candidate.context(),
            candidate
                .recipe_preview()
                .map_err(|_| SurvivalProjectionError::Preview)?,
        )
    }
    /// Explicit reconnect projection. Ordinary menu projection continues to
    /// refuse retained inputs, so recovery cannot silently become a table.
    pub fn project_recovery_current(
        &self,
        view: &ControlledSnapshot<'_>,
    ) -> Result<ControlledMenuProjection, SurvivalProjectionError> {
        if view.config().profile() != self.profile {
            return Err(SurvivalProjectionError::ProfileMismatch);
        }
        self.project_recovery(
            view.actor().inventory,
            view.menu().cursor(),
            view.table(),
            view.context(),
        )
    }
    pub fn project_recovery_prepared(
        &self,
        candidate: &PreparedControlledInventory<'_>,
    ) -> Result<ControlledMenuProjection, SurvivalProjectionError> {
        if candidate.resource_snapshot().profile != self.profile {
            return Err(SurvivalProjectionError::ProfileMismatch);
        }
        self.project_recovery(
            candidate.inventory(),
            candidate.cursor(),
            candidate.table(),
            candidate.context(),
        )
    }
    fn project_recovery(
        &self,
        inventory: &Inventory,
        cursor: Option<Stack>,
        table: &OwnedTableInputs,
        context: ControlledMenuContext,
    ) -> Result<ControlledMenuProjection, SurvivalProjectionError> {
        if context != ControlledMenuContext::RetainedTable {
            return Err(SurvivalProjectionError::MenuContext);
        }
        self.project_menu_inner(inventory, cursor, table, context, None, true)
    }
    /// Stage a content BODY from the current owner and caller-bound codec
    /// metadata. This does not validate an active container/state lifecycle or
    /// grant send authority. It reserves no other transaction outputs.
    pub fn stage_current_menu_content(
        &self,
        view: &ControlledSnapshot<'_>,
        container_id: i32,
        state_id: i32,
        limits: InventoryLimits,
    ) -> Result<Vec<u8>, SurvivalProjectionError> {
        Self::stage_menu_content(self.project_current(view)?, container_id, state_id, limits)
    }
    /// Borrow the same prepared candidate through projection and bounded
    /// encoding. Failure leaves the guard available for discard/retry; success
    /// returns only staged bytes and neither commits nor publishes the action.
    pub fn stage_prepared_menu_content(
        &self,
        candidate: &PreparedControlledInventory<'_>,
        container_id: i32,
        state_id: i32,
        limits: InventoryLimits,
    ) -> Result<Vec<u8>, SurvivalProjectionError> {
        Self::stage_menu_content(
            self.project_prepared(candidate)?,
            container_id,
            state_id,
            limits,
        )
    }
    /// Stage only after matching the supplied private stamp to the actual
    /// publication guard and its kind to this owner's current semantic view.
    /// Guard construction checked publication expectations under an exclusive
    /// binding borrow. Actual connection attachment/replay/send remain external.
    pub fn stage_bound_current_menu_content(
        &self,
        view: &ControlledSnapshot<'_>,
        publication: &PreparedMenuPublication<'_>,
        stamp: ControlledMenuPublication,
        limits: InventoryLimits,
    ) -> Result<Vec<u8>, SurvivalProjectionError> {
        if stamp != publication.publication() {
            return Err(SurvivalProjectionError::PublicationStamp);
        }
        let projection = if stamp.kind() == ControlledMenuKind::Recovery {
            self.project_recovery_current(view)?
        } else {
            self.project_current(view)?
        };
        Self::stage_bound_projection(projection, stamp, limits)
    }
    /// Borrow BOTH candidates without committing either. Content encoding is
    /// not complete model/history/output admission; discard/retry stays with
    /// the caller, and no independent commit or send is performed here.
    pub fn stage_bound_prepared_menu_content(
        &self,
        candidate: &PreparedControlledInventory<'_>,
        publication: &PreparedMenuPublication<'_>,
        stamp: ControlledMenuPublication,
        limits: InventoryLimits,
    ) -> Result<Vec<u8>, SurvivalProjectionError> {
        if stamp != publication.publication() {
            return Err(SurvivalProjectionError::PublicationStamp);
        }
        let projection = if stamp.kind() == ControlledMenuKind::Recovery {
            self.project_recovery_prepared(candidate)?
        } else {
            self.project_prepared(candidate)?
        };
        Self::stage_bound_projection(projection, stamp, limits)
    }
    fn stage_bound_projection(
        projection: ControlledMenuProjection,
        stamp: ControlledMenuPublication,
        limits: InventoryLimits,
    ) -> Result<Vec<u8>, SurvivalProjectionError> {
        if projection.kind() != stamp.kind() {
            return Err(SurvivalProjectionError::PublicationKind);
        }
        Self::stage_menu_content(projection, stamp.container_id(), stamp.state_id(), limits)
    }
    fn stage_menu_content(
        projection: ControlledMenuProjection,
        container_id: i32,
        state_id: i32,
        limits: InventoryLimits,
    ) -> Result<Vec<u8>, SurvivalProjectionError> {
        gameplay_inventory::encode_container_content(
            &ContainerContentEnvelope {
                container_id,
                content: ContainerContent {
                    state_id,
                    slots: projection.slots,
                    carried: projection.cursor,
                },
            },
            limits,
        )
        .map_err(SurvivalProjectionError::Inventory)
    }
    fn project_menu(
        &self,
        inventory: &Inventory,
        cursor: Option<Stack>,
        table: &OwnedTableInputs,
        context: ControlledMenuContext,
        result: Option<MatchedRecipe>,
    ) -> Result<ControlledMenuProjection, SurvivalProjectionError> {
        self.project_menu_inner(inventory, cursor, table, context, result, false)
    }
    fn project_menu_inner(
        &self,
        inventory: &Inventory,
        cursor: Option<Stack>,
        table: &OwnedTableInputs,
        context: ControlledMenuContext,
        result: Option<MatchedRecipe>,
        recovery: bool,
    ) -> Result<ControlledMenuProjection, SurvivalProjectionError> {
        if inventory.slots().len() != 41 || inventory.max_count() != self.profile.stack_limit() {
            return Err(SurvivalProjectionError::InventoryShape);
        }
        let mut slots = [None; 46];
        let kind = match context {
            ControlledMenuContext::Player => {
                if !table.is_empty() {
                    return Err(SurvivalProjectionError::InventoryShape);
                }
                for (backing, stack) in inventory.slots().iter().copied().enumerate() {
                    let menu = InventoryLayout::player_custody_menu_index(backing)
                        .map_err(|_| SurvivalProjectionError::InventoryShape)?;
                    let menu = usize::try_from(menu)
                        .map_err(|_| SurvivalProjectionError::InventoryShape)?;
                    slots[menu] = stack.map(|s| self.stack(s)).transpose()?;
                }
                ControlledMenuKind::Player
            }
            ControlledMenuContext::Table(_) | ControlledMenuContext::RetainedTable => {
                if context == ControlledMenuContext::RetainedTable && !recovery {
                    return Err(SurvivalProjectionError::MenuContext);
                }
                if inventory.slots()[36..40].iter().any(Option::is_some) {
                    return Err(SurvivalProjectionError::InventoryShape);
                }
                for (cell, stack) in table.cells().iter().copied().enumerate() {
                    slots[cell + 1] = stack.map(|s| self.stack(s)).transpose()?;
                }
                for backing in 9..36 {
                    slots[backing + 1] = inventory.slots()[backing]
                        .map(|s| self.stack(s))
                        .transpose()?;
                }
                for backing in 0..9 {
                    slots[backing + 37] = inventory.slots()[backing]
                        .map(|s| self.stack(s))
                        .transpose()?;
                }
                // The owner's offhand is retained, but has no table wire slot.
                if recovery {
                    ControlledMenuKind::Recovery
                } else {
                    ControlledMenuKind::Table
                }
            }
        };
        slots[0] = result.map(|m| self.stack(m.output)).transpose()?;
        Ok(ControlledMenuProjection {
            kind,
            slots,
            cursor: cursor.map(|s| self.stack(s)).transpose()?,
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
