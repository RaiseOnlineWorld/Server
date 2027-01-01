//! The quests of [`ContentBuilder`] (Phase 5 Task 2): two plain quests to start from, and the setters.
//! The builder applies every check of the loader that the loaded types leave open.

use ro_protocol::enums::{EQuestAreaType, EQuestSystemType};
use ro_util::{Exp, Gold, ItemId, NpcId, QuestHash, QuestId, QuestKey};

use super::ContentBuilder;
use crate::Nation;
use crate::quest::{
    BringTask, KillTarget, KillTask, Limits, Quest, QuestConditions, QuestOverride,
    QuestRegistration, QuestRewards, QuestSwitch, QuestTasks, SkillQuest,
};

/// A quest for everybody without conditions and rewards; its hash is its number.
fn plain(id: i32, key: &str, tasks: QuestTasks) -> Quest {
    let asset_path = format!(
        "{}{key}.{}",
        ro_util::QUEST_ASSET_FOLDER,
        key.rsplit('/').next().unwrap_or(key)
    );
    #[allow(
        clippy::expect_used,
        reason = "test support: a wrong key is a mistake of the test"
    )]
    let key = QuestKey::from_asset_path(&asset_path).expect("a quest key");
    Quest {
        id: QuestId(id),
        key,
        asset_path,
        name: format!("Quest {id}"),
        hash: QuestHash(id),
        friend_hash: None,
        nation: Nation::All,
        previous: None,
        conditions: QuestConditions {
            level: Limits::from_stored(0, 0),
            gear_score: Limits::from_stored(0, 0),
            action_points: Limits::from_stored(0, 0),
            monthly_battle_points: Limits::from_stored(0, 0),
            equipment: Vec::new(),
            premiums: Vec::new(),
            zones: Vec::new(),
            area: EQuestAreaType::None,
        },
        tasks,
        rewards: QuestRewards {
            experience: Exp(0),
            premium_experience: None,
            gold: Gold(0),
            battle_points: 0,
            gives_all_items: true,
            items: Vec::new(),
        },
        ends_at_other_npc: false,
        system: EQuestSystemType::DefaultNpcQuest,
        is_party: false,
        is_only_solo: false,
        is_account_quest: false,
        is_auto_complete: false,
        is_repeatable: false,
        repeat_hours: None,
        expiration_minutes: None,
        slot_teleport: None,
    }
}

/// A quest with the script key `key` and one task: kill `monster` `kills` times.
pub fn kill_quest(id: i32, key: &str, monster: NpcId, kills: i32) -> Quest {
    let task = KillTask {
        targets: vec![KillTarget::Monster(monster)],
        kills,
        hours: None,
        slot_names: Vec::new(),
    };
    plain(id, key, QuestTasks::Kill(vec![task]))
}

/// A quest with the script key `key` and one task: bring `amount` of `item`.
pub fn bring_quest(id: i32, key: &str, item: ItemId, amount: u32) -> Quest {
    let task = BringTask {
        item,
        amount,
        slot_names: Vec::new(),
    };
    plain(id, key, QuestTasks::Bring(vec![task]))
}

impl ContentBuilder {
    /// Adds a `content.quest` row with its children.
    pub fn quest(mut self, quest: Quest) -> Self {
        self.quests.quests.push(quest);
        self
    }

    /// Adds a `content.quest_map_former_path` row; older builds come first.
    pub fn quest_former_path(mut self, path: &str, quest: QuestId) -> Self {
        self.quests.former_paths.push((path.to_owned(), quest));
        self
    }

    /// Adds a `content.quest_registration` row.
    pub fn quest_registration(mut self, registration: QuestRegistration) -> Self {
        self.quests.registrations.push(registration);
        self
    }

    /// Adds a `content.quest_offer_switch` row.
    pub fn quest_switch(mut self, switch: QuestSwitch) -> Self {
        self.quests.switches.push(switch);
        self
    }

    /// Adds a `content.quest_rule_override` row.
    pub fn quest_override(mut self, row: QuestOverride) -> Self {
        self.quests.overrides.push(row);
        self
    }

    /// Adds a `content.quest_disabled_hash` row.
    pub fn quest_disabled_hash(mut self, hash: QuestHash) -> Self {
        self.quests.disabled_hashes.insert(hash);
        self
    }

    /// Adds a `content.quest_reset_hash` row.
    pub fn quest_reset_hash(mut self, hash: QuestHash) -> Self {
        self.quests.reset_hashes.insert(hash);
        self
    }

    /// Adds a teleport-closed area of the level `level_path` (`content.map_region`, `RegionTeleportDisbaled`).
    pub fn teleport_block(mut self, level_path: &str, block: crate::TeleportBlock) -> Self {
        self.teleport_blocks.push((level_path.to_owned(), block));
        self
    }

    /// Adds a quest area of the level `level_path` (`content.map_region`).
    pub fn quest_area(mut self, level_path: &str, area: crate::QuestArea) -> Self {
        self.quest_areas.push((level_path.to_owned(), area));
        self
    }

    /// Adds a `content.skill_quest` row with its costs.
    pub fn skill_quest(mut self, quest: SkillQuest) -> Self {
        self.quests.skill_quests.push(quest);
        self
    }
}
