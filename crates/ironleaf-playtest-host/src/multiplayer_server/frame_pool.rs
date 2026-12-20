//! Reuse per-recipient packet storage after bytes enter an owned write batch.
//! The queue still holds one complete frame per slot, including under pressure.

use super::{MAX_OUTBOUND_QUEUE_FRAMES, VecDeque};

pub(super) const SEGMENT: usize = 4096;
// Relative motion, head rotation and swing frames fit in 32 bytes.
const SMALL: usize = 32;
// Keep at most 32 KiB of spare payloads. The queue limit is unchanged.
const SPARES: usize = MAX_OUTBOUND_QUEUE_FRAMES;

#[derive(Default, Clone, Debug)]
pub(super) struct FramePool {
    spare: Vec<Vec<u8>>,
}

impl FramePool {
    pub(super) fn copy(&mut self, bytes: &[u8]) -> Vec<u8> {
        if bytes.len() > SMALL {
            return bytes.to_vec();
        }
        let mut frame = self
            .spare
            .pop()
            .unwrap_or_else(|| Vec::with_capacity(SMALL));
        frame.extend_from_slice(bytes);
        frame
    }

    /// Combine whole frames without waiting for more. Pass a larger frame
    /// straight to the socket pump, which retains partial writes.
    pub(super) fn take_batch(&mut self, queue: &mut VecDeque<Vec<u8>>) -> Option<Vec<u8>> {
        let mut batch = queue.pop_front()?;
        // A busy movement batch would otherwise grow from 32 to 4096
        // bytes over seven reallocations. Keep the single-frame path free.
        if batch.capacity() == SMALL && queue.len() >= 8 {
            let extra = queue.len().min(SEGMENT / SMALL - 1) * SMALL;
            batch.reserve_exact(extra);
        }
        while let Some(next) = queue.front() {
            if batch.len() + next.len() > SEGMENT {
                break;
            }
            let mut frame = queue.pop_front()?;
            batch.extend_from_slice(&frame);
            if frame.capacity() == SMALL && self.spare.len() < SPARES {
                frame.clear();
                self.spare.push(frame);
            }
        }
        Some(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_only_completed_small_frames_and_bounds_retention() {
        let mut pool = FramePool::default();
        let mut queue = VecDeque::from([vec![7], pool.copy(&[9; 31])]);
        let allocation = queue[1].as_ptr();
        let batch = pool.take_batch(&mut queue);
        assert_eq!(pool.spare.len(), 1);
        let shorter = pool.copy(&[5; 6]);
        assert_eq!(allocation, shorter.as_ptr());
        assert_eq!(shorter, [5; 6]);
        assert_eq!(batch, Some([&[7][..], &[9; 31]].concat()));
        queue.extend((0..SPARES + 10).map(|_| pool.copy(&[1])));
        queue.push_back(pool.copy(&[2; SMALL + 1]));
        let sent = pool.take_batch(&mut queue).map(|v| v.len());
        assert_eq!(sent, Some(SPARES + 11 + SMALL));
        assert_eq!(pool.spare.len(), SPARES);
        for spare in &pool.spare {
            assert!(spare.is_empty() && spare.capacity() == SMALL);
        }
        assert!(queue.is_empty());
    }
}
