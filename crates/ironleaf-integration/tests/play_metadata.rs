//! Cross-check the simulation's independent writer with the Java Play reader.
use ironleaf_java::multiplayer_packets::{decode_entity_data_entries, encode_entity_data_entries};
use ironleaf_model::DimensionId;
use ironleaf_sim::entities::{
    ENTITIES, EntityInstance, EntityKindState, EntityTypeId as E, data_idx,
};
use ironleaf_wire::primitive::Reader;

#[test]
fn all_spawn_layouts_are_contiguous_and_java_decodable() -> Result<(), String> {
    for meta in ENTITIES.iter() {
        let mut entity = EntityInstance::new(1, [0; 16], meta.id, DimensionId::Overworld, [0.; 3]);
        let bytes = entity.data.encode_wire_bytes(false);
        let mut reader = Reader::new(&bytes);
        let entries =
            decode_entity_data_entries(&mut reader).map_err(|e| format!("{}: {e:?}", meta.name))?;
        assert!(reader.remaining().is_empty(), "{}", meta.name);
        let mut reencoded = Vec::new();
        encode_entity_data_entries(&mut reencoded, &entries)
            .map_err(|e| format!("{}: {e:?}", meta.name))?;
        assert_eq!(reencoded, bytes, "{}", meta.name);
        let ids: Vec<_> = entries.iter().map(|e| e.value.serializer_id()).collect();
        assert_eq!(&ids[..8], &[0, 1, 6, 8, 8, 8, 20, 1]);
        if meta.mob {
            assert_eq!(&ids[8..16], &[0, 3, 17, 8, 1, 1, 11, 0], "{}", meta.name);
        }
        for (i, e) in entries.iter().enumerate() {
            assert_eq!(usize::from(e.id), i, "{}", meta.name);
        }
        let (start, tail): (usize, &[i32]) = match meta.id {
            E::TEXT_DISPLAY => (
                8,
                &[
                    1, 1, 1, 39, 39, 40, 40, 0, 1, 3, 3, 3, 3, 3, 1, 5, 1, 1, 0, 0,
                ],
            ),
            E::BLOCK_DISPLAY => (23, &[14]),
            E::ITEM_DISPLAY => (23, &[7, 0]),
            E::ARMOR_STAND => (15, &[0, 9, 9, 9, 9, 9, 9]),
            E::MANNEQUIN => (15, &[42, 0, 41, 8, 6]),
            E::PLAYER => (15, &[42, 0, 3, 1, 19, 19]),
            E::ENDERMAN => (16, &[15, 8, 8]),
            E::SHULKER => (16, &[12, 0, 0]),
            E::IRON_GOLEM => (16, &[0]),
            E::COPPER_GOLEM => (16, &[38, 37]),
            E::ZOMBIE_VILLAGER => (16, &[8, 1, 8, 8, 18, 8]),
            E::VILLAGER => (16, &[8, 8, 1, 18, 8]),
            E::WANDERING_TRADER => (16, &[8, 8, 1]),
            E::ZOMBIE_NAUTILUS => (16, &[8, 8, 0, 13, 8, 32]),
            E::SLIME | E::MAGMA_CUBE => (16, &[8, 8, 1]),
            E::SULFUR_CUBE => (16, &[8, 8, 1, 1, 8]),
            E::PHANTOM => (16, &[1]),
            E::CAMEL | E::CAMEL_HUSK => (16, &[8, 8, 0, 8, 2]),
            E::LLAMA | E::TRADER_LLAMA => (16, &[8, 8, 0, 8, 1, 1]),
            E::CAT => (16, &[8, 8, 0, 13, 21, 8, 8, 1, 22]),
            E::WOLF => (16, &[8, 8, 0, 13, 8, 1, 2, 25, 26]),
            E::PAINTING => (8, &[12, 34]),
            E::FIREWORK_ROCKET => (8, &[7, 19, 8]),
            E::COMMAND_BLOCK_MINECART => (8, &[1, 1, 3, 15, 1, 4, 5]),
            _ => (ids.len(), &[]),
        };
        assert_eq!(&ids[start..], tail, "{}", meta.name);
        entity.sync_kind_metadata();
        entity.data.clear_dirty();
        entity.sync_kind_metadata();
        assert_eq!(
            entity.data.encode_wire_bytes(true),
            vec![255],
            "{}",
            meta.name
        );
    }
    Ok(())
}

#[test]
fn stand_pose_changes_dirty_only_one_rotation() {
    let mut entity =
        EntityInstance::new(1, [0; 16], E::ARMOR_STAND, DimensionId::Overworld, [0.; 3]);
    entity.data.clear_dirty();
    if let EntityKindState::ArmorStand(s) = &mut entity.kind {
        s.poses[2] = [12., 30., 45.];
    }
    entity.sync_kind_metadata();
    let dirty = entity.data.encode_wire_bytes(true);
    assert_eq!(&dirty[..2], &[data_idx::ARMOR_STAND_LEFT_ARM_POSE, 9]);
    assert_eq!(dirty.len(), 15);
}

#[test]
fn baby_updates_use_the_specific_class_layout() {
    for (ty, index) in [
        (E::PIGLIN, Some(data_idx::PIGLIN_BABY)),
        (E::PIG, Some(data_idx::AGEABLE_BABY)),
        (E::DROWNED, Some(data_idx::ZOMBIE_BABY)),
        (E::CREEPER, None),
    ] {
        let mut entity = EntityInstance::new(1, [0; 16], ty, DimensionId::Overworld, [0.; 3]);
        entity.data.clear_dirty();
        ironleaf_sim::mob_behaviors::set_mob_baby(&mut entity, true);
        let expected = index.map_or_else(|| vec![255], |i| vec![i, 8, 1, 255]);
        assert_eq!(entity.data.encode_wire_bytes(true), expected, "{ty:?}");
    }
}
