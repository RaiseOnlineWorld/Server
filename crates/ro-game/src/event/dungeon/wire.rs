//! The dungeon records of a player (Phase 7 Tasks 10 and 11a): what the client asks for ([`DungeonRpc`]) and
//! what it is told ([`DungeonCall`], [`DungeonLine`]).
//!
//! | Client call | Served as |
//! |---|---|
//! | `ServerGetDungoenRemainingEntrance` | the entries left, `ClientGetDungoenRemainingEntrance` |
//! | `Server_RegisterIntoDungeonMap` | the entry of the player or its party. `PlayersCounter` is the client's own count and is not read |
//! | `ServerGroupDungeonPoolReg` | into the pool; a second call for the same dungeon leaves it (`guessed`: the client has no call to leave) |
//! | `ServerResetGroupDungeon` | the party's old room is closed, when nobody is in it |
//! | `Server_Dungeon_Reset_Item` | refused: which item it takes is not known (RE 7-06) |
//! | `reducePlayerHak` | nothing: the client sends it at every zone entry, and the server counts itself (RE 7-08) |
//! | `ServerRecvObjeTrigger` | the use of a world object ([`super::objects`]) |

use std::collections::BTreeSet;

use ro_protocol::FString;
use ro_protocol::enums::{EDungeonDifficulty, EDungeonType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::BeaconRegisterEventUser;
use ro_protocol::ue::ObjectRef;
use ro_util::{CharacterId, ZoneId};

use super::entry::{DungeonRefusal, EntryRefusal};
use super::port::RosterMember;

/// A dungeon request of a player's client. The numbers are the client's: nothing is checked yet.
#[derive(Debug, Clone, PartialEq)]
pub enum DungeonRpc {
    /// How many entries are left?
    Remaining {
        /// `dungeonPort`: the dungeon's zone number.
        zone: ZoneId,
    },
    /// Enter now.
    Register {
        /// The dungeon.
        zone: ZoneId,
        /// Alone, as a party, as a clan.
        kind: EDungeonType,
        /// The difficulty.
        difficulty: EDungeonDifficulty,
    },
    /// Wait for a group.
    Pool {
        /// The dungeon.
        zone: ZoneId,
        /// The difficulty.
        difficulty: EDungeonDifficulty,
    },
    /// Close the party's old room.
    Reset,
    /// Take an item to get an entry back.
    ResetByItem,
    /// The client counted an entry itself.
    CountedEntry,
    /// The player used a world object.
    UseObject(ObjectRef),
}

/// The dungeon calls of the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DungeonRpcName {
    /// `ServerGetDungoenRemainingEntrance`.
    Remaining,
    /// `Server_RegisterIntoDungeonMap`.
    Register,
    /// `ServerGroupDungeonPoolReg`.
    Pool,
    /// `ServerResetGroupDungeon`.
    Reset,
    /// `Server_Dungeon_Reset_Item`.
    ResetByItem,
    /// `reducePlayerHak`.
    CountedEntry,
    /// `ServerRecvObjeTrigger`.
    UseObject,
}

/// The dungeon call `name` of `class`, if it is one.
pub fn rpc_name(class: &str, name: &str) -> Option<DungeonRpcName> {
    let calls = [
        (
            pawn::ServerGetDungoenRemainingEntranceParams::CLASS,
            pawn::ServerGetDungoenRemainingEntranceParams::NAME,
            DungeonRpcName::Remaining,
        ),
        (
            pawn::ServerRegisterIntoDungeonMapParams::CLASS,
            pawn::ServerRegisterIntoDungeonMapParams::NAME,
            DungeonRpcName::Register,
        ),
        (
            pawn::ServerGroupDungeonPoolRegParams::CLASS,
            pawn::ServerGroupDungeonPoolRegParams::NAME,
            DungeonRpcName::Pool,
        ),
        (
            pawn::ServerResetGroupDungeonParams::CLASS,
            pawn::ServerResetGroupDungeonParams::NAME,
            DungeonRpcName::Reset,
        ),
        (
            pawn::ServerDungeonResetItemParams::CLASS,
            pawn::ServerDungeonResetItemParams::NAME,
            DungeonRpcName::ResetByItem,
        ),
        (
            pc::ReducePlayerHakParams::CLASS,
            pc::ReducePlayerHakParams::NAME,
            DungeonRpcName::CountedEntry,
        ),
        (
            pc::ServerRecvObjeTriggerParams::CLASS,
            pc::ServerRecvObjeTriggerParams::NAME,
            DungeonRpcName::UseObject,
        ),
    ];
    calls
        .into_iter()
        .find(|(c, n, _)| *c == class && *n == name)
        .map(|(_, _, call)| call)
}

/// A dungeon record of the server.
#[derive(Debug, Clone, PartialEq)]
pub enum DungeonCall {
    /// `ClientGetDungoenRemainingEntrance`, on the pawn.
    Remaining(pawn::ClientGetDungoenRemainingEntranceParams),
    /// `ClientGroupDungeonPoolNotify`, on the PlayerState.
    Pool(ps::ClientGroupDungeonPoolNotifyParams),
    /// `ClientZehirNotify`, on the PlayerState: the countdown of the swamp's poison.
    Poison(ps::ClientZehirNotifyParams),
    /// `FireTheLight`, on the PlayerState: the swamp's light effect.
    Light,
    /// `UpdateSwampBigMap`, on the PlayerState: a source of the swamp is defeated.
    SourceDefeated(ps::UpdateSwampBigMapParams),
    /// `kalebWidget`, on the PlayerState: the window that waits until everybody has loaded. The client counts 60
    /// seconds down in it.
    Loading(Box<ps::KalebWidgetParams>),
    /// `kalebWidgetRemove`, on the PlayerState: the window closes.
    Loaded,
}

impl DungeonCall {
    /// The function name, for the log.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Remaining(_) => pawn::ClientGetDungoenRemainingEntranceParams::NAME,
            Self::Pool(_) => ps::ClientGroupDungeonPoolNotifyParams::NAME,
            Self::Poison(_) => ps::ClientZehirNotifyParams::NAME,
            Self::Light => ps::FireTheLightParams::NAME,
            Self::SourceDefeated(_) => ps::UpdateSwampBigMapParams::NAME,
            Self::Loading(_) => ps::KalebWidgetParams::NAME,
            Self::Loaded => ps::KalebWidgetRemoveParams::NAME,
        }
    }

    /// The entries left: `(is it a dungeon, how many)`.
    pub fn remaining((can_open, remaining): (bool, u32)) -> Self {
        Self::Remaining(pawn::ClientGetDungoenRemainingEntranceParams {
            can_open,
            remaining: Some(wire_count(remaining)),
        })
    }

    /// The state of the pool.
    pub fn pool(current: u32, maximum: u32, difficulty: EDungeonDifficulty) -> Self {
        Self::Pool(ps::ClientGroupDungeonPoolNotifyParams {
            cuurent_count: Some(wire_count(current)),
            max_count: Some(wire_count(maximum)),
            dungeon_difficulty: Some(difficulty),
        })
    }

    /// The poison countdown opens or closes.
    pub fn poison(open: bool) -> Self {
        Self::Poison(ps::ClientZehirNotifyParams { open })
    }

    /// The window that waits for `roster`; `present` = who has loaded. `level_name` is the last part of the level's
    /// path, by which the client finds the text.
    pub fn loading(
        roster: &[RosterMember],
        present: &BTreeSet<CharacterId>,
        difficulty: EDungeonDifficulty,
        level_name: &str,
    ) -> Self {
        let users = roster.iter().map(|member| BeaconRegisterEventUser {
            zone_id: i32::from(present.contains(&member.character)),
            player_id: i32::try_from(member.character.0).unwrap_or(0),
            clan_id: 0,
            party_id: 0,
            player_class: member.class,
            player_race: member.race,
            player_nation: member.nation,
            player_level: wire_count(member.level),
            pv_p_gold: FString::new(""),
            team_number: 0,
            monthly_battel_point: 0,
            player_name: FString::new(&member.name),
            clan_name: FString::new(member.clan.as_deref().unwrap_or_default()),
            rank_icon_index: 0,
            accept_un_blanced_party: false,
            gear_score: 0,
            str: 0,
            not_joining_reason: FString::new(""),
        });
        Self::Loading(Box::new(ps::KalebWidgetParams {
            registered_users: Some(users.collect()),
            difficality: Some(difficulty),
            zone_name_packet: Some(FString::new(level_name)),
        }))
    }

    /// The source `slot` is defeated.
    pub fn source_defeated(slot: &str) -> Self {
        Self::SourceDefeated(ps::UpdateSwampBigMapParams {
            slot_name: Some(FString::new(slot)),
        })
    }
}

fn wire_count(count: u32) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// A chat line about a dungeon. The texts are our own (`guessed`: no official refusal is known).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DungeonLine {
    /// The entry is refused.
    Refused(DungeonRefusal),
    /// A party enters by its leader.
    NotLeader,
    /// The player is in no party.
    NoParty,
    /// A request of the player is under way.
    Busy,
    /// Nobody could be moved, or the database failed: nothing was taken.
    Failed,
    /// There is no old room to close.
    NothingToReset,
    /// Somebody of the group is inside, or may still come back.
    GroupInside,
    /// The old room is closed.
    Reset,
    /// The clan has a room already.
    ClanRoomOpen,
    /// The clan has no open room.
    NoClanRoom,
    /// Only the leader of a clan opens its room.
    NotClanLeader,
    /// The item that gives an entry back is not known.
    NoResetItem,
    /// The player waits in the pool.
    PoolJoined,
    /// The player, or its party, waits no more.
    PoolLeft,
    /// The player is no longer of the group: it goes home in so many seconds.
    GoesHome(u64),
    /// The dungeon is done; it closes in so many seconds.
    Finished(u64),
}

impl DungeonLine {
    /// The text and whether it is good news. `me` is the reader: a refusal names another member as one of
    /// the group.
    pub fn text(self, me: CharacterId) -> (String, bool) {
        let text = |text: &str| (text.to_owned(), false);
        match self {
            Self::Refused(refusal) => (refusal_text(refusal, me), false),
            Self::NotLeader => text("Only the party leader can do that."),
            Self::NoParty => text("You are not in a party."),
            Self::Busy => text("Please wait: your last request is being processed."),
            Self::Failed => text("The dungeon could not be entered. Nothing was taken."),
            Self::NothingToReset => text("Your party has no dungeon to reset."),
            Self::GroupInside => text("The dungeon cannot be reset while a member is inside."),
            Self::Reset => ("The dungeon was reset.".to_owned(), true),
            Self::ClanRoomOpen => text("The dungeon of your clan is open already."),
            Self::NoClanRoom => text("The dungeon of your clan is not open."),
            Self::NotClanLeader => text("Only the clan leader can open a clan dungeon."),
            Self::NoResetItem => text("Dungeon entries cannot be reset with an item."),
            Self::PoolJoined => ("You are waiting for a dungeon group.".to_owned(), true),
            Self::PoolLeft => text("You are no longer waiting for a dungeon group."),
            Self::GoesHome(seconds) => (
                format!(
                    "You are no longer in the group and will leave the dungeon in {seconds} seconds."
                ),
                false,
            ),
            Self::Finished(seconds) => (
                format!("The dungeon is completed. It closes in {seconds} seconds."),
                true,
            ),
        }
    }
}

fn refusal_text(refusal: DungeonRefusal, me: CharacterId) -> String {
    match refusal {
        DungeonRefusal::Closed | DungeonRefusal::KeyUnknown => {
            "This dungeon is not open yet.".to_owned()
        }
        DungeonRefusal::Difficulty => "This difficulty is not available.".to_owned(),
        DungeonRefusal::Kind => "This dungeon cannot be entered this way.".to_owned(),
        DungeonRefusal::TooMany(most) => {
            format!("At most {most} players can enter this dungeon.")
        }
        DungeonRefusal::TooFew(least) => {
            format!("At least {least} players are needed for this dungeon.")
        }
        DungeonRefusal::Member { character, why } => {
            let own = character == me;
            let who = if own { "You" } else { "A member of your party" };
            let (are, have) = if own { ("are", "have") } else { ("is", "has") };
            match why {
                EntryRefusal::Offline => format!("{who} {are} not in the game."),
                EntryRefusal::Punished => format!("{who} {are} punished and cannot enter."),
                EntryRefusal::Level => format!("{who} {have} not the level for this dungeon."),
                EntryRefusal::Dead => format!("{who} {are} dead."),
                EntryRefusal::Trading => format!("{who} {are} trading."),
                EntryRefusal::Duel => format!("{who} {are} in a duel."),
                EntryRefusal::Room => format!("{who} {are} already in a dungeon or an event."),
                EntryRefusal::Registered => format!("{who} {are} registered elsewhere."),
                EntryRefusal::NoEntries => format!("{who} {have} no entry left today."),
                EntryRefusal::NoKey => format!("{who} {have} no key for this dungeon."),
                // Our words (guessed): no official text of the refusal is known.
                EntryRefusal::NoPremium => format!("{who} {have} no premium for the clan boss."),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use ro_content::{Nation, PlayerClass, Race};

    fn member(number: i64, name: &str, clan: Option<&str>) -> RosterMember {
        RosterMember {
            character: CharacterId(number),
            name: name.to_owned(),
            level: 82,
            class: PlayerClass::LunaskarPriest,
            race: Race::try_from(12_u8).unwrap(),
            nation: Nation::Karus,
            clan: clan.map(str::to_owned),
        }
    }

    /// The window lists everybody the room was opened for, in the order of the roster, and marks who has loaded
    /// (`ZoneID` 1 = `Ready`); the members the window does not read are empty (K85).
    #[test]
    fn widget_lists_the_registered_users() {
        let roster = [
            member(7, "First", Some("Clan")),
            member(3, "Second", None),
            member(9, "Third", None),
        ];
        let present = BTreeSet::from([CharacterId(7), CharacterId(9)]);
        let DungeonCall::Loading(window) = DungeonCall::loading(
            &roster,
            &present,
            EDungeonDifficulty::Hard,
            "L_KalebDungeon",
        ) else {
            panic!("the window")
        };
        assert_eq!(window.difficality, Some(EDungeonDifficulty::Hard));
        assert_eq!(
            window
                .zone_name_packet
                .as_ref()
                .map(|name| name.to_text().unwrap()),
            Some("L_KalebDungeon".to_owned())
        );
        let users = window.registered_users.unwrap();
        let shown: Vec<(i32, i32, String, String, i32)> = users
            .iter()
            .map(|user| {
                (
                    user.player_id,
                    user.zone_id,
                    user.player_name.to_text().unwrap(),
                    user.clan_name.to_text().unwrap(),
                    user.player_level,
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                (7, 1, "First".to_owned(), "Clan".to_owned(), 82),
                (3, 0, "Second".to_owned(), String::new(), 82),
                (9, 1, "Third".to_owned(), String::new(), 82),
            ]
        );
        let first = &users[0];
        assert_eq!(first.player_class, PlayerClass::LunaskarPriest);
        assert_eq!(first.player_nation, Nation::Karus);
        assert_eq!((first.clan_id, first.party_id, first.gear_score), (0, 0, 0));
        assert_eq!(DungeonCall::Loaded.name(), "kalebWidgetRemove");
    }
}
