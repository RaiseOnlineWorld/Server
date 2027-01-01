//! The character services (Phase 4 Task 34, K206 (3), K208; `docs/phase-4/re-character-services.md`,
//! "Client evidence of the results"): a new name, nation, race (the client's "gender") and job, the
//! premium coupon, and the requests that are only refused so far.
//!
//! **What pays.** The scroll of the service leaves the inventory through [`crate::item::txn`], and the
//! character changes in the same database transaction ([`ro_db::ServiceChange`]). Memory follows after
//! the commit, then the client gets the result. A job change is free (K208): its transaction carries the
//! change alone, so it has the same lock, commit and unknown-outcome rules.
//!
//! | Service | Pays | Checks, in order |
//! |---|---|---|
//! | name | 810410200 | length, characters, the same name, the scroll; the database refuses a name in use |
//! | nation | 810410500 | the same nation, the scroll, worn equipment, a counterpart; the whole account moves (K163) |
//! | race | 810411700 | the same race, the nation, the job, the scroll, worn equipment |
//! | job | nothing | the class is one the client's job buttons lead to, another job, the wait, the level |
//! | coupon | the coupon | one of the four coupons, held in the named slot |
//! | skill recovery | 389046000 | the scroll, a skill of the other nation to move (Phase 5 Task 16, K232 (1)) |
//! | battle points | gold (K220 (1)) | one of the three packages, for oneself, no battle points held, the gold |
//!
//! **After a nation change** (K411 (12), (13); F 31136, 2026-11-18) the account's characters that stand on a map of
//! the nation they left go to Dorion in the same transaction, and the server ends the player's session
//! [`NATION_CHANGE_SESSION_END`] after the result. **After a race change** (the client's "gender", K411 (14);
//! F 31017, F 17293) the look is the default one ([`ro_content::creation::default_appearance`]).
//!
//! The codes with a text are the client's; the order of the checks and the codes without a text are ours
//! (`guessed`, `docs/phase-3/guessed-values.md`, rows "P4 T34"). The client's refusals "quit your clan"
//! and "cancel quests" wait for those systems (gap list).

pub mod codes;
pub mod job;
pub mod plan;
pub mod records;

use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_util::{Gold, ItemId};

use crate::gm::character::Identity;

/// What a player reads who uses the Export Character Scroll in the game. Ours. No window of the client is known for
/// our transfer, so the page of the account is the only way (`docs/phase-8/character-transfer.md`).
pub const TRANSFER_LINE: &str = "Characters are given to another account on the account page, under Transfer. Keep the scroll in the bag of the character that leaves.";
use ro_content::{Nation, PremiumKind};
use ro_util::ZoneId;

/// "Character Name Change": pays for a new name.
pub const NAME_SCROLL: ItemId = ItemId(810_410_200);
/// "Faction Change Scroll": pays for a new nation.
pub const NATION_SCROLL: ItemId = ItemId(810_410_500);
/// "Skill Recovery Scroll" ("Recovers unlocked skills from other nation."): moves the quest skills to the
/// present nation.
pub const SKILL_SCROLL: ItemId = ItemId(389_046_000);
/// "Gender Change": pays for a new race.
pub const RACE_SCROLL: ItemId = ItemId(810_411_700);

/// The maps of each nation: its kingdom and its castle (`content.zone_definition`). Lunaskar Kingdom 2000 and Haddar
/// Lighlands 3000 are Karus's, Protean Kingdom 1000 and Hagard Castle 4000 El Morad's: every gate of every level to
/// Haddar is Karus's and to Hagard El Morad's (`docs/tools/level-data-17.0.0.md`, the user 2026-12-23). The forum
/// research reads F 31136 as "Lunaskar Kingdom, Hagard / Protean Kingdom, Haddar"; the gate table wins.
pub static NATION_MAPS: [(Nation, [ZoneId; 2]); 2] = [
    (Nation::Karus, [ZoneId(2000), ZoneId(3000)]),
    (Nation::Elmorad, [ZoneId(1000), ZoneId(4000)]),
];

/// Where a nation change puts the account's characters that stand on a map of the nation they leave: Dorion
/// (`content.zone_definition` 7000; K411 (12): the official server refuses the change until they are there, F 31136).
pub const NATION_CHANGE_EXIT: ZoneId = ZoneId(7000);

/// How long after a nation change's result the server ends the player's session (K411 (13), F 31136: "the game
/// disconnects the player"). `guessed`: no recording shows the wait; a few seconds let the client show its result.
pub const NATION_CHANGE_SESSION_END: std::time::Duration = std::time::Duration::from_secs(5);

/// The maps of `nation` ([`NATION_MAPS`]); none for a nation that is no player's.
pub fn maps_of(nation: Nation) -> &'static [ZoneId] {
    match NATION_MAPS.iter().find(|(of, _)| *of == nation) {
        Some((_, maps)) => maps,
        None => &[],
    }
}

/// A request of the character services, decoded where it arrives. An absent enum parameter is its value
/// 0 (the engine does not send a zero parameter).
#[derive(Debug, Clone, PartialEq)]
pub enum CharacterRequest {
    /// `Server_CharacterNameChangeRequest`; `None` for text that is not valid.
    Name(Option<String>),
    /// `Server_CharacterNationChangeRequest`.
    Nation(social::ServerCharacterNationChangeRequestParams),
    /// `Server_CharacterRaceChangeRequest`.
    Race(social::ServerCharacterRaceChangeRequestParams),
    /// `JobChangeRequest`: the job button, 1 to 4.
    JobIndex(i32),
    /// `Server_CharacterJobChangeRequest`.
    JobClass(social::ServerCharacterJobChangeRequestParams),
    /// `Server_CharacterSkillTransferRequest()`: the OK of the client's dialog 31, its only sender. It names
    /// nothing, so the server looks for the scroll.
    SkillTransfer,
    /// `Server_BuyBattlePoints`.
    BuyBattlePoints {
        /// The package, named by its battle points.
        package: i32,
        /// The player they are for; the client's window names none.
        target: Option<ObjectRef>,
    },
    /// `Server_ExchangePremiumCoupon`.
    Coupon(pc::ServerExchangePremiumCouponParams),
    /// `Server_ReloadPremiumFromDB`: a player's pawn.
    ReloadPremium(Option<ObjectRef>),
}

/// A service whose transaction waits or was carried out: what the instance does after the commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharacterService {
    /// The new name and the slot its scroll left.
    Name {
        /// The name.
        to: String,
        /// The scroll's slot.
        used: i32,
        /// The database refused the name as taken.
        taken: bool,
    },
    /// The new nation, with the race and class it brings.
    Nation {
        /// The identity.
        to: Identity,
        /// The scroll's slot.
        used: i32,
        /// The database refused it: another character of the account has an unfinished quest (K252 (2)).
        account_quests: bool,
    },
    /// The new race.
    Race {
        /// The identity.
        to: Identity,
        /// The scroll's slot.
        used: i32,
    },
    /// The new class, with its race.
    Job {
        /// The identity.
        to: Identity,
    },
    /// The quest skills of the other nation moved to the present one.
    SkillTransfer {
        /// How many.
        moved: usize,
    },
    /// More time of a premium.
    Coupon {
        /// The premium.
        kind: PremiumKind,
        /// The time it gives.
        seconds: i64,
        /// The second the end counts from, as the stored rows were computed.
        now_s: i64,
    },
    /// Battle points for gold (K220 (1)).
    BattlePoints {
        /// How many.
        points: i64,
        /// Their price.
        cost: Gold,
        /// The carried-gold cap, for the gold record.
        cap: Gold,
    },
}

impl CharacterService {
    /// The service after its transaction failed with `failure`.
    #[must_use]
    pub fn after(mut self, failure: crate::item::ItemTxnFailure) -> Self {
        use crate::item::ItemTxnFailure;
        match &mut self {
            Self::Name { taken, .. } => *taken = failure == ItemTxnFailure::NameTaken,
            Self::Nation { account_quests, .. } => {
                *account_quests = failure == ItemTxnFailure::AccountQuests;
            }
            _ => {}
        }
        self
    }
}
