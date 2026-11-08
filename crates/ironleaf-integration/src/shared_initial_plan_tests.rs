use super::*;
use ironleaf_java::{
    core_profile::CandidateCoreProfile,
    join::{JoinLimits, decode_join},
};

#[test]
fn shared_join_advertises_configured_capacity_without_changing_legacy() -> Result<(), String> {
    let profile = CandidateCoreProfile::new().map_err(show)?;
    let dimension = profile
        .id("minecraft:dimension_type", "minecraft:overworld")
        .map_err(show)?;
    let limits = JoinLimits {
        maximum_payload_bytes: 1024,
        maximum_dimensions: 4,
        maximum_identifier_bytes: 128,
    };
    let shared = encode_shared_join(9, 2, 123, 63, dimension).map_err(show)?;
    let legacy = crate::loading_join::encode_candidate_join(9, 123, 63, dimension).map_err(show)?;
    let shared = decode_join(&shared, limits).map_err(show)?;
    let legacy = decode_join(&legacy, limits).map_err(show)?;
    assert_eq!(shared.fields().maximum_players, 2);
    assert_eq!(legacy.fields().maximum_players, 1);
    assert_eq!(shared.fields().player_id, 9);
    assert_eq!(shared.fields().spawn.seed, 123);
    Ok(())
}

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}

#[test]
fn complete_order_keeps_actual_heads_distinct_and_all_nine_columns() -> Result<(), String> {
    use Role::*;
    for menu in [false, true] {
        let plan: Vec<_> = roles(menu).map(|(role, _)| role).collect();
        assert_eq!(plan.len(), if menu { 25 } else { 24 });
        assert_eq!(
            &plan[..8],
            &[
                Join, Difficulty, Abilities, Selected, Correction, Border, Clocks, Spawn
            ]
        );
        assert!(
            plan.iter()
                .position(|r| *r == Selected)
                .ok_or("missing selected")?
                < plan
                    .iter()
                    .position(|r| *r == Inventory)
                    .ok_or("missing inventory")?
        );
        assert_eq!(
            plan.iter().filter(|r| **r == Menu).count(),
            usize::from(menu)
        );
        let center = plan
            .iter()
            .position(|r| *r == Center)
            .ok_or("missing center")?;
        for index in 0..8 {
            assert_eq!(plan[center + 1 + index], Neighbor(index as u8));
        }
        assert_eq!(plan.last(), Some(&Finish));
    }
    Ok(())
}

#[test]
fn budget_refusal_is_atomic_at_exact_boundaries_and_overflow() -> Result<(), String> {
    let mut budget = Budget::new(2, 10);
    budget.account(4).map_err(show)?;
    let before = budget;
    assert_eq!(budget.account(7), Err(BudgetError::Bytes));
    assert_eq!(budget, before);
    budget.account(6).map_err(show)?;
    assert_eq!((budget.frames(), budget.bytes()), (2, 10));
    let before = budget;
    assert_eq!(budget.account(0), Err(BudgetError::Frames));
    assert_eq!(budget, before);
    let mut overflow = Budget::new(2, usize::MAX);
    overflow.account(usize::MAX).map_err(show)?;
    let before = overflow;
    assert_eq!(overflow.account(1), Err(BudgetError::Bytes));
    assert_eq!(overflow, before);
    Ok(())
}

#[test]
fn neighbor_yard_contains_eight_distinct_expected_columns() -> Result<(), String> {
    use crate::loading_chunk::{CandidateChunkLimits, render_loading_neighbors};
    use ironleaf_model::ChunkPos;
    let center = ChunkPos { x: -1, z: 128 };
    let neighbors = render_loading_neighbors(
        center,
        CandidateChunkLimits {
            maximum_output_bytes: 131_072,
            maximum_cells: 98_304,
            maximum_comparisons: 196_608,
        },
    )
    .map_err(show)?;
    let expected = [
        (-2, 127),
        (-1, 127),
        (0, 127),
        (-2, 128),
        (0, 128),
        (-2, 129),
        (-1, 129),
        (0, 129),
    ];
    assert_eq!(neighbors.len(), expected.len());
    for (payload, (x, z)) in neighbors.iter().zip(expected) {
        assert_eq!(&payload[..4], &i32::to_be_bytes(x));
        assert_eq!(&payload[4..8], &i32::to_be_bytes(z));
    }
    Ok(())
}

#[test]
fn ordering_evidence_distinguishes_located_and_unresolved_edges() -> Result<(), String> {
    let plan: Vec<_> = roles(true).collect();
    assert_eq!(
        plan.iter()
            .find(|(r, _)| *r == Role::Difficulty)
            .ok_or("missing difficulty")?
            .1,
        EdgeEvidence::JavaLocated
    );
    assert_eq!(
        plan.iter()
            .find(|(r, _)| *r == Role::Inventory)
            .ok_or("missing inventory")?
            .1,
        EdgeEvidence::Unresolved
    );
    assert_eq!(
        plan.iter()
            .find(|(r, _)| *r == Role::Center)
            .ok_or("missing center")?
            .1,
        EdgeEvidence::AlphaDesign
    );
    Ok(())
}
