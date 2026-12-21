use super::*;

/// A mob counts toward each player's cap within the eight-chunk spawning radius.
pub struct LocalMobCapCalculator {
    caps: Vec<([f64; 3], [usize; 8])>,
}
impl LocalMobCapCalculator {
    pub fn new(players: &[[f64; 3]]) -> Self {
        Self {
            caps: players.iter().map(|&p| (p, [0; 8])).collect(),
        }
    }
    fn nearby(player: [f64; 3], pos: [f64; 3]) -> bool {
        let dx = (player[0] - pos[0]).abs();
        let dz = (player[2] - pos[2]).abs();
        // Distant regions miss the outer square. The inner square fits
        // entirely inside the circle. Preserve hypot at the boundary.
        if dx > 128.0 || dz > 128.0 {
            return false;
        }
        (dx <= 90.0 && dz <= 90.0) || dx.hypot(dz) <= 128.0
    }
    pub fn add(&mut self, pos: [f64; 3], cat: EntityCategory) {
        self.track_nearby(pos, cat);
    }
    // A shared mob spends one global slot even if two players can see it.
    pub(super) fn track_nearby(&mut self, pos: [f64; 3], cat: EntityCategory) -> bool {
        let mut active = false;
        for (player, counts) in &mut self.caps {
            if Self::nearby(*player, pos) {
                counts[category_index(cat)] += 1;
                active = true;
            }
        }
        active
    }
    pub fn permits(&self, pos: [f64; 3], cat: EntityCategory) -> bool {
        let cap = category_mob_cap(cat).unwrap_or(0);
        self.caps
            .iter()
            .any(|(p, n)| n[category_index(cat)] < cap && Self::nearby(*p, pos))
    }
}

/// Biomes with a spawn cost limit the local density of designated species.
#[derive(Default)]
pub struct PotentialCalculator {
    charges: Vec<([f64; 3], f64)>,
}

impl PotentialCalculator {
    pub fn cost(biome: BiomeId, t: EntityTypeId) -> Option<(f64, f64)> {
        match (biome.0, t) {
            (
                57,
                EntityTypeId::SKELETON
                | EntityTypeId::GHAST
                | EntityTypeId::ENDERMAN
                | EntityTypeId::STRIDER,
            ) => Some((0.7, 0.15)),
            (59, EntityTypeId::ENDERMAN) => Some((1.0, 0.12)),
            _ => None,
        }
    }
    pub fn add(&mut self, pos: [f64; 3], charge: f64) {
        if charge > 0.0 && self.charges.len() < MAX_NON_PLAYER_ENTITIES_PER_SHARD {
            self.charges.push((pos, charge));
        }
    }
    pub fn energy(&self, pos: [f64; 3], charge: f64) -> f64 {
        if charge == 0.0 {
            return 0.0;
        }
        charge
            * self
                .charges
                .iter()
                .map(|(p, q)| q / dist_sq_3d(*p, pos).sqrt())
                .sum::<f64>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_distance_matches_the_circle_at_edges_and_across_regions() {
        for x in [-4096., -128., -90., 0., 90., 127.999, 128., 128.001, 4096.] {
            for z in [-128., -91., 0., 0.001, 90., 128.] {
                let pos: [f64; 3] = [x, 2048., z];
                assert_eq!(
                    LocalMobCapCalculator::nearby([0.; 3], pos),
                    x.hypot(z) <= 128.
                );
            }
        }
    }
}
