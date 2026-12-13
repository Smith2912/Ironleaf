//! Named game-time callbacks. Equal deadlines retain insertion order.
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_TIMERS: usize = 4096;
pub const MAX_TIMER_NAME: usize = 256;

#[derive(Debug, Default)]
pub struct TimerQueue {
    deadlines: BTreeMap<(u64, u64), String>,
    keys: BTreeSet<(u64, String)>,
    sequence: u64,
}

impl TimerQueue {
    /// Names beginning with '#' address function tags.
    pub fn schedule(&mut self, name: &str, tick: u64, replace: bool) -> bool {
        if name.is_empty() || name.len() > MAX_TIMER_NAME || self.sequence == u64::MAX {
            return false;
        }
        if replace {
            self.remove(name);
        }
        if self.keys.len() >= MAX_TIMERS || !self.keys.insert((tick, name.to_owned())) {
            return false;
        }
        self.deadlines
            .insert((tick, self.sequence), name.to_owned());
        self.sequence += 1;
        true
    }
    pub fn remove(&mut self, name: &str) -> usize {
        let before = self.keys.len();
        self.keys.retain(|(_, n)| n != name);
        self.deadlines.retain(|_, n| n != name);
        before - self.keys.len()
    }
    pub fn entries(&self) -> impl Iterator<Item = (u64, &str)> {
        self.deadlines
            .iter()
            .map(|(&(tick, _), name)| (tick, name.as_str()))
    }
    pub fn drain_due(&mut self, now: u64, limit: usize) -> Vec<String> {
        let mut due = Vec::new();
        while due.len() < limit
            && self
                .deadlines
                .first_key_value()
                .is_some_and(|(&(tick, _), _)| tick <= now)
        {
            if let Some(((tick, _), name)) = self.deadlines.pop_first() {
                self.keys.remove(&(tick, name.clone()));
                due.push(name);
            }
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deadlines_replace_and_budget() {
        let mut timers = TimerQueue::default();
        assert!(timers.schedule("a", 20, false));
        assert!(timers.schedule("#b", 5, false));
        assert!(!timers.schedule("#b", 5, false));
        assert!(timers.schedule("a", 5, true));
        assert_eq!(timers.drain_due(5, 1), ["#b"]);
        assert_eq!(timers.drain_due(21, 5), ["a"]);
        assert_eq!(timers.remove("a"), 0);
    }
}
