//! One controlled player handback. Identity bytes are a host assertion, never
//! authentication; production binding must compare sealed service evidence.
use ironleaf_integration::{actors::ActorState, edit_owner::ChunkEditor};
use ironleaf_sim::inventory::{Inventory, InventorySession, ItemId, Stack};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack},
    playable::{IdentityEntry, PlayableLimits, PlayableRecord, validate_playable_record},
};
use ironleaf_world::snapshot::SnapshotLimits;

pub const STORAGE_SLOTS: usize = 36;
pub const PLAYER_CUSTODY_SLOTS: usize = 41;
/// Legacy record cursor index. New records append the cursor after all 41 roles.
/// Neither private cursor index is a player-menu slot.
pub const CURSOR_SLOT: usize = STORAGE_SLOTS;
/// Finite controlled digging yard: three foundation layers, fifteen removable
/// targets and eight starter placements fit without widening the record codec.
/// Older slab records remain valid; loading never regenerates saved blocks.
pub const MAXIMUM_WORLD_ENTRIES: usize = 1024;
pub const LIMITS: PlayableLimits = PlayableLimits {
    maximum_bytes: 65536,
    maximum_identities: 1,
    world: SnapshotLimits {
        maximum_bytes: 65000,
        maximum_entries: MAXIMUM_WORLD_ENTRIES,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 512,
        maximum_actors: 1,
        maximum_slots_per_actor: 42,
        maximum_total_slots: 42,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustodyError {
    Shape,
    ItemPolicy,
    Allocation,
    World,
    Record,
}

#[must_use = "retain or coherently checkpoint world, inventory and cursor together"]
pub struct SessionCustody {
    editor: ChunkEditor,
    actor: ActorState,
    cursor: InventorySession,
    identity: [u8; 16],
}

impl std::fmt::Debug for SessionCustody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionCustody { world_and_private_player_state: retained }")
    }
}
impl SessionCustody {
    /// Trusted handback only; these bytes do not establish a verified identity.
    pub fn from_parts(
        editor: ChunkEditor,
        actor: ActorState,
        cursor: InventorySession,
        identity: [u8; 16],
    ) -> Self {
        Self {
            editor,
            actor,
            cursor,
            identity,
        }
    }
    pub fn editor(&self) -> &ChunkEditor {
        &self.editor
    }
    pub fn actor(&self) -> &ActorState {
        &self.actor
    }
    pub fn cursor(&self) -> &InventorySession {
        &self.cursor
    }
    pub fn matches_identity(&self, identity: &[u8; 16]) -> bool {
        &self.identity == identity
    }
    pub fn item_count(&self) -> u64 {
        self.actor
            .inventory
            .slots()
            .iter()
            .copied()
            .chain([self.cursor.cursor()])
            .flatten()
            .map(|stack| u64::from(stack.count()))
            .sum()
    }
    pub fn into_parts(self) -> (ChunkEditor, ActorState, InventorySession) {
        (self.editor, self.actor, self.cursor)
    }
    /// Existing coherent record format, one identity and one actor. Cursor lives
    /// after the owned slots: legacy 37-entry or explicit 42-entry shape.
    /// No second file or independent epoch; exact length disambiguates custody.
    pub fn record(&self, world_id: [u8; 16]) -> Result<PlayableRecord, CustodyError> {
        let slots = self.actor.inventory.slots().len();
        if !matches!(slots, STORAGE_SLOTS | PLAYER_CUSTODY_SLOTS)
            || self.actor.inventory.max_count() != 8
        {
            return Err(CustodyError::Shape);
        }
        let mut inventory = Vec::new();
        inventory
            .try_reserve_exact(slots + 1)
            .map_err(|_| CustodyError::Allocation)?;
        let mut total = 0u32;
        for stack in self
            .actor
            .inventory
            .slots()
            .iter()
            .copied()
            .chain([self.cursor.cursor()])
        {
            if let Some(stack) = stack {
                if stack.item() != ItemId(23) || stack.count() > 8 {
                    return Err(CustodyError::ItemPolicy);
                }
                total = total
                    .checked_add(stack.count())
                    .ok_or(CustodyError::ItemPolicy)?;
            }
            inventory.push(stack.map(|stack| StoredStack {
                item: stack.item().0,
                count: stack.count(),
            }));
        }
        if total > 8 {
            return Err(CustodyError::ItemPolicy);
        }
        let world = self
            .editor
            .prepare_checkpoint()
            .map_err(|_| CustodyError::World)?
            .snapshot()
            .clone();
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(1)
            .map_err(|_| CustodyError::Allocation)?;
        entries.push(StoredActor {
            slot: 0,
            revision: 0,
            position: self.actor.position,
            maximum_stack_count: 8,
            inventory,
        });
        let mut identities = Vec::new();
        identities
            .try_reserve_exact(1)
            .map_err(|_| CustodyError::Allocation)?;
        identities.push(IdentityEntry {
            key: self.identity,
            slot: 0,
            revision: 0,
        });
        let record = PlayableRecord {
            world_id,
            world,
            actors: ActorRecord { entries },
            identities,
            motions: Vec::new(),
        };
        validate_playable_record(&record, LIMITS).map_err(|_| CustodyError::Record)?;
        Ok(record)
    }
    /// Decoded data is private staging, not a login grant. The actual service
    /// UUID must match before a caller projects this actor to a connection.
    pub fn from_record(record: &PlayableRecord, generation: u64) -> Result<Self, CustodyError> {
        validate_playable_record(record, LIMITS).map_err(|_| CustodyError::Record)?;
        // Until motion is retained by this owner, refuse its entire saved shape
        // before reconstructing inventory/editor state instead of stripping it.
        if !record.motions.is_empty()
            || generation == 0
            || record.actors.entries.len() != 1
            || record.identities.len() != 1
        {
            return Err(CustodyError::Shape);
        }
        let actor = &record.actors.entries[0];
        if actor.slot != 0
            || actor.revision != 0
            || actor.maximum_stack_count != 8
            || !matches!(actor.inventory.len(), 37 | 42)
        {
            return Err(CustodyError::Shape);
        }
        // The legacy record's entry36 is its cursor, never crafting input36.
        let slots = actor.inventory.len() - 1;
        let mut inventory =
            Inventory::new(slots, slots, 8).map_err(|_| CustodyError::Allocation)?;
        let mut total = 0u32;
        let mut carried = None;
        for (index, entry) in actor.inventory.iter().enumerate() {
            let stack = match entry {
                None => None,
                Some(value) => {
                    if value.item != 23 || value.count == 0 || value.count > 8 {
                        return Err(CustodyError::ItemPolicy);
                    }
                    total = total
                        .checked_add(value.count)
                        .ok_or(CustodyError::ItemPolicy)?;
                    Some(
                        Stack::new(ItemId(value.item), value.count)
                            .map_err(|_| CustodyError::ItemPolicy)?,
                    )
                }
            };
            if index == slots {
                carried = stack;
            } else {
                inventory
                    .set_slot(index, stack)
                    .map_err(|_| CustodyError::Shape)?;
            }
        }
        if total > 8 {
            return Err(CustodyError::ItemPolicy);
        }
        let cursor = InventorySession::with_cursor(carried);
        let editor =
            ChunkEditor::from_stored(record.world.clone(), generation, MAXIMUM_WORLD_ENTRIES)
                .map_err(|_| CustodyError::World)?;
        Ok(Self::from_parts(
            editor,
            ActorState {
                position: actor.position,
                inventory,
            },
            cursor,
            record.identities[0].key,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::{BlockPos, BlockState, ChunkPos};
    use ironleaf_sim::inventory::{ClickButton, InventoryAction, InventoryLayout};
    use ironleaf_world::ChunkSnapshot;
    fn fixture(carried: bool) -> Result<SessionCustody, String> {
        let editor = ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(2),
                entries: Vec::new(),
            },
            264,
        )
        .map_err(|error| format!("{error:?}"))?;
        let mut inventory = Inventory::new(36, 36, 8).map_err(|error| format!("{error:?}"))?;
        let stack = Stack::new(ItemId(23), 8).map_err(|error| format!("{error:?}"))?;
        inventory
            .set_slot(0, Some(stack))
            .map_err(|error| format!("{error:?}"))?;
        let mut cursor = InventorySession::new();
        if carried {
            let _ = cursor
                .prepare(
                    &mut inventory,
                    InventoryLayout::player_storage(),
                    0,
                    InventoryAction::Click {
                        slot: 0,
                        button: ClickButton::Right,
                    },
                    36,
                )
                .map_err(|error| format!("{error:?}"))?
                .commit();
        }
        Ok(SessionCustody::from_parts(
            editor,
            ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
                inventory,
            },
            cursor,
            [7; 16],
        ))
    }
    #[test]
    fn saved_motion_refuses_without_discarding_borrowed_inventory_cursor_or_bits()
    -> Result<(), String> {
        let saved = fixture(true)?;
        let mut record = saved.record([3; 16]).map_err(|e| format!("{e:?}"))?;
        let actor = &record.actors.entries[0];
        record
            .motions
            .push(ironleaf_storage::playable::MotionEntry {
                slot: actor.slot,
                revision: actor.revision,
                position_bits: [
                    f64::from(actor.position.x) + 0.5,
                    f64::from(actor.position.y) + 0.25,
                    f64::from(actor.position.z) + 0.5,
                ]
                .map(f64::to_bits),
                vertical_velocity_bits: (-0.5f64).to_bits(),
                flags: 0x1e,
            });
        let before = record.clone();
        validate_playable_record(&record, LIMITS).map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            SessionCustody::from_record(&record, 1),
            Err(CustodyError::Shape)
        ));
        assert_eq!(record, before);
        assert_eq!(saved.item_count(), 8);
        assert_eq!(saved.cursor().cursor().map(|stack| stack.count()), Some(4));
        Ok(())
    }

    #[test]
    fn existing_record_roundtrip_preserves_storage_cursor_identity_and_exhaustion()
    -> Result<(), String> {
        let owner = fixture(true)?;
        let record = owner
            .record([4; 16])
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(record.actors.entries[0].inventory.len(), 37);
        assert_eq!(
            record.actors.entries[0].inventory[0].map(|stack| stack.count),
            Some(4)
        );
        assert_eq!(
            record.actors.entries[0].inventory[CURSOR_SLOT].map(|stack| stack.count),
            Some(4)
        );
        let bytes = ironleaf_storage::playable::encode_playable_record(&record, LIMITS)
            .map_err(|error| format!("{error:?}"))?;
        let decoded = ironleaf_storage::playable::decode_playable_record(&bytes, LIMITS)
            .map_err(|error| format!("{error:?}"))?;
        let restored =
            SessionCustody::from_record(&decoded, 1).map_err(|error| format!("{error:?}"))?;
        assert!(restored.matches_identity(&[7; 16]));
        assert!(!restored.matches_identity(&[8; 16]));
        assert_eq!(restored.actor.inventory, owner.actor.inventory);
        assert_eq!(restored.cursor.cursor(), owner.cursor.cursor());
        let mut exhausted = record;
        exhausted.actors.entries[0].inventory.fill(None);
        let restored =
            SessionCustody::from_record(&exhausted, 2).map_err(|error| format!("{error:?}"))?;
        assert!(restored.actor.inventory.slots().iter().all(Option::is_none));
        assert_eq!(restored.cursor.cursor(), None);
        assert_eq!(
            restored
                .record([4; 16])
                .map_err(|error| format!("{error:?}"))?
                .actors
                .entries[0]
                .inventory,
            vec![None; 37]
        );
        Ok(())
    }
    #[test]
    fn unsupported_shape_identity_incoherence_and_minted_totals_are_refused() -> Result<(), String>
    {
        let owner = fixture(true)?;
        let original = owner
            .record([4; 16])
            .map_err(|error| format!("{error:?}"))?;
        let mut bad = original.clone();
        bad.actors.entries[0].inventory[1] = Some(StoredStack { item: 23, count: 1 });
        assert!(matches!(
            SessionCustody::from_record(&bad, 1),
            Err(CustodyError::ItemPolicy)
        ));
        let mut bad = original.clone();
        bad.identities[0].revision = 1;
        assert!(SessionCustody::from_record(&bad, 1).is_err());
        let mut bad = original.clone();
        bad.actors.entries[0].inventory.pop();
        assert!(SessionCustody::from_record(&bad, 1).is_err());
        let mut bad = original.clone();
        bad.actors.entries[0].inventory[0] = Some(StoredStack { item: 24, count: 4 });
        assert!(SessionCustody::from_record(&bad, 1).is_err());
        assert!(SessionCustody::from_record(&original, 0).is_err());
        assert_eq!(owner.cursor.cursor().map(Stack::count), Some(4));
        Ok(())
    }
    #[test]
    fn debug_does_not_expose_identity_or_items() -> Result<(), String> {
        assert_eq!(
            format!("{:?}", fixture(true)?),
            "SessionCustody { world_and_private_player_state: retained }"
        );
        Ok(())
    }

    #[test]
    fn auxiliary_roles_and_cursor_roundtrip_without_reinterpreting_legacy_cursor()
    -> Result<(), String> {
        let legacy = fixture(true)?;
        let legacy_record = legacy
            .record([4; 16])
            .map_err(|error| format!("{error:?}"))?;
        let restored =
            SessionCustody::from_record(&legacy_record, 1).map_err(|error| format!("{error:?}"))?;
        assert_eq!(restored.actor.inventory.slots().len(), 36);
        assert_eq!(restored.cursor.cursor().map(Stack::count), Some(4));

        let (editor, mut actor, _) = restored.into_parts();
        actor.inventory = Inventory::new(41, 41, 8).map_err(|error| format!("{error:?}"))?;
        for slot in 36..40 {
            actor
                .inventory
                .set_slot(
                    slot,
                    Some(Stack::new(ItemId(23), 1).map_err(|error| format!("{error:?}"))?),
                )
                .map_err(|error| format!("{error:?}"))?;
        }
        actor
            .inventory
            .set_slot(
                40,
                Some(Stack::new(ItemId(23), 2).map_err(|error| format!("{error:?}"))?),
            )
            .map_err(|error| format!("{error:?}"))?;
        let owner = SessionCustody::from_parts(
            editor,
            actor,
            InventorySession::with_cursor(Some(
                Stack::new(ItemId(23), 2).map_err(|error| format!("{error:?}"))?,
            )),
            [7; 16],
        );
        let record = owner
            .record([4; 16])
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(record.actors.entries[0].inventory.len(), 42);
        let bytes = ironleaf_storage::playable::encode_playable_record(&record, LIMITS)
            .map_err(|error| format!("{error:?}"))?;
        let decoded = ironleaf_storage::playable::decode_playable_record(&bytes, LIMITS)
            .map_err(|error| format!("{error:?}"))?;
        let restored =
            SessionCustody::from_record(&decoded, 2).map_err(|error| format!("{error:?}"))?;
        assert_eq!(restored.actor.inventory, owner.actor.inventory);
        assert_eq!(restored.cursor.cursor(), owner.cursor.cursor());
        assert_eq!(restored.item_count(), 8);
        assert_eq!(
            restored.actor.inventory.slots()[36].map(Stack::count),
            Some(1)
        );
        assert_eq!(
            restored.actor.inventory.slots()[40].map(Stack::count),
            Some(2)
        );

        for length in 38..=41 {
            let mut ambiguous = record.clone();
            ambiguous.actors.entries[0].inventory.truncate(length);
            assert!(matches!(
                SessionCustody::from_record(&ambiguous, 2),
                Err(CustodyError::Shape)
            ));
        }
        for slot in [36, 40, 41] {
            let mut minted = record.clone();
            minted.actors.entries[0].inventory[slot] = Some(StoredStack { item: 23, count: 3 });
            assert!(matches!(
                SessionCustody::from_record(&minted, 2),
                Err(CustodyError::ItemPolicy)
            ));
            let mut foreign = record.clone();
            foreign.actors.entries[0].inventory[slot] = Some(StoredStack { item: 24, count: 1 });
            assert!(matches!(
                SessionCustody::from_record(&foreign, 2),
                Err(CustodyError::ItemPolicy)
            ));
        }
        Ok(())
    }
}
