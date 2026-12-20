//! Terrain that is not loaded must neither tick nor be treated as air.
use super::*;

#[test]
fn overlapping_farms_share_one_neighborhood_and_cold_timers_resume()
-> Result<(), Box<dyn std::error::Error>> {
    let dim = DimensionId::Overworld;
    let mut rt = WorldRuntime::new(WorldRuntimeConfig {
        overworld_radius: 1,
        secondary_radius: 1,
        ..WorldRuntimeConfig::default()
    })?;
    rt.set_gamerule("spawn_mobs", "false")?;
    for x in -1..=1 {
        for z in -1..=1 {
            rt.ensure_chunk(dim, ChunkPos { x, z })?;
        }
    }
    for uuid in [[1; 16], [2; 16]] {
        rt.admit_or_get_player(uuid, "Test".into());
        rt.players.get_mut(&uuid).ok_or("player")?.position = [8., 135., 8.];
        let centers = rt.simulation_centers(dim);
        assert_eq!(centers, [ChunkPos { x: 0, z: 0 }]);
        assert_eq!(rt.random_tick_chunks(dim, &centers).len(), 9);
    }

    let cold = BlockPos {
        x: 520,
        y: 135,
        z: 8,
    };
    let chunk = ironleaf_world::chunk_position(cold);
    assert!(rt.get_block(dim, cold).is_err());
    schedule_tick_tracked(
        &mut rt.overworld,
        cold,
        TickKind::Block,
        1,
        rt.world_tick,
        0,
    );
    rt.step_tick()?;
    assert!(!rt.dimensions.dimension(dim).store().is_loaded(chunk));
    let waiting = |rt: &WorldRuntime| {
        rt.overworld
            .scheduled_ticks_shadow
            .values()
            .filter(|tick| tick.pos == cold)
            .count()
    };
    assert_eq!(waiting(&rt), 1);
    rt.ensure_chunk(dim, chunk)?;
    for _ in 0..20 {
        rt.step_tick()?;
    }
    assert_eq!(waiting(&rt), 0);
    Ok(())
}
