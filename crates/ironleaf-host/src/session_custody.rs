//! One controlled player handback. Identity bytes are a host assertion, never
//! authentication; production binding must compare sealed service evidence.
use crate::motion_checkpoint::{capture_snapshot, retained_motion};
use ironleaf_integration::{
    actors::ActorState, edit_owner::ChunkEditor, fractional_survival::FractionalSessionParts,
};
use ironleaf_sim::{
    inventory::{Inventory, InventorySession, ItemId},
    player_motion::MotionSnapshot,
};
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

#[must_use = "retain or coherently checkpoint world, items, cursor, motion and resource budgets together"]
pub struct SessionCustody {
    editor: ChunkEditor,
    actor: ActorState,
    cursor: InventorySession,
    identity: [u8; 16],
    motion: Option<MotionSnapshot>,
    resources: Option<ironleaf_integration::resource_custody::ResourceSessionSnapshot>,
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
            motion: None,
            resources: None,
        }
    }
    /// Complete trusted handback; retained motion is not a profile, collision or
    /// authentication assertion. Failure to encode it preserves this owner.
    pub fn from_motion_parts(parts: FractionalSessionParts, identity: [u8; 16]) -> Self {
        Self {
            editor: parts.editor,
            actor: parts.actor,
            cursor: parts.cursor,
            identity,
            motion: parts.motion,
            resources: parts.resources,
        }
    }
    pub fn motion_snapshot(&self) -> Option<MotionSnapshot> {
        self.motion
    }
    pub fn resource_snapshot(
        &self,
    ) -> Option<&ironleaf_integration::resource_custody::ResourceSessionSnapshot> {
        self.resources.as_ref()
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
    /// Inventory/cursor count only, not conservation evidence for resource mode.
    /// Ground items and world material require the complete paired ledger.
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
    pub fn into_parts(self) -> FractionalSessionParts {
        FractionalSessionParts {
            editor: self.editor,
            actor: self.actor,
            cursor: self.cursor,
            motion: self.motion,
            resources: self.resources,
        }
    }
    /// Existing coherent record format, one identity and one actor. Cursor lives
    /// after the owned slots: legacy 37-entry or explicit 42-entry shape.
    /// No second file or independent epoch; exact length disambiguates custody.
    pub fn record(&self, world_id: [u8; 16]) -> Result<PlayableRecord, CustodyError> {
        let slots = self.actor.inventory.slots().len();
        if !matches!(slots, STORAGE_SLOTS | PLAYER_CUSTODY_SLOTS)
            || self.actor.inventory.max_count()
                != self
                    .resources
                    .as_ref()
                    .map_or(8, |value| value.ledger.profile.resource_stack_limit())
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
                if self.resources.is_none()
                    && (stack.item() != ItemId(23) || stack.count() > 8 || stack.wear().is_some())
                {
                    return Err(CustodyError::ItemPolicy);
                }
                if self.resources.is_none() {
                    total = total
                        .checked_add(stack.count())
                        .ok_or(CustodyError::ItemPolicy)?;
                }
            }
            inventory.push(stack.map(|stack| {
                StoredStack {
                    item: stack.item().0,
                    count: stack.count(),
                    wear: stack
                        .wear()
                        .map(|wear| ironleaf_storage::actors::StoredToolWear {
                            damage: wear.damage(),
                            maximum: wear.maximum(),
                        }),
                }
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
            maximum_stack_count: self.actor.inventory.max_count(),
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
        let mut motions = Vec::new();
        if let Some(snapshot) = self.motion {
            motions
                .try_reserve_exact(1)
                .map_err(|_| CustodyError::Allocation)?;
            motions.push(capture_snapshot(0, 0, snapshot));
        }
        let record = PlayableRecord {
            world_id,
            world,
            actors: ActorRecord { entries },
            identities,
            motions,
            resources: self
                .resources
                .as_ref()
                .map(crate::resource_checkpoint::capture_resources)
                .transpose()?,
        };
        validate_playable_record(&record, LIMITS).map_err(|_| CustodyError::Record)?;
        Ok(record)
    }
    /// Decoded data is private staging, not a login grant. The actual service
    /// UUID must match before a caller projects this actor to a connection.
    pub fn from_record(record: &PlayableRecord, generation: u64) -> Result<Self, CustodyError> {
        // This validates the whole record (including every motion association)
        // before inventory/editor allocation. Physics remains a projection gate.
        let motion = retained_motion(record, LIMITS, 0).map_err(|_| CustodyError::Record)?;
        if generation == 0 || record.actors.entries.len() != 1 || record.identities.len() != 1 {
            return Err(CustodyError::Shape);
        }
        let actor = &record.actors.entries[0];
        if actor.slot != 0
            || actor.revision != 0
            || actor.maximum_stack_count
                != record
                    .resources
                    .as_ref()
                    .map_or(8, |value| value.profile.resource_stack_limit)
            || !matches!(actor.inventory.len(), 37 | 42)
        {
            return Err(CustodyError::Shape);
        }
        // The legacy record's entry36 is its cursor, never crafting input36.
        let slots = actor.inventory.len() - 1;
        let mut inventory = Inventory::new(slots, slots, actor.maximum_stack_count)
            .map_err(|_| CustodyError::Allocation)?;
        let mut total = 0u32;
        let mut carried = None;
        for (index, entry) in actor.inventory.iter().enumerate() {
            let stack = match entry {
                None => None,
                Some(value) => {
                    if record.resources.is_none()
                        && (value.item != 23
                            || value.count == 0
                            || value.count > 8
                            || value.wear.is_some())
                    {
                        return Err(CustodyError::ItemPolicy);
                    }
                    if record.resources.is_none() {
                        total = total
                            .checked_add(value.count)
                            .ok_or(CustodyError::ItemPolicy)?;
                    }
                    Some(crate::resource_checkpoint::retained_stack(*value)?)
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
        Ok(Self::from_motion_parts(
            FractionalSessionParts {
                editor,
                actor: ActorState {
                    position: actor.position,
                    inventory,
                },
                cursor,
                motion,
                resources: record
                    .resources
                    .as_ref()
                    .map(crate::resource_checkpoint::retained_resources)
                    .transpose()?,
            },
            record.identities[0].key,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::{BlockPos, BlockState, ChunkPos};
    use ironleaf_sim::inventory::{ClickButton, InventoryAction, InventoryLayout, Stack};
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
    fn unprojectable_tool_wear_refuses_without_erasing_live_or_borrowed_custody()
    -> Result<(), String> {
        use ironleaf_sim::inventory::ToolWear;
        use ironleaf_storage::actors::StoredToolWear;
        let mut owner = fixture(false)?;
        let tool = Stack::tool(
            ItemId(23),
            ToolWear::new(7, 10).map_err(|e| format!("{e:?}"))?,
        );
        owner
            .actor
            .inventory
            .set_slot(0, Some(tool))
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(owner.record([4; 16]), Err(CustodyError::ItemPolicy));
        assert_eq!(owner.actor.inventory.slots()[0], Some(tool));
        let mut raw = fixture(false)?
            .record([4; 16])
            .map_err(|e| format!("{e:?}"))?;
        raw.actors.entries[0].inventory[0] = Some(StoredStack {
            item: 23,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 7,
                maximum: 10,
            }),
        });
        validate_playable_record(&raw, LIMITS).map_err(|e| format!("{e:?}"))?;
        let before = raw.clone();
        assert!(matches!(
            SessionCustody::from_record(&raw, 1),
            Err(CustodyError::ItemPolicy)
        ));
        assert_eq!(raw, before);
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
        bad.actors.entries[0].inventory[1] = Some(StoredStack {
            item: 23,
            count: 1,
            wear: None,
        });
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
        bad.actors.entries[0].inventory[0] = Some(StoredStack {
            item: 24,
            count: 4,
            wear: None,
        });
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

        let FractionalSessionParts {
            editor,
            mut actor,
            cursor: _,
            motion,
            resources: _,
        } = restored.into_parts();
        assert!(motion.is_none());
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
            minted.actors.entries[0].inventory[slot] = Some(StoredStack {
                item: 23,
                count: 3,
                wear: None,
            });
            assert!(matches!(
                SessionCustody::from_record(&minted, 2),
                Err(CustodyError::ItemPolicy)
            ));
            let mut foreign = record.clone();
            foreign.actors.entries[0].inventory[slot] = Some(StoredStack {
                item: 24,
                count: 1,
                wear: None,
            });
            assert!(matches!(
                SessionCustody::from_record(&foreign, 2),
                Err(CustodyError::ItemPolicy)
            ));
        }
        Ok(())
    }

    fn motion_fixture(snapshot: MotionSnapshot) -> Result<SessionCustody, String> {
        use ironleaf_world::LocalBlockPos;
        let mut parts = fixture(true)?.into_parts();
        parts.editor = ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(2),
                entries: vec![(LocalBlockPos { x: 9, y: 0, z: 9 }, BlockState(9))],
            },
            MAXIMUM_WORLD_ENTRIES,
        )
        .map_err(|e| format!("{e:?}"))?;
        parts.actor.inventory = Inventory::new(41, 41, 8).map_err(|e| format!("{e:?}"))?;
        for (slot, count) in [(0, 1), (36, 1), (37, 1), (38, 1), (39, 1), (40, 2)] {
            parts
                .actor
                .inventory
                .set_slot(
                    slot,
                    Some(Stack::new(ItemId(23), count).map_err(|e| format!("{e:?}"))?),
                )
                .map_err(|e| format!("{e:?}"))?;
        }
        parts.cursor = InventorySession::with_cursor(Some(
            Stack::new(ItemId(23), 1).map_err(|e| format!("{e:?}"))?,
        ));
        parts.actor.position = BlockPos {
            x: snapshot.position[0].floor() as i32,
            y: snapshot.position[1].floor() as i32,
            z: snapshot.position[2].floor() as i32,
        };
        parts.motion = Some(snapshot);
        Ok(SessionCustody::from_motion_parts(parts, [7; 16]))
    }
    fn midair_snapshot() -> MotionSnapshot {
        MotionSnapshot {
            position: [8.5, 1.875, 8.25],
            vertical_velocity: -0.25,
            grounded: false,
            jump_held: true,
            jump_delay: 0,
            controls: ironleaf_sim::ground_locomotion::GroundControls {
                crouching: true,
                sprinting: true,
                jump_requested: false,
            },
        }
    }

    #[test]
    fn exact_motion_world_all_roles_and_cursor_roundtrip_without_profile_or_geometry_inference()
    -> Result<(), String> {
        let midair = midair_snapshot();
        let mut signed_zero = midair;
        signed_zero.position = [-0.0, -0.0, 8.25];
        signed_zero.vertical_velocity = -0.0;
        signed_zero.grounded = true;
        signed_zero.jump_held = false;
        signed_zero.controls.jump_requested = true;
        for snapshot in [midair, signed_zero] {
            let owner = motion_fixture(snapshot)?;
            let record = owner.record([4; 16]).map_err(|e| format!("{e:?}"))?;
            assert_eq!(record.actors.entries[0].inventory.len(), 42);
            assert_eq!(record.motions, vec![capture_snapshot(0, 0, snapshot)]);
            assert_eq!(record.identities[0].slot, 0);
            assert_eq!(record.identities[0].revision, 0);
            assert_eq!(record.actors.entries[0].revision, 0);
            let bytes = ironleaf_storage::playable::encode_playable_record(&record, LIMITS)
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(bytes[4], 4);
            let decoded = ironleaf_storage::playable::decode_playable_record(&bytes, LIMITS)
                .map_err(|e| format!("{e:?}"))?;
            let restored =
                SessionCustody::from_record(&decoded, 1).map_err(|e| format!("{e:?}"))?;
            assert_eq!(restored.item_count(), 8);
            assert_eq!(restored.actor().inventory, owner.actor().inventory);
            assert_eq!(restored.cursor().cursor(), owner.cursor().cursor());
            assert!(restored.matches_identity(&[7; 16]));
            let retained = restored
                .motion_snapshot()
                .ok_or("missing retained motion")?;
            assert_eq!(
                capture_snapshot(0, 0, retained),
                capture_snapshot(0, 0, snapshot)
            );
            let repeated = restored.record([4; 16]).map_err(|e| format!("{e:?}"))?;
            assert_eq!(repeated, record);
            let parts = restored.into_parts();
            assert_eq!(
                capture_snapshot(0, 0, parts.motion.ok_or("typed handback lost motion")?),
                record.motions[0]
            );
            assert_eq!(parts.actor.inventory, owner.actor().inventory);
            assert_eq!(parts.cursor.cursor(), owner.cursor().cursor());
            assert_eq!(
                parts
                    .editor
                    .prepare_checkpoint()
                    .map_err(|e| format!("{e:?}"))?
                    .snapshot(),
                &record.world
            );
            // Motion presence never restores synthetic items after exhaustion.
            let mut exhausted = record;
            exhausted.actors.entries[0].inventory.fill(None);
            let empty = SessionCustody::from_record(&exhausted, 2).map_err(|e| format!("{e:?}"))?;
            assert_eq!(empty.item_count(), 0);
            assert!(empty.motion_snapshot().is_some());
            assert_eq!(
                empty.record([4; 16]).map_err(|e| format!("{e:?}"))?,
                exhausted
            );
        }
        Ok(())
    }

    #[test]
    fn malformed_motion_is_refused_without_changing_the_borrowed_record_or_live_owner()
    -> Result<(), String> {
        let owner = motion_fixture(midair_snapshot())?;
        let record = owner.record([4; 16]).map_err(|e| format!("{e:?}"))?;
        for bad in 0..8 {
            let mut invalid = record.clone();
            match bad {
                0 => invalid.motions[0].slot = 1,
                1 => invalid.motions[0].revision = 1,
                2 => invalid.identities[0].revision = 1,
                3 => invalid.motions[0].flags |= 0x80,
                4 => invalid.motions[0].position_bits[0] = f64::NAN.to_bits(),
                5 => invalid.motions[0].vertical_velocity_bits = f64::INFINITY.to_bits(),
                6 => invalid.motions[0].position_bits[0] = 9.5f64.to_bits(),
                _ => invalid.motions.push(invalid.motions[0]),
            }
            let before = invalid.clone();
            assert!(matches!(
                SessionCustody::from_record(&invalid, 1),
                Err(CustodyError::Record)
            ));
            assert_eq!(invalid, before);
            assert_eq!(owner.record([4; 16]).map_err(|e| format!("{e:?}"))?, record);
            assert_eq!(owner.item_count(), 8);
            assert_eq!(owner.cursor().cursor().map(Stack::count), Some(1));
        }
        Ok(())
    }

    #[test]
    fn invalid_motion_encoding_retains_complete_typed_handback_and_legacy_stays_v1()
    -> Result<(), String> {
        let legacy = fixture(true)?;
        assert!(legacy.motion_snapshot().is_none());
        let record = legacy.record([4; 16]).map_err(|e| format!("{e:?}"))?;
        let bytes = ironleaf_storage::playable::encode_playable_record(&record, LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(bytes[4], 1);
        let restored = SessionCustody::from_record(&record, 1).map_err(|e| format!("{e:?}"))?;
        assert!(restored.motion_snapshot().is_none());
        assert_eq!(
            ironleaf_storage::playable::encode_playable_record(
                &restored.record([4; 16]).map_err(|e| format!("{e:?}"))?,
                LIMITS
            )
            .map_err(|e| format!("{e:?}"))?,
            bytes
        );
        let mut parts = legacy.into_parts();
        assert!(parts.motion.is_none());
        parts.motion = Some(midair_snapshot());
        let moving_legacy = SessionCustody::from_motion_parts(parts, [7; 16]);
        let moving_record = moving_legacy
            .record([4; 16])
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(moving_record.actors.entries[0].inventory.len(), 37);
        assert_eq!(
            moving_record.actors.entries[0].inventory[36].map(|stack| stack.count),
            Some(4)
        );
        assert_eq!(
            moving_record.motions,
            vec![capture_snapshot(0, 0, midair_snapshot())]
        );
        let encoded = ironleaf_storage::playable::encode_playable_record(&moving_record, LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(encoded[4], 4);
        let decoded = ironleaf_storage::playable::decode_playable_record(&encoded, LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        let retained_legacy =
            SessionCustody::from_record(&decoded, 2).map_err(|e| format!("{e:?}"))?;
        assert_eq!(retained_legacy.actor().inventory.slots().len(), 36);
        assert_eq!(retained_legacy.cursor().cursor().map(Stack::count), Some(4));
        assert_eq!(
            retained_legacy
                .record([4; 16])
                .map_err(|e| format!("{e:?}"))?,
            moving_record
        );
        let mut parts = retained_legacy.into_parts();
        let mut invalid = midair_snapshot();
        invalid.position[0] = f64::INFINITY;
        parts.motion = Some(invalid);
        let owner = SessionCustody::from_motion_parts(parts, [7; 16]);
        assert_eq!(owner.record([4; 16]), Err(CustodyError::Record));
        assert_eq!(
            capture_snapshot(0, 0, owner.motion_snapshot().ok_or("lost invalid staging")?),
            capture_snapshot(0, 0, invalid)
        );
        assert_eq!(owner.item_count(), 8);
        assert_eq!(owner.cursor().cursor().map(Stack::count), Some(4));
        let parts = owner.into_parts();
        assert_eq!(
            capture_snapshot(0, 0, parts.motion.ok_or("lost failed motion")?),
            capture_snapshot(0, 0, invalid)
        );
        Ok(())
    }

    fn resource_fixture() -> Result<SessionCustody, String> {
        use ironleaf_integration::{
            mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
            resource_custody::ResourceSessionSnapshot,
        };
        use ironleaf_sim::{ground_items::GroundItems, inventory::ToolWear};
        let mut owner = fixture(true)?;
        owner
            .actor
            .inventory
            .set_slot(
                1,
                Some(Stack::tool(
                    ItemId(24),
                    ToolWear::new(7, 10).map_err(|e| format!("{e:?}"))?,
                )),
            )
            .map_err(|e| format!("{e:?}"))?;
        let mut ground = GroundItems::new(8, 32).map_err(|e| format!("{e:?}"))?;
        ground
            .prepare_spawn(
                0,
                BlockPos { x: 8, y: 1, z: 8 },
                Stack::new(ItemId(23), 2).map_err(|e| format!("{e:?}"))?,
                7,
            )
            .map_err(|e| format!("{e:?}"))?
            .commit();
        for tick in 1..=3 {
            ground.advance_tick(tick).map_err(|e| format!("{e:?}"))?;
        }
        let profile = MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10)
            .map_err(|e| format!("{e:?}"))?;
        let ledger = MiningResources::fresh(
            profile,
            ResourceView {
                editor: &owner.editor,
                inventory: &owner.actor.inventory,
                cursor: owner.cursor.cursor(),
                ground: ground.items(),
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        owner.resources =
            Some(ResourceSessionSnapshot::capture(&ground, &ledger).map_err(|e| format!("{e:?}"))?);
        Ok(owner)
    }
    #[test]
    fn resource_world_tool_ground_cursor_and_saved_budgets_roundtrip_without_refill()
    -> Result<(), String> {
        use ironleaf_storage::playable::{decode_playable_record, encode_playable_record};
        let owner = resource_fixture()?;
        let before = owner
            .resource_snapshot()
            .ok_or("missing resources")?
            .clone();
        let record = owner.record([4; 16]).map_err(|e| format!("{e:?}"))?;
        let encoded = encode_playable_record(&record, LIMITS).map_err(|e| format!("{e:?}"))?;
        assert_eq!(encoded[4], 5);
        let decoded = decode_playable_record(&encoded, LIMITS).map_err(|e| format!("{e:?}"))?;
        let restored = SessionCustody::from_record(&decoded, 2).map_err(|e| format!("{e:?}"))?;
        assert_eq!(restored.resource_snapshot(), Some(&before));
        assert_eq!(restored.actor.inventory, owner.actor.inventory);
        assert_eq!(restored.cursor.cursor(), owner.cursor.cursor());
        assert!(restored.matches_identity(&[7; 16]));
        let (ground, ledger) = before
            .restore_owners(
                &restored.editor,
                &restored.actor.inventory,
                restored.cursor.cursor(),
                before.ledger.profile,
                8,
                32,
            )
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(ground.tick(), 3);
        assert_eq!(ground.items()[0].available_at, 7);
        assert_eq!(ground.next_id(), 2);
        assert_eq!(ledger.snapshot().material_budget, 10);
        assert_eq!(ledger.snapshot().spent_wear, 7);
        let different_profile = ironleaf_integration::mining_resources::MiningResourceProfile::new(
            ironleaf_model::BlockState(9),
            ItemId(23),
            8,
            ItemId(25),
            10,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            before
                .restore_owners(
                    &restored.editor,
                    &restored.actor.inventory,
                    restored.cursor.cursor(),
                    different_profile,
                    0,
                    0
                )
                .err(),
            Some(
                ironleaf_integration::resource_custody::ResourceCustodyError::Ledger(
                    ironleaf_integration::mining_resources::MiningResourceError::ProfileMismatch
                )
            )
        );
        assert_eq!(restored.resource_snapshot(), Some(&before));
        let parts = restored.into_parts();
        assert_eq!(parts.resources, Some(before));
        assert_eq!(
            parts.actor.inventory.slots()[1]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(7)
        );
        Ok(())
    }
    #[test]
    fn malformed_resource_budget_or_clock_identity_preserves_borrowed_record_and_live_handback()
    -> Result<(), String> {
        let owner = resource_fixture()?;
        let before = owner
            .resource_snapshot()
            .ok_or("missing resources")?
            .clone();
        let mut record = owner.record([4; 16]).map_err(|e| format!("{e:?}"))?;
        record
            .resources
            .as_mut()
            .ok_or("missing record resource")?
            .ledger
            .material_budget += 1;
        let borrowed = record.clone();
        assert!(SessionCustody::from_record(&record, 1).is_err());
        assert_eq!(record, borrowed);
        assert_eq!(owner.resource_snapshot(), Some(&before));
        assert_eq!(owner.cursor.cursor().map(|s| s.count()), Some(4));
        let mut record = owner.record([4; 16]).map_err(|e| format!("{e:?}"))?;
        record
            .resources
            .as_mut()
            .ok_or("missing record resource")?
            .ground
            .next_id = 1;
        assert!(SessionCustody::from_record(&record, 1).is_err());
        let mut parts = owner.into_parts();
        parts
            .resources
            .as_mut()
            .ok_or("missing resources")?
            .ledger
            .spent_wear = 0;
        let owner = SessionCustody::from_motion_parts(parts, [7; 16]);
        assert!(owner.record([4; 16]).is_err());
        assert_eq!(
            owner
                .resource_snapshot()
                .ok_or("lost resources")?
                .ledger
                .spent_wear,
            0
        );
        assert_eq!(
            owner.actor.inventory.slots()[1]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(7)
        );
        Ok(())
    }
}
