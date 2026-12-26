//! The quest paths in the simulation (Phase 5 acceptance, line 6): the requests of a player as the inbound
//! seam hands them on (the quest RPCs, the rune socket's c2s 0x40, the skill book), the quest jobs the stub
//! writes with the injected faults, what the committed records of the paths came to, and the quest state
//! that memory and the database agree on once nothing waits.

use super::*;
use ro_content::MagicId;
use ro_db::{AccountPremium, AccountPremiumSave, QuestChange, QuestJobError, QuestWrite};
use ro_game::item::service::ServiceRpc;
use ro_game::persist::{QuestJob, QuestJobFailure};
use ro_game::premium::Premiums;
use ro_game::quest::QuestRpc;
use ro_protocol::FString;
use ro_protocol::enums::{EPremiumType, EQuestSystemType, ERuinType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::tcp::RuneSocketRequest;
use ro_protocol::ue::{ObjectExport, ObjectPath};

/// The socket of the rune blade the requests name: the first one (the request counts from 1).
const SOCKET: u8 = 1;
/// How long the premium of [`AntiDupeSim::give_premium`] lasts: ten days, in seconds.
const PREMIUM_S: i64 = 10 * 24 * 3600;

/// What the quest paths came to (Phase 5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestStats {
    /// Quest jobs taken; of them the spins of the wheel and the abandons that committed, and the spins
    /// that did not.
    pub jobs: usize,
    pub spins: usize,
    pub spins_not_written: usize,
    pub abandons: usize,
    /// Committed item transactions: turn-ins, accepts that moved items (a delivery), skills opened, slot
    /// teleports and rune attempts.
    pub turn_ins: usize,
    pub item_accepts: usize,
    pub skills: usize,
    pub teleports: usize,
    pub runes: usize,
    /// Quest requests sent while an exchange of the player waited: none may start another one.
    pub while_pending: usize,
}

/// The asset of the skill quest that opens `magic`.
pub fn skill_path(magic: i32) -> String {
    format!("/Game/MMO/Quests/PlayerSkillQuest/Lunaskar/Skill{magic}.Skill{magic}")
}

/// A reference by path, outermost name first, as the client writes an asset it was not told about.
fn asset_ref(path: &str) -> ObjectRef {
    let (package, object) = path.rsplit_once('.').unwrap();
    let names = [package, object];
    names
        .iter()
        .fold(ObjectRef::new(0), |outer, name| ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH,
                path: Some(ObjectPath {
                    outer,
                    name: FString::new(name),
                    network_checksum: None,
                }),
            })),
        })
}

/// The pieces of `item` that `record`'s rows with the reason `reason` move.
fn moved(record: &ItemTxnRecord, item: ItemId, reason: i16) -> i64 {
    record
        .log
        .iter()
        .filter_map(|entry| match entry {
            ro_db::EconomyLogEntry::Item {
                reason: code,
                item_id,
                amount,
                ..
            } if code.get() == reason && *item_id == item.0 => Some(i64::from(amount.get())),
            _ => None,
        })
        .sum()
}

/// Counts what the committed Exchange `record` did of the quest paths; a slot teleport takes one item.
pub(super) fn note(stats: &mut QuestStats, record: &ItemTxnRecord) {
    match &record.quest {
        Some(QuestWrite::Complete(_)) => stats.turn_ins += 1,
        Some(QuestWrite::Accept(_)) => stats.item_accepts += 1,
        None => {}
    }
    if record.skill_unlock.is_some() {
        stats.skills += 1;
    }
    let by_quest = i16::from(u8::from(EItemDeleteOperationType::DeleteOperationQuest));
    let scrolls = moved(record, TRIP_SCROLL, by_quest);
    if scrolls != 0 {
        assert_eq!(scrolls, -1, "a slot teleport takes one item: {record:?}");
        stats.teleports += 1;
    }
    let rune_cost = i16::from(u8::from(EGoldLossType::RuneCost));
    let is_rune = record.log.iter().any(|entry| {
        matches!(entry, ro_db::EconomyLogEntry::Gold { reason, .. } if reason.get() == rune_cost)
    });
    if is_rune {
        stats.runes += 1;
    }
}

impl AntiDupeSim {
    // ------------------------------------------------------------ the quest jobs

    /// Takes a quest job (an abandon, a spin of the wheel) into its character's order, with the next
    /// fault.
    pub(super) fn take_quest_job(&mut self, job: QuestJob) {
        let order = self.stub.order();
        let fault = self.stub.faults.pop_front().flatten();
        self.stub.stats.quests.jobs += 1;
        self.stub.quest_jobs.push(QuestJobEntry {
            character: job.record.character,
            record: job.record,
            done: Some(job.done),
            fault,
            commit_at: None,
            finished: false,
            committed: false,
            result: None,
            reply: Reply::Waiting,
            order,
        });
    }

    /// Writes quest job `index` unless a delay holds it, and answers it as the writer does
    /// (`persist::writer`): a refusal writes nothing, a lost answer (`CrashBeforeReply`) closes the answer
    /// after the commit. Whether the character's next job may follow.
    pub(super) fn commit_quest(&mut self, index: usize, step: u64) -> bool {
        let job = &mut self.stub.quest_jobs[index];
        if let Some(Fault::Delay { ticks }) = job.fault {
            let at = *job.commit_at.get_or_insert(step + u64::from(ticks));
            if at > step {
                return false;
            }
        }
        let result = if job.fault == Some(Fault::Refuse) {
            Err(QuestJobFailure::Refused)
        } else {
            match ready(self.repo.run_quest_job(&job.record)) {
                Ok(()) => Ok(()),
                Err(QuestJobError::Owed(_)) => Err(QuestJobFailure::Owed),
                Err(QuestJobError::Conflict(_) | QuestJobError::NoQuests) => {
                    Err(QuestJobFailure::Refused)
                }
                Err(QuestJobError::Db(_)) => Err(QuestJobFailure::Database),
            }
        };
        job.finished = true;
        job.committed = result.is_ok();
        job.result = Some(result);
        let stats = &mut self.stub.stats;
        match (&job.record.change, job.committed) {
            (QuestChange::Spin(_), true) => stats.quests.spins += 1,
            (QuestChange::Spin(_), false) => stats.quests.spins_not_written += 1,
            (QuestChange::Abandon(_) | QuestChange::AbandonWheel(..), true) => {
                stats.quests.abandons += 1;
            }
            _ => {}
        }
        match job.fault {
            Some(Fault::CrashBeforeReply) => {
                stats.crashed += 1;
                job.done = None;
                job.reply = Reply::Delivered(step);
            }
            Some(Fault::Reorder) => {
                stats.reordered += 1;
                job.reply = Reply::HeldUntil(step + 1);
            }
            fault => {
                match fault {
                    Some(Fault::Refuse) => stats.refused += 1,
                    Some(Fault::Delay { .. }) => stats.delayed += 1,
                    _ => {}
                }
                if let Some(done) = job.done.take() {
                    let _ = done.send(result);
                }
                job.reply = Reply::Delivered(step);
            }
        }
        true
    }

    // ------------------------------------------------------------ the requests

    /// A quest request of `who` as the inbound seam hands it on (`Instance::quest_request`). Whether it
    /// started an Exchange or queued a quest job; never an Exchange while another one of the player waits.
    pub fn quest(&mut self, who: usize, rpc: QuestRpc) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let jobs = self.stub.quest_jobs.len();
        let instance = &mut self.channels[channel].instance;
        let pending = |instance: &Instance| {
            instance
                .player(player)
                .map_or(0, |p| p.player.pending_txns().len())
        };
        let before = pending(instance);
        instance.quest_request(player, rpc);
        let started = pending(instance) > before;
        if before > 0 {
            self.stub.stats.quests.while_pending += 1;
            assert!(
                !started,
                "a quest request started an exchange beside a pending one"
            );
        }
        self.settle_requests();
        started || self.stub.quest_jobs.len() > jobs
    }

    fn quest_ref(&self, quest: QuestId) -> Option<ObjectRef> {
        let quest = self.content.quests.quest(quest)?;
        Some(asset_ref(&quest.asset_path))
    }

    /// `AcceptQuest` of `quest` at the quest giver.
    pub fn accept_quest(&mut self, who: usize, quest: QuestId) -> bool {
        let Some((channel, _)) = self.placed(who) else {
            return false;
        };
        let rpc = QuestRpc::Accept {
            quest: self.quest_ref(quest),
            npc: Some(self.level_npc(channel, GIVER)),
        };
        self.quest(who, rpc)
    }

    /// `TurnInQuest` of `quest` at the NPC it ends at: the merchant for [`MAIL`], else the quest giver.
    pub fn turn_in(&mut self, who: usize, quest: QuestId) -> bool {
        let Some((channel, _)) = self.placed(who) else {
            return false;
        };
        let at = if quest == MAIL { MERCHANT } else { GIVER };
        let rpc = QuestRpc::TurnIn {
            quest: self.quest_ref(quest),
            reward: 0,
            npc: Some(self.level_npc(channel, at)),
            is_remote: false,
        };
        self.quest(who, rpc)
    }

    /// `ServerGiveQuest` of `quest`: the player gives it up.
    pub fn abandon_quest(&mut self, who: usize, quest: QuestId) -> bool {
        let rpc = QuestRpc::Abandon {
            quest: self.quest_ref(quest),
        };
        self.quest(who, rpc)
    }

    /// `Server_TeleportQuestSlot` of [`TRIP`]'s bring task: "Teleport (Item)" of the quest window.
    pub fn slot_teleport(&mut self, who: usize) -> bool {
        let rpc = QuestRpc::TeleportToSlot {
            quest: self.quest_ref(TRIP),
            task: 0,
            monster: 0,
        };
        self.quest(who, rpc)
    }

    /// `Server_GetRandomDynamicQuest`: a spin of the wheel for one player.
    pub fn spin(&mut self, who: usize) -> bool {
        let rpc = QuestRpc::Spin {
            is_party: false,
            system: EQuestSystemType::DynamicWheelQuest,
        };
        self.quest(who, rpc)
    }

    /// The first inventory slot of `who` that holds `item`.
    fn first_slot(&self, who: usize, item: ItemId) -> Option<u16> {
        let player = self.player(who)?;
        let mut held = player.inventory.iter(Container::Inventory);
        held.find(|(_, i)| i.item == item).map(|(at, _)| at.index())
    }

    /// c2s 0x40 of `who`: the first `stone` on the first socket of the rune blade, through the rune
    /// socket's handler as the inbound seam calls it. Whether an attempt started: never beside a pending
    /// exchange.
    pub fn rune(&mut self, who: usize, stone: ItemId) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let (Some(blade_at), Some(stone_at)) = (
            self.first_slot(who, RUNE_BLADE),
            self.first_slot(who, stone),
        ) else {
            return false;
        };
        let request = RuneSocketRequest {
            inventory_slot: u8::try_from(blade_at).unwrap(),
            rune_slot: SOCKET,
            rune_stone_slot: u8::try_from(stone_at).unwrap(),
        };
        let instance = &mut self.channels[channel].instance;
        let pending = |instance: &Instance| {
            instance
                .player(player)
                .map_or(0, |p| p.player.pending_txns().len())
        };
        let before = pending(instance);
        instance.rune_request(player, &request);
        let started = pending(instance) > before;
        if before > 0 {
            self.stub.stats.service_while_pending += 1;
            assert!(!started, "a rune attempt beside a pending exchange");
        }
        self.settle_requests();
        started
    }

    /// The stone that does something to the first socket of `who`'s rune blade now: a Genesis opens it, a
    /// common rune writes the empty one, a Destruction clears the written one.
    pub fn fitting_stone(&self, who: usize) -> Option<ItemId> {
        let player = self.player(who)?;
        let mut held = player.inventory.iter(Container::Inventory);
        let (_, blade) = held.find(|(_, i)| i.item == RUNE_BLADE)?;
        let socket = blade.runes[usize::from(SOCKET - 1)];
        Some(if !socket.is_open {
            GENESIS
        } else if matches!(socket.kind, ERuinType::Unlock) {
            COMMON_RUNE
        } else {
            DESTRUCTION
        })
    }

    /// `NativeServerPlayerSkillQuest` of `who`: the skill book of `magic` paid with item group `group`.
    pub fn open_skill(&mut self, who: usize, magic: i32, group: u8) -> bool {
        let params = pc::NativeServerPlayerSkillQuestParams {
            open_guest: Some(asset_ref(&skill_path(magic))),
            item_group: Some(group),
        };
        self.service(who, ServiceRpc::OpenSkill(params))
    }

    /// Gives `who`'s account an experience premium, in the database and in memory: the wheel turns only
    /// for a premium.
    pub fn give_premium(&mut self, who: usize) {
        let now_s = self.clock.unix_millis() / 1000;
        let premium = || AccountPremium {
            premium_type: i16::from(u8::from(EPremiumType::XpPremium)),
            active_server: 0,
            expires_at: jiff::Timestamp::from_second(now_s + PREMIUM_S).unwrap(),
            is_active: true,
        };
        let save = AccountPremiumSave {
            rows: vec![premium()],
            removed: Vec::new(),
        };
        self.repo.set_premiums(self.chars[who].account, &save);
        if let Some((channel, player)) = self.placed(who)
            && let Some(player) = self.channels[channel].instance.player_mut(player)
        {
            player.premiums = Premiums::from_stored(
                &[premium()],
                now_s,
                ro_game::server_number::ServerNumber::DEVELOPMENT,
            );
        }
    }

    // ------------------------------------------------------------ the quiet check

    /// Once nothing waits, every character in a channel holds in memory what the database holds of its
    /// quests: the completions of each quest, the unlocked skills of the skill quests and the wheel's wait.
    pub(super) fn check_quests_quiet(&self) {
        for ch in &self.chars {
            let At::In { channel, player } = ch.at else {
                continue;
            };
            let Some(placed) = self.channels[channel].instance.player(player) else {
                continue;
            };
            let log = &placed.player.quests;
            let rows = self.repo.quests(ch.id);
            let mut quests: BTreeSet<QuestId> = rows.iter().map(|row| row.quest).collect();
            quests.extend(log.accepted().iter().map(|quest| quest.quest));
            quests.extend(log.completed().map(|quest| quest.quest));
            for quest in quests {
                let stored = rows
                    .iter()
                    .find(|row| row.quest == quest)
                    .map_or(0, |row| row.count);
                let held = log
                    .get(quest)
                    .map(|accepted| accepted.count())
                    .or_else(|| {
                        log.completed()
                            .find(|done| done.quest == quest)
                            .map(|done| done.count)
                    })
                    .unwrap_or(0);
                assert_eq!(
                    held, stored,
                    "quiet: the completions of {quest:?} of {:?}",
                    ch.id
                );
            }
            let stored: BTreeSet<i32> = self
                .repo
                .unlocked_skills(ch.id)
                .iter()
                .map(|skill| skill.magic)
                .collect();
            let unlocks = &placed.player.skill_unlocks;
            let held: BTreeSet<i32> = stored
                .iter()
                .chain(SKILLS.iter())
                .copied()
                .filter(|magic| unlocks.source(MagicId(*magic)).is_some())
                .collect();
            assert_eq!(held, stored, "quiet: the unlocked skills of {:?}", ch.id);
            let second = |at: Option<jiff::Timestamp>| at.map(jiff::Timestamp::as_second);
            assert_eq!(
                second(log.next_spin()),
                second(self.repo.next_wheel_spin(ch.id)),
                "quiet: the next spin of {:?}",
                ch.id
            );
        }
    }
}
