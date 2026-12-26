//! The quest records of a player (Phase 5 Task 9a, R-PROTO-6), all on the pawn: the lists at the login and
//! after a change, the accepted quest, the place of one given up.
//!
//! **How a quest is named.** The client names a quest by its asset, and so does the server: as a NetGUID of
//! the instance, exported with its path. Once the client has that export it answers with the bare NetGUID
//! and no path. [`QuestAssets`] therefore holds both directions, and [`QuestAssets::named_by`] reads either
//! form.
//!
//! **The lists have a limit.** A bunch of more than 64 KiB is refused by both ends, and a refused list would
//! close the connection at every login. [`MAXIMUM_LISTED`] entries always fit; no nation is offered more
//! than 294 quests that stay finished in build 2026-12-04, and 210 in build 2026-12-17 (offered here, neither
//! repeatable nor timed, of the nation or of both: 163 Lunaskar, 162 Protean and 47 of both, counted from the
//! snapshot and `docs/phase-5/quest-coverage-17.csv`; wheel quests included, so the bound is an upper one).

use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_content::quest::{Quest, QuestCatalog};
use ro_net_ue::NetGuid;
use ro_protocol::enums::{EQuestSystemType, MmoESystemMessageType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{LinearColor, QuestStatusCpp, QuestTaskStatus};
use ro_protocol::ue::{DateTime, ObjectRef, SourceText};
use ro_protocol::{FString, facts};
use ro_util::QuestId;

use super::log::{AcceptedQuest, CompletedQuest};
use super::turn_in::OfficialLine;
use crate::item::service::asset_path;
use crate::player::Player;
use crate::server_zone::ServerZone;

/// The most entries of both lists together. An entry is at most 150 bytes (a NetGUID of up to 5 bytes, 26
/// counters, four dates, the count, the hash and the group), and the other answers to `GetServerQuest` share
/// the bunch. Without the oldest completions the client offers those quests again; the server refuses them.
pub const MAXIMUM_LISTED: usize = 380;

/// `QuestTaskStatus.completed`.
const COMPLETED: i32 = 1;
/// `QuestTaskStatus.QuestGroup` of a quest of the account and of one of the character
/// (`IsAccountQuest ? 1 : 2`, `re-quests.md` Q5).
const GROUP_ACCOUNT: u8 = 1;
const GROUP_CHARACTER: u8 = 2;

/// A quest as the instance's connections know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Asset {
    guid: NetGuid,
    group: u8,
    /// Not kept in the list of finished quests that is sent: the official body only removes it.
    is_repeatable: bool,
}

/// The quest assets the instance has given a NetGUID.
#[derive(Debug, Clone, Default)]
pub struct QuestAssets {
    known: BTreeMap<QuestId, Asset>,
    quests: BTreeMap<u64, QuestId>,
}

impl QuestAssets {
    /// Whether `quest` has its NetGUID.
    pub fn knows(&self, quest: QuestId) -> bool {
        self.known.contains_key(&quest)
    }

    /// Notes that `quest` is exported as `guid`.
    pub fn learn(&mut self, quest: &Quest, guid: NetGuid) {
        let group = if quest.is_account_quest {
            GROUP_ACCOUNT
        } else {
            GROUP_CHARACTER
        };
        let asset = Asset {
            guid,
            group,
            is_repeatable: quest.is_repeatable,
        };
        self.known.insert(quest.id, asset);
        self.quests.insert(guid.0, quest.id);
    }

    /// The quest a client's `reference` names, by NetGUID or by path; `None` for anything else.
    pub fn named_by(&self, reference: &ObjectRef, catalog: &QuestCatalog) -> Option<QuestId> {
        if reference.net_guid == ObjectRef::DEFAULT_GUID {
            return catalog.by_path(&asset_path(reference)?);
        }
        self.quests.get(&reference.net_guid).copied()
    }

    /// The reference of the quest `quest`; `None` before [`Self::learn`].
    fn reference(&self, quest: QuestId) -> Option<ObjectRef> {
        self.known
            .get(&quest)
            .map(|asset| ObjectRef::new(asset.guid.0))
    }
}

/// The colour of a refused turn-in, a constant of the official body (`MMOPlayerCharacter.uexp` 0x33dc8).
const REFUSED_COLOR: LinearColor = LinearColor {
    r: 1.0,
    g: 0.000_304,
    b: 0.000_304,
    a: 1.0,
};

/// A quest record queued in apply for the player's connection.
#[derive(Debug, Clone, PartialEq)]
pub enum QuestCall {
    /// `ClinetNewAcceptQuest(NewQuestDurum)`: the client adds the entry to its list.
    Accepted(Box<pawn::ClinetNewAcceptQuestParams>),
    /// `ClinetGiveQuest(Index)`: the entry at that place was given up.
    GivenUp(pawn::ClinetGiveQuestParams),
    /// `ClinetCoplateAcceptQuest(Index)`: the entry at that place is finished.
    Finished(pawn::ClinetCoplateAcceptQuestParams),
    /// `UpdateAcceptedCompletedQuests(…)`: both lists, in place of the client's.
    Lists(Box<pawn::UpdateAcceptedCompletedQuestsParams>),
    /// `SendClinetUpdateQuestTask(Index, UpdsteQuests)`: a kill raised the counters of that quest.
    Task(Box<pawn::SendClinetUpdateQuestTaskParams>),
    /// `ClinetUpdateAcceptedQuest(Index, NewQuestDurum)`: the entry changed without a kill.
    Changed(Box<pawn::ClinetUpdateAcceptedQuestParams>),
    /// `UpdateCompletedQuestInfo(CompletedQuestsData)`: the finished quests, in place of the client's.
    Completed(Box<pawn::UpdateCompletedQuestInfoParams>),
    /// `InventoryFullError(…)`: a delivery without the free slots it needs.
    BagFull(pawn::InventoryFullErrorParams),
    /// `AddInfoLogWindow(LogString, LogColor)`: the official line about a refused turn-in.
    Refused(Box<pawn::AddInfoLogWindowParams>),
    /// `Client_ReceiveSystemMessage(…)`: what a quest script says, or a refusal without an official line.
    Say(social::ClientReceiveSystemMessageParams),
    /// `Client_CanSpinRandomDynamicQuestStatus(…)` on the controller: whether the wheel opens.
    MaySpin(pc::ClientCanSpinRandomDynamicQuestStatusParams),
    /// `Client_GetRandomDynamicQuestRequest(…)` on the controller: the quest of a spin.
    Spun(pc::ClientGetRandomDynamicQuestRequestParams),
}

impl QuestCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Accepted(_) => pawn::ClinetNewAcceptQuestParams::NAME,
            Self::GivenUp(_) => pawn::ClinetGiveQuestParams::NAME,
            Self::Finished(_) => pawn::ClinetCoplateAcceptQuestParams::NAME,
            Self::Lists(_) => pawn::UpdateAcceptedCompletedQuestsParams::NAME,
            Self::Task(_) => pawn::SendClinetUpdateQuestTaskParams::NAME,
            Self::Changed(_) => pawn::ClinetUpdateAcceptedQuestParams::NAME,
            Self::Completed(_) => pawn::UpdateCompletedQuestInfoParams::NAME,
            Self::BagFull(_) => pawn::InventoryFullErrorParams::NAME,
            Self::Refused(_) => pawn::AddInfoLogWindowParams::NAME,
            Self::Say(_) => social::ClientReceiveSystemMessageParams::NAME,
            Self::MaySpin(_) => pc::ClientCanSpinRandomDynamicQuestStatusParams::NAME,
            Self::Spun(_) => pc::ClientGetRandomDynamicQuestRequestParams::NAME,
        }
    }
}

/// `date` as `FDateTime` ticks of the server's local time: the client compares the dates with the clock of its
/// machine, so they are written in the server's zone, UTC+3 on the official server (observed,
/// `docs/phase-5/re-turn-in-answers.md`; `quest_progress.md` decision 6; [`crate::server_zone`]). 0 ticks for
/// none or one the type cannot hold.
fn date_time(date: Option<Timestamp>, zone: ServerZone) -> DateTime {
    let ticks = date.and_then(|date| {
        zone.wire_ms(date.as_millisecond())
            .checked_mul(facts::UDP_DATE_TIME_TICKS_PER_MS)?
            .checked_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS)
    });
    DateTime {
        ticks: ticks.unwrap_or(0),
    }
}

/// What the two kinds of entry differ in.
struct Entry {
    asset: Option<Asset>,
    completed: i32,
    tasks: [i32; ro_db::QUEST_COUNTERS],
    accepted_at: Timestamp,
    completed_at: Option<Timestamp>,
    count: i32,
    repeatable_at: Option<Timestamp>,
    expires_at: Option<Timestamp>,
    hash: ro_util::QuestHash,
    /// The zone the dates are written in.
    zone: ServerZone,
}

impl Entry {
    /// The 20 counters per class and weapon stay 0: the client reads `task1` to `task5` for every class
    /// (0x145533C60, 0x14573D370).
    fn status(self) -> QuestStatusCpp {
        let [task1, task2, task3, task4, task5] = self.tasks;
        QuestStatusCpp {
            quest: ObjectRef::new(self.asset.map_or(NetGuid::NULL.0, |asset| asset.guid.0)),
            task_progress: QuestTaskStatus {
                completed: self.completed,
                task1,
                task2,
                task3,
                task4,
                task5,
                task1_mg_sh: 0,
                task2_mg_sh: 0,
                task3_mg_sh: 0,
                task4_mg_sh: 0,
                task5_mg_sh: 0,
                task1_mg_st: 0,
                task2_mg_st: 0,
                task3_mg_st: 0,
                task4_mg_st: 0,
                task5_mg_st: 0,
                task1_rg_ar: 0,
                task2_rg_ar: 0,
                task3_rg_ar: 0,
                task4_rg_ar: 0,
                task5_rg_ar: 0,
                task1_rg_as: 0,
                task2_rg_as: 0,
                task3_rg_as: 0,
                task4_rg_as: 0,
                task5_rg_as: 0,
                accep_date: date_time(Some(self.accepted_at), self.zone),
                complate_date: date_time(self.completed_at, self.zone),
                count: self.count,
                repeatable_date: date_time(self.repeatable_at, self.zone),
                quest_expiration_date: date_time(self.expires_at, self.zone),
                quest_hash: self.hash.0,
                quest_group: self.asset.map_or(GROUP_CHARACTER, |asset| asset.group),
            },
        }
    }
}

/// The entry of an accepted quest. A quest without a NetGUID is a fault of the instance: it keeps its place,
/// because the other records name places.
fn accepted_status(
    quest: &AcceptedQuest,
    assets: &QuestAssets,
    zone: ServerZone,
) -> QuestStatusCpp {
    let asset = assets.known.get(&quest.quest).copied();
    if asset.is_none() {
        tracing::error!(
            quest_id = quest.quest.0,
            "accepted quest without a network id"
        );
    }
    Entry {
        asset,
        completed: 0,
        tasks: quest.tasks,
        accepted_at: quest.accepted_at,
        completed_at: None,
        count: quest.count(),
        repeatable_at: None,
        expires_at: quest.expires_at,
        hash: quest.hash.current.unwrap_or(quest.hash.stored),
        zone,
    }
    .status()
}

/// The entry of a finished quest; `None` for one that is not sent: a quest that may come again at once, and
/// one this build does not have, which the client could not load.
fn completed_status(
    quest: &CompletedQuest,
    assets: &QuestAssets,
    zone: ServerZone,
) -> Option<QuestStatusCpp> {
    let asset = *assets
        .known
        .get(&quest.quest)
        .filter(|asset| !asset.is_repeatable)?;
    let entry = Entry {
        asset: Some(asset),
        completed: COMPLETED,
        tasks: [0; ro_db::QUEST_COUNTERS],
        accepted_at: quest.accepted_at,
        completed_at: Some(quest.completed_at),
        count: quest.count,
        repeatable_at: quest.repeatable_at,
        expires_at: None,
        hash: quest.hash.current?,
        zone,
    };
    Some(entry.status())
}

/// `Index` of the records that name a place in the client's list.
fn place(index: usize) -> i32 {
    i32::try_from(index).unwrap_or(i32::MAX)
}

impl Player {
    /// `UpdateAcceptedCompletedQuests(AcceptedQuests, CompletedQuests)`: both lists of the log, the accepted
    /// one in the order whose places the other records name.
    pub fn quest_lists(&self, assets: &QuestAssets) -> pawn::UpdateAcceptedCompletedQuestsParams {
        let accepted: Vec<QuestStatusCpp> = self
            .quests
            .accepted()
            .iter()
            .map(|quest| accepted_status(quest, assets, self.server_zone))
            .collect();
        let room = MAXIMUM_LISTED.saturating_sub(accepted.len());
        pawn::UpdateAcceptedCompletedQuestsParams {
            accepted_quests: Some(accepted),
            completed_quests: Some(self.finished_quests(assets, room)),
        }
    }

    /// The finished quests as the client is told them, at most `room`, the newest where there are more. A
    /// quest whose repeat time has passed is left out: the client then offers it again.
    fn finished_quests(&self, assets: &QuestAssets, room: usize) -> Vec<QuestStatusCpp> {
        let log = &self.quests;
        let mut completed: Vec<(Timestamp, QuestStatusCpp)> = log
            .completed()
            .filter(|quest| !log.is_open_again(quest.quest))
            .filter_map(|quest| {
                Some((
                    quest.completed_at,
                    completed_status(quest, assets, self.server_zone)?,
                ))
            })
            .collect();
        if completed.len() > room {
            tracing::warn!(
                character_id = self.character.0,
                finished = completed.len(),
                sent = room,
                "more finished quests than one record holds; the oldest are not sent"
            );
            completed.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
            completed.truncate(room);
        }
        completed.into_iter().map(|(_, status)| status).collect()
    }

    /// `UpdateCompletedQuestInfo(CompletedQuestsData)`: the finished quests alone, when only they changed.
    /// The record is unreliable; a lost one is made good by the next list.
    pub fn quest_completed_list(
        &self,
        assets: &QuestAssets,
    ) -> pawn::UpdateCompletedQuestInfoParams {
        pawn::UpdateCompletedQuestInfoParams {
            completed_quests_data: Some(self.finished_quests(assets, MAXIMUM_LISTED)),
        }
    }

    /// The place of the accepted quest `quest` and its entry.
    fn accepted_entry(
        &self,
        quest: QuestId,
        assets: &QuestAssets,
    ) -> Option<(i32, QuestStatusCpp)> {
        let index = self.quests.index_of(quest)?;
        let accepted = self.quests.accepted().get(index)?;
        Some((
            place(index),
            accepted_status(accepted, assets, self.server_zone),
        ))
    }

    /// `SendClinetUpdateQuestTask(Index, UpdsteQuests)` after a kill that counted for `quest`; `None` when it
    /// is not accepted.
    pub fn quest_task_updated(
        &self,
        quest: QuestId,
        assets: &QuestAssets,
    ) -> Option<pawn::SendClinetUpdateQuestTaskParams> {
        let (index, status) = self.accepted_entry(quest, assets)?;
        Some(pawn::SendClinetUpdateQuestTaskParams {
            index: Some(index),
            updste_quests: Some(status),
        })
    }

    /// `ClinetUpdateAcceptedQuest(Index, NewQuestDurum)` after a change of `quest` without a kill; `None` when
    /// it is not accepted.
    pub fn quest_entry_changed(
        &self,
        quest: QuestId,
        assets: &QuestAssets,
    ) -> Option<pawn::ClinetUpdateAcceptedQuestParams> {
        let (index, status) = self.accepted_entry(quest, assets)?;
        Some(pawn::ClinetUpdateAcceptedQuestParams {
            index: Some(index),
            new_quest_durum: Some(status),
        })
    }

    /// `ClinetNewAcceptQuest(NewQuestDurum)` for the accepted quest `quest`; `None` when it is not accepted.
    pub fn quest_accepted(
        &self,
        quest: QuestId,
        assets: &QuestAssets,
    ) -> Option<pawn::ClinetNewAcceptQuestParams> {
        let accepted = self.quests.get(quest)?;
        Some(pawn::ClinetNewAcceptQuestParams {
            new_quest_durum: Some(accepted_status(accepted, assets, self.server_zone)),
        })
    }

    /// `ClinetGiveQuest(Index)`: `index` is the place the quest had before it was given up.
    pub fn quest_given_up(&self, index: usize) -> pawn::ClinetGiveQuestParams {
        pawn::ClinetGiveQuestParams {
            index: Some(place(index)),
        }
    }

    /// `ClinetCoplateAcceptQuest(Index)`: the quest at that place of the accepted list is finished. The client
    /// moves it to its finished ones and works out the dates itself; the official server sends no list with it
    /// (`docs/phase-5/re-turn-in-answers.md`).
    pub fn quest_accept_completed(&self, index: usize) -> pawn::ClinetCoplateAcceptQuestParams {
        pawn::ClinetCoplateAcceptQuestParams {
            index: Some(place(index)),
        }
    }

    /// `InventoryFullError(whyFull?)` with the text of a delivery that needs more free slots.
    pub fn quest_bag_full(&self, text: &str) -> pawn::InventoryFullErrorParams {
        pawn::InventoryFullErrorParams {
            why_full: Some(FString::new(text)),
        }
    }

    /// `Client_CanSpinRandomDynamicQuestStatus(QuestSystemType, bIsSuccess)`: whether the wheel opens.
    pub fn wheel_status(
        &self,
        system: EQuestSystemType,
        may_spin: bool,
    ) -> pc::ClientCanSpinRandomDynamicQuestStatusParams {
        pc::ClientCanSpinRandomDynamicQuestStatusParams {
            quest_system_type: Some(system),
            b_is_success: may_spin,
        }
    }

    /// `Client_GetRandomDynamicQuestRequest(bIsParty, QuestSystemType, QuestAssetPtr)`: the quest the wheel
    /// gave. The client adds it to its list itself, so no record of an accept goes with it. `None` for a
    /// quest without a network id.
    pub fn wheel_quest(
        &self,
        quest: QuestId,
        is_party: bool,
        assets: &QuestAssets,
    ) -> Option<pc::ClientGetRandomDynamicQuestRequestParams> {
        Some(pc::ClientGetRandomDynamicQuestRequestParams {
            b_is_party: is_party,
            quest_system_type: Some(EQuestSystemType::DynamicWheelQuest),
            quest_asset_ptr: Some(assets.reference(quest)?),
        })
    }

    /// `RandomizeQuestAccept_Client(QuestAssetData)`. **Nothing sends it:** it belongs to the pool of random
    /// quests, which is off in every quest of the build (`docs/phase-5/re-quests.md`, Q5).
    pub fn random_pool_quest(
        &self,
        quest: QuestId,
        assets: &QuestAssets,
    ) -> Option<pawn::RandomizeQuestAcceptClientParams> {
        Some(pawn::RandomizeQuestAcceptClientParams {
            quest_asset_data: Some(assets.reference(quest)?),
        })
    }

    /// The official line about a refused turn-in, red in the combat log: `AddInfoLogWindow`.
    pub fn quest_refused_line(&self, line: &OfficialLine) -> pawn::AddInfoLogWindowParams {
        pawn::AddInfoLogWindowParams {
            log_string: Some(SourceText::literal(line.key, line.text)),
            log_color: Some(REFUSED_COLOR),
        }
    }

    /// A line for this player alone, from a quest script or about a turn-in: `Client_ReceiveSystemMessage` with the type 6 (`Status`) the official bodies
    /// use for a notice to one player.
    pub fn quest_script_line(&self, text: &str) -> social::ClientReceiveSystemMessageParams {
        social::ClientReceiveSystemMessageParams {
            system_message_type: Some(MmoESystemMessageType::Status),
            message: Some(FString::new(text)),
        }
    }
}
