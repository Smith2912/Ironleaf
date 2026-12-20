//! Stronghold searches share an immutable climate tree. Only the noise and
//! nearest-candidate searches are independent. Biome tie breaking and the
//! random choice among preferred positions retain their original order.
use super::*;
use crate::vanilla_biomes::{ClimateMatch, ClimateParameterList, ClimateRTree, ClimateTargetPoint};
use crate::vanilla_density::DensityVolume;

const RADIUS: i32 = 112 >> 2;
const SIDE: usize = (2 * RADIUS + 1) as usize;
const CELLS: usize = SIDE * SIDE;

#[derive(Clone, Copy)]
pub(super) struct Candidate {
    pub(super) center: ChunkPos,
    seed: i64,
}

pub(super) fn candidates(
    seed: i64,
    distance: i32,
    spread_init: i32,
    count: i32,
) -> impl Iterator<Item = Candidate> {
    let mut rng = LegacyRandomSource::new(seed);
    let mut angle = rng.next_double() * std::f64::consts::TAU;
    let mut spread = spread_init.max(1);
    let mut pos_in_circle = 0;
    let mut circle = 0;

    (0..count).map(move |i| {
        let dist = f64::from(4 * distance + distance * circle * 6)
            + (rng.next_double() - 0.5) * f64::from(distance) * 2.5;
        let init_x = (angle.cos() * dist).round() as i32;
        let init_z = (angle.sin() * dist).round() as i32;
        let biome_seed = rng.next_long();
        angle += std::f64::consts::TAU / f64::from(spread);
        pos_in_circle += 1;
        if pos_in_circle == spread {
            circle += 1;
            pos_in_circle = 0;
            spread += 2 * spread / (circle + 1);
            spread = spread.min((count - i).max(1));
            angle += rng.next_double() * std::f64::consts::TAU;
        }
        Candidate {
            center: ChunkPos {
                x: init_x,
                z: init_z,
            },
            seed: biome_seed,
        }
    })
}

impl Candidate {
    fn corner(self) -> (i32, i32) {
        let q = |chunk: i32| (((chunk << 4) + 8) >> 2) - RADIUS;
        (q(self.center.x), q(self.center.z))
    }

    fn select(self, preferred: (u64, u64), mut biome: impl FnMut(i32, i32) -> BiomeId) -> ChunkPos {
        let (x, z) = self.corner();
        let mut rng = LegacyRandomSource::new(self.seed);
        let mut chosen = self.center;
        let mut matches = 0;
        for qz in z..=z + 2 * RADIUS {
            for qx in x..=x + 2 * RADIUS {
                if preferred_biome_matches(preferred.0, preferred.1, biome(qx, qz)) {
                    if matches == 0 || rng.next_int_bound(matches + 1).unwrap_or(0) == 0 {
                        chosen = ChunkPos {
                            x: qx >> 2,
                            z: qz >> 2,
                        };
                    }
                    matches += 1;
                }
            }
        }
        chosen
    }
}

pub(super) fn scan_positions(
    sites: impl Iterator<Item = Candidate>,
    source: &VanillaBiomeSource,
    router: &VanillaNoiseRouter,
    preferred: (u64, u64),
) -> Vec<ChunkPos> {
    let mut ctx = SamplerContext::cached();
    sites
        .map(|site| {
            site.select(preferred, |x, z| {
                source.biome_at_quart(router, &mut ctx, x, 0, z)
            })
        })
        .collect()
}

fn prepare(
    site: Candidate,
    index: &ClimateRTree<BiomeId>,
    router: &VanillaNoiseRouter,
) -> Option<Vec<ClimateMatch>> {
    let (x, z) = site.corner();
    let plane = DensityVolume {
        size_x: SIDE,
        size_y: 1,
        size_z: SIDE,
        min_x: x * 4,
        min_y: 0,
        min_z: z * 4,
        step_x: 4,
        step_y: 4,
        step_z: 4,
    };
    let mut ctx = SamplerContext::cached();
    let mut fields = vec![[0.; 6]; CELLS];
    let mut values = vec![0.; CELLS];
    for (channel, field) in [
        router.temperature,
        router.vegetation,
        router.continents,
        router.erosion,
        router.depth,
        router.ridges,
    ]
    .into_iter()
    .enumerate()
    {
        router
            .arena()
            .sample_volume_into(&mut ctx, field, plane, &mut values)
            .ok()?;
        for (point, value) in fields.iter_mut().zip(&values) {
            point[channel] = *value;
        }
    }
    Some(
        fields
            .into_iter()
            .map(|p| index.nearest(ClimateTargetPoint::from_array(p)))
            .collect(),
    )
}

// Only called for the fixed 128-site Overworld preset. Each producer can
// hold one 57×57 result and queue one more. No process-global seed cache.
pub(super) fn prepare_positions(
    sites: &[Candidate],
    params: &ClimateParameterList<BiomeId>,
    router: &VanillaNoiseRouter,
    preferred: (u64, u64),
) -> Vec<ChunkPos> {
    let index = params.index();
    let lanes = crate::dimensions::TerrainCapacity::detect()
        .logical_cpus
        .clamp(1, 20);
    std::thread::scope(|scope| {
        let mut results = Vec::with_capacity(lanes);
        for lane in 0..lanes {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let worker = std::thread::Builder::new().spawn_scoped(scope, move || {
                for &site in sites.iter().skip(lane).step_by(lanes) {
                    if tx.send(prepare(site, index, router)).is_err() {
                        break;
                    }
                }
            });
            results.push(worker.ok().map(|_| rx));
        }
        let mut ctx = SamplerContext::cached();
        let mut out = Vec::with_capacity(sites.len());
        for (i, &site) in sites.iter().enumerate() {
            let mut matches = results[i % lanes]
                .as_ref()
                .and_then(|rx| rx.recv().ok())
                .flatten()
                .into_iter()
                .flatten();
            out.push(site.select(preferred, |x, z| {
                // A failed thread launch or volume preparation uses the
                // original point sampler in this same traversal order.
                if let Some(nearest) = matches.next() {
                    params.resolve(nearest)
                } else {
                    params.find_value(ClimateTargetPoint::from_array(
                        router.sample_climate_at_quart(&mut ctx, x, 0, z),
                    ))
                }
            }));
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_router::NoiseSettingsPreset;

    #[test]
    fn prepared_strongholds_preserve_positions_and_final_leaf() -> Result<(), String> {
        let ss = structure_set_from_name("minecraft:strongholds").ok_or("missing strongholds")?;
        let StaticPlacement::ConcentricRings {
            distance,
            spread,
            count,
            preferred_biomes_lo,
            preferred_biomes_hi,
            ..
        } = STRUCTURE_SETS[usize::from(ss.0)].placement
        else {
            return Err("missing concentric rings".into());
        };
        assert_eq!((distance, spread, count), (32, 3, 128));
        for seed in [42, -901] {
            let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, seed)
                .map_err(|e| format!("{e:?}"))?;
            let source = VanillaBiomeSource::overworld().map_err(|e| format!("{e:?}"))?;
            let expected = source.clone();
            let preferred = (preferred_biomes_lo, preferred_biomes_hi);
            let start = std::time::Instant::now();
            let control = scan_positions(
                candidates(seed, distance, spread, count),
                &expected,
                &router,
                preferred,
            );
            let scalar = start.elapsed();
            let start = std::time::Instant::now();
            let fast = generate_concentric_ring_positions(
                seed,
                distance,
                spread,
                count,
                preferred.0,
                preferred.1,
                Some((&source, &router)),
            );
            eprintln!(
                "strongholds seed={seed} scalar={scalar:?} prepared={:?}",
                start.elapsed()
            );
            assert_eq!(fast, control);
            let (VanillaBiomeSource::Overworld(a), VanillaBiomeSource::Overworld(b)) =
                (source, expected)
            else {
                return Err("missing Overworld list".into());
            };
            assert_eq!(a.last_leaf(), b.last_leaf());
        }
        Ok(())
    }
}
