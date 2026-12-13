use super::*;
// Bounded A* PathFinder (Walk / Swim / Fly, <= 200 expansions)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeEvaluatorKind {
    Walk,
    Swim,
    Fly,
    Amphibious,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobPath {
    pub nodes: Vec<BlockPos>,
    pub reached_target: bool,
    pub nodes_expanded: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct OpenNode {
    f_cost: f32,
    h_cost: f32,
    pos: BlockPos,
}

impl Eq for OpenNode {}
impl Ord for OpenNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_cost
            .total_cmp(&self.f_cost)
            .then_with(|| other.h_cost.total_cmp(&self.h_cost))
            .then_with(|| self.pos.cmp(&other.pos))
    }
}

impl PartialOrd for OpenNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub const FUDGING: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathType {
    Walkable,
    Water,
    DangerFire,
    DamageFire,
    Blocked,
    WaterBorder,
    StickyHoney,
    PowderSnow,
}
impl PathType {
    pub fn malus(self, kind: NodeEvaluatorKind) -> f32 {
        match self {
            Self::Walkable => 0.0,
            Self::Water
                if matches!(
                    kind,
                    NodeEvaluatorKind::Swim | NodeEvaluatorKind::Amphibious
                ) =>
            {
                0.0
            }
            Self::Water | Self::WaterBorder | Self::DangerFire | Self::StickyHoney => 8.0,
            Self::DamageFire | Self::Blocked | Self::PowderSnow => -1.0,
        }
    }
}

pub struct PathFinder;

impl PathFinder {
    fn is_hazard_block(state: VanillaBlockState) -> bool {
        if fluid_at(state).is_some_and(|(f, _, _)| f.is_lava()) {
            return true;
        }
        let Some(bid) = state_to_block(state) else {
            return false;
        };
        let Some(meta) = blocks::block_meta(bid) else {
            return false;
        };
        matches!(
            meta.name,
            "fire" | "soul_fire" | "cactus" | "sweet_berry_bush" | "magma_block" | "wither_rose"
        )
    }

    fn column_clear(
        world: &dyn WorldAccess,
        base: BlockPos,
        width_blocks: i32,
        height_blocks: i32,
    ) -> bool {
        for dx in 0..width_blocks {
            for dz in 0..width_blocks {
                for dy in 0..height_blocks {
                    let p = BlockPos {
                        x: base.x + dx,
                        y: base.y + dy,
                        z: base.z + dz,
                    };
                    let Ok(st) = world.get_block(p) else {
                        return false;
                    };
                    if blocks_motion(st) || Self::is_hazard_block(st) {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn walk_neighbor(
        world: &dyn WorldAccess,
        from: BlockPos,
        dx: i32,
        dz: i32,
        width_blocks: i32,
        height_blocks: i32,
    ) -> Option<(BlockPos, PathType)> {
        // Diagonal move requires both cardinal clearances to avoid corner clipping.
        if dx != 0 && dz != 0 {
            let c1 = BlockPos {
                x: from.x + dx,
                y: from.y,
                z: from.z,
            };
            let c2 = BlockPos {
                x: from.x,
                y: from.y,
                z: from.z + dz,
            };
            if !Self::column_clear(world, c1, width_blocks, height_blocks)
                || !Self::column_clear(world, c2, width_blocks, height_blocks)
            {
                return None;
            }
        }

        // Try flat, +1 step-up, then drops 1..=3.
        for dy in [0, 1, -1, -2, -3] {
            let cand = BlockPos {
                x: from.x + dx,
                y: from.y + dy,
                z: from.z + dz,
            };
            if dy == 1 {
                // Headroom above starting cell for step-up.
                let head = BlockPos {
                    x: from.x,
                    y: from.y + height_blocks,
                    z: from.z,
                };
                if world.get_block(head).map(blocks_motion).unwrap_or(true) {
                    continue;
                }
            }
            // A lower landing requires a clear shaft through the approach level.
            if !Self::column_clear(world, cand, width_blocks, height_blocks + (-dy).max(0)) {
                continue;
            }
            let below = BlockPos {
                x: cand.x,
                y: cand.y - 1,
                z: cand.z,
            };
            let Ok(below_state) = world.get_block(below) else {
                continue;
            };
            let in_water = world
                .get_block(cand)
                .ok()
                .and_then(fluid_at)
                .is_some_and(|(f, _, _)| f.is_water());
            if !blocks_motion(below_state) && !in_water {
                continue;
            }
            if Self::is_hazard_block(below_state) {
                continue;
            }
            let terrain = if world
                .get_block(cand)
                .ok()
                .and_then(state_to_block)
                .and_then(blocks::block_meta)
                .is_some_and(|b| b.name == "powder_snow")
            {
                PathType::PowderSnow
            } else if in_water {
                PathType::Water
            } else if state_to_block(below_state)
                .and_then(blocks::block_meta)
                .is_some_and(|b| b.name == "honey_block")
            {
                PathType::StickyHoney
            } else if [(0, 1), (1, 0), (-1, 0), (0, -1)]
                .into_iter()
                .any(|(x, z)| {
                    world
                        .get_block(BlockPos {
                            x: cand.x + x,
                            z: cand.z + z,
                            ..cand
                        })
                        .is_ok_and(Self::is_hazard_block)
                })
            {
                PathType::DangerFire
            } else {
                PathType::Walkable
            };
            return Some((cand, terrain));
        }
        None
    }

    fn swim_neighbor(
        world: &dyn WorldAccess,
        from: BlockPos,
        dx: i32,
        dy: i32,
        dz: i32,
        width_blocks: i32,
        height_blocks: i32,
    ) -> Option<(BlockPos, PathType)> {
        let cand = BlockPos {
            x: from.x + dx,
            y: from.y + dy,
            z: from.z + dz,
        };
        for ox in 0..width_blocks {
            for oz in 0..width_blocks {
                for oy in 0..height_blocks {
                    let p = BlockPos {
                        x: cand.x + ox,
                        y: cand.y + oy,
                        z: cand.z + oz,
                    };
                    let Ok(st) = world.get_block(p) else {
                        return None;
                    };
                    if blocks_motion(st) || !fluid_at(st).is_some_and(|(f, _, _)| f.is_water()) {
                        return None;
                    }
                }
            }
        }
        let border = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .any(|(x, z)| {
                world
                    .get_block(BlockPos {
                        x: cand.x + x,
                        z: cand.z + z,
                        ..cand
                    })
                    .is_ok_and(blocks_motion)
            });
        Some((
            cand,
            if border {
                PathType::WaterBorder
            } else {
                PathType::Water
            },
        ))
    }

    fn fly_neighbor(
        world: &dyn WorldAccess,
        from: BlockPos,
        dx: i32,
        dy: i32,
        dz: i32,
        width_blocks: i32,
        height_blocks: i32,
    ) -> Option<(BlockPos, PathType)> {
        let cand = BlockPos {
            x: from.x + dx,
            y: from.y + dy,
            z: from.z + dz,
        };
        if !Self::column_clear(world, cand, width_blocks, height_blocks) {
            return None;
        }
        Some((cand, PathType::Walkable))
    }

    #[inline]
    fn heuristic(a: BlockPos, b: BlockPos) -> f32 {
        (a.x.abs_diff(b.x) as f32)
            .hypot(a.z.abs_diff(b.z) as f32)
            .hypot(a.y.abs_diff(b.y) as f32)
    }

    pub fn find_path(
        world: &dyn WorldAccess,
        start: BlockPos,
        target: BlockPos,
        mob_width: f32,
        mob_height: f32,
        kind: NodeEvaluatorKind,
        max_nodes: usize,
    ) -> Option<MobPath> {
        if max_nodes == 0
            || !mob_width.is_finite()
            || !mob_height.is_finite()
            || mob_width > 16.0
            || mob_height > 16.0
            || mob_width <= 0.0
            || mob_height <= 0.0
            || [start.x, start.y, start.z]
                .into_iter()
                .any(|c| c.unsigned_abs() > 30_000_000)
        {
            return None;
        }
        let budget = max_nodes.min(MAX_PATHFIND_NODES_PER_MOB_PER_TICK);
        let width_blocks = mob_width.ceil().max(1.0) as i32;
        let height_blocks = mob_height.ceil().max(1.0) as i32;

        if start == target {
            return Some(MobPath {
                nodes: vec![start],
                reached_target: true,
                nodes_expanded: 0,
            });
        }

        let mut open = BinaryHeap::new();
        let mut came_from: HashMap<BlockPos, BlockPos> = HashMap::new();
        let mut g_score: HashMap<BlockPos, f32> = HashMap::new();

        let h0 = Self::heuristic(start, target);
        g_score.insert(start, 0.0);
        open.push(OpenNode {
            f_cost: h0,
            h_cost: h0,
            pos: start,
        });

        let mut best_pos = start;
        let mut best_h = h0;
        let mut expanded = 0_usize;
        let mut reached = false;

        const CARDINAL_AND_DIAG: [(i32, i32); 8] = [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ];
        const SIX_DIRS: [(i32, i32, i32); 6] = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 0, 1),
            (0, 0, -1),
            (0, 1, 0),
            (0, -1, 0),
        ];

        while let Some(current) = open.pop() {
            if current.pos == target {
                best_pos = target;
                reached = true;
                break;
            }
            if expanded >= budget {
                break;
            }
            let cur_g = g_score.get(&current.pos).copied().unwrap_or(f32::INFINITY);
            if current.f_cost > cur_g + FUDGING * current.h_cost {
                continue;
            }
            expanded += 1;

            if current.h_cost < best_h {
                best_h = current.h_cost;
                best_pos = current.pos;
            }

            let mut visit = |candidate: Option<(BlockPos, PathType)>| {
                let Some((next, terrain)) = candidate else {
                    return;
                };
                let malus = terrain.malus(kind);
                if malus < 0.0 {
                    return;
                }
                let g = cur_g + Self::heuristic(current.pos, next) + malus;
                if g < g_score.get(&next).copied().unwrap_or(f32::INFINITY) {
                    came_from.insert(next, current.pos);
                    g_score.insert(next, g);
                    let h = Self::heuristic(next, target);
                    open.push(OpenNode {
                        f_cost: g + FUDGING * h,
                        h_cost: h,
                        pos: next,
                    });
                }
            };
            if matches!(
                kind,
                NodeEvaluatorKind::Walk | NodeEvaluatorKind::Amphibious
            ) {
                for (dx, dz) in CARDINAL_AND_DIAG {
                    visit(Self::walk_neighbor(
                        world,
                        current.pos,
                        dx,
                        dz,
                        width_blocks,
                        height_blocks,
                    ));
                }
            }
            if kind != NodeEvaluatorKind::Walk {
                for (dx, dy, dz) in SIX_DIRS {
                    let evaluate = if kind == NodeEvaluatorKind::Fly {
                        Self::fly_neighbor
                    } else {
                        Self::swim_neighbor
                    };
                    visit(evaluate(
                        world,
                        current.pos,
                        dx,
                        dy,
                        dz,
                        width_blocks,
                        height_blocks,
                    ));
                }
            }
        }

        if best_pos == start && !reached {
            return None;
        }
        let mut nodes = vec![best_pos];
        let mut cur = best_pos;
        let mut guard = 0_usize;
        while let Some(&prev) = came_from.get(&cur) {
            if guard > MAX_PATHFIND_NODES_PER_MOB_PER_TICK {
                break;
            }
            guard += 1;
            nodes.push(prev);
            cur = prev;
            if cur == start {
                break;
            }
        }
        nodes.reverse();
        Some(MobPath {
            nodes,
            reached_target: reached,
            nodes_expanded: expanded,
        })
    }
}

// ---------------------------------------------------------------------------

pub struct PathNavigation;
impl PathNavigation {
    pub fn steer(
        world: &dyn WorldAccess,
        b: &mut entities::MobBrainState,
        pos: [f64; 3],
        target: [f64; 3],
        size: (f64, f64),
        kind: NodeEvaluatorKind,
    ) -> Option<[f64; 3]> {
        let block = |v: [f64; 3]| BlockPos {
            x: v[0].floor() as i32,
            y: v[1].floor() as i32,
            z: v[2].floor() as i32,
        };
        if b.path_recalc_cooldown == 0 {
            b.path_recalc_cooldown = 10;
            b.cached_path = PathFinder::find_path(
                world,
                block(pos),
                block(target),
                size.0 as f32,
                size.1 as f32,
                kind,
                MAX_PATHFIND_NODES_PER_MOB_PER_TICK,
            )
            .map_or_else(Vec::new, |p| p.nodes);
            b.path_index = usize::from(b.cached_path.len() > 1);
        }
        while let Some(node) = b.cached_path.get(b.path_index) {
            let point = [
                f64::from(node.x) + 0.5,
                f64::from(node.y),
                f64::from(node.z) + 0.5,
            ];
            if (point[0] - pos[0]).hypot(point[2] - pos[2]) > 0.4
                || (point[1] - pos[1]).abs() >= 1.0
            {
                return Some(point);
            }
            b.path_index += 1;
        }
        None
    }
}
