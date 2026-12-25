//! `docs/phase-5/quest-coverage.md`: every quest with what it asks for, where that is, what it gives and
//! whether it can be played.

use std::fmt::Write as _;

use ro_content::quest::{KillTarget, QuestTasks, QuestZone, RewardClass};
use ro_content::{CharacterClass, Content, Nation, Quest};
use ro_protocol::enums::EQuestAreaType;
use ro_util::{ItemId, NpcId, QuestId, ZoneId};

use crate::sources::{Open, Sources, zone_name};
use crate::verdict;

const HEAD: &str = "\
# All 727 quests

Build 2026-12-04. Written by the test `ro-server::all_quests` (`the_table_of_all_quests_is_current`) from the
server's own content; do not edit it by hand. When the test fails it writes the present table beside the build
and says where: copy it here and read what changed.

- **Zone:** of the first registration that starts the quest, active or not.
- **Needs:** who may take it. No quest asks for a class; a reward for one class says so. The script of every quest
  is a plain line over the data (`quest.simple`), so there is no column for it.
- **Target:** what to do, and where in the open zones: the zones the monster spawns in, or how the item can be had.
  `nowhere` means in no open zone. Open are Protean, Lunaskar, Haddar, Arden Valley, Hagard, Narungard, Death
  Valley, Dorion and Narun Tower.
- **Verdict:** `playable`; `waits` for the named task or decision; `off`, offered by nobody.
";

fn item(content: &Content, item: ItemId) -> String {
    let name = content.items.get(item).map(|def| def.item.name.trim());
    match name {
        Some(name) if !name.is_empty() => format!("{name} ({})", item.0),
        Some(_) => item.0.to_string(),
        None => format!("{} (does not exist)", item.0),
    }
}

fn monster(content: &Content, open: &Open, npc: NpcId) -> String {
    let name = content.npcs.template(npc).map_or("", |npc| npc.name.trim());
    let zones: Vec<&str> = open
        .monsters
        .get(&npc)
        .into_iter()
        .flatten()
        .filter_map(|zone| zone_name(*zone))
        .collect();
    let place = if zones.is_empty() {
        "nowhere".to_owned()
    } else {
        zones.join(", ")
    };
    format!("{name} ({}): {place}", npc.0)
}

fn zone(content: &Content, zone: ZoneId) -> String {
    let known = content.zones.definition(zone);
    known.map_or(zone.0.to_string(), |known| known.zone_name.clone())
}

fn nation(nation: Nation) -> &'static str {
    match nation {
        Nation::Karus => "Lunaskar",
        Nation::Elmorad => "Protean",
        _ => "both nations",
    }
}

fn needs(content: &Content, quest: &Quest) -> String {
    let conditions = &quest.conditions;
    let level = &conditions.level;
    let level = match (level.minimum, level.maximum) {
        (Some(least), Some(most)) if least == most => format!("level {least}"),
        (least, Some(most)) => format!("level {}-{most}", least.unwrap_or(1)),
        (Some(least), None) => format!("level {least}+"),
        (None, None) => "any level".to_owned(),
    };
    let mut needs = vec![level, nation(quest.nation).to_owned()];
    if let Some(previous) = quest.previous {
        needs.push(format!("after quest {}", previous.quest.0));
    }
    if !conditions.premiums.is_empty() {
        let kinds = conditions.premiums.iter();
        let kinds: Vec<String> = kinds.map(|kind| u8::from(*kind).to_string()).collect();
        needs.push(format!("premium {}", kinds.join("/")));
    }
    if !conditions.equipment.is_empty() {
        needs.push("a worn item".to_owned());
    }
    let points = &conditions.monthly_battle_points;
    if points.minimum.is_some() || points.maximum.is_some() {
        let least = points.minimum.unwrap_or(0);
        let most = points
            .maximum
            .map_or(String::new(), |most| most.to_string());
        needs.push(format!("{least}-{most} battle points this month"));
    }
    if !conditions.zones.is_empty() {
        let zones = conditions.zones.iter().map(|id| zone(content, *id));
        needs.push(format!("in {}", zones.collect::<Vec<_>>().join(" or ")));
    }
    if conditions.area != EQuestAreaType::None {
        needs.push("in a quest area".to_owned());
    }
    if let Some(minutes) = quest.expiration_minutes {
        needs.push(format!("{minutes} min"));
    }
    match (quest.is_repeatable, quest.repeat_hours) {
        (true, _) => needs.push("again at once".to_owned()),
        (false, Some(hours)) => needs.push(format!("again after {hours} h")),
        (false, None) => {}
    }
    needs.join("; ")
}

fn target(content: &Content, open: &Open, sources: &Sources, quest: &Quest) -> String {
    let tasks: Vec<String> = match &quest.tasks {
        QuestTasks::Kill(tasks) => tasks
            .iter()
            .map(|task| {
                let targets = task.targets.iter().map(|target| match target {
                    KillTarget::Monster(npc) => monster(content, open, *npc),
                    KillTarget::LunaskarPlayer => "a Lunaskar player".to_owned(),
                    KillTarget::ProteanPlayer => "a Protean player".to_owned(),
                });
                let targets: Vec<String> = targets.collect();
                let hours = task.hours.map_or(String::new(), |hours| {
                    format!(" (hours {} to {})", hours.minimum, hours.maximum)
                });
                format!("kill {} x {}{hours}", task.kills, targets.join(" / "))
            })
            .collect(),
        QuestTasks::Bring(tasks) => tasks
            .iter()
            .map(|task| {
                let way = match sources.way(task.item) {
                    _ if quest.ends_at_other_npc => "given with the quest",
                    Some(way) => way.text(),
                    None => "nowhere",
                };
                format!(
                    "bring {} x {}: {way}",
                    task.amount,
                    item(content, task.item)
                )
            })
            .collect(),
    };
    tasks.join("<br>")
}

fn rewards(content: &Content, quest: &Quest) -> String {
    let given = &quest.rewards;
    let mut out = Vec::new();
    match given.premium_experience {
        Some(premium) => out.push(format!(
            "{} exp ({} with premium)",
            given.experience.0, premium.0
        )),
        None if given.experience.0 > 0 => out.push(format!("{} exp", given.experience.0)),
        None => {}
    }
    if given.gold.0 > 0 {
        out.push(format!("{} gold", given.gold.0));
    }
    if given.battle_points > 0 {
        out.push(format!("{} battle points", given.battle_points));
    }
    if !given.items.is_empty() && !given.gives_all_items {
        out.push("one of:".to_owned());
    }
    for reward in &given.items {
        let class = match reward.class {
            RewardClass::All => "",
            RewardClass::Family(CharacterClass::Warrior) => " for warriors",
            RewardClass::Family(CharacterClass::Rogue) => " for rogues",
            RewardClass::Family(CharacterClass::Mage) => " for mages",
            RewardClass::Family(_) => " for priests",
            RewardClass::Exact(_) => " for one class",
        };
        out.push(format!(
            "{} x {}{class}",
            reward.amount,
            item(content, reward.item)
        ));
    }
    if out.is_empty() {
        "nothing".to_owned()
    } else {
        out.join("<br>")
    }
}

/// The zone column of every quest.
fn zone_of(content: &Content, quest: QuestId) -> String {
    match content.quests.zone_of(quest) {
        QuestZone::Wheel => "wheel".to_owned(),
        QuestZone::Unregistered => "-".to_owned(),
        QuestZone::Zone(base) if base.0 == 0 => "every zone".to_owned(),
        QuestZone::Zone(base) => zone(content, ZoneId(base.0)),
    }
}

pub fn render(content: &Content, waiting: &'static verdict::Waiting) -> String {
    let (open, sources) = (Open::of(content), Sources::of(content));
    let verdicts = verdict::all(content, waiting);
    let count = |start: &str| {
        let texts = verdicts.iter().map(verdict::Verdict::text);
        texts.filter(|text| text.starts_with(start)).count()
    };
    let mut out = HEAD.to_owned();
    write!(
        out,
        "\n**{} quests: {} playable, {} wait, {} off.**\n\n\
         | Id | Quest | Zone | Needs | Target | Reward | Verdict |\n\
         |---:|---|---|---|---|---|---|\n",
        verdicts.len(),
        count("playable"),
        count("waits"),
        count("off"),
    )
    .unwrap();
    for verdict in &verdicts {
        let quest = content.quests.quest(verdict.quest).unwrap();
        let cells = [
            zone_of(content, quest.id),
            needs(content, quest),
            target(content, &open, &sources, quest),
            rewards(content, quest),
            verdict.text(),
        ];
        let cells = cells.map(|cell| cell.replace('|', "/"));
        writeln!(
            out,
            "| {} | `{}` | {} |",
            quest.id.0,
            quest.key,
            cells.join(" | ")
        )
        .unwrap();
    }
    out
}

/// The quests in a table.
pub fn rows_of(table: &str) -> usize {
    let rows = table.lines().filter(|line| line.starts_with("| "));
    rows.filter(|line| !line.starts_with("| Id")).count()
}
