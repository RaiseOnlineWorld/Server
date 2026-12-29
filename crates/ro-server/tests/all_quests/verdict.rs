//! Whether a player can finish each quest in the open zones, and which offered quests are known to wait.

use std::collections::{BTreeMap, BTreeSet};

use ro_content::quest::{KillTarget, QuestNotice, QuestTasks};
use ro_content::{Content, Nation, Quest};
use ro_protocol::enums::EQuestAreaType;
use ro_util::{QuestId, ZoneId};

use crate::sources::{Open, Sources, zone_name};

/// Darkness Cavern (17000) and the clan dungeon.
pub const DUNGEONS: &str = "its monsters or items are only in dungeons: Phase 7 Task 11";
pub const EVENT_NPC: &str = "its NPC 8325 is an event NPC, not switched on: K219 (4)";
pub const CHRISTMAS: &str = "Christmas quest of zone 7500: Phase 7 Task 6";
/// The New Year quests of Ayaz Ata 62019 in Dorion, offered since K342 (1): their item comes from the Snowmen, which
/// stand only while the New Year event runs (the seed's `SEASONS`, content 0542).
#[allow(dead_code)] // only the 2026-12-17 list (all_quests_17) names it
pub const NEW_YEAR: &str = "the Snowmen stand only while the New Year event runs: Phase 7 Task 6";

/// The offered quests nobody can finish yet, each with the decision or the task it waits for (one of the three
/// texts above). Each build's test names its own list; the task that opens a zone removes its lines, and a quest
/// that is not in the list must be possible.
pub type Waiting = [(&'static str, &'static str)];

/// The folders of the sponsors' quests below `DorionQuest/Chat`.
const SPONSORS: [&str; 7] = [
    "GENCER",
    "Klasgame",
    "Oyuneks",
    "Sonteklif",
    "Vatangame",
    "dnzgame",
    "Yemeksepeti",
];

/// One quest.
#[derive(Debug)]
pub struct Verdict {
    pub quest: QuestId,
    pub key: String,
    pub is_offered: bool,
    /// Why nobody offers it.
    pub off: Option<&'static str>,
    /// Everything that stops a player in the open zones.
    pub obstacles: Vec<String>,
    /// What the list of waiting quests says it waits for.
    pub waits: Option<&'static str>,
}

impl Verdict {
    /// The decision or task the quest waits for.
    pub fn waits_for(&self) -> Option<&'static str> {
        self.waits
    }

    /// The state of the coverage table (Phase 5 Task 19 step 3; `tools/quest-scripts/coverage.py` uses the same
    /// words).
    pub fn state(&self) -> &'static str {
        match (self.off, self.waits) {
            (Some(_), _) => "not offered",
            (None, _) if self.obstacles.is_empty() => "playable",
            (None, Some(EVENT_NPC)) => "waits for its event NPC",
            (None, Some(_)) => "waits for a zone",
            (None, None) => "not possible",
        }
    }

    /// The last column of the table.
    pub fn text(&self) -> String {
        match (self.off, self.waits_for()) {
            (Some(off), _) => format!("off: {off}"),
            (None, _) if self.obstacles.is_empty() => "playable".to_owned(),
            (None, Some(reason)) => format!("waits: {reason}"),
            (None, None) => "NOT POSSIBLE, and no decision says so".to_owned(),
        }
    }
}

/// Every quest, in id order; `waiting` is the build's list of quests that wait.
pub fn all(content: &Content, waiting: &'static Waiting) -> Vec<Verdict> {
    all_in(content, waiting, &Open::of(content))
}

/// Every quest, in id order, judged in the open zones as `open` holds them (with the groups of running events).
pub fn all_in(content: &Content, waiting: &'static Waiting, open: &Open) -> Vec<Verdict> {
    let sources = Sources::of_open(content, open);
    let report = content.quest_report();
    let notices: BTreeMap<QuestId, &[QuestNotice]> = report
        .findings()
        .map(|finding| (finding.quest, finding.notices.as_slice()))
        .collect();
    let notices_of = |quest: &Quest| notices.get(&quest.id).copied().unwrap_or_default();
    let mut verdicts: Vec<Verdict> = content
        .quests
        .iter()
        .map(|quest| Verdict {
            quest: quest.id,
            key: quest.key.to_string(),
            is_offered: content.quests.is_offered(quest.id),
            off: off(content, quest, notices_of(quest)),
            obstacles: obstacles(content, open, &sources, quest, notices_of(quest)),
            waits: waiting
                .iter()
                .find(|(key, _)| *key == quest.key.as_str())
                .map(|(_, reason)| *reason),
        })
        .collect();
    behind_another(content, &mut verdicts);
    verdicts
}

fn off(content: &Content, quest: &Quest, notices: &[QuestNotice]) -> Option<&'static str> {
    if content.quests.is_offered(quest.id) {
        return None;
    }
    let mut folders = quest.key.as_str().split('/');
    let is_sponsor = folders.next() == Some("DorionQuest")
        && folders.next() == Some("Chat")
        && folders.next().is_some_and(|name| SPONSORS.contains(&name));
    let is_broken = notices
        .iter()
        .any(|notice| matches!(notice, QuestNotice::KnownError(_)));
    Some(if is_broken {
        "its item does not exist (K228 (4))"
    } else if is_sponsor {
        "a sponsor's quest (K230 (2), K236 (2))"
    } else if notices.contains(&QuestNotice::NotRegistered) {
        "no registration in the official data (K219 (3))"
    } else {
        "disabled in the official data (K219 (3))"
    })
}

fn obstacles(
    content: &Content,
    open: &Open,
    sources: &Sources,
    quest: &Quest,
    notices: &[QuestNotice],
) -> Vec<String> {
    let catalog = &content.quests;
    let mut found = Vec::new();
    let is_wheel = [false, true]
        .into_iter()
        .any(|party| catalog.wheel(party).contains(&quest.id));
    let is_offered = catalog.is_offered(quest.id);
    let mut stands = open.npcs.iter();
    if is_offered && !is_wheel {
        if !stands.any(|(npc, zone)| catalog.offered_by(*npc, *zone).contains(&quest.id)) {
            found.push("no NPC that offers it stands in an open zone".to_owned());
        }
        let mut stands = open.npcs.iter();
        if !stands.any(|(npc, zone)| catalog.ends_at(quest.id, *npc, *zone)) {
            found.push("no NPC that ends it stands in an open zone".to_owned());
        }
    }
    for notice in notices {
        if let QuestNotice::NoPrevious { .. } | QuestNotice::PreviousNotOffered { .. } = notice {
            found.push(notice.to_string());
        }
    }
    let conditions = &quest.conditions;
    let is_here = |zone: &ZoneId| {
        zone_name(*zone).is_some()
            && (conditions.zones.is_empty() || conditions.zones.contains(zone))
    };
    if !conditions.zones.is_empty() && !conditions.zones.iter().any(is_here) {
        let zones: Vec<String> = conditions.zones.iter().map(|z| z.0.to_string()).collect();
        found.push(format!("needs zone {}, not open", zones.join(" or ")));
    }
    if conditions.area != EQuestAreaType::None {
        let mut areas = open
            .levels
            .iter()
            .flat_map(|(_, level)| content.quest_areas.areas_in(level));
        if !areas.any(|area| area.kind == conditions.area) {
            found.push("its quest area is in no open zone".to_owned());
        }
    }
    match &quest.tasks {
        QuestTasks::Kill(tasks) => {
            for (number, task) in (1..).zip(tasks) {
                let can_be_met = |target: &KillTarget| match target {
                    KillTarget::Monster(npc) => open
                        .monsters
                        .get(npc)
                        .is_some_and(|zones| zones.iter().any(is_here)),
                    // Its own nation does not count for it: a player of the other one does.
                    KillTarget::LunaskarPlayer => quest.nation != Nation::Karus,
                    KillTarget::ProteanPlayer => quest.nation != Nation::Elmorad,
                };
                if !task.targets.iter().any(can_be_met) {
                    found.push(format!("task {number}: no target in an open zone"));
                }
                if let Some(hours) = task.hours
                    && !(0..24).any(|hour| hours.holds(hour))
                {
                    found.push(format!("task {number}: counts in no hour"));
                }
            }
        }
        // The accept gives the item of a delivery.
        QuestTasks::Bring(_) if quest.ends_at_other_npc => {}
        QuestTasks::Bring(tasks) => {
            let missing: Vec<String> = tasks
                .iter()
                .filter(|task| !sources.has(task.item))
                .map(|task| task.item.0.to_string())
                .collect();
            if !missing.is_empty() {
                found.push(format!("no source for item {}", missing.join(", ")));
            }
        }
    }
    found
}

/// A quest behind one that cannot be finished cannot be finished either.
fn behind_another(content: &Content, verdicts: &mut [Verdict]) {
    loop {
        let possible: BTreeSet<QuestId> = verdicts
            .iter()
            .filter(|verdict| verdict.is_offered && verdict.obstacles.is_empty())
            .map(|verdict| verdict.quest)
            .collect();
        let mut changed = false;
        for verdict in verdicts.iter_mut().filter(|v| v.obstacles.is_empty()) {
            let quest = content.quests.quest(verdict.quest).unwrap();
            let Some(previous) = quest.previous else {
                continue;
            };
            let places = previous.hash.map(|hash| content.quests.by_hash(hash));
            let is_open = places
                .unwrap_or_default()
                .iter()
                .any(|place| possible.contains(place));
            if !is_open {
                let text = format!("quest {} before it cannot be finished", previous.quest.0);
                verdict.obstacles.push(text);
                changed = true;
            }
        }
        if !changed {
            return;
        }
    }
}
