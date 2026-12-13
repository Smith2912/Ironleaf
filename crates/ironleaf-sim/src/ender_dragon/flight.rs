//! Arena navigation and trailing orientation samples. Graph indices run around
//! the 60, 40 and 20 block rings, starting on the positive X axis.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct DragonFlightHistory {
    samples: [(f64, f32); 64],
    cursor: usize,
}

impl DragonFlightHistory {
    pub fn new(y: f64, yaw: f32) -> Self {
        Self {
            samples: [(y, yaw); 64],
            cursor: 0,
        }
    }
    pub fn record(&mut self, y: f64, yaw: f32) {
        self.cursor = (self.cursor + 1) % 64;
        self.samples[self.cursor] = (y, yaw);
    }
    pub fn sample(&self, age: usize) -> (f64, f32) {
        self.samples[(self.cursor + 64 - age.min(63)) % 64]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DragonGraph {
    pub nodes: [[f64; 3]; 24],
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[2] - b[2]).hypot(a[1] - b[1])
}

impl DragonGraph {
    pub fn new(world: &dyn WorldAccess) -> Self {
        let nodes = std::array::from_fn(|i| {
            let (base, count, radius, lift) = match i {
                0..=11 => (0, 12, 60.0, 5),
                12..=19 => (12, 8, 40.0, 15),
                _ => (20, 4, 20.0, 5),
            };
            let angle = std::f64::consts::TAU * (i - base) as f64 / f64::from(count);
            let x = (radius * angle.cos() + 1e-9).floor() as i32;
            let z = (radius * angle.sin() + 1e-9).floor() as i32;
            let surface = (0..world.geometry().max_y().min(256))
                .rev()
                .find(|&y| {
                    world
                        .get_block(BlockPos { x, y, z })
                        .is_ok_and(ironleaf_model::blocks::blocks_motion)
                })
                .map_or(0, |y| y + 1);
            [
                f64::from(x),
                f64::from((surface + lift).max(73)),
                f64::from(z),
            ]
        });
        Self { nodes }
    }

    pub fn connected(a: usize, b: usize) -> bool {
        let (i, j) = (a.min(b), a.max(b));
        match (i, j) {
            (0..=11, 0..=11) => matches!(j - i, 1 | 11),
            (12..=19, 12..=19) => matches!(j - i, 1 | 7),
            (20..=23, 20..=23) => i != j,
            (0..=11, 12..=19) => 12 + (2 * i + 1) / 3 == j,
            (12..=19, 20..=23) => {
                let sector = (i - 12) / 2;
                j == 20 + sector || (i % 2 == 1 && j == 20 + (sector + 1) % 4)
            }
            _ => false,
        }
    }

    pub fn closest(&self, pos: [f64; 3], outer: bool) -> usize {
        let first = if outer { 0 } else { 12 };
        (first..24)
            .min_by(|&a, &b| distance(pos, self.nodes[a]).total_cmp(&distance(pos, self.nodes[b])))
            .unwrap_or(first)
    }

    /// A* with a fixed frontier. With no healing crystals, the outer ring
    /// is excluded from both candidate selection and intermediate nodes.
    pub fn route(&self, start: usize, end: usize, outer: bool) -> Vec<usize> {
        let first = if outer { 0 } else { 12 };
        if !(first..24).contains(&start) || !(first..24).contains(&end) {
            return Vec::new();
        }
        let mut cost = [f64::INFINITY; 24];
        let mut parent = [0; 24];
        let mut closed = [false; 24];
        cost[start] = 0.0;
        let score = |i: usize, g: f64| g + distance(self.nodes[i], self.nodes[end]);
        for _ in 0..24 {
            let Some(i) = (first..24)
                .filter(|&i| !closed[i] && cost[i].is_finite())
                .min_by(|&a, &b| score(a, cost[a]).total_cmp(&score(b, cost[b])))
            else {
                break;
            };
            if i == end {
                let mut path = vec![i];
                let mut cursor = i;
                while cursor != start {
                    cursor = parent[cursor];
                    path.push(cursor);
                }
                path.reverse();
                return path;
            }
            closed[i] = true;
            for j in first..24 {
                if closed[j] || !Self::connected(i, j) {
                    continue;
                }
                let g = cost[i] + distance(self.nodes[i], self.nodes[j]);
                if g < cost[j] {
                    cost[j] = g;
                    parent[j] = i;
                }
            }
        }
        Vec::new()
    }
}
