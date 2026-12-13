//! Keep terrain generation out of packet handlers and the 50ms simulation.
//! Only the main thread installs completed chunks, replays edits and sends
//! frames. Never commit a position until its entire batch has been framed.
use super::*;

const STREAM_SLICE: Duration = Duration::from_millis(5);

#[cfg(test)]
mod benchmarks;
const DIMENSIONS: [VanillaDimensionId; 3] = [
    VanillaDimensionId::Overworld,
    VanillaDimensionId::Nether,
    VanillaDimensionId::End,
];

#[derive(Default)]
pub(super) struct StreamState {
    last_player: Option<i32>,
    pub corrections: usize,
    pub sent: usize,
    pub generated: usize,
    pub max_slice: Duration,
}

impl MultiplayerWorld {
    /// A saved player can be well outside the boot area. Finish generating
    /// their initial 3x3 batch and light halo before the synchronous join.
    #[cfg(feature = "railway-playtest")]
    pub(super) fn prepare_join_terrain(&mut self, uuid: &[u8; 16]) -> Result<bool, &'static str> {
        let (dim, pos) = self
            .coordinator
            .saved_location(uuid)
            .unwrap_or((VanillaDimensionId::Overworld, self.spawn_pos));
        let center = ChunkPos {
            x: (pos[0].floor() as i32) >> 4,
            z: (pos[2].floor() as i32) >> 4,
        };
        let runtime = self.coordinator.runtime_mut();
        if runtime
            .poll_streamed_chunk(dim)
            .map_err(|_| "join terrain installation failed")?
        {
            self.streams.generated += 1;
        }
        let radius = self.streaming_radius.min(1);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let chunk = ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                };
                if !runtime
                    .prepare_streamed_chunk(dim, chunk)
                    .map_err(|_| "join terrain request failed")?
                {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// Serve one ready batch in round-robin order. A player waiting for
    /// terrain does not block other players with resident chunks.
    pub(super) fn poll_chunk_streams(&mut self) -> Result<(), &'static str> {
        let start = Instant::now();
        for dim in DIMENSIONS {
            if self
                .coordinator
                .runtime_mut()
                .poll_streamed_chunk(dim)
                .map_err(|_| "terrain generation or installation failed")?
            {
                self.streams.generated += 1;
                if start.elapsed() >= STREAM_SLICE {
                    self.streams.max_slice = self.streams.max_slice.max(start.elapsed());
                    return Ok(());
                }
            }
        }
        let mut ready: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                !p.pending_disconnect
                    && !p.pending_chunks.is_empty()
                    && p.outbound.len() + STREAMING_BATCH_CHUNKS + 2 <= MAX_OUTBOUND_QUEUE_FRAMES
            })
            .map(|(&id, _)| id)
            .collect();
        if let Some(last) = self.streams.last_player {
            let offset = ready.partition_point(|&id| id <= last);
            ready.rotate_left(offset);
        }
        for id in ready {
            let sent = self.pump_chunk_batches(id, start)?;
            if sent > 0 {
                self.streams.sent += sent;
                self.streams.last_player = Some(id);
                break;
            }
        }
        self.streams.max_slice = self.streams.max_slice.max(start.elapsed());
        Ok(())
    }

    fn pump_chunk_batches(&mut self, id: i32, start: Instant) -> Result<usize, &'static str> {
        let Some(p) = self.players.get(&id) else {
            return Ok(0);
        };
        let dim = p.dimension;
        let waiting = p.waiting_chunk_batch_ack;
        let limit = p.chunk_batch_limit.min(p.pending_chunks.len());
        let mut frames = Vec::new();
        for index in 0..limit {
            let Some(&pos) = self
                .players
                .get(&id)
                .and_then(|p| p.pending_chunks.get(index))
            else {
                break;
            };
            // While the previous batch is in transit, only request terrain.
            // No encoding or packet submission until the client acknowledges.
            let ready = self
                .coordinator
                .runtime_mut()
                .prepare_streamed_chunk(dim, pos)
                .map_err(|_| "failed to schedule chunk")?;
            if !ready || start.elapsed() >= STREAM_SLICE {
                break;
            }
            if waiting {
                continue;
            }
            frames.push(self.stage_chunk_frame_in_dim(dim, pos)?);
        }
        let count = frames.len();
        if count == 0 {
            return Ok(0);
        }
        let begin = encode_play_frame(0x0c, &[])?;
        let finish = encode_multiplayer_frame(&ClientboundMultiplayer::ChunkBatchFinished {
            batch_size: count as i32,
        })?;
        let p = self
            .players
            .get_mut(&id)
            .ok_or("player left during chunk batch")?;
        p.waiting_chunk_batch_ack = true;
        p.sent_chunks.extend(p.pending_chunks.drain(..count));
        p.push_frame(begin);
        p.outbound.extend(frames);
        p.push_frame(finish);
        Ok(count)
    }
}
