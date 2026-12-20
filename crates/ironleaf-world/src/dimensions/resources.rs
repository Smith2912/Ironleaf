//! Container-aware limits for lazy terrain allocation. Re-evaluate on a
//! fresh process start, including after a Railway resource change.
use std::sync::OnceLock;

/// Ten generators with one helper each leave four of the largest supported
/// container's logical CPUs for the host, sockets and other dimensions.
pub const MAX_VIEW_WORKERS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainCapacity {
    pub logical_cpus: usize,
    pub memory_bytes: Option<u64>,
    pub view_workers: usize,
    pub chunks_per_dimension: usize,
}

impl TerrainCapacity {
    pub fn detect() -> Self {
        static CAPACITY: OnceLock<TerrainCapacity> = OnceLock::new();
        *CAPACITY.get_or_init(|| {
            // Rust accounts for affinity restrictions and Linux CPU quotas.
            let cpus = std::thread::available_parallelism().map_or(1, usize::from);
            Self::from_limits(cpus, memory_limit())
        })
    }

    /// Automatic frame preparation starts on hosts with at least four CPUs.
    /// Only add a second encoder when two other CPUs still fit alongside
    /// the terrain threads and both encoders.
    pub fn frame_workers(&self) -> usize {
        if self.logical_cpus < 4 {
            return 0;
        }
        let terrain = self.view_workers.saturating_mul(2);
        1 + usize::from(self.logical_cpus.saturating_sub(terrain) >= 4)
    }

    fn from_limits(cpus: usize, bytes: Option<u64>) -> Self {
        let logical_cpus = cpus.clamp(1, 24);
        let gb = bytes.unwrap_or(0) / 1_000_000_000;
        // Reserve room for resident chunks, the simulation and saves.
        // Unreported limits keep the previous two-generator memory ceiling.
        let cpu_slots = (logical_cpus.saturating_sub(2) / 2).clamp(2, MAX_VIEW_WORKERS);
        let memory_slots = (gb.saturating_sub(4) / 2).clamp(2, MAX_VIEW_WORKERS as u64);
        let view_workers = match cpu_slots.min(memory_slots as usize) {
            5 => 4,
            7 => 6,
            n => n,
        };
        let chunks_per_dimension = match gb {
            20.. => 4096,
            12.. => 3072,
            10.. => 2048,
            _ => 1024,
        };
        Self {
            logical_cpus,
            memory_bytes: bytes,
            view_workers,
            chunks_per_dimension,
        }
    }
}

#[cfg(target_os = "linux")]
fn memory_limit() -> Option<u64> {
    use std::fs::read_to_string;
    use std::path::{Component, Path};

    let total = read_to_string("/proc/meminfo").ok().and_then(|text| {
        text.lines()
            .find_map(|line| line.strip_prefix("MemTotal:"))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    });
    let memberships = read_to_string("/proc/self/cgroup").ok()?;
    let mut limit = total;
    let mut known = false;
    for line in memberships.lines() {
        let mut fields = line.splitn(3, ':');
        let (_, Some(controllers), Some(path)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (root, file) = if controllers.is_empty() {
            ("/sys/fs/cgroup", "memory.max")
        } else if controllers.split(',').any(|v| v == "memory") {
            ("/sys/fs/cgroup/memory", "memory.limit_in_bytes")
        } else {
            continue;
        };
        // The mount can expose just this container or its entire hierarchy.
        // Inspect each visible ancestor, including the mount root.
        let root = Path::new(root);
        let relative = Path::new(path.trim_start_matches('/'));
        let mut dir = root.to_owned();
        if relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            dir.push(relative);
        }
        for parent in dir.ancestors().take_while(|p| p.starts_with(root)) {
            if let Ok(text) = read_to_string(parent.join(file)) {
                if let Ok(n) = text.trim().parse::<u64>() {
                    limit = Some(limit.map_or(n, |v| v.min(n)));
                    known = true;
                } else if text.trim() == "max" {
                    known = true;
                }
            }
        }
    }
    known.then_some(limit).flatten()
}

#[cfg(not(target_os = "linux"))]
fn memory_limit() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_budget_respects_both_container_limits() {
        let capacity = |cpus, gb: u64| TerrainCapacity::from_limits(cpus, Some(gb * 1_000_000_000));
        assert_eq!(capacity(24, 24).view_workers, 10);
        assert_eq!(capacity(24, 24).frame_workers(), 2);
        assert_eq!(capacity(22, 24).frame_workers(), 1);
        assert_eq!(capacity(4, 24).frame_workers(), 1);
        assert_eq!(capacity(2, 24).frame_workers(), 0);
        assert_eq!(capacity(24, 24).chunks_per_dimension, 4096);
        assert_eq!(capacity(4, 24).view_workers, 2);
        assert_eq!(capacity(24, 8).view_workers, 2);
        assert_eq!(capacity(16, 16).view_workers, 6);
        assert_eq!(capacity(64, 96).view_workers, MAX_VIEW_WORKERS);
        let fallback = TerrainCapacity::from_limits(24, None);
        assert_eq!(
            (fallback.view_workers, fallback.chunks_per_dimension),
            (2, 1024)
        );
    }
}
