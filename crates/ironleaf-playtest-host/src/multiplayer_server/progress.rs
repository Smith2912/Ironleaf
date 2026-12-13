//! Ironleaf's server-defined advancement tree and per-player protocol statistics.
use super::*;
use multiplayer_packets::{
    AdvancementDisplayInfoWire, AdvancementTypeWire, AdvancementWire, PositionedAdvancementWire,
    RecipeBookSettingsWire, RecipeBookTypeSettingsWire,
};

pub(super) const ROOT: &str = "ironleaf:welcome";
pub(super) const MINE: &str = "ironleaf:excavation";
pub(super) const BUILD: &str = "ironleaf:builder";
pub(super) const TRAVEL: &str = "ironleaf:traveller";
pub(super) const WRITE: &str = "ironleaf:author";
const TASKS: [(&str, &str, &str, &str); 5] = [
    (ROOT, "Welcome to Ironleaf", "Join the world", "oak_sapling"),
    (MINE, "Excavation", "Break a block", "stone"),
    (BUILD, "Builder", "Place a block", "bricks"),
    (TRAVEL, "Traveller", "Change dimensions", "compass"),
    (WRITE, "Author", "Sign a book", "written_book"),
];

#[derive(Debug, Clone, Default)]
pub(super) struct Progress {
    stats: BTreeMap<(i32, i32), i32>,
    earned: BTreeMap<&'static str, i64>,
    pub tags: BTreeSet<String>,
    pub recipes: BTreeSet<i32>,
    pub settings: [(bool, bool); 4],
    pub tab: Option<String>,
}
impl Progress {
    pub fn recipe_settings(&self) -> ClientboundMultiplayer {
        let [crafting, furnace, blast_furnace, smoker] = self
            .settings
            .map(|(open, filtering)| RecipeBookTypeSettingsWire { open, filtering });
        ClientboundMultiplayer::RecipeBookSettings(RecipeBookSettingsWire {
            crafting,
            furnace,
            blast_furnace,
            smoker,
        })
    }
    pub fn increment(&mut self, category: i32, value: i32, amount: i32) {
        let count = self.stats.entry((category, value)).or_default();
        *count = count.saturating_add(amount);
    }
    pub fn send_stats(&self, queue: &mut VecDeque<Vec<u8>>) {
        let mut entries = self
            .stats
            .iter()
            .map(|(&(kind, id), &value)| (kind, id, value));
        // An empty reply still closes the client's loading screen.
        loop {
            let stats = entries
                .by_ref()
                .take(multiplayer_packets::MAXIMUM_ENTRIES * 8)
                .collect();
            if let Ok(frame) =
                encode_multiplayer_frame(&ClientboundMultiplayer::AwardStats { stats })
            {
                queue.push_back(frame);
            }
            if entries.len() == 0 {
                break;
            }
        }
    }
    fn update(
        &mut self,
        which: Option<&str>,
        grant: bool,
        reset: bool,
    ) -> Option<ClientboundMultiplayer> {
        let mut added = Vec::new();
        let mut progress = Vec::new();
        for (i, (id, title, desc, item)) in TASKS.iter().copied().enumerate() {
            if reset {
                let icon =
                    RuntimeItemStack::new(vanilla_items::item_from_name(item)?, 1).to_java_stack();
                added.push(PositionedAdvancementWire {
                    id: id.into(),
                    x: if i == 0 { 0. } else { 1. },
                    y: i.saturating_sub(1) as f32,
                    value: AdvancementWire {
                        parent: (i != 0).then(|| ROOT.into()),
                        requirements: vec![vec!["done".into()]],
                        sends_telemetry_event: false,
                        display: Some(AdvancementDisplayInfoWire {
                            title: NbtTextComponent::literal(title),
                            description: NbtTextComponent::literal(desc),
                            icon,
                            frame: AdvancementTypeWire::Task,
                            flags: if i == 0 { 0 } else { 2 },
                            background: None,
                        }),
                    },
                });
            }
            if which.is_none_or(|w| w == id) && grant != self.earned.contains_key(id) {
                if grant {
                    self.earned.insert(id, chat::now_ms());
                } else {
                    self.earned.remove(id);
                }
            } else if !reset {
                continue;
            }
            progress.push((
                id.into(),
                vec![("done".into(), self.earned.get(id).copied())],
            ));
        }
        (!progress.is_empty()).then_some(ClientboundMultiplayer::UpdateAdvancements {
            should_reset: reset,
            added,
            removed: Vec::new(),
            progress,
            show_advancements: !reset && grant,
        })
    }
    pub fn initial(&mut self) -> Option<ClientboundMultiplayer> {
        self.update(Some(ROOT), true, true)
    }
}
impl MultiplayerWorld {
    pub(super) fn advance_player(&mut self, eid: i32, task: &str) {
        if let Some(p) = self.players.get_mut(&eid)
            && let Some(update) = p.progress.update(Some(task), true, false)
        {
            self.send_packet(eid, update);
        }
    }
    pub(super) fn advancement_command(
        &mut self,
        eid: i32,
        args: &[&str],
    ) -> Result<String, &'static str> {
        let [action, selector, _, rest @ ..] = args else {
            return Err("Missing advancement");
        };
        let which = rest.first().copied();
        if which.is_some_and(|name| !TASKS.iter().any(|t| t.0 == name)) {
            return Err("Unknown advancement");
        }
        let mut changed = 0;
        for target in self.resolve_player_targets(eid, Some(selector)) {
            if let Some(p) = self.players.get_mut(&target)
                && let Some(update) = p.progress.update(which, *action == "grant", false)
            {
                self.send_packet(target, update);
                changed += 1;
            }
        }
        Ok(format!("Updated advancements for {changed} players"))
    }
}
