//! Phase 7 uses only generated terrain and private test directories.
use super::fixtures::join;
use super::*;

#[test]
fn cold_dimension_change_streams_one_lit_center_without_blocking_the_peer() -> Result<(), String> {
    let (mut w, peer) = flat_mob_arena()?;
    let traveler = [2; 16];
    let id = join(&mut w, traveler, "Runner")?;
    prepare(&mut w, peer, block("stone")?, Some("wooden_pickaxe"))?;
    dig(&mut w, peer, 0, 4, 1)?;
    ticks(&mut w, 22)?;
    let dest = VanillaDimensionId::Nether;
    let center = ChunkPos { x: -18, z: 23 };
    let pos = [
        f64::from(center.x * 16) + 0.5,
        70.,
        f64::from(center.z * 16) + 15.5,
    ];
    let loaded = |w: &MultiplayerWorld| {
        w.coordinator
            .runtime()
            .dimensions
            .store(dest)
            .loaded_chunks()
    };
    let rt = w.coordinator.runtime_mut();
    // An earlier visit initialized the adapter in another region.
    rt.ensure_dimension_adapter(dest, ChunkPos { x: 0, z: 0 })
        .map_err(|e| e.to_string())?;
    rt.travel_player_dimension(traveler, dest, pos)
        .map_err(|e| e.to_string())?;
    let before = loaded(&w);
    assert!(w.players[&id].waiting_chunk_batch_ack);
    w.players.get_mut(&id).ok_or("runner")?.outbound.clear();
    let start = Instant::now();
    w.flush_all_runtime_events();
    eprintln!(
        "dimension change dispatch={:?} extra_chunks={}",
        start.elapsed(),
        loaded(&w) - before
    );
    assert_eq!(loaded(&w), before, "generated light halo synchronously");
    let p = w.players.get_mut(&id).ok_or("runner")?;
    assert_eq!(p.dimension, dest);
    assert!(p.sent_chunks.is_empty());
    assert_eq!(p.pending_chunks.front(), Some(&center));
    assert!(
        !p.waiting_chunk_batch_ack,
        "old dimension blocked the first batch"
    );
    let initial = decode_all_outbound(&mut p.outbound)?;
    assert_eq!(
        initial
            .iter()
            .filter(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID)
            .count(),
        1
    );
    assert!(!initial.iter().any(|(id, _)| *id == 0x2e));
    send_accept_tp(&mut w, id)?;
    let tick = w.world_tick;
    w.step_world_tick()?;
    assert_eq!(w.world_tick, tick + 1);
    assert_eq!(w.players[&peer].dimension, DIM);
    // Finish the other player's dig before pumping any destination terrain.
    dig(&mut w, peer, 3, 4, 2)?;
    dig(&mut w, peer, 3, 4, 3)?;
    assert_eq!(
        w.current_block_at_in_dim(DIM, TARGET),
        Some(VanillaBlockState::AIR)
    );
    assert_eq!(drops(&w, "cobblestone"), 1);
    assert_eq!(
        w.coordinator.runtime().players[&PLAYER]
            .held_item()
            .ok_or("pick")?
            .damage,
        1
    );

    let until = Instant::now() + Duration::from_secs(90);
    while w.players[&id].sent_chunks.is_empty() {
        assert!(Instant::now() < until, "cold destination stalled");
        w.poll_chunk_streams()?;
        std::thread::sleep(Duration::from_millis(1));
    }
    let state = w.coordinator.runtime().dimensions.dimension(dest);
    assert!(state.light_data(center).is_some());
    let p = w.players.get_mut(&id).ok_or("runner")?;
    assert!(p.waiting_chunk_batch_ack);
    assert!(p.sent_chunks.contains(&center));
    assert!(!p.pending_chunks.contains(&center));
    let packets = decode_all_outbound(&mut p.outbound)?;
    let chunks: Vec<_> = packets.iter().filter(|(id, _)| *id == 0x2e).collect();
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].1[..4], center.x.to_be_bytes());
    assert_eq!(chunks[0].1[4..8], center.z.to_be_bytes());
    assert_eq!(w.streams.corrections, 0);
    Ok(())
}

#[cfg(feature = "railway-playtest")]
#[test]
fn isolated_restarts_preserve_dormant_herd_after_respawn_and_reconnect()
-> Result<(), Box<dyn std::error::Error>> {
    use super::fixtures::{SaveDir, save, stack};
    use ironleaf_sim::entities::EntityCategory;
    let original = SaveDir::new("phase7-original")?;
    let restored = SaveDir::new("phase7-restore")?;
    let mut w = original.open()?;
    let peer = [2; 16];
    join(&mut w, PLAYER, "Keeper")?;
    join(&mut w, peer, "Builder")?;
    let snapshot = |w: &MultiplayerWorld| {
        w.coordinator
            .runtime()
            .overworld
            .entities
            .entities()
            .iter()
            .filter(|e| !e.removed && e.meta().category == EntityCategory::Creature)
            .map(|e| (e.uuid, (e.type_id, e.pos, e.health, e.custom_name.clone())))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let rt = w.coordinator.runtime_mut();
    rt.set_gamerule("keep_inventory", "true")?;
    let tool = stack("wooden_pickaxe", 1)?;
    rt.players.get_mut(&PLAYER).ok_or("keeper")?.slots[6] = Some(tool.clone());
    for i in 0..238 {
        let species = [
            EntityTypeId::HORSE,
            EntityTypeId::COW,
            EntityTypeId::PIG,
            EntityTypeId::CHICKEN,
        ][i % 4];
        let id = rt.spawn_mob(
            DIM,
            species,
            [
                512.5 + 2. * (i % 16) as f64,
                100.,
                -500. + 2. * (i / 16) as f64,
            ],
        )?;
        if i % 4 == 0 {
            rt.overworld
                .entities
                .get_mut(id)
                .ok_or("horse")?
                .custom_name = Some(format!("Horse {i}"));
        }
    }
    let herd = snapshot(&w);
    assert_eq!(herd.len(), 238);
    let mut generation = save(w)?;
    let path = original.0.join("region.ilrg");
    let source = std::fs::read(&path)?;
    std::fs::copy(&path, restored.0.join("region.ilrg"))?;
    for pass in 0..=2 {
        let mut w = restored.open()?;
        assert_eq!(
            w.coordinator
                .loaded_checkpoint()
                .ok_or("checkpoint")?
                .generation,
            generation
        );
        let sample = runtime_server::sample_animals(&w.coordinator);
        assert_eq!(
            (sample.saved, sample.matched, sample.dormant),
            (238, 238, [238, 0, 0])
        );
        assert_eq!(snapshot(&w), herd);
        let id = join(&mut w, PLAYER, "Keeper")?;
        let builder = join(&mut w, peer, "Builder")?;
        assert_eq!(
            w.coordinator.runtime().players[&PLAYER].slots[6].as_ref(),
            Some(&tool)
        );
        if pass == 0 {
            w.kill_session_player(id);
            w.handle_respawn(id);
            let until = Instant::now() + Duration::from_secs(90);
            while w.players[&id].dead {
                assert!(Instant::now() < until, "respawn stalled");
                w.poll_chunk_streams()?;
                std::thread::sleep(Duration::from_millis(1));
            }
            send_accept_tp(&mut w, id)?;
            w.remove_player(builder);
            join(&mut w, peer, "Builder")?;
            w.coordinator
                .runtime_mut()
                .set_block(DIM, TARGET, block("oak_planks")?)?;
        }
        ticks(&mut w, 3)?;
        assert_eq!(
            w.current_block_at_in_dim(DIM, TARGET),
            Some(block("oak_planks")?)
        );
        assert_eq!(snapshot(&w), herd);
        let next = save(w)?;
        assert!(next > generation);
        generation = next;
        assert_eq!(std::fs::read(&path)?, source);
    }
    Ok(())
}
