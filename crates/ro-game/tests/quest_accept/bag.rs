//! The harness of the quests that move items: a content with a few items, a bag the test fills, and the
//! item transactions and quest jobs the test answers itself.

use ro_content::quest::{RewardClass, RewardItem};
use ro_content::test_support::bring_quest;
use ro_content::{CharacterClass, Expiration, Item, ItemBase};
use ro_db::{ItemTxnRecord, QuestWrite};
use ro_game::item::{Container, Inventory, ItemInstance, ItemTxnFailure, SlotRef};
use ro_game::persist::{ItemTxnJob, QuestJob, QuestJobFailure};
use ro_protocol::enums::ItemFlag;
use ro_util::{Exp, Gold, ItemId, ItemSerial};

use super::*;

/// Stacks, 1 heavy each.
pub const HIDE: ItemId = ItemId(910_253_000);
pub const COIN: ItemId = ItemId(910_254_000);
/// Single, 10 heavy.
pub const SWORD: ItemId = ItemId(120_110_041);
pub const STAFF: ItemId = ItemId(180_110_041);
/// Single: what the delivery hands over.
pub const LETTER: ItemId = ItemId(910_352_000);

/// Brings 5 hides for the rewards of [`rewarding`].
pub const HIDES: QuestId = QuestId(21);
/// The same, one of its rewards to choose: a sword for warriors, a staff for mages, 3 coins for all.
pub const CHOICE: QuestId = QuestId(22);
/// Asks for nothing but a wolf and gives nothing but points.
pub const POINTS: QuestId = QuestId(23);
/// May be finished from afar, and taken again at once.
pub const AFAR: QuestId = QuestId(24);
/// Takes [`LETTER`] from the giver to [`OTHER`].
pub const MAIL: QuestId = QuestId(25);
/// A choice that has nothing for a warrior.
pub const FOR_MAGES: QuestId = QuestId(26);
/// May be taken again [`HOURS`] after the turn-in.
pub const NIGHTLY: QuestId = QuestId(27);

pub const EXPERIENCE: i64 = 500;
/// Of [`AFAR`]: twice does not raise the level.
pub const AFAR_EXPERIENCE: i64 = 300;
pub const PREMIUM_EXPERIENCE: i64 = 700;
pub const POINTS_GIVEN: i64 = 7;
pub const GOLD: i64 = 60_000;
/// What the player carries at the start.
pub const PURSE: i64 = 1_000;

fn item(id: ItemId, countable: i32, weight: i32) -> Item {
    Item {
        item_id: id,
        extension_number: 0,
        name: String::new(),
        kind: 97,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 600,
        countable,
    }
}

pub fn reward(item: ItemId, amount: u32, class: RewardClass) -> RewardItem {
    RewardItem {
        item,
        amount,
        duration: None,
        class,
        flag: ItemFlag::ItemFlagNone,
        expiration: Expiration::Never,
    }
}

/// `quest` with a sword, 3 coins, gold, experience and battle points as its reward.
pub fn rewarding(mut quest: Quest) -> Quest {
    let warrior = RewardClass::Family(CharacterClass::Warrior);
    let mage = RewardClass::Family(CharacterClass::Mage);
    quest.rewards.items = vec![
        reward(SWORD, 1, warrior),
        reward(STAFF, 1, mage),
        reward(COIN, 3, RewardClass::All),
    ];
    quest.rewards.gold = Gold(GOLD);
    quest.rewards.experience = Exp(EXPERIENCE);
    quest.rewards.premium_experience = Some(Exp(PREMIUM_EXPERIENCE));
    quest.rewards.battle_points = POINTS_GIVEN;
    quest
}

fn hides(id: QuestId) -> Quest {
    bring_quest(id.0, &format!("Test/Quest{}", id.0), HIDE, 5)
}

pub fn item_quests() -> Vec<Quest> {
    let mut choice = rewarding(hides(CHOICE));
    choice.rewards.gives_all_items = false;
    let mut points = kill_quest(POINTS.0, "Test/Quest23", WOLF, 1);
    points.rewards.experience = Exp(EXPERIENCE);
    points.rewards.battle_points = POINTS_GIVEN;
    let mut afar = kill_quest(AFAR.0, "Test/Quest24", WOLF, 1);
    afar.is_auto_complete = true;
    afar.is_repeatable = true;
    afar.rewards.experience = Exp(AFAR_EXPERIENCE);
    let mut mail = bring_quest(MAIL.0, "Test/Quest25", LETTER, 1);
    mail.ends_at_other_npc = true;
    mail.rewards.gold = Gold(GOLD);
    let mut for_mages = hides(FOR_MAGES);
    for_mages.rewards.gives_all_items = false;
    let mage = RewardClass::Family(CharacterClass::Mage);
    for_mages.rewards.items = vec![reward(STAFF, 1, mage)];
    let mut nightly = hides(NIGHTLY);
    nightly.repeat_hours = Some(HOURS);
    vec![
        rewarding(hides(HIDES)),
        choice,
        points,
        afar,
        mail,
        for_mages,
        nightly,
    ]
}

/// [`world`] with the items, the end of [`MAIL`] and three levels of 1,000 experience.
pub fn item_world(quests: Vec<Quest>) -> ContentBuilder {
    let mut builder = world(quests).quest_registration(QuestRegistration {
        id: 1_000,
        kind: RegistrationType::End,
        npc: Some(OTHER),
        ..registration(MAIL)
    });
    for level in 1..=3 {
        builder = builder.level(level, Exp(1_000));
    }
    for (id, countable, weight) in [
        (HIDE, 1, 1),
        (COIN, 1, 1),
        (SWORD, 0, 10),
        (STAFF, 0, 10),
        (LETTER, 0, 1),
        (ro_game::character_service::NATION_SCROLL, 1, 1),
    ] {
        builder = builder
            // The base of an item is its number without the last three digits (`ItemTable::base`).
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1_000 * 1_000),
                extension_number: 0,
            })
            .item(item(id, countable, weight));
    }
    builder
}

fn item_content() -> Content {
    item_world(item_quests()).build().unwrap()
}

pub fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

pub fn held(serial: i64, item: ItemId, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), item, amount, 600)
}

/// A joined player with an empty bag, strong enough for anything, whose client reads the script lines.
pub async fn carrier() -> Stay {
    carrier_with(item_content).await
}

pub async fn carrier_with(content: fn() -> Content) -> Stay {
    let mut s = stay_with(content).await;
    let scripts = scripts::Scripts::new(scripts::PLAIN, Vec::new());
    scripts::use_scripts(&mut s, &scripts);
    s.fill(&[]);
    s
}

impl Stay {
    /// Uses `scripts` from now on.
    pub fn script(&mut self, scripts: &scripts::Scripts) {
        self.h.instance.set_quest_scripts(Box::new(scripts.clone()));
    }

    /// The bag holds exactly `items`, the purse [`PURSE`].
    pub fn fill(&mut self, items: &[(SlotRef, ItemInstance)]) {
        let mut inventory = Inventory::new();
        let content = self.h.instance.content();
        for (at, held) in items {
            let is_stack = content.items.get(held.item).unwrap().is_stack();
            inventory.place(*at, *held, is_stack).unwrap();
        }
        let player = self.player_mut();
        player.inventory = inventory;
        player.weight.maximum = 100_000;
        player.gold = Gold(PURSE);
    }

    /// (item, pieces, flag) of the bag, in slot order.
    pub fn bag(&self) -> Vec<(ItemId, u32, ItemFlag)> {
        let player = &self.h.instance.player(self.h.viewer).unwrap().player;
        player
            .inventory
            .iter(Container::Inventory)
            .map(|(_, held)| (held.item, held.amount, held.flag))
            .collect()
    }

    /// (gold, experience, battle points, those of the month).
    pub fn wealth(&self) -> (i64, i64, i64, i64) {
        let player = &self.h.instance.player(self.h.viewer).unwrap().player;
        (
            player.gold.0,
            player.exp.0,
            player.loyalty,
            player.loyalty_monthly,
        )
    }

    /// Accepts `quest` past every rule, with its first kill task done.
    pub fn give_quest(&mut self, quest: QuestId) {
        let now = self.now();
        self.give_quest_at(quest, now);
    }

    /// [`Self::give_quest`] at another time.
    pub fn give_quest_at(&mut self, quest: QuestId, now: Timestamp) {
        let data = self.quest(quest);
        let expires_at = ro_game::quest::rules::expires_at(&data, now);
        let log = &mut self.player_mut().quests;
        log.accept(&data, now, expires_at).unwrap();
        for (task, asked) in data.tasks.kill_tasks() {
            log.raise(quest, task, asked.kills, asked.kills);
        }
    }

    /// `TurnInQuest` at `npc`, or from afar without one.
    pub fn turn_in(&mut self, quest: QuestId, reward: i32, npc: Option<ObjectRef>) {
        let call = turn_in_call(quest, reward, npc);
        self.send(&[call]);
    }

    /// The item transactions queued since the last look.
    pub fn exchanges(&mut self) -> Vec<ItemTxnJob> {
        let mut found = Vec::new();
        while let Ok(job) = self.jobs.try_recv() {
            match job {
                PersistJob::ItemTxn(job) => found.push(job),
                other => self.held.push(other),
            }
        }
        found
    }

    /// Answers the one item transaction that waits.
    pub fn answer(&mut self, answer: Result<(), ItemTxnFailure>) -> ItemTxnRecord {
        let mut jobs = self.exchanges();
        assert_eq!(jobs.len(), 1, "one transaction");
        let job = jobs.pop().unwrap();
        job.done.send(answer).unwrap();
        self.h.tick();
        job.record
    }

    /// The quest jobs queued since the last look, to be answered.
    pub fn jobs_of_quests(&mut self) -> Vec<QuestJob> {
        let mut found = Vec::new();
        while let Ok(job) = self.jobs.try_recv() {
            match job {
                PersistJob::Quest(job) => found.push(job),
                other => self.held.push(other),
            }
        }
        found
    }

    /// Answers the one quest job that waits.
    pub fn answer_quest(&mut self, answer: Result<(), QuestJobFailure>) -> QuestChange {
        let mut jobs = self.jobs_of_quests();
        assert_eq!(jobs.len(), 1, "one quest job");
        let job = jobs.pop().unwrap();
        job.done.send(answer).unwrap();
        self.h.tick();
        job.record.change
    }

    /// The official lines about refused turn-ins since `mark`.
    pub fn logged(&self, mark: usize) -> Vec<String> {
        self.calls::<pawn::AddInfoLogWindowParams>(mark)
            .into_iter()
            .map(|line| line.log_string.unwrap().source.to_text().unwrap())
            .collect()
    }

    /// The texts of the system messages since `mark`.
    pub fn said(&self, mark: usize) -> Vec<String> {
        let lines = scripts::lines(self, mark);
        lines.into_iter().map(|(_, text)| text).collect()
    }
}

pub fn turn_in_call(
    quest: QuestId,
    reward: i32,
    npc: Option<ObjectRef>,
) -> ro_bitstream::BitWriter {
    let params = pawn::TurnInQuestParams {
        quest: Some(by_path(&path(quest))),
        reward_index: Some(reward),
        is_remote: npc.is_none(),
        quest_npc: npc,
    };
    call(&params, &udp::MODULAR_PLAYER_CHARACTER_C)
}

/// The completion a transaction writes.
pub fn completion(record: &ItemTxnRecord) -> ro_db::QuestCompletion {
    match &record.quest {
        Some(QuestWrite::Complete(done)) => *done,
        other => panic!("a completion, not {other:?}"),
    }
}
