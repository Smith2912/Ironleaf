//! Original composed ground-to-storage transfer. No wire, login or harvest grant.
use crate::actors::{
    ActorError, ActorHandle, ActorPickupError, ActorPickupReport, Actors, PreparedActorPickup,
};
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_sim::{
    ground_items::{GroundChange, GroundItem, GroundItemError, GroundItems, PreparedGroundChange},
    inventory::{Inventory, InventoryLayout, InventorySession, Stack},
};
use ironleaf_world::chunk_position;

/// Trusted controlled-world scope. This is an original finite policy, not a
/// Minecraft pickup radius or a substitute for sealed session identity.
#[derive(Debug, Clone, Copy)]
pub struct PickupPolicy {
    chunk: ChunkPos,
    minimum_y: i32,
    maximum_y: i32,
    radius: f64,
    layout: InventoryLayout,
    maximum_staged_slots: usize,
    region_radius: Option<u32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupError {
    Policy,
    Boundary,
    Reach,
    Ground(GroundItemError),
    Actor(ActorError),
    Inventory(ActorPickupError),
    MissingItem,
    StaleGround,
    StackChanged,
}
impl PickupPolicy {
    pub fn new(
        chunk: ChunkPos,
        minimum_y: i32,
        maximum_y: i32,
        radius: f64,
        layout: InventoryLayout,
        maximum_staged_slots: usize,
    ) -> Result<Self, PickupError> {
        if minimum_y > maximum_y
            || !radius.is_finite()
            || !(0.0..=4.0).contains(&radius)
            || maximum_staged_slots > crate::actors::MAXIMUM_STAGED_ACTOR_SLOTS
            || layout.slot_count() > maximum_staged_slots
        {
            return Err(PickupError::Policy);
        }
        Ok(Self {
            chunk,
            minimum_y,
            maximum_y,
            radius,
            layout,
            maximum_staged_slots,
            region_radius: None,
        })
    }
    pub(crate) fn with_region(mut self) -> Self {
        self.region_radius = Some(1);
        self
    }
    pub(crate) fn with_region_radius(mut self, radius: u32) -> Self {
        self.region_radius = Some(radius);
        self
    }
    fn admits(self, position: BlockPos) -> bool {
        let chunk = chunk_position(position);
        let inside = match self.region_radius {
            Some(radius) => {
                let bound = u64::from(radius);
                i64::from(chunk.x).abs_diff(i64::from(self.chunk.x)) <= bound
                    && i64::from(chunk.z).abs_diff(i64::from(self.chunk.z)) <= bound
            }
            None => chunk == self.chunk,
        };
        inside && position.y >= self.minimum_y && position.y <= self.maximum_y
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickupIntent {
    pub actor: ActorHandle,
    pub actor_revision: u64,
    pub menu_revision: u64,
    pub ground_revision: u64,
    pub item_id: u64,
    pub expected_stack: Stack,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickupReport {
    pub inventory: ActorPickupReport,
    pub before: GroundItem,
    pub after: Option<GroundItem>,
    pub removed: Stack,
}
#[must_use = "admit the complete pickup output before commit, or drop unchanged"]
pub struct PreparedGroundPickup<'a> {
    inventory: PreparedActorPickup<'a>,
    ground: PreparedGroundChange<'a>,
    report: PickupReport,
}
const _: () = assert!(core::mem::size_of::<PreparedGroundPickup<'static>>() <= 1024);
impl PreparedGroundPickup<'_> {
    pub fn preview_inventory(&self) -> &Inventory {
        self.inventory.preview_inventory()
    }
    pub fn preview_ground(&self) -> &[GroundItem] {
        self.ground.preview()
    }
    pub fn report(&self) -> PickupReport {
        self.report
    }
    pub fn commit(self) -> PickupReport {
        self.inventory.commit();
        self.ground.commit();
        self.report
    }
}

/// Only resources already owned by `ground` can be credited through this API.
/// Actor/menu/ground revisions and exact source stack fence retries. All fallible
/// work and complete previews precede either infallible commit. Partial capacity
/// leaves the exact remainder on the same ground ID; cursor/auxiliary slots stay.
pub fn prepare_ground_pickup<'a>(
    actors: &'a mut Actors,
    session: &'a mut InventorySession,
    ground: &'a mut GroundItems,
    intent: PickupIntent,
    policy: PickupPolicy,
) -> Result<PreparedGroundPickup<'a>, PickupError> {
    if intent.ground_revision != ground.revision() {
        return Err(PickupError::StaleGround);
    }
    let item = ground
        .items()
        .iter()
        .find(|item| item.id == intent.item_id)
        .copied()
        .ok_or(PickupError::MissingItem)?;
    if item.stack != intent.expected_stack {
        return Err(PickupError::StackChanged);
    }
    if ground.tick() < item.available_at {
        return Err(PickupError::Ground(GroundItemError::PickupDelayed {
            now: ground.tick(),
            available_at: item.available_at,
        }));
    }
    let actor = actors.view(intent.actor).map_err(PickupError::Actor)?;
    if actor.revision != intent.actor_revision {
        return Err(PickupError::Actor(ActorError::RevisionMismatch {
            expected: intent.actor_revision,
            actual: actor.revision,
        }));
    }
    if !policy.admits(actor.position) || !policy.admits(item.position) {
        return Err(PickupError::Boundary);
    }
    let squared = [
        f64::from(item.position.x) - f64::from(actor.position.x),
        f64::from(item.position.y) - f64::from(actor.position.y),
        f64::from(item.position.z) - f64::from(actor.position.z),
    ]
    .iter()
    .map(|value| value * value)
    .sum::<f64>();
    if squared > policy.radius * policy.radius {
        return Err(PickupError::Reach);
    }
    let inventory = actors
        .prepare_pickup_credit(
            intent.actor,
            intent.actor_revision,
            session,
            intent.menu_revision,
            item.stack,
            policy.layout,
            policy.maximum_staged_slots,
        )
        .map_err(PickupError::Inventory)?;
    let ground = ground
        .prepare_take(
            intent.ground_revision,
            item.id,
            item.stack,
            inventory.report().accepted,
        )
        .map_err(PickupError::Ground)?;
    let GroundChange::Taken {
        before,
        removed,
        after,
    } = ground.change()
    else {
        return Err(PickupError::Policy);
    };
    let report = PickupReport {
        inventory: inventory.report(),
        before,
        after,
        removed,
    };
    Ok(PreparedGroundPickup {
        inventory,
        ground,
        report,
    })
}
