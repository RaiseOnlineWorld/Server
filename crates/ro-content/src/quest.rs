//! The quests (Phase 5 Task 2; `docs/data/tables/quest.md` and its group): what each one asks for and
//! gives, which NPC starts and ends it, and the wheel. [`QuestCatalog`] is immutable and answers every
//! question the quest rules of `ro-game` ask of the data.
//!
//! **Every quest is loaded**, the ones no NPC offers too (K214 (2), K219 (3)): [`QuestCatalog::is_offered`]
//! says which can be taken. A broken quest is never hidden: it stops the boot with its number, key and
//! reason ([`crate::ContentError::Quests`]), unless it is one of the few known mistakes of the official
//! data (gap G-P5-07), which [`QuestCatalog::notices`] names. What is whole in itself but cannot be
//! played in the loaded world, such as an NPC that stands nowhere, is named by
//! [`crate::Content::quest_report`].
//!
//! Not loaded: the texts (the client has its own), `quest_zones` and the NPC names (display only),
//! `is_tutorial` and `is_randomize_pool_quest` (false in all 727 quests).

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::enums::{EPremiumType, EQuestAreaType, EQuestSystemType};
use ro_util::{Gold, ItemId, NpcId, QuestHash, QuestId, QuestKey, ZoneId};

use crate::item::ItemTable;
use crate::magic::MagicId;
use crate::npc::NpcTable;
use crate::{ContentError, Nation};

mod chain;
mod opposite;
mod problem;
mod registration;
mod report;
mod rewards;
mod same_monster;
mod skill;
mod tasks;
mod wheel;

pub use opposite::opposite_quested_skill;
pub use problem::{BrokenQuest, BrokenQuests, KNOWN_ERRORS_GAP, QuestProblem};
pub use registration::{QuestRegistration, QuestSwitch, RegistrationType, ZoneBase};
pub use report::{QuestFinding, QuestNotice, QuestReport, QuestZone, QuestZoneReport};
pub use rewards::{QuestRewards, RewardClass, RewardItem};
pub use skill::{SkillQuest, SkillQuestCost};
pub use tasks::{
    BringTask, BringTaskRow, KillTarget, KillTask, KillTaskRow, MAXIMUM_KILL_TASKS, QuestTasks,
    RawHourWindow, TaskIndex,
};

use problem::Treatment;
use registration::Offers;

/// A lowest and a highest value, both allowed themselves; a stored 0 is no limit (0x1455E1D90).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits<T> {
    /// The lowest value allowed.
    pub minimum: Option<T>,
    /// The highest value allowed.
    pub maximum: Option<T>,
}

impl<T: Copy + Default + PartialOrd> Limits<T> {
    /// Reads the two stored numbers.
    pub fn from_stored(minimum: T, maximum: T) -> Self {
        let limit = |value: T| (value != T::default()).then_some(value);
        Self {
            minimum: limit(minimum),
            maximum: limit(maximum),
        }
    }

    /// Whether `value` lies inside.
    pub fn allow(&self, value: T) -> bool {
        self.minimum.is_none_or(|minimum| value >= minimum)
            && self.maximum.is_none_or(|maximum| value <= maximum)
    }
}

/// One entry of `NeedEquipments`: met when any of these items is worn in the slot it names. Every
/// requirement of a quest must be met.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentRequirement {
    /// `equipment_slot` (the index into the client's `EquipmentArray`) and `item_id` of each row.
    pub any_of: Vec<(u8, ItemId)>,
}

/// Who may take the quest (`IsQuestLevel` 0x1455E1D90), and where its kills count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestConditions {
    /// `minimum_level`, `maximum_level`.
    pub level: Limits<i32>,
    /// `minimum_gear_score`, `maximum_gear_score`.
    pub gear_score: Limits<i32>,
    /// `minimum_action_points`, `maximum_action_points`.
    pub action_points: Limits<i32>,
    /// `minimum_monthly_battle_points`, `maximum_monthly_battle_points`.
    pub monthly_battle_points: Limits<i64>,
    /// `quest_required_equipment`, in `requirement_number` order.
    pub equipment: Vec<EquipmentRequirement>,
    /// `quest_required_premium`: any one of them is enough; empty = none needed.
    pub premiums: Vec<EPremiumType>,
    /// `quest_required_zone`; empty = anywhere. Whether it limits the accept, the kills or both is
    /// guessed (`quest_required_zone.md` 2a).
    pub zones: Vec<ZoneId>,
    /// `regional_limit`: the kind of area the quest is bound to.
    pub area: EQuestAreaType,
}

/// The slot teleport of a quest (`Server_TeleportQuestSlot`; `is_teleportable_slot_quest`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotTeleport {
    /// `slot_teleport_cost_price`.
    pub price: Gold,
    /// `slot_teleport_item_id`: one of it is used up; `None` = none needed.
    pub item: Option<ItemId>,
    /// `slot_teleport_add_cooldown`, in seconds (`re-quests.md` Q1).
    pub cooldown_seconds: u32,
}

/// The quest that must be finished first (`lock_quest_id`). The client looks for its **hash** among
/// the finished quests, so the copy of the other nation counts as well (0x1455C8150).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviousQuest {
    /// The quest the data names.
    pub quest: QuestId,
    /// Its hash, from `content.quest_map`: that table keeps it after a patch has removed the quest
    /// (K74). `None` for a quest that was never seen as an asset: nobody can have finished it.
    pub hash: Option<QuestHash>,
}

/// One quest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quest {
    /// Our number.
    pub id: QuestId,
    /// The key of the scripts and the logs.
    pub key: QuestKey,
    /// The asset path, which names the quest on the wire.
    pub asset_path: String,
    /// The display name.
    pub name: String,
    /// `quest_hash`: shared by all quests of this name.
    pub hash: QuestHash,
    /// `friend_quest_hash`: a taken or finished quest with this hash counts as this one; `None` =
    /// stored 0.
    pub friend_hash: Option<QuestHash>,
    /// `quest_nation`: `Nation::All` for both.
    pub nation: Nation,
    /// The quest that must be finished first.
    pub previous: Option<PreviousQuest>,
    /// Who may take it.
    pub conditions: QuestConditions,
    /// What must be done.
    pub tasks: QuestTasks,
    /// What it gives.
    pub rewards: QuestRewards,
    /// `is_other_npc`: a delivery; it ends at another NPC than the one that started it.
    pub ends_at_other_npc: bool,
    /// `quest_system_type`: from an NPC or from the wheel.
    pub system: EQuestSystemType,
    /// `is_party` (guessed, `quest.md` 2a): the class default, so also true for two NPC quests.
    pub is_party: bool,
    /// `is_only_solo` (guessed, `quest.md` 2a).
    pub is_only_solo: bool,
    /// `is_account_quest`: sent as `QuestGroup` 1, a character quest as 2.
    pub is_account_quest: bool,
    /// `is_auto_complete_quest`: can be turned in away from the NPC (observed,
    /// `docs/phase-5/re-turn-in-answers.md`).
    pub is_auto_complete: bool,
    /// `is_repeatable_quest`: may be taken again at once.
    pub is_repeatable: bool,
    /// `repeat_hours`: may be taken again so many hours after it was finished; `None` = stored 0. The
    /// value of `content.quest_rule_override` where that has one.
    pub repeat_hours: Option<u32>,
    /// `quest_expiration_minute`: an accepted quest ends after so many minutes; `None` = stored 0.
    pub expiration_minutes: Option<u32>,
    /// The slot teleport, if the quest has one.
    pub slot_teleport: Option<SlotTeleport>,
}

impl Quest {
    /// Whether a player of `nation` may take it, as far as the nation decides.
    pub fn is_for(&self, nation: Nation) -> bool {
        self.nation == Nation::All || self.nation == nation
    }
}

/// One `content.quest_rule_override` row: a rule of a quest that we change against the data. The row's
/// reason stays in the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestOverride {
    /// The quest.
    pub quest: QuestId,
    /// `repeat_hours`, instead of [`Quest::repeat_hours`]; `None` keeps the value of the data.
    pub repeat_hours: Option<u32>,
}

/// The rows the catalog is built from.
#[derive(Debug, Default)]
pub struct QuestRows {
    /// The quests whose own rows are whole.
    pub quests: Vec<Quest>,
    /// What the loader found broken in a quest's own rows.
    pub broken: Vec<BrokenQuest>,
    /// `content.quest_map_former_path`: the path and its quest, older builds first.
    pub former_paths: Vec<(String, QuestId)>,
    /// `content.quest_registration`.
    pub registrations: Vec<QuestRegistration>,
    /// `content.quest_offer_switch`.
    pub switches: Vec<QuestSwitch>,
    /// `content.quest_rule_override`.
    pub overrides: Vec<QuestOverride>,
    /// `content.quest_disabled_hash`.
    pub disabled_hashes: BTreeSet<QuestHash>,
    /// `content.quest_reset_hash`.
    pub reset_hashes: BTreeSet<QuestHash>,
    /// `content.skill_quest` with its costs.
    pub skill_quests: Vec<SkillQuest>,
}

/// Every quest of the content, with the lookups of the quest rules.
#[derive(Debug, Default)]
pub struct QuestCatalog {
    quests: BTreeMap<QuestId, Quest>,
    /// In lower case ([`Self::by_path`]), as `skill_paths`.
    paths: BTreeMap<String, QuestId>,
    keys: BTreeMap<QuestKey, QuestId>,
    hashes: BTreeMap<QuestHash, Vec<QuestId>>,
    kills: BTreeMap<KillTarget, Vec<(QuestId, TaskIndex)>>,
    offers: Offers,
    registrations: Vec<QuestRegistration>,
    disabled_hashes: BTreeSet<QuestHash>,
    reset_hashes: BTreeSet<QuestHash>,
    skill_quests: BTreeMap<MagicId, SkillQuest>,
    skill_paths: BTreeMap<String, MagicId>,
    notices: BTreeMap<QuestId, Vec<QuestNotice>>,
}

impl QuestCatalog {
    /// The catalog of `rows`. Refused with the full list when a quest is broken in itself, names an
    /// item or a monster that does not exist, stands in a circle of previous quests, or is missing although an active registration names it; the known mistakes of the official
    /// data are treated instead, each with a notice.
    pub(crate) fn new(
        rows: QuestRows,
        items: &ItemTable,
        npcs: &NpcTable,
    ) -> Result<Self, ContentError> {
        let mut quests: BTreeMap<QuestId, Quest> =
            rows.quests.into_iter().map(|q| (q.id, q)).collect();
        let mut broken = rows.broken;
        for quest in quests.values() {
            unknown_references(quest, items, npcs, &mut broken);
        }
        broken.extend(chain::circles(&quests));

        let mut notices: BTreeMap<QuestId, Vec<QuestNotice>> = BTreeMap::new();
        for row in &rows.registrations {
            if quests.contains_key(&row.quest) || broken.iter().any(|b| b.quest == row.quest) {
                continue;
            }
            if row.is_active() {
                broken.push(BrokenQuest {
                    quest: row.quest,
                    key: "no key".to_owned(),
                    problem: QuestProblem::RegistrationWithoutQuest(row.id),
                });
            } else {
                let list = notices.entry(row.quest).or_default();
                list.push(QuestNotice::RegistrationWithoutQuest(row.id));
            }
        }

        for row in &rows.overrides {
            let Some(quest) = quests.get_mut(&row.quest) else {
                let list = notices.entry(row.quest).or_default();
                list.push(QuestNotice::OverrideWithoutQuest);
                continue;
            };
            quest.repeat_hours = row.repeat_hours.or(quest.repeat_hours);
        }

        let mut never = BTreeSet::new();
        let mut unknown = Vec::new();
        for item in broken {
            let treated = match (problem::known(&item), &item.problem) {
                (Some(Treatment::NeverOffered), _) => {
                    never.insert(item.quest);
                    true
                }
                (Some(Treatment::LeaveTargetOut), QuestProblem::UnknownMonster { npc, .. }) => {
                    let target = KillTarget::Monster(*npc);
                    quests
                        .get_mut(&item.quest)
                        .is_some_and(|quest| leave_out(quest, target))
                }
                _ => false,
            };
            if treated {
                let list = notices.entry(item.quest).or_default();
                list.push(QuestNotice::KnownError(item.problem));
            } else {
                unknown.push(item);
            }
        }
        if !unknown.is_empty() {
            unknown.sort_by_key(|broken| broken.quest);
            return Err(ContentError::Quests(BrokenQuests(unknown)));
        }

        for quest in quests.values_mut() {
            same_monster::add_placed(quest, npcs);
        }

        let offers = Offers::new(&quests, &never, &rows.registrations, &rows.switches);
        for (quest, notice) in registration::useless_switches(&quests, &never, &rows.switches) {
            notices.entry(quest).or_default().push(notice);
        }
        for (quest, notice) in chain::notices(&quests, &offers) {
            notices.entry(quest).or_default().push(notice);
        }

        let mut catalog = Self {
            offers,
            registrations: rows.registrations,
            disabled_hashes: rows.disabled_hashes,
            reset_hashes: rows.reset_hashes,
            notices,
            ..Self::default()
        };
        for (path, quest) in rows.former_paths {
            if quests.contains_key(&quest) {
                catalog.paths.insert(path.to_ascii_lowercase(), quest);
            }
        }
        for quest in quests.values() {
            // A current path wins over a former path of another quest.
            let path = quest.asset_path.to_ascii_lowercase();
            catalog.paths.insert(path, quest.id);
            catalog.keys.insert(quest.key.clone(), quest.id);
            catalog.hashes.entry(quest.hash).or_default().push(quest.id);
            for (index, task) in quest.tasks.kill_tasks() {
                for target in &task.targets {
                    let list = catalog.kills.entry(*target).or_default();
                    list.push((quest.id, index));
                }
            }
        }
        for skill in rows.skill_quests {
            let path = skill.asset_path.to_ascii_lowercase();
            catalog.skill_paths.insert(path, skill.magic);
            catalog.skill_quests.insert(skill.magic, skill);
        }
        catalog.quests = quests;
        Ok(catalog)
    }

    /// The quest `id`; `None` also for a quest a patch has removed.
    pub fn quest(&self, id: QuestId) -> Option<&Quest> {
        self.quests.get(&id)
    }

    /// The quest at `asset_path` (`<package>.<name>`); a path the quest had in an older build finds it too.
    /// Upper and lower case do not count: the client sends names of the engine's name table, which compares
    /// without case and keeps the spelling it met first, so a quest `Slime` can arrive as `slime`.
    pub fn by_path(&self, asset_path: &str) -> Option<QuestId> {
        self.paths.get(&asset_path.to_ascii_lowercase()).copied()
    }

    /// The quest with the script key `key`; former paths have no key.
    pub fn by_key(&self, key: &str) -> Option<QuestId> {
        self.keys.get(key).copied()
    }

    /// The quests that share `hash`, in id order.
    pub fn by_hash(&self, hash: QuestHash) -> &[QuestId] {
        self.hashes.get(&hash).map_or(&[], Vec::as_slice)
    }

    /// The quests `npc` starts in `zone`, in id order.
    pub fn offered_by(&self, npc: NpcId, zone: ZoneId) -> &[QuestId] {
        self.offers.starts(npc, zone)
    }

    /// Whether `quest` can be turned in at `npc` in `zone`: where it started, or for a delivery at the
    /// NPC of its end row (0x1455C62C0).
    pub fn ends_at(&self, quest: QuestId, npc: NpcId, zone: ZoneId) -> bool {
        self.offers.ends(quest, npc, zone)
    }

    /// Whether the quest can be taken at all: from an NPC or from the wheel.
    pub fn is_offered(&self, quest: QuestId) -> bool {
        self.offers.is_offered(quest)
    }

    /// Number of quests that can be taken.
    pub fn offered_count(&self) -> usize {
        self.offers.offered_count()
    }

    /// The quests of the wheel for one player or for a party, in id order.
    pub fn wheel(&self, party: bool) -> &[QuestId] {
        self.offers.wheel(party)
    }

    /// The kill tasks that count `target`, in quest order.
    pub fn killed(&self, target: KillTarget) -> &[(QuestId, TaskIndex)] {
        self.kills.get(&target).map_or(&[], Vec::as_slice)
    }

    /// The kill tasks that count the monster template `npc`.
    pub fn killed_by_template(&self, npc: NpcId) -> &[(QuestId, TaskIndex)] {
        self.killed(KillTarget::Monster(npc))
    }

    /// Whether the operator has disabled every quest with `hash` (`content.quest_disabled_hash`).
    pub fn is_disabled_hash(&self, hash: QuestHash) -> bool {
        self.disabled_hashes.contains(&hash)
    }

    /// The hashes the daily reset clears (`content.quest_reset_hash`).
    pub fn reset_hashes(&self) -> impl Iterator<Item = QuestHash> + '_ {
        self.reset_hashes.iter().copied()
    }

    /// The skill quest that opens the skill `magic`.
    pub fn skill_quest(&self, magic: MagicId) -> Option<&SkillQuest> {
        self.skill_quests.get(&magic)
    }

    /// Every skill quest, by skill number.
    pub fn skill_quests(&self) -> impl Iterator<Item = &SkillQuest> {
        self.skill_quests.values()
    }

    /// The skill quest at `asset_path`, the object the client sends; case as in [`Self::by_path`].
    pub fn skill_quest_by_path(&self, asset_path: &str) -> Option<&SkillQuest> {
        let path = asset_path.to_ascii_lowercase();
        self.skill_quest(*self.skill_paths.get(&path)?)
    }

    /// The skill of the other nation that stands for the skill `magic` ([`SkillQuest`]). The client's own table
    /// decides ([`opposite_quested_skill`], P9-008): a skill it names has that counterpart, when it is a skill quest
    /// here. Only a skill the table does not name falls back on the pairing by asset name, class and level; no skill
    /// quest of the build is such a one (`every_skill_quest_has_its_counterpart_in_the_other_nation`). `None` when
    /// there is not exactly one.
    pub fn skill_of_other_nation(&self, magic: MagicId) -> Option<MagicId> {
        let skill = self.skill_quest(magic)?;
        if let Some(other) = opposite_quested_skill(magic) {
            return self.skill_quest(other).map(|other| other.magic);
        }
        let mut found = self
            .skill_quests
            .values()
            .filter(|other| skill.is_counterpart_of(other));
        let only = found.next()?;
        found.next().is_none().then_some(only.magic)
    }

    /// Every quest number, in order.
    pub fn ids(&self) -> impl Iterator<Item = QuestId> + '_ {
        self.quests.keys().copied()
    }

    /// Every quest, in id order.
    pub fn iter(&self) -> impl Iterator<Item = &Quest> {
        self.quests.values()
    }

    /// What the load has to say about single quests: the known mistakes of the data, a previous quest
    /// that cannot be finished, a switch without effect. A quest without data can be among them.
    pub fn notices(&self) -> impl Iterator<Item = (QuestId, &QuestNotice)> {
        self.notices
            .iter()
            .flat_map(|(quest, list)| list.iter().map(move |notice| (*quest, notice)))
    }

    /// Number of quests.
    pub fn len(&self) -> usize {
        self.quests.len()
    }

    /// `true` if no quest is loaded.
    pub fn is_empty(&self) -> bool {
        self.quests.is_empty()
    }

    /// Number of registrations, active or not.
    pub fn registration_count(&self) -> usize {
        self.registrations.len()
    }

    /// Number of skill quests.
    pub fn skill_quest_count(&self) -> usize {
        self.skill_quests.len()
    }
}

/// Takes `target` out of the kill tasks of `quest`; `false` when a task would be left without a
/// target, or when no task has it. The quest is changed only on `true`.
fn leave_out(quest: &mut Quest, target: KillTarget) -> bool {
    let QuestTasks::Kill(tasks) = &mut quest.tasks else {
        return false;
    };
    let mut holding: Vec<&mut KillTask> = tasks
        .iter_mut()
        .filter(|task| task.targets.contains(&target))
        .collect();
    if holding.is_empty() || holding.iter().any(|task| task.targets.len() == 1) {
        return false;
    }
    for task in &mut holding {
        task.targets.retain(|t| *t != target);
    }
    true
}

/// Adds what `quest` names and the content does not have. The previous quest needs no check here: its
/// number is a foreign key, and one that a patch has removed is a notice ([`chain::notices`]).
fn unknown_references(
    quest: &Quest,
    items: &ItemTable,
    npcs: &NpcTable,
    broken: &mut Vec<BrokenQuest>,
) {
    let mut add = |problem: QuestProblem| {
        broken.push(BrokenQuest {
            quest: quest.id,
            key: quest.key.to_string(),
            problem,
        });
    };
    for (index, task) in quest.tasks.kill_tasks() {
        for target in &task.targets {
            if let KillTarget::Monster(npc) = target
                && npcs.template(*npc).is_none()
            {
                add(QuestProblem::UnknownMonster {
                    task: i16::from(index.0),
                    npc: *npc,
                });
            }
        }
    }
    for (task, bring) in (0_i16..).zip(quest.tasks.bring_tasks()) {
        if items.get(bring.item).is_none() {
            add(QuestProblem::UnknownBringItem {
                task,
                item: bring.item,
            });
        }
    }
    for (reward, given) in (0_i16..).zip(&quest.rewards.items) {
        if items.get(given.item).is_none() {
            add(QuestProblem::UnknownRewardItem {
                reward,
                item: given.item,
            });
        }
    }
    let required = quest.conditions.equipment.iter().flat_map(|r| &r.any_of);
    let teleport = quest.slot_teleport.and_then(|teleport| teleport.item);
    for item in required.map(|(_, item)| *item).chain(teleport) {
        if items.get(item).is_none() {
            add(QuestProblem::UnknownRequiredItem { item });
        }
    }
}
