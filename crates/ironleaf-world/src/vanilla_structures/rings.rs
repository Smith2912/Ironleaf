//! Stronghold searches share an immutable climate tree. Only the noise and
//! nearest-candidate searches are independent. Biome tie breaking and the
//! random choice among preferred positions retain their original order.
use super::*;
use crate::vanilla_biomes::{ClimateMatch, ClimateParameterList, ClimateRTree, ClimateTargetPoint};
use crate::vanilla_density::DensityVolume;
use std::sync::Arc;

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

// Searching one site reads up to 57×57 points. Only its final climate
// leaf can affect the next site. Work backwards to the last point with
// a unique winner, then replay ties forwards. If the whole site is tied,
// retain its incoming leaf and replay the entire site. This uses constant
// extra memory and never advances a site's independent selection RNG.
fn finish_site(
    params: &ClimateParameterList<BiomeId>,
    mut point: impl FnMut(usize) -> ClimateTargetPoint,
) {
    let mut suffix = CELLS;
    while suffix > 0 {
        let nearest = params.nearest(point(suffix - 1));
        if params.index().unique(nearest) {
            params.resolve(nearest);
            break;
        }
        suffix -= 1;
    }
    for i in suffix..CELLS {
        params.find_value(point(i));
    }
}

struct Site {
    candidate: Candidate,
    incoming: Option<usize>,
    position: OnceLock<ChunkPos>,
}

// Shared only by generators with the same seed and immutable climate tree.
// Exactly 128 single-assignment slots. No background threads, saved state
// or mutable biome history are captured here.
pub(super) struct Deferred {
    sites: Vec<Site>,
    preferred: (u64, u64),
    index: Arc<ClimateRTree<BiomeId>>,
    router: Arc<VanillaNoiseRouter>,
    complete: OnceLock<StructurePlanner>,
}

impl std::fmt::Debug for Deferred {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deferred")
            .field("sites", &self.sites.len())
            .finish_non_exhaustive()
    }
}

// Quart coordinates for a site range from 4*center + 2 - 28 through
// 4*center + 2 + 28. Both endpoints are seven chunks from the center.
const REACH: u32 = 7;

impl Deferred {
    fn position(&self, site: &Site) -> ChunkPos {
        *site.position.get_or_init(|| {
            let mut last = site.incoming;
            let mut ctx = SamplerContext::cached();
            site.candidate.select(self.preferred, |x, z| {
                let fields = self.router.sample_climate_at_quart(&mut ctx, x, 0, z);
                self.index
                    .search(ClimateTargetPoint::from_array(fields), &mut last)
            })
        })
    }

    pub(super) fn contains(&self, chunk: ChunkPos) -> bool {
        self.sites.iter().any(|site| {
            let center = site.candidate.center;
            center.x.abs_diff(chunk.x) <= REACH
                && center.z.abs_diff(chunk.z) <= REACH
                && self.position(site) == chunk
        })
    }
}

impl StructurePlanner {
    pub(crate) fn for_generator(
        dimension: DimensionId,
        seed: i64,
        source: &VanillaBiomeSource,
        router: &Arc<VanillaNoiseRouter>,
    ) -> Self {
        if dimension == DimensionId::Overworld
            && let VanillaBiomeSource::Overworld(params) = source
            && let Some(set) = structure_set_from_name("minecraft:strongholds")
            && let StaticPlacement::ConcentricRings {
                distance: 32,
                spread: 3,
                count: 128,
                preferred_biomes_lo,
                preferred_biomes_hi,
                ..
            } = STRUCTURE_SETS[usize::from(set.0)].placement
        {
            let mut ctx = SamplerContext::cached();
            let mut sites = Vec::with_capacity(128);
            for candidate in candidates(seed, 32, 3, 128) {
                sites.push(Site {
                    candidate,
                    incoming: params.last_leaf(),
                    position: OnceLock::new(),
                });
                let (x, z) = candidate.corner();
                finish_site(params, |i| {
                    let x = x + (i % SIDE) as i32;
                    let z = z + (i / SIDE) as i32;
                    let fields = router.sample_climate_at_quart(&mut ctx, x, 0, z);
                    ClimateTargetPoint::from_array(fields)
                });
            }
            let search = Deferred {
                sites,
                preferred: (preferred_biomes_lo, preferred_biomes_hi),
                index: Arc::clone(params.index()),
                router: Arc::clone(router),
                complete: OnceLock::new(),
            };
            return Self {
                deferred: Some(Arc::new(search)),
                ..Self::with_rings(dimension, seed, Vec::new())
            };
        }
        Self::new(dimension, seed, Some((source, router)))
    }

    // Preserve the public full-list API. The materialized planner has
    // no deferred state, so it cannot hold a reference back to this one.
    pub(crate) fn complete(&self) -> &Self {
        let Some(search) = &self.deferred else {
            return self;
        };
        search.complete.get_or_init(|| {
            let positions = search.sites.iter().map(|s| search.position(s)).collect();
            Self::with_rings(self.dimension, self.seed, positions)
        })
    }

    pub(crate) fn nearest_stronghold(&self, [x, z]: [i32; 2], anchor: i32) -> Option<ChunkPos> {
        let distance = |pos: ChunkPos, padding: i128| {
            let square = |chunk: i32, block: i32| {
                let delta = i128::from(chunk) * 16 + i128::from(anchor) - i128::from(block);
                (delta.abs() - padding).max(0).pow(2)
            };
            square(pos.x, x) + square(pos.z, z)
        };
        let Some(search) = &self.deferred else {
            return self
                .stronghold_rings
                .iter()
                .copied()
                .min_by_key(|&p| distance(p, 0));
        };
        // Visit the closest possible sites first. The index breaks ties
        // in the original ring order, including equality at a box edge.
        let mut order: Vec<_> = search
            .sites
            .iter()
            .enumerate()
            .map(|(i, s)| (distance(s.candidate.center, i128::from(REACH) * 16), i))
            .collect();
        order.sort_unstable();
        let mut best = None;
        for (lower, i) in order {
            if best.is_some_and(|(key, _)| key <= (lower, i)) {
                break;
            }
            let position = search.position(&search.sites[i]);
            let key = (distance(position, 0), i);
            if best.is_none_or(|(current, _)| key < current) {
                best = Some((key, position));
            }
        }
        best.map(|(_, p)| p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_router::NoiseSettingsPreset;

    #[test]
    fn stronghold_climate_suffix_replays_ties_and_preserves_incoming_leaf() -> Result<(), String> {
        use crate::vanilla_biomes::{BIOME_DESERT, BIOME_PLAINS, ClimateParameterPoint};

        let leaf = |t| ClimateParameterPoint::point(t, 0., 0., 0., 0., 0., 0.);
        let point = |t| ClimateTargetPoint::from_floats(t, 0., 0., 0., 0., 0.);
        let list = ClimateParameterList::new(vec![
            (leaf(-1.), BIOME_PLAINS),
            (leaf(1.), BIOME_DESERT),
        ])
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(list.find_value(point(1.)), BIOME_DESERT);
        let initial = list.last_leaf();
        finish_site(&list, |_| point(0.));
        assert_eq!(list.last_leaf(), initial);
        let mut reads = 0;
        finish_site(&list, |i| {
            reads += 1;
            point(if i == CELLS - 4 { -1. } else { 0. })
        });
        assert_eq!(reads, 7);
        assert_eq!(list.find_value(point(0.)), BIOME_PLAINS);
        finish_site(&list, |i| {
            assert_eq!(i, CELLS - 1);
            point(1.)
        });
        assert_eq!(list.last_leaf(), initial);
        Ok(())
    }

    fn check_deferred(
        seed: i64,
        source: &VanillaBiomeSource,
        router: &Arc<VanillaNoiseRouter>,
        set: usize,
        expected: &[ChunkPos],
        last: Option<usize>,
    ) -> Result<(), String> {
        let start = std::time::Instant::now();
        let plan = StructurePlanner::for_generator(DimensionId::Overworld, seed, source, router);
        let elapsed = start.elapsed();
        let VanillaBiomeSource::Overworld(params) = source else {
            return Err("missing Overworld list".into());
        };
        assert_eq!(params.last_leaf(), last);
        let deferred = plan.deferred.as_ref().ok_or("expected deferred sites")?;
        assert_eq!(deferred.sites.len(), 128);
        let resolved = || {
            deferred
                .sites
                .iter()
                .filter(|s| s.position.get().is_some())
                .count()
        };
        assert!(!plan.is_placement_chunk_for_set(set, ChunkPos { x: 0, z: 0 }));
        assert_eq!(resolved(), 0);
        let fork = plan.without_cache();
        let control = StructurePlanner::with_rings(DimensionId::Overworld, seed, expected.to_vec());
        let start = std::time::Instant::now();
        assert_eq!(
            fork.nearest_stronghold([0, 0], 8),
            control.nearest_stronghold([0, 0], 8)
        );
        eprintln!(
            "strongholds seed={seed} deferred={elapsed:?} eye={:?} resolved={}",
            start.elapsed(),
            resolved()
        );
        assert!((1..128).contains(&resolved()));
        assert!(deferred.complete.get().is_none());
        for &position in expected.iter().rev() {
            assert!(plan.is_placement_chunk_for_set(set, position));
            let next = ChunkPos {
                x: position.x + 1,
                ..position
            };
            assert_eq!(
                plan.is_placement_chunk_for_set(set, next),
                expected.contains(&next)
            );
        }
        for origin in [[0, 0], [-2345, 600], [50000, -60000], [i32::MIN, i32::MAX]] {
            for anchor in [4, 8] {
                assert_eq!(
                    plan.nearest_stronghold(origin, anchor),
                    control.nearest_stronghold(origin, anchor)
                );
            }
        }
        let complete = fork.complete();
        assert_eq!(complete.stronghold_rings, expected);
        assert!(complete.deferred.is_none());
        assert!(std::ptr::eq(complete, plan.complete()));
        assert_eq!(params.last_leaf(), last);
        Ok(())
    }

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
            let deferred = source.clone();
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
            check_deferred(
                seed,
                &deferred,
                &Arc::new(router),
                usize::from(ss.0),
                &control,
                b.last_leaf(),
            )?;
        }
        Ok(())
    }
}
