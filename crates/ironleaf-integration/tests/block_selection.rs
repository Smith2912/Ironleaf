//! Independently authored exact geometry scenarios; never execute these bodies here.
use ironleaf_integration::block_selection::*;
use ironleaf_model::{BlockPos, BlockState, BlockWorld, WorldError};
use std::cell::Cell;

const FULL: LocalBox = LocalBox {
    min: [0; 3],
    max: [1024; 3],
};
const LIMITS: SelectionLimits = SelectionLimits {
    maximum_candidate_cells: 4096,
    maximum_abs_delta_ticks: 65536,
};
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn delta(x: i32, y: i32, z: i32) -> DeltaTicks {
    DeltaTicks { x, y, z }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn catalog(boxes: &[LocalBox]) -> Result<ShapeCatalog, String> {
    ShapeCatalog::new(
        &[
            ShapeEntry {
                state: BlockState(0),
                boxes: &[],
            },
            ShapeEntry {
                state: BlockState(1),
                boxes,
            },
        ],
        CatalogLimits {
            maximum_entries: 2,
            maximum_boxes_per_state: 32,
        },
    )
    .map_err(show)
}
struct FakeWorld {
    states: Vec<(BlockPos, BlockState)>,
    unavailable: Option<BlockPos>,
    reads: Cell<usize>,
    writes: Cell<usize>,
}
impl FakeWorld {
    fn new(states: &[(BlockPos, BlockState)]) -> Self {
        Self {
            states: states.to_vec(),
            unavailable: None,
            reads: Cell::new(0),
            writes: Cell::new(0),
        }
    }
}
impl BlockWorld for FakeWorld {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        self.reads.set(self.reads.get() + 1);
        if self.unavailable == Some(position) {
            return Err(WorldError::Unavailable);
        }
        Ok(self
            .states
            .iter()
            .find(|(p, _)| *p == position)
            .map_or(BlockState(0), |(_, state)| *state))
    }
    fn set_block(&mut self, _: BlockPos, _: BlockState) -> Result<BlockState, WorldError> {
        self.writes.set(self.writes.get() + 1);
        Err(WorldError::Unavailable)
    }
}
fn fraction(hit: SelectionHit) -> (u64, u64) {
    (hit.fraction.numerator(), hit.fraction.denominator())
}

#[test]
fn catalog_validates_complete_host_shapes_and_owns_their_copy() -> Result<(), String> {
    let caps = CatalogLimits {
        maximum_entries: 2,
        maximum_boxes_per_state: 2,
    };
    let mut boxes = [FULL];
    let owned = ShapeCatalog::new(
        &[ShapeEntry {
            state: BlockState(u32::MAX),
            boxes: &boxes,
        }],
        caps,
    )
    .map_err(show)?;
    boxes[0] = LocalBox {
        min: [1; 3],
        max: [2; 3],
    };
    assert_ne!(boxes[0], FULL);
    assert_eq!(owned.shapes(BlockState(u32::MAX)), Some([FULL].as_slice()));
    assert_eq!(owned.max_boxes_per_state(), 1);
    assert!(owned.shapes(BlockState(0)).is_none());
    assert!(matches!(
        ShapeCatalog::new(
            &[],
            CatalogLimits {
                maximum_entries: 257,
                ..caps
            }
        ),
        Err(CatalogError::InvalidLimits)
    ));
    assert!(matches!(
        ShapeCatalog::new(
            &[],
            CatalogLimits {
                maximum_boxes_per_state: 33,
                ..caps
            }
        ),
        Err(CatalogError::InvalidLimits)
    ));
    assert!(matches!(
        ShapeCatalog::new(
            &[ShapeEntry {
                state: BlockState(0),
                boxes: &[]
            }; 2],
            caps
        ),
        Err(CatalogError::DuplicateState)
    ));
    assert!(matches!(
        ShapeCatalog::new(
            &[ShapeEntry {
                state: BlockState(0),
                boxes: &[FULL; 3]
            }],
            caps
        ),
        Err(CatalogError::BoxLimit)
    ));
    assert!(matches!(
        ShapeCatalog::new(
            &[ShapeEntry {
                state: BlockState(0),
                boxes: &[]
            }],
            CatalogLimits {
                maximum_entries: 0,
                ..caps
            }
        ),
        Err(CatalogError::EntryLimit)
    ));
    for shape in [
        LocalBox {
            min: [0, 4, 0],
            max: [1024, 4, 1024],
        },
        LocalBox {
            min: [0; 3],
            max: [1025, 1024, 1024],
        },
    ] {
        assert!(matches!(
            ShapeCatalog::new(
                &[ShapeEntry {
                    state: BlockState(0),
                    boxes: &[shape]
                }],
                caps
            ),
            Err(CatalogError::InvalidBox)
        ));
    }
    let empty = ShapeCatalog::new(
        &[],
        CatalogLimits {
            maximum_entries: 0,
            maximum_boxes_per_state: 0,
        },
    )
    .map_err(show)?;
    assert_eq!(empty.max_boxes_per_state(), 0);
    Ok(())
}

#[test]
fn closed_endpoints_include_positive_and_negative_adjacent_cells() -> Result<(), String> {
    let shapes = catalog(&[FULL])?;
    for (direction, target, face) in [
        (512, pos(1, 0, 0), Face::NegativeX),
        (-512, pos(-1, 0, 0), Face::PositiveX),
    ] {
        let world = FakeWorld::new(&[(target, BlockState(1))]);
        let mut work = SelectionCredits { cells: 2, boxes: 2 };
        let hit = select(
            &world,
            &shapes,
            pos(0, 0, 0),
            delta(direction, 0, 0),
            LIMITS,
            &mut work,
        )
        .map_err(show)?
        .ok_or("endpoint hit missing")?;
        assert_eq!(hit.position, target);
        assert_eq!(fraction(hit), (1, 1));
        assert_eq!(hit.face, Some(face));
        assert_eq!(
            (
                work.cells,
                work.boxes,
                world.reads.get(),
                world.writes.get()
            ),
            (0, 0, 2, 0)
        );
    }
    Ok(())
}

#[test]
fn equal_fraction_uses_lexicographic_cell_box_index_and_axis_face_order() -> Result<(), String> {
    let shapes = catalog(&[FULL, FULL])?;
    let world = FakeWorld::new(&[
        (pos(0, 1, 0), BlockState(1)),
        (pos(1, 0, 0), BlockState(1)),
        (pos(1, 1, 0), BlockState(1)),
    ]);
    let mut work = SelectionCredits { cells: 4, boxes: 8 };
    let hit = select(
        &world,
        &shapes,
        pos(0, 0, 0),
        delta(1024, 1024, 0),
        LIMITS,
        &mut work,
    )
    .map_err(show)?
    .ok_or("corner hit missing")?;
    assert_eq!(
        (hit.position, hit.box_index, hit.face),
        (pos(0, 1, 0), 0, Some(Face::NegativeY))
    );
    assert_eq!(fraction(hit), (1, 2));
    let diagonal = FakeWorld::new(&[(pos(1, 1, 0), BlockState(1))]);
    let mut work = SelectionCredits { cells: 4, boxes: 8 };
    let hit = select(
        &diagonal,
        &shapes,
        pos(0, 0, 0),
        delta(1024, 1024, 0),
        LIMITS,
        &mut work,
    )
    .map_err(show)?
    .ok_or("diagonal hit missing")?;
    assert_eq!(hit.face, Some(Face::NegativeX));
    assert_eq!(hit.box_index, 0);
    assert_eq!(fraction(hit), (1, 2));
    assert_eq!(diagonal.reads.get(), 4);
    Ok(())
}

#[test]
fn partial_coplanar_inside_and_explicit_empty_shapes_have_distinct_meanings() -> Result<(), String>
{
    let world = FakeWorld::new(&[(pos(0, 0, 0), BlockState(1))]);
    let shapes = catalog(&[LocalBox {
        min: [512, 768, 0],
        max: [1024; 3],
    }])?;
    let mut work = SelectionCredits { cells: 2, boxes: 2 };
    let hit = select(
        &world,
        &shapes,
        pos(0, 0, 0),
        delta(0, 512, 0),
        LIMITS,
        &mut work,
    )
    .map_err(show)?
    .ok_or("coplanar hit missing")?;
    assert_eq!(fraction(hit), (1, 2));
    assert_eq!(hit.face, Some(Face::NegativeY));
    let shapes = catalog(&[LocalBox {
        min: [512; 3],
        max: [900; 3],
    }])?;
    let mut work = SelectionCredits { cells: 1, boxes: 1 };
    let hit = select(
        &world,
        &shapes,
        pos(0, 0, 0),
        delta(128, 0, 0),
        LIMITS,
        &mut work,
    )
    .map_err(show)?
    .ok_or("inclusive inside missing")?;
    assert_eq!(fraction(hit), (0, 1));
    assert_eq!(hit.face, None);
    let shapes = catalog(&[LocalBox {
        min: [0; 3],
        max: [1024, 256, 1024],
    }])?;
    let mut work = SelectionCredits { cells: 2, boxes: 2 };
    assert!(
        select(
            &world,
            &shapes,
            pos(0, 0, 0),
            delta(1024, 0, 0),
            LIMITS,
            &mut work
        )
        .map_err(show)?
        .is_none()
    );
    let empty = catalog(&[])?;
    let air = FakeWorld::new(&[(pos(0, 0, 0), BlockState(1))]);
    let mut work = SelectionCredits { cells: 2, boxes: 0 };
    assert!(
        select(
            &air,
            &empty,
            pos(0, 0, 0),
            delta(1024, 0, 0),
            LIMITS,
            &mut work
        )
        .map_err(show)?
        .is_none()
    );
    assert_eq!(air.reads.get(), 2);
    assert_eq!(air.writes.get(), 0);
    Ok(())
}

#[test]
fn earlier_hit_does_not_hide_later_unavailable_or_unmapped_candidates() -> Result<(), String> {
    let shapes = catalog(&[FULL])?;
    let bad = pos(2, 0, 0);
    let mut world = FakeWorld::new(&[(pos(1, 0, 0), BlockState(1))]);
    world.unavailable = Some(bad);
    let mut work = SelectionCredits { cells: 3, boxes: 3 };
    assert_eq!(
        select(
            &world,
            &shapes,
            pos(0, 0, 0),
            delta(2048, 0, 0),
            LIMITS,
            &mut work
        ),
        Err(SelectionError::World {
            position: bad,
            error: WorldError::Unavailable
        })
    );
    assert_eq!((world.reads.get(), work.cells, work.boxes), (3, 0, 0));
    let world = FakeWorld::new(&[(pos(1, 0, 0), BlockState(1)), (bad, BlockState(99))]);
    let mut work = SelectionCredits { cells: 3, boxes: 3 };
    assert_eq!(
        select(
            &world,
            &shapes,
            pos(0, 0, 0),
            delta(2048, 0, 0),
            LIMITS,
            &mut work
        ),
        Err(SelectionError::UnmappedState(BlockState(99)))
    );
    assert_eq!(
        (
            world.reads.get(),
            work.cells,
            work.boxes,
            world.writes.get()
        ),
        (3, 0, 0, 0)
    );
    Ok(())
}

#[test]
fn invalid_segment_volume_and_coordinate_preflight_preserve_work_before_queries()
-> Result<(), String> {
    let shapes = catalog(&[FULL])?;
    let world = FakeWorld::new(&[]);
    let cases = [
        (
            pos(0, 0, 0),
            delta(1, 0, 0),
            SelectionLimits {
                maximum_candidate_cells: 4097,
                ..LIMITS
            },
            SelectionError::InvalidLimits,
        ),
        (
            pos(0, 0, 0),
            delta(1, 0, 0),
            SelectionLimits {
                maximum_abs_delta_ticks: 65537,
                ..LIMITS
            },
            SelectionError::InvalidLimits,
        ),
        (
            pos(0, 0, 0),
            delta(0, 0, 0),
            LIMITS,
            SelectionError::ZeroDelta,
        ),
        (
            pos(0, 0, 0),
            delta(i32::MIN, 0, 0),
            LIMITS,
            SelectionError::DeltaLimit,
        ),
        (
            pos(0, 0, 0),
            delta(65536, 65536, 65536),
            LIMITS,
            SelectionError::CandidateLimit,
        ),
        (
            pos(0, 0, 0),
            delta(1024, 0, 0),
            SelectionLimits {
                maximum_candidate_cells: 1,
                ..LIMITS
            },
            SelectionError::CandidateLimit,
        ),
        (
            pos(i32::MAX, 0, 0),
            delta(512, 0, 0),
            LIMITS,
            SelectionError::CoordinateOverflow,
        ),
        (
            pos(i32::MIN, 0, 0),
            delta(-512, 0, 0),
            LIMITS,
            SelectionError::CoordinateOverflow,
        ),
    ];
    for (origin, direction, limits, error) in cases {
        let mut work = SelectionCredits {
            cells: 4096,
            boxes: 4096,
        };
        assert_eq!(
            select(&world, &shapes, origin, direction, limits, &mut work),
            Err(error)
        );
        assert_eq!(
            work,
            SelectionCredits {
                cells: 4096,
                boxes: 4096
            }
        );
    }
    assert_eq!((world.reads.get(), world.writes.get()), (0, 0));
    Ok(())
}

#[test]
fn signed_cell_extremes_and_hard_delta_edge_use_reduced_exact_fractions() -> Result<(), String> {
    let shapes = catalog(&[FULL])?;
    for (origin, target, direction, face) in [
        (
            pos(i32::MAX - 1, 0, 0),
            pos(i32::MAX, 0, 0),
            1024,
            Face::NegativeX,
        ),
        (
            pos(i32::MIN + 1, 0, 0),
            pos(i32::MIN, 0, 0),
            -1024,
            Face::PositiveX,
        ),
    ] {
        let world = FakeWorld::new(&[(target, BlockState(1))]);
        let mut work = SelectionCredits { cells: 2, boxes: 2 };
        let hit = select(
            &world,
            &shapes,
            origin,
            delta(direction, 0, 0),
            LIMITS,
            &mut work,
        )
        .map_err(show)?
        .ok_or("extreme hit missing")?;
        assert_eq!(hit.position, target);
        assert_eq!(fraction(hit), (1, 2));
        assert_eq!(hit.face, Some(face));
    }
    let world = FakeWorld::new(&[(pos(64, 0, 0), BlockState(1))]);
    let mut work = SelectionCredits {
        cells: 65,
        boxes: 65,
    };
    let hit = select(
        &world,
        &shapes,
        pos(0, 0, 0),
        delta(65536, 0, 0),
        LIMITS,
        &mut work,
    )
    .map_err(show)?
    .ok_or("hard delta hit missing")?;
    assert_eq!(fraction(hit), (127, 128));
    assert_eq!(world.reads.get(), 65);
    assert_eq!(work, SelectionCredits { cells: 0, boxes: 0 });
    Ok(())
}

#[test]
fn whole_box_allowance_uses_actual_catalog_max_even_for_empty_queried_states() -> Result<(), String>
{
    let shapes = catalog(&[FULL, FULL])?;
    let world = FakeWorld::new(&[]);
    assert_eq!(shapes.max_boxes_per_state(), 2);
    for mut work in [
        SelectionCredits { cells: 1, boxes: 4 },
        SelectionCredits { cells: 2, boxes: 3 },
    ] {
        let before = work;
        assert_eq!(
            select(
                &world,
                &shapes,
                pos(0, 0, 0),
                delta(1024, 0, 0),
                LIMITS,
                &mut work
            ),
            Err(SelectionError::WorkLimit)
        );
        assert_eq!(work, before);
        assert_eq!(world.reads.get(), 0);
    }
    let mut work = SelectionCredits { cells: 2, boxes: 4 };
    assert!(
        select(
            &world,
            &shapes,
            pos(0, 0, 0),
            delta(1024, 0, 0),
            LIMITS,
            &mut work
        )
        .map_err(show)?
        .is_none()
    );
    assert_eq!(work, SelectionCredits { cells: 0, boxes: 0 });
    assert_eq!(world.reads.get(), 2);
    Ok(())
}
