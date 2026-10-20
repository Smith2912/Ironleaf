//! Actual existing inventory/entity/block codecs with synthetic caller bindings.
use ironleaf_host::survival_projection::*;
use ironleaf_integration::{
    section_projection::StateMapping, survival_resources::SurvivalResourceProfile,
};
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayLimits},
    gameplay_inventory::{self, InventoryLimits, InventoryPayload},
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::{Inventory, ItemId, Stack, ToolWear},
};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn profile() -> Result<SurvivalResourceProfile, String> {
    SurvivalResourceProfile::new(
        SurvivalItems {
            log: ItemId(101),
            planks: ItemId(102),
            stick: ItemId(103),
            table: ItemId(104),
            cobblestone: ItemId(105),
            wooden_pickaxe: ItemId(106),
            stone_pickaxe: ItemId(107),
        },
        [0, 10, 11, 12, 13, 14].map(BlockState),
        RecipeRules::new(11, 19, 23).map_err(show)?,
        64,
    )
    .and_then(|p| p.with_protected_solid(BlockState(99)))
    .map_err(show)
}
fn states() -> [StateMapping; 7] {
    core::array::from_fn(|i| StateMapping {
        state: BlockState([0, 10, 11, 12, 13, 14, 99][i]),
        external_id: [0, 701, 702, 703, 704, 705, 706][i],
    })
}
fn bindings() -> Result<FiniteSurvivalBindings, String> {
    FiniteSurvivalBindings::new(profile()?, [501, 502, 503, 504, 505, 506, 507], &states())
        .map_err(show)
}
#[test]
fn all_items_exact_tool_wear_and_actual_player_cursor_use_one_catalogue() -> Result<(), String> {
    let b = bindings()?;
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    for i in 0..5 {
        inventory
            .set_slot(
                i,
                Some(Stack::new(ItemId(101 + i as u32), 2 + i as u32).map_err(show)?),
            )
            .map_err(show)?;
    }
    inventory
        .set_slot(
            5,
            Some(Stack::tool(
                ItemId(106),
                ToolWear::new(3, 11).map_err(show)?,
            )),
        )
        .map_err(show)?;
    inventory
        .set_slot(
            6,
            Some(Stack::tool(
                ItemId(107),
                ToolWear::new(4, 19).map_err(show)?,
            )),
        )
        .map_err(show)?;
    inventory
        .set_slot(36, Some(Stack::new(ItemId(102), 2).map_err(show)?))
        .map_err(show)?;
    inventory
        .set_slot(40, Some(Stack::new(ItemId(101), 7).map_err(show)?))
        .map_err(show)?;
    let cursor = Some(Stack::tool(
        ItemId(107),
        ToolWear::new(0, 19).map_err(show)?,
    ));
    let bytes = b
        .encode_player_content(
            &inventory,
            cursor,
            7,
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(show)?;
    let InventoryPayload::Content(content) = gameplay_inventory::decode_inventory_payload(
        0x12,
        &bytes,
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?
    else {
        return Err("content".into());
    };
    assert_eq!(content.state_id, 7);
    assert_eq!(
        content.carried.map(|v| (v.item_id, v.damage)),
        Some((507, None))
    );
    for i in 0..5 {
        assert_eq!(
            content.slots[36 + i].map(|v| (v.item_id, v.count)),
            Some((501 + i as i32, 2 + i as u8))
        );
    }
    assert_eq!(
        content.slots[41].map(|v| (v.item_id, v.damage)),
        Some((506, Some(3)))
    );
    assert_eq!(
        content.slots[42].map(|v| (v.item_id, v.damage)),
        Some((507, Some(4)))
    );
    assert_eq!(
        content.slots[1].map(|v| (v.item_id, v.count)),
        Some((502, 2))
    );
    assert_eq!(
        content.slots[45].map(|v| (v.item_id, v.count)),
        Some((501, 7))
    );
    assert!(
        content.slots[..1]
            .iter()
            .chain(&content.slots[5..9])
            .all(Option::is_none)
    );
    let before = inventory.clone();
    assert!(
        b.encode_player_content(
            &inventory,
            cursor,
            7,
            InventoryLimits {
                maximum_payload_bytes: 1
            }
        )
        .is_err()
    );
    assert_eq!(inventory, before);
    Ok(())
}
#[test]
fn updates_and_stationary_drop_stack_have_independent_literal_wire_identity() -> Result<(), String>
{
    let b = bindings()?;
    let packet = b
        .block_update(
            BlockPos {
                x: -1,
                y: -63,
                z: -16,
            },
            BlockState(12),
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
    let expected = i64::from_be_bytes([0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x0f, 0xc1]);
    assert_eq!(&packet.as_bytes()[..8], &expected.to_be_bytes());
    assert_eq!(
        gameplay::decode_clientbound(
            0x08,
            packet.as_bytes(),
            GameplayLimits {
                maximum_payload_bytes: 64
            }
        )
        .map_err(show)?,
        ClientboundGameplay::BlockUpdate {
            packed_position: expected,
            state_id: 703
        }
    );
    let bytes = b
        .entity_stack(
            7,
            Stack::tool(ItemId(106), ToolWear::new(3, 11).map_err(show)?),
            128,
        )
        .map_err(show)?;
    assert_eq!(bytes, [7, 5, 8, 1, 8, 7, 1, 0xfa, 3, 1, 0, 3, 3, 0xff]); // native values here are synthetic501..507, not catalog facts.
    Ok(())
}
#[test]
fn incomplete_alias_unknown_and_worn_material_bindings_refuse() -> Result<(), String> {
    let p = profile()?;
    let s = states();
    assert!(FiniteSurvivalBindings::new(p, [501; 7], &s).is_err());
    assert!(FiniteSurvivalBindings::new(p, [-1, 502, 503, 504, 505, 506, 507], &s).is_err());
    assert!(FiniteSurvivalBindings::new(p, [501, 502, 503, 504, 505, 506, 507], &s[..6]).is_err());
    let mut alias = s;
    alias[2].external_id = 701;
    assert!(FiniteSurvivalBindings::new(p, [501, 502, 503, 504, 505, 506, 507], &alias).is_err());
    let mut air = s;
    air[0].external_id = 700;
    assert!(FiniteSurvivalBindings::new(p, [501, 502, 503, 504, 505, 506, 507], &air).is_err());
    let b = bindings()?;
    assert!(b.stack(Stack::new(ItemId(999), 1).map_err(show)?).is_err());
    assert!(
        b.stack(Stack::tool(
            ItemId(101),
            ToolWear::new(0, 11).map_err(show)?
        ))
        .is_err()
    );
    assert!(
        b.stack(Stack::tool(
            ItemId(106),
            ToolWear::new(0, 19).map_err(show)?
        ))
        .is_err()
    );
    assert!(b.block_id(BlockState(777)).is_err());
    Ok(())
}

#[test]
fn all_eight_protected_bindings_and_oversized_real_wire_output_are_explicit() -> Result<(), String>
{
    let mut p = profile()?;
    for id in 1000..1007 {
        p = p.with_protected_solid(BlockState(id)).map_err(show)?;
    }
    let model = p
        .states()
        .into_iter()
        .chain(p.protected_solids().into_iter().flatten());
    let map: Vec<_> = model
        .enumerate()
        .map(|(i, state)| StateMapping {
            state,
            external_id: if i == 0 { 0 } else { 700 + i as i32 },
        })
        .collect();
    assert_eq!(map.len(), 14);
    let b =
        FiniteSurvivalBindings::new(p, [501, 502, 503, 504, 505, 506, 507], &map).map_err(show)?;
    assert_eq!(b.section_catalogue().ids().len(), 14);
    assert!(
        FiniteSurvivalBindings::new(p, [501, 502, 503, 504, 505, 506, 507], &map[..13]).is_err()
    );
    let items = p.items();
    let huge = SurvivalResourceProfile::new(
        items,
        p.states(),
        RecipeRules::new(2147483648, 2147483648, 2147483648).map_err(show)?,
        64,
    )
    .map_err(show)?;
    let states = &map[..6];
    let b = FiniteSurvivalBindings::new(
        huge,
        [
            2147483640, 2147483641, 2147483642, 2147483643, 2147483644, 2147483645, 2147483646,
        ],
        states,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    for slot in 0..41 {
        inventory
            .set_slot(
                slot,
                Some(Stack::tool(
                    items.wooden_pickaxe,
                    ToolWear::new(2147483647, 2147483648).map_err(show)?,
                )),
            )
            .map_err(show)?;
    }
    let before = inventory.clone();
    assert!(
        b.encode_player_content(
            &inventory,
            None,
            0,
            InventoryLimits {
                maximum_payload_bytes: 512
            }
        )
        .is_err()
    );
    assert_eq!(inventory, before);
    Ok(())
}
