use ironleaf_integration::{
    edit_owner::ChunkEditor,
    shared_fresh_yard::{LOGS, SPAWNS, STONE, TABLE, YardStates, fresh_layout},
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::ground_locomotion::GroundMotionState;

#[test]
fn bounded_layout_has_protected_floor_and_clear_supported_spawns() -> Result<(), String> {
    let states = YardStates {
        air: BlockState(1),
        protected: BlockState(2),
        log: BlockState(3),
        stone: BlockState(4),
        table: BlockState(5),
    };
    let snapshot = fresh_layout(states).ok_or("layout")?;
    assert_eq!(snapshot.entries.len(), 266);
    assert_eq!(
        snapshot
            .entries
            .iter()
            .filter(|(_, s)| *s == states.log)
            .count(),
        4
    );
    assert_eq!(
        snapshot
            .entries
            .iter()
            .filter(|(_, s)| *s == states.stone)
            .count(),
        6
    );
    assert_eq!(
        snapshot
            .entries
            .iter()
            .filter(|(_, s)| *s == states.protected)
            .count(),
        256
    );
    assert_eq!(
        snapshot
            .entries
            .iter()
            .filter(|(_, s)| *s == states.table)
            .count(),
        0
    );
    let editor = ChunkEditor::new(snapshot, 266).map_err(|e| format!("{e:?}"))?;
    for x in 0..16 {
        for z in 0..16 {
            assert_eq!(editor.block(BlockPos { x, y: 0, z }), Ok(states.protected));
        }
    }
    assert_ne!(SPAWNS[0], SPAWNS[1]);
    for spawn in SPAWNS {
        let stance = GroundMotionState::new([f64::from(spawn.x), 1.0, f64::from(spawn.z)], 0)
            .map_err(|e| format!("{e:?}"))?;
        stance
            .validate_body(|p| {
                if p.y == 0 {
                    editor.block(p) == Ok(states.protected)
                } else {
                    editor.block(p) != Ok(states.air)
                }
            })
            .map_err(|e| format!("{e:?}"))?;
    }
    for p in LOGS {
        assert_eq!(editor.block(p), Ok(states.log));
    }
    for p in STONE {
        assert_eq!(editor.block(p), Ok(states.stone));
    }
    assert_eq!(editor.block(TABLE), Ok(states.air));
    assert_eq!(
        editor.block(BlockPos { y: 0, ..TABLE }),
        Ok(states.protected)
    );
    Ok(())
}

#[test]
fn roles_cannot_alias_and_targets_have_adjacent_free_approaches() -> Result<(), String> {
    let states = YardStates {
        air: BlockState(1),
        protected: BlockState(2),
        log: BlockState(3),
        stone: BlockState(4),
        table: BlockState(5),
    };
    assert!(
        fresh_layout(YardStates {
            stone: states.log,
            ..states
        })
        .is_none()
    );
    let original = [
        states.air,
        states.protected,
        states.log,
        states.stone,
        states.table,
    ];
    for i in 0..original.len() {
        for j in 0..i {
            let mut roles = original;
            roles[i] = roles[j];
            assert!(
                fresh_layout(YardStates {
                    air: roles[0],
                    protected: roles[1],
                    log: roles[2],
                    stone: roles[3],
                    table: roles[4]
                })
                .is_none()
            );
        }
    }
    let editor = ChunkEditor::new(fresh_layout(states).ok_or("layout")?, 266)
        .map_err(|e| format!("{e:?}"))?;
    for target in LOGS.into_iter().chain(STONE).chain([TABLE]) {
        // The adjacent cell is within both existing controlled reach bounds;
        // this checks geometry only, not authenticated interaction permission.
        let approach = BlockPos {
            z: if target.z == 10 { 11 } else { target.z - 1 },
            ..target
        };
        assert_eq!(editor.block(approach), Ok(states.air));
        assert_eq!(editor.block(BlockPos { y: 2, ..approach }), Ok(states.air));
        assert_eq!(
            editor.block(BlockPos { y: 0, ..approach }),
            Ok(states.protected)
        );
        let stance = GroundMotionState::new(
            [
                f64::from(approach.x) + 0.5,
                1.0,
                f64::from(approach.z) + 0.5,
            ],
            0,
        )
        .map_err(|e| format!("{e:?}"))?;
        stance
            .validate_body(|p| {
                if p.y == 0 {
                    editor.block(p) == Ok(states.protected)
                } else {
                    editor.block(p) != Ok(states.air)
                }
            })
            .map_err(|e| format!("{e:?}"))?;
    }
    Ok(())
}
