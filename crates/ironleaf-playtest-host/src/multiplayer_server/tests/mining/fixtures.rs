//! Shared protocol helpers for disposable multiplayer sessions.
use super::*;

pub(super) struct SaveDir(pub(super) std::path::PathBuf);

impl SaveDir {
    pub(super) fn new(label: &str) -> Result<Self, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};

        // Several tests can exercise the same save scenario concurrently
        // in one process. Only take ownership of a directory we created.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir();
        let pid = std::process::id();
        for _ in 0..32 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!("ironleaf-{label}-{pid}-{id}"));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err(format!("no unused test save directory for {label}"))
    }

    pub(super) fn open(&self) -> Result<MultiplayerWorld, String> {
        MultiplayerWorld::open_test_with_radius(
            &test_config()?.with_region_save_dir(Some(self.0.clone())),
            YardPolicy::Material64,
            4,
            0,
        )
    }
}

impl Drop for SaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn simultaneous_saves_with_the_same_label_are_independent() -> Result<(), String> {
    let first = SaveDir::new("same-label")?;
    let second = SaveDir::new("same-label")?;
    assert_ne!(first.0, second.0);
    let marker = second.0.join("marker");
    std::fs::write(&marker, b"second").map_err(|e| e.to_string())?;
    assert!(!first.0.join("marker").exists());
    drop(first);
    assert_eq!(
        std::fs::read(&marker).map_err(|e| e.to_string())?,
        b"second"
    );
    Ok(())
}

pub(super) fn save(mut world: MultiplayerWorld) -> Result<u64, String> {
    world.coordinator.mark_dirty();
    world
        .coordinator
        .shutdown()
        .map_err(|e| format!("{e:?}"))?
        .ok_or_else(|| "expected persistent world".into())
}

pub(super) fn stack(name: &str, count: u32) -> Result<RuntimeItemStack, String> {
    Ok(RuntimeItemStack::new(
        vanilla_items::item_from_name(name).ok_or("item")?,
        count.try_into().map_err(|_| "count")?,
    ))
}

pub(super) fn balance(w: &MultiplayerWorld, name: &str) -> u32 {
    let p = &w.coordinator.runtime().players[&PLAYER];
    p.slots
        .iter()
        .flatten()
        .chain(p.cursor.iter())
        .chain(p.ender_chest.iter().flatten())
        .filter(|s| vanilla_items::item_name(s.item) == Some(name))
        .map(|s| u32::from(s.count))
        .sum::<u32>()
        + drops(w, name)
}

pub(super) fn join(w: &mut MultiplayerWorld, uuid: [u8; 16], name: &str) -> Result<i32, String> {
    let id = w.admit_player(uuid, name.into(), Vec::new())?;
    send_accept_tp(w, id)?;
    w.coordinator
        .runtime_mut()
        .set_gamerule("spawn_mobs", "false")?;
    w.coordinator.runtime_mut().set_client_loaded(uuid);
    Ok(id)
}

pub(super) fn use_on(
    w: &mut MultiplayerWorld,
    id: i32,
    pos: BlockPos,
    seq: i32,
) -> Result<(), String> {
    hand(w, id, pos, 0, 1, seq)
}

pub(super) fn open(w: &mut MultiplayerWorld, id: i32, pos: BlockPos) -> Result<i32, String> {
    use_on(w, id, pos, 1)?;
    Ok(w.players[&id].open_container.ok_or("missing menu")?.0)
}

pub(super) fn click(
    w: &mut MultiplayerWorld,
    id: i32,
    cid: i32,
    slot_num: i16,
    mode: ContainerClickMode,
) -> Result<(), String> {
    let data = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
        container_id: cid,
        state_id: w.players[&id].container_state_id,
        slot_num,
        button_num: 0,
        mode,
        changed_slots: Vec::new(),
        carried: None,
    })
    .map_err(|e| format!("{e:?}"))?;
    w.handle_client_packet(
        id,
        multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
        &data,
    );
    Ok(())
}

pub(super) fn close(w: &mut MultiplayerWorld, id: i32, cid: i32) -> Result<(), String> {
    let data = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClose {
        container_id: cid,
    })
    .map_err(|e| format!("{e:?}"))?;
    w.handle_client_packet(
        id,
        multiplayer_packets::SERVERBOUND_CONTAINER_CLOSE_ID,
        &data,
    );
    Ok(())
}

pub(super) fn replace(
    w: &mut MultiplayerWorld,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Result<(), String> {
    w.coordinator
        .runtime_mut()
        .set_block(DIM, pos, state)
        .map_err(|e| format!("{e:?}"))?;
    Ok(())
}

pub(super) fn hand(
    w: &mut MultiplayerWorld,
    id: i32,
    pos: BlockPos,
    hand: i32,
    face: u8,
    seq: i32,
) -> Result<(), String> {
    send(
        w,
        id,
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: hand.try_into().map_err(|_| "hand")?,
            packed_position: packed_position::pack(pos.x, pos.y, pos.z)
                .map_err(|e| format!("{e:?}"))?,
            face,
            relative_hit: [0.5, 0.5, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
}
pub(super) fn item(w: &MultiplayerWorld, idx: usize) -> &'static str {
    w.coordinator.runtime().players[&PLAYER].slots[idx]
        .as_ref()
        .and_then(|s| vanilla_items::item_name(s.item))
        .unwrap_or("empty")
}
pub(super) fn fill(w: &mut MultiplayerWorld, to: usize) -> Result<(), String> {
    let e = &mut w.coordinator.runtime_mut().overworld.entities;
    for i in e.non_player_count()..to {
        e.spawn_entity(
            EntityTypeId::COW,
            DIM,
            [(i % 13 + 1) as f64, 135.0, (i / 13 % 13 + 1) as f64],
        )
        .map_err(|e| format!("{e:?}"))?;
    }
    assert_eq!(e.non_player_count(), to);
    Ok(())
}

pub(super) fn packet(
    w: &mut MultiplayerWorld,
    id: i32,
    msg: ServerboundMultiplayer,
) -> Result<(), String> {
    let bytes = multiplayer_packets::encode_serverbound(&msg).map_err(|e| format!("{e:?}"))?;
    w.handle_client_packet(id, msg.id(), &bytes);
    Ok(())
}
pub(super) fn frames(
    w: &mut MultiplayerWorld,
    id: i32,
) -> Result<Vec<ClientboundMultiplayer>, String> {
    let raw = decode_all_outbound(&mut w.players.get_mut(&id).ok_or("session")?.outbound)?;
    Ok(raw
        .into_iter()
        .filter_map(|(pid, bytes)| multiplayer_packets::decode_clientbound(pid, &bytes).ok())
        .collect())
}

pub(super) fn blockname(w: &MultiplayerWorld, pos: BlockPos) -> &'static str {
    w.current_block_at_in_dim(DIM, pos)
        .and_then(vanilla_blocks::state_to_block)
        .and_then(vanilla_blocks::block_meta)
        .map_or("unknown", |m| m.name)
}
pub(super) fn peer(w: &mut MultiplayerWorld) -> Result<i32, String> {
    let other = [2; 16];
    let peer = join(w, other, "Builder")?;
    w.step_world_tick()?;
    let where_to = [5.5, 135., 8.5];
    w.coordinator
        .set_player_position(other, where_to, [0.; 2])
        .map_err(|e| format!("{e:?}"))?;
    w.players.get_mut(&peer).ok_or("peer")?.position = where_to;
    Ok(peer)
}
