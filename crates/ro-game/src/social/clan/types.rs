//! What is asked of the clans' owner, what it answers, and the numbers it goes by.

use std::sync::Arc;

use jiff::SignedDuration;
use ro_content::{ClanCostVersion, CountKey, MechanicSettings, PercentKey};
use ro_db::clan::{ClanAuthority, ClanCurrency, ClanState, Recruitment};
use ro_protocol::enums::EExternalBonusTypes;
use ro_protocol::facts;
use ro_util::{CharacterId, ClanId, ItemId, ItemSerial};

use crate::item::{ItemInstance, SlotRef};
use crate::player::points::PointCalendar;
use crate::player::stats::RunningBonus;
use crate::server_zone::ServerZone;
use crate::social::Group;

/// The numbers of Clan Premium (F 31205, K227 (2)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PremiumRules {
    /// Rise Cash out of the clan's balance: 10,000.
    pub cash: i64,
    /// How long one purchase lasts: 30 days.
    pub time: SignedDuration,
    /// Experience of a kill: 20 %.
    pub experience_percent: u16,
    /// Gold of a box: 5 %.
    pub gold_percent: u16,
    /// Battle points for a rewarded kill: 5.
    pub battle_points: i32,
}

/// The numbers of the Clan Bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankRules {
    /// The lowest grade of a clan that may put items in: 3 (K227 (2)).
    pub grade: i16,
    /// Its slots: 160, 5 pages of 32 (PN 17.0.0, picture 71), never more than `CLAN_BANK_CONTAINER` holds.
    pub slots: i32,
    /// The most coins it holds: 2,100,000,000, as the personal bank (guessed).
    pub coins_max: i64,
    /// How long a member may use it: 2 minutes (guessed; question 4 of `official-schema-check.md`).
    pub session: SignedDuration,
}

/// Seconds of an hour.
const SECONDS_PER_HOUR: i64 = 3600;

/// The numbers of the clans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClanRules {
    /// Gold for a new clan: 1,000,000 (client text C1).
    pub create_cost: i64,
    /// Shortest name in letters: 3 (C2).
    pub name_min: usize,
    /// Longest name in letters: 21 (C2).
    pub name_max: usize,
    /// `EClanTypeFlag` of a new clan: 0, None (guessed).
    pub start_flag: i16,
    /// Grade of a new clan: 0, before the first Main Hall (guessed).
    pub start_grade: i16,
    /// Members of a clan without a Main Hall: 30 (PN 5.0.4).
    pub member_limit: i64,
    /// Assistants of a clan: 3 (`ClansDataStruct` of the client has three).
    pub assistant_limit: i64,
    /// How long an invitation can be accepted: 30 seconds (guessed).
    pub invite_lifetime: SignedDuration,
    /// Open applications a clan keeps: 100 (guessed; ours, so that nobody fills the memory).
    pub application_limit: usize,
    /// Letters of a notice or a description: 500 (guessed).
    pub text_max: usize,
    /// Percent of its donations a removed member gets back: 50 (K227 (1)).
    pub refund_percent: i64,
    /// The month of the action points a refund belongs to.
    pub calendar: PointCalendar,
    /// Which official price list the buildings follow: Aarvad (K227 (3)). It counts for what is started
    /// from then on.
    pub cost_version: ClanCostVersion,
    /// Blueprint, which some levels ask for beside their materials (F 31129).
    pub blueprint: ItemId,
    /// Rise Cash of the clan for one: 1,000 (PN 17.0.0, picture 72).
    pub blueprint_cash: i64,
    /// The most percent of its whole time all speed-ups together may take off a construction: 50 (guessed,
    /// K242 (2); no source names it).
    pub speed_up_percent: i64,
    /// The kinds of material a clan stores before its Warehouse has a level: 6 (official, F 17974, 2023-06-01; K411).
    /// The levels' "Item slot +N" effects are read as the total (guessed): the client holds neither the 6 nor the
    /// +N and shows the `warehouse_slot` count the server sends (RE-2.3, A9), so the rule is the server's: the user
    /// kept this reading (K415 (7), P11-108).
    pub material_places: i64,
    /// How long a bonus lasts: 10,800 s (recorded clan socket).
    pub bonus_time: SignedDuration,
    /// How long after its activation it can be activated again: 86,400 s (the same).
    pub bonus_wait: SignedDuration,
    /// How often before a repair: 3 (the same).
    pub bonus_uses: i32,
    /// How many activated bonuses of a clan run at once: [`ACTIVE_BONUS_MAX`] (`guessed`, RE-2.5, K412).
    pub bonus_active_max: usize,
    /// Clan Premium.
    pub premium: PremiumRules,
    /// The Clan Bank.
    pub bank: BankRules,
    /// The item that is used up for another name; `None`: nobody can change it with an item.
    pub rename_item: Option<ItemId>,
    /// Rise Cash of the clan for another name without the item: 2,750 (official forum guide, K392).
    pub rename_cash: i64,
    /// How long after its purchase a new name shows: 15 minutes (official 15 to 20, the exact delay guessed;
    /// the setting `social.clan_rename_delay_s`).
    pub rename_delay: SignedDuration,
    /// Rise Cash of the clan for the move of the whole clan to the other nation: 38,000 (official window picture,
    /// F 18278; K411).
    pub nation_cash: i64,
    /// How long the member accounts cannot log in after that move: 10 minutes (official forum guide).
    pub nation_pause: SignedDuration,
}

/// The most activated building bonuses of a clan that run at the same time: 3 (`guessed`). The only source is a GM's
/// answer on the official forum, F 17332 (2023-03-29): "only 2 or 3 bonuses could be active at once, to be decided";
/// no later word settled it. We take the upper of the two, so no official clan is held to less than it may have had.
/// RE-2.5 (K412) found no such gate in the client: the server enforces it. Buildings whose effect is always on count
/// not, as nobody activates them.
pub const ACTIVE_BONUS_MAX: usize = 3;

/// The pause of the logins after a clan nation change: 10 minutes (official forum guide, K391 (2)).
pub const NATION_PAUSE: SignedDuration = SignedDuration::from_mins(10);

/// The delay before a new clan name shows, unless the setting says another: 15 minutes (official 15 to 20, the exact
/// delay guessed; K392).
pub const RENAME_DELAY: SignedDuration = SignedDuration::from_mins(15);

/// "Clan Name Change Scroll" ("Changes your clan name.", `ITEMEXT_22`; P9-041,
/// `docs/phase-9/re-p9-041-052-053-060.md`): what a clan's new name uses up (K384 (5)).
pub const CLAN_NAME_SCROLL: ItemId = ItemId(810_410_300);

impl Default for ClanRules {
    fn default() -> Self {
        Self {
            create_cost: 1_000_000,
            name_min: 3,
            name_max: 21,
            start_flag: 0,
            start_grade: 0,
            member_limit: 30,
            assistant_limit: 3,
            invite_lifetime: SignedDuration::from_secs(30),
            application_limit: 100,
            text_max: 500,
            refund_percent: 50,
            calendar: PointCalendar::default(),
            cost_version: ClanCostVersion::Aarvad,
            blueprint: ItemId(607_010_000),
            blueprint_cash: 1_000,
            speed_up_percent: 50,
            material_places: 6,
            bonus_time: SignedDuration::from_secs(10_800),
            bonus_wait: SignedDuration::from_secs(86_400),
            bonus_uses: 3,
            bonus_active_max: ACTIVE_BONUS_MAX,
            premium: PremiumRules {
                cash: 10_000,
                time: SignedDuration::from_hours(30 * 24),
                experience_percent: 20,
                gold_percent: 5,
                battle_points: 5,
            },
            bank: BankRules {
                grade: 3,
                slots: 160,
                coins_max: 2_100_000_000,
                session: SignedDuration::from_mins(2),
            },
            rename_item: Some(CLAN_NAME_SCROLL),
            rename_cash: facts::SOCKETIO_CLAN_NAME_CHANGE_PRICE,
            rename_delay: RENAME_DELAY,
            nation_cash: facts::SOCKETIO_CLAN_NATION_CHANGE_PRICE,
            nation_pause: NATION_PAUSE,
        }
    }
}

impl ClanRules {
    /// The rules with the numbers K351 makes settings read from `mechanics` (`content.mechanic_setting`,
    /// migration `content/0900`): the building price list, Clan Premium, the refund and the Clan Bank. The
    /// other numbers keep their defaults. The loader's ranges keep every value inside its field; a value that
    /// still does not fit keeps the default.
    pub fn from_mechanics(mechanics: &MechanicSettings) -> Self {
        let default = Self::default();
        let count = |key| mechanics.count(key);
        let percent = |key, or: u16| u16::try_from(mechanics.percent(key)).unwrap_or(or);
        let cost_version = i16::try_from(count(CountKey::ClanBuildingCostVersion))
            .ok()
            .and_then(ClanCostVersion::from_code)
            .unwrap_or(default.cost_version);
        let premium = PremiumRules {
            cash: count(CountKey::ClanPremiumCash),
            time: SignedDuration::from_secs(
                count(CountKey::ClanPremiumHours).saturating_mul(SECONDS_PER_HOUR),
            ),
            experience_percent: percent(
                PercentKey::ClanPremiumExperiencePercent,
                default.premium.experience_percent,
            ),
            gold_percent: percent(
                PercentKey::ClanPremiumGoldPercent,
                default.premium.gold_percent,
            ),
            battle_points: i32::try_from(count(CountKey::ClanPremiumBattlePoints))
                .unwrap_or(default.premium.battle_points),
        };
        let bank = BankRules {
            grade: i16::try_from(count(CountKey::ClanBankGrade)).unwrap_or(default.bank.grade),
            slots: i32::try_from(count(CountKey::ClanBankSlots)).unwrap_or(default.bank.slots),
            ..default.bank
        };
        Self {
            cost_version,
            refund_percent: i64::from(mechanics.percent(PercentKey::ClanRefundPercent)),
            premium,
            bank,
            // The official zone; the server sets its own ([`Self::in_zone`]).
            calendar: PointCalendar::from_mechanics(mechanics, ServerZone::default()),
            ..default
        }
    }

    /// The rules with the delay `delay` before a new clan name shows (the setting `social.clan_rename_delay_s`).
    #[must_use]
    pub fn with_rename_delay(self, delay: SignedDuration) -> Self {
        Self {
            rename_delay: delay,
            ..self
        }
    }

    /// The rules with the month of the action points in the server's zone `zone` (P9-442).
    #[must_use]
    pub fn in_zone(self, zone: ServerZone) -> Self {
        Self {
            calendar: PointCalendar {
                zone,
                ..self.calendar
            },
            ..self
        }
    }
}

/// The form of a new clan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanDraft {
    /// Its name.
    pub name: String,
    /// The number of its emblem.
    pub symbol: i32,
    /// What it says about itself and who may ask to join.
    pub recruitment: Recruitment,
}

/// A character on its way into a clan, as the server knows it, never as a client says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newcomer {
    /// The character.
    pub character: CharacterId,
    /// Its name.
    pub name: String,
    /// `Nation`.
    pub nation: i32,
    /// `PlayerClass`.
    pub class: i32,
    /// Its level.
    pub level: i32,
    /// Its awake level.
    pub awake_level: i32,
    /// Its battle points.
    pub battle_points: i64,
    /// Those of this month.
    pub battle_points_monthly: i64,
}

/// A member as a request names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberRef {
    /// By its character.
    Id(CharacterId),
    /// By its name, letters in any case.
    Name(String),
}

/// What a character asks of the clans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClanCommand {
    /// The clan as it is now.
    Look(ClanId),
    /// The own clan as it is now.
    Own,
    /// The members of the own clan for the clan window (`ServerGetGuildMemberInfo`); the window of the asker
    /// hears [`super::ClanEvent::Members`].
    Members,
    /// Who hears a line of the character in its clan, or in its clan and the ally's.
    Hearers {
        /// The ally's members too; without an ally there is no such chat.
        with_ally: bool,
    },
    /// Found a clan, for gold.
    Create(ClanDraft),
    /// Invite a player.
    Invite {
        /// Whom.
        to: Box<Newcomer>,
        /// Over the clan socket: the player is asked there too, and not in the zone as well.
        by_socket: bool,
    },
    /// Accept the invitation of this player.
    AcceptInvite(CharacterId),
    /// Refuse the invitation of this player.
    DeclineInvite(CharacterId),
    /// Ask to join a clan.
    Apply {
        /// The clan.
        clan: ClanId,
        /// Who asks: the character itself.
        applicant: Box<Newcomer>,
    },
    /// Accept or refuse an application.
    AnswerApplication {
        /// Who asked.
        who: CharacterId,
        /// Whether it joins.
        accept: bool,
    },
    /// Give something to the own clan; nothing takes it out again.
    Donate {
        /// What.
        currency: ClanCurrency,
        /// How much, above 0.
        amount: i64,
    },
    /// Leave the own clan. The leader cannot.
    Leave,
    /// Remove a member, who gets half of its donations back.
    Kick(MemberRef),
    /// Name another leader.
    SetLeader(MemberRef),
    /// Appoint or dismiss an assistant.
    SetAssistant {
        /// Who.
        who: MemberRef,
        /// Whether it becomes one.
        on: bool,
    },
    /// Write the notice of the day.
    Notice(String),
    /// Change the description and the join rule.
    Recruit(Recruitment),
    /// Give the clan another name, for the clan's Rise Cash (K392); it shows after [`ClanRules::rename_delay`].
    Rename(String),
    /// Give the clan another name, for the item that allows it; it shows after the same delay (guessed).
    RenameWithItem(String),
    /// The clans whose bought name is due; asked by the server ([`super::sweep`]), answered with
    /// [`ClanAnswer::NamesDue`].
    NamesDue,
    /// The bought name of this clan shows now; only the server says so.
    ShowName(ClanId),
    /// Move the whole clan to the other nation with every account of its members (K391 (2)). Only the leader can.
    ChangeNation,
    /// Give building material to the Warehouse; nothing takes it out again but a price.
    DonateMaterial {
        /// The kind.
        item: ItemId,
        /// Pieces, above 0.
        count: u32,
    },
    /// Destroy this material of the Warehouse with all its pieces; nothing comes back (official, F 17974; WP-2.9).
    /// The leader's and the assistants' ([`super::rights::ClanRight::Buildings`]).
    DestroyMaterial(ItemId),
    /// Start the next level of this building.
    Upgrade(i32),
    /// Repair this building.
    Repair(i32),
    /// Activate the bonus of this kind.
    ActivateBonus(EExternalBonusTypes),
    /// Buy blueprints or speed-ups in the clan shop.
    BuyGoods {
        /// Which.
        item: ItemId,
        /// How many.
        count: u32,
    },
    /// Use one speed-up on a running construction.
    UseSpeedUp {
        /// `content.clan_building_type`.
        building: i32,
        /// The speed-up.
        item: ItemId,
    },
    /// Buy a cape.
    BuyCape(i16),
    /// The clans a window asks for.
    List(super::ClanQuery),
    /// The clans the character has asked and waits for.
    Asked,
    /// The open applications to the own clan.
    Applications,
    /// Take back the own application to this clan.
    CancelApplication(ClanId),
    /// Ask the clan of this leader to become an ally.
    AskAlly(CharacterId),
    /// Answer that question.
    AnswerAlly {
        /// The clan that asked.
        parent: ClanId,
        /// Yes or no.
        accept: bool,
    },
    /// End the alliance of the own clan, with this clan when one is named.
    EndAlly(Option<ClanId>),
    /// Buy Clan Premium or make it longer.
    BuyPremium,
    /// Use the Clan Bank, if nobody else does; [`ClanAnswer::Bank`] or [`ClanAnswer::BankInUse`].
    BankOpen,
    /// See the bank the character has open once more; [`ClanAnswer::Bank`].
    BankLook,
    /// Use it no longer.
    BankClose,
    /// The server ends the sessions at the banks whose time is over.
    EndBankSessions,
    /// The server tells the members of each clan whose Clan Premium ended since the last look (P9-417).
    EndPremiums,
    /// Put pieces of a stack into the Clan Bank.
    BankDeposit {
        /// The stack exactly as the bag holds it.
        item: Box<ItemInstance>,
        /// Pieces of it.
        count: u32,
        /// The slot; `None`: where there is room.
        slot: Option<i32>,
    },
    /// Take pieces out of the Clan Bank.
    BankWithdraw {
        /// The slot.
        slot: i32,
        /// The stack that was seen there.
        serial: ItemSerial,
        /// Pieces of it.
        count: u32,
        /// The bag slot the client named (`TargetSlot`), a wish: they go there when it takes them
        /// ([`crate::item::Receive::NewAt`]); `None` when it named none inside the bag.
        into: Option<SlotRef>,
    },
    /// Move a stack inside the Clan Bank; what lies there takes its place.
    BankMove {
        /// The slot.
        slot: i32,
        /// The stack that was seen there.
        serial: ItemSerial,
        /// The other slot.
        to: i32,
    },
    /// Coins into the Clan Bank, or out of it below 0.
    BankCoins(i64),
    /// Which constructions are finished by now; asked by the server ([`super::sweep`]).
    Due,
    /// A construction is finished; only the server says so.
    FinishUpgrade {
        /// The clan.
        clan: ClanId,
        /// The building.
        building: i32,
    },
    /// The character itself changed (another name) or is deleted: its clan is read again.
    ReadAgain,
    /// The character left this clan with a GM's nation change of its account, which the database already wrote
    /// (K306 (4)); only the server says so. Players hear it as a leave.
    LeftWithNation(ClanId),
    /// The player is in a zone and looks like this: the window of the members shows it. Only memory: the
    /// character's own save writes it.
    Seen {
        /// `PlayerClass`.
        class: i32,
        /// Its level.
        level: i32,
        /// Its awake level.
        awake_level: i32,
    },
    /// The player left the zone: that is its last logout, unless it is seen again.
    Gone,
    /// The castle war began (`running`) or ended (Phase 7 Task 23a): while it runs no alliance is formed,
    /// accepted or ended (Phase 6 T13, B-2). A command of the event director; memory only.
    CastleWar {
        /// Whether it runs now.
        running: bool,
    },
    /// End the own clan. Only the leader can.
    Disband,
}

/// What a carried out command answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClanAnswer {
    /// The clan, `None` when there is none.
    Clan(Option<Arc<ClanState>>),
    /// The hearers, the character among them; `None` when it is in no clan or has no ally.
    Hearers(Option<Group>),
    /// It is done.
    Done,
    /// The new clan.
    Founded(ClanId),
    /// The Clan Bank, which the character has open.
    Bank {
        /// The clan with everything in it.
        clan: Arc<ClanState>,
        /// Whether it may take something out.
        can_withdraw: bool,
        /// Whether Clan Premium runs.
        has_premium: bool,
        /// How long it may use the bank.
        remaining: SignedDuration,
    },
    /// Another member has the Clan Bank open.
    BankInUse {
        /// Who.
        by: CharacterId,
        /// Its name.
        name: String,
    },
    /// The clans of a list, in its order.
    Clans(Vec<Arc<ClanState>>),
    /// The clans that were asked, with their names.
    Asked(Vec<(ClanId, String)>),
    /// Open applications.
    Applications(Vec<super::OpenApplication>),
    /// The finished constructions: the clan and the building.
    Due(Vec<(ClanId, i32)>),
    /// The clans whose bought name is due.
    NamesDue(Vec<ClanId>),
}

/// What an instance knows of a player's clan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanTag {
    /// The clan.
    pub id: ClanId,
    /// Its name.
    pub name: String,
    /// The player's rank.
    pub authority: ClanAuthority,
    /// Its grade.
    pub grade: i16,
    /// Its cape.
    pub cape: Option<i16>,
    /// The clan that leads its alliance; the own one, when that leads it.
    pub alliance: Option<ClanId>,
    /// What its buildings and its premium give, each part up to its end.
    pub bonuses: Vec<RunningBonus>,
}

impl ClanTag {
    /// Whether clients see the same clan in both.
    pub fn looks_like(&self, other: &Self) -> bool {
        let look = |tag: &Self| (tag.id, tag.authority, tag.grade, tag.cape, tag.alliance);
        look(self) == look(other) && self.name == other.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Warehouse holds 6 kinds of material before its first level (official, F 17974, 2023-06-01; K411); the
    /// faction change of the clan costs 38,000 of its Rise Cash (official window picture, F 18278; K411).
    #[test]
    fn official_clan_numbers_are_the_defaults() {
        let rules = ClanRules::default();
        assert_eq!(rules.material_places, 6);
        assert_eq!(rules.nation_cash, 38_000);
    }
}
