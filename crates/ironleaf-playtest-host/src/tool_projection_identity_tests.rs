//! Original projection identity regressions; no account/client or disk-save access.
use super::*;
use crate::yard_policy::YardPolicy;
use ironleaf_host::{
    candidate_bootstrap::{
        BootstrapError, BootstrapLimits, BootstrapSpec, MAXIMUM_BOOTSTRAP_BYTES,
    },
    gameplay_slice::{GameplaySliceLimits, ToolProjection},
};
use ironleaf_integration::section_projection::ProjectionCredits;
use ironleaf_sim::inventory::{ClickButton, InventoryAction};

fn explicit_yard(policy: YardPolicy) -> Result<CandidateBootstrap, String> {
    crate::assembly::assemble_resource_yard_with_policy(
        POLICY,
        crate::assembly::resource_yard_motion_profile()?,
        policy,
    )
    .map(|(_, value)| value)
}

fn projection_limits() -> BootstrapLimits {
    BootstrapLimits {
        maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
        chunk: ironleaf_host::candidate_chunk::CandidateChunkLimits {
            maximum_output_bytes: 131072,
            maximum_cells: 98304,
            maximum_comparisons: 196608,
        },
        gameplay: GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 64,
            },
            inventory: gameplay_inventory::InventoryLimits {
                maximum_payload_bytes: 512,
            },
        },
    }
}

fn payload(bootstrap: &mut CandidateBootstrap, value: ServerboundGameplay) -> Result<(), String> {
    let bytes = gameplay::encode_serverbound(
        &value,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    bootstrap
        .trusted_payload(value.id(), bytes.as_bytes())
        .map_err(show)?;
    while bootstrap.pop_output().is_some() {}
    Ok(())
}

fn initial_content(
    bootstrap: &mut CandidateBootstrap,
) -> Result<gameplay_inventory::ContainerContent, String> {
    let mut content = None;
    while let Some(packet) = bootstrap.pop_output() {
        if packet.id() == 0x12 {
            let decoded = gameplay_inventory::decode_inventory_payload(
                packet.id(),
                packet.as_bytes(),
                gameplay_inventory::InventoryLimits {
                    maximum_payload_bytes: 512,
                },
            )
            .map_err(show)?;
            let InventoryPayload::Content(value) = decoded else {
                return Err("content payload".into());
            };
            assert!(content.replace(value).is_none());
        }
    }
    content.ok_or("initial content missing".into())
}

fn earned_moved_custody(policy: YardPolicy) -> Result<SessionCustody, String> {
    let mut bootstrap = explicit_yard(policy)?;
    ready_bootstrap(&mut bootstrap)?;
    payload(&mut bootstrap, ServerboundGameplay::SelectedSlot(1))?;
    payload(&mut bootstrap, action(0, 1)?)?;
    for _ in 0..10 {
        bootstrap.tick().map_err(show)?;
        while bootstrap.pop_output().is_some() {}
    }
    payload(&mut bootstrap, action(3, 2)?)?;
    let config = bootstrap
        .gameplay()
        .host()
        .resource_config()
        .ok_or("config")?;
    let tick = bootstrap.gameplay().host().motion_tick().ok_or("tick")?;
    let mut host = SliceHost::restore_resource_mode(
        bootstrap.into_session_parts().map_err(show)?,
        context(),
        config,
        Some((crate::assembly::resource_yard_motion_profile()?, tick)),
    )
    .map_err(show)?;
    host.prepare_inventory(InventoryAction::SwapOffhand { slot: 1 })
        .map_err(show)?
        .commit();
    host.prepare_inventory(InventoryAction::Click {
        slot: 0,
        button: ClickButton::Right,
    })
    .map_err(show)?
    .commit();
    let saved =
        SessionCustody::from_motion_parts(host.into_motion_session_parts().map_err(show)?, ID);
    let tool = saved.actor().inventory.slots()[40].ok_or("moved tool")?;
    assert_eq!(tool.item(), ItemId(24));
    assert_eq!(tool.count(), 1);
    assert_eq!(
        tool.wear().map(|wear| (wear.damage(), wear.maximum())),
        Some((1, 131))
    );
    assert!(saved.actor().inventory.slots()[1].is_none());
    assert_eq!(
        saved
            .cursor()
            .cursor()
            .map(|stack| (stack.item(), stack.count())),
        Some((ItemId(23), 4))
    );
    let resources = saved.resource_snapshot().ok_or("resources")?;
    assert_eq!(resources.ledger.profile.tool(), ItemId(24));
    assert_eq!(
        (
            resources.ledger.material_budget,
            resources.ledger.tool_budget,
            resources.ledger.spent_wear,
            resources.ledger.broken_tools
        ),
        (791, 1, 1, 0)
    );
    assert_eq!(resources.ground.tick, 10);
    assert_eq!(resources.ground.entries.len(), 1);
    assert_eq!(resources.ground.entries[0].stack.item(), ItemId(23));
    assert_eq!(resources.ground.entries[0].available_at, 20);
    assert_eq!(saved.item_count(), 9);
    Ok(saved)
}

#[test]
fn wrong_733_projection_is_refused_before_projection_credits_are_consumed() -> Result<(), String> {
    for policy in [YardPolicy::Legacy8, YardPolicy::Material64] {
        let template = explicit_yard(policy)?;
        let mapping = template.gameplay().mapping();
        let config = template
            .gameplay()
            .host()
            .resource_config()
            .ok_or("config")?;
        let parts = template.into_session_parts().map_err(show)?;
        assert_eq!(
            parts.actor.inventory.slots()[1].map(|s| s.item()),
            Some(ItemId(24))
        );
        let host = SliceHost::restore_resource_mode(
            parts,
            context(),
            config,
            Some((crate::assembly::resource_yard_motion_profile()?, 0)),
        )
        .map_err(show)?
        .with_policy(POLICY)
        .map_err(show)?;
        let mut credits = ProjectionCredits {
            cells: 98304,
            comparisons: 196608,
        };
        let before = credits;
        // Independent negative identity: 733 is the reported incorrect projection,
        // not an expected value obtained from the production ToolProjection.
        let result = CandidateBootstrap::new_resource_motion(
            host,
            mapping,
            ToolProjection {
                item: ItemId(24),
                item_id: 733,
                durability: 131,
            },
            BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: 63,
            },
            projection_limits(),
            &mut credits,
        );
        assert!(matches!(result, Err(BootstrapError::Mapping)));
        assert_eq!(credits, before);
    }
    Ok(())
}

#[test]
fn both_trusted_yard_profiles_project_the_independently_qualified_tool_identity()
-> Result<(), String> {
    for (policy, capacity) in [(YardPolicy::Legacy8, 8), (YardPolicy::Material64, 64)] {
        let mut bootstrap = explicit_yard(policy)?;
        let actor = bootstrap.gameplay().host().actor().map_err(show)?;
        assert_eq!(actor.inventory.max_count(), capacity);
        let internal = actor.inventory.slots()[1].ok_or("starter tool")?;
        assert_eq!(internal.item(), ItemId(24));
        assert_eq!(internal.count(), 1);
        assert_eq!(
            internal.wear().map(|wear| (wear.damage(), wear.maximum())),
            Some((0, 131))
        );
        let resources = bootstrap
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?;
        assert_eq!(
            (
                resources.ledger.material_budget,
                resources.ledger.tool_budget,
                resources.ledger.spent_wear
            ),
            (791, 1, 0)
        );
        assert_eq!(resources.ledger.profile.resource_stack_limit(), capacity);
        let content = initial_content(&mut bootstrap)?;
        assert_eq!(
            content.slots[36].map(|stack| (stack.item_id, stack.count, stack.damage)),
            Some((62, 8, None))
        );
        // Literal1037 is independently qualified by the coordinator's bounded
        // registration accounting; the production ToolProjection is not this oracle.
        assert_eq!(
            content.slots[37].map(|stack| (stack.item_id, stack.count, stack.damage)),
            Some((1037, 1, None))
        );
        assert!(content.carried.is_none());
        assert!(!bootstrap.ready_for_actions());
        assert_eq!(bootstrap.gameplay().host().motion_tick(), Some(0));
    }
    Ok(())
}

#[test]
fn earned_worn_moved_tool_v3_resume_preserves_internal_custody_and_corrects_only_projection()
-> Result<(), String> {
    for policy in [YardPolicy::Legacy8, YardPolicy::Material64] {
        let saved = earned_moved_custody(policy)?;
        let before_record = record(&saved)?;
        assert_eq!(
            before_record.actors.entries[0].inventory[40].map(|stack| (
                stack.item,
                stack.count,
                stack.wear.map(|wear| (wear.damage, wear.maximum))
            )),
            Some((24, 1, Some((1, 131))))
        );
        let stored_resources = before_record.resources.as_ref().ok_or("stored resources")?;
        assert_eq!(stored_resources.profile.tool, 24);
        assert_eq!(
            (
                stored_resources.ledger.tool_budget,
                stored_resources.ledger.spent_wear,
                stored_resources.ledger.broken_tools
            ),
            (1, 1, 0)
        );
        let encoded = ironleaf_storage::playable::encode_playable_record(&before_record, LIMITS)
            .map_err(show)?;
        let decoded_record =
            ironleaf_storage::playable::decode_playable_record(&encoded, LIMITS).map_err(show)?;
        assert_eq!(decoded_record, before_record);
        let restored = SessionCustody::from_record(&decoded_record, 1).map_err(show)?;
        assert_eq!(record(&restored)?, before_record);
        let template = explicit_yard(policy)?;
        let mut resumed = crate::assembly::bootstrap_from_template(&restored, &template)?;
        assert_eq!(
            resumed
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?,
            restored.resource_snapshot().cloned()
        );
        assert_eq!(
            resumed.gameplay().host().motion_snapshot(),
            restored.motion_snapshot()
        );
        assert_eq!(resumed.gameplay().host().motion_tick(), Some(10));
        let content = initial_content(&mut resumed)?;
        assert!(content.slots[37].is_none());
        assert_eq!(
            content.slots[45].map(|stack| (stack.item_id, stack.count, stack.damage)),
            Some((1037, 1, Some(1)))
        );
        assert_eq!(
            content.slots[36].map(|stack| (stack.item_id, stack.count, stack.damage)),
            Some((62, 4, None))
        );
        assert_eq!(
            content
                .carried
                .map(|stack| (stack.item_id, stack.count, stack.damage)),
            Some((62, 4, None))
        );
        let projected = custody(resumed)?;
        assert_eq!(record(&projected)?, before_record);
        assert_eq!(projected.item_count(), 9);
        assert_eq!(
            projected
                .resource_snapshot()
                .ok_or("resources")?
                .ground
                .entries
                .len(),
            1
        );
        // The borrowed decoded record and owner remain usable and byte-identical.
        assert_eq!(record(&restored)?, before_record);
        assert_eq!(
            ironleaf_storage::playable::encode_playable_record(&record(&restored)?, LIMITS)
                .map_err(show)?,
            encoded
        );
        assert_eq!(decoded_record, before_record);
    }
    Ok(())
}
