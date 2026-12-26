//! The player entity (spec 9.1): the canonical state of a character in an instance (R-ARCH-4) and
//! the writers of the zone TCP messages that describe it (R-PROTO-6, [`tcp_out`]).
//!
//! A [`Player`] is built once per entry from the stored character ([`Player::from_row`]), the
//! account's authority (K94 P4), the actor id the instance allocated (K94 P5), the session values of
//! the zone login, the character's stored items and the static content. The derived values (maximum
//! HP, MP and weight, defence, attack, hit rate, resistances) are the port of the client's stat
//! recalc ([`stats::recalc`], K141, Phase 3 Task 22), run at entry and after every change of the
//! worn items ([`Player::refresh_stats`]). The stored items are loaded with the character (Task 29) into its
//! [`Inventory`](crate::item::Inventory): equipment, inventory and bags. They change only through
//! item transactions (Phase 3 Task 15, [`crate::item`]); the writers project them into the wire
//! records. Bag items are kept but not sent (the 0x31 bags list is empty, K85, G-P1-11).
//!
//! The fields below hold everything the Phase 1 TCP messages carry about the player. Values a later
//! system owns (clan, party, rankings, event rooms) keep their "none" state until
//! that system exists; the writers project them as the catalog's "none" values.

mod abnormal;
pub mod correction;
mod derived;
mod detached;
mod equipment_info;
mod load;
pub mod money;
mod owed;
mod parts;
pub mod points;
pub mod remote_tcp;
pub mod replicated;
pub mod rpc_out;
mod rune_flags;
mod season;
pub mod shortcuts;
pub mod stats;
mod stealth;
pub mod tcp_out;
pub mod titles;

use glam::Vec3;
use jiff::Timestamp;
use ro_content::{Nation, PlayerClass, Race};
use ro_db::{Appearance, CharacterShortcut, SKILL_POINT_COLUMNS, SKILLBAR_BARS, SKILLBAR_SLOTS};
use ro_protocol::enums::{AuthorityTypes, EGmModeType, ItemFlag, MerchantState, PlayerResHpType};
use ro_util::{AccountId, CharacterId, Exp, Gold, ZoneId};
use std::time::Instant;

use crate::item::{Container, Entry, Inventory, ItemError, PendingTxn, TxnId};
use crate::server_zone::ServerZone;
use crate::unit::{ActorId, Life, Unit};

pub use abnormal::{AbnormalType, SPAWN_PROTECTION};
pub use replicated::{PlayerActorIds, PlayerReplicated};
pub use stats::{DerivedStats, RecalcInput, RecalcTerms, WornItem, recalc};

use derived::{Shape, combat_of, derive};
pub use derived::{StatsChange, recalc_terms, shield_defense_rate, worn_items, write_passives};
use load::{NO_EXPIRY, PLAIN_STACK_SERIAL};
pub use parts::{
    AbilityBonus, Activity, CombatStats, Display, ItemSlot, PlayerEntry, PlayerSession, Ranks,
    RepairAlerts, Resistances, RuneSlot, SkillShortcut, SlotFill, Stats, TargetBonus,
    WeaponMasteries, Weight,
};

/// GM level of the account (`game.account.authority`, enum `AuthorityTypes`): 0 GM, 1 player, 250
/// limited GM, 255 blocked (prototype `docs/gm-features.md` §1).
pub type Authority = AuthorityTypes;

/// Why a player could not be built or a message not written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlayerError {
    /// The stored nation is not a value of `Nation`.
    #[error("unknown nation {0}")]
    Nation(i32),
    /// The stored race is not a value of `ClassRace`.
    #[error("unknown race {0}")]
    Race(i32),
    /// The stored class is not a value of `EPlayerClass`.
    #[error("unknown class {0}")]
    Class(i32),
    /// The account's authority is not a value of `AuthorityTypes`.
    #[error("unknown authority {0}")]
    Authority(i32),
    /// The content has no class factors for the class.
    #[error("no class coefficient for class {0}")]
    NoCoefficient(i32),
    /// The class factors have neither an MP nor an SP factor.
    #[error("class {0} has neither an MP nor an SP factor")]
    NoManaFactor(i32),
    /// A value does not fit the field that carries it; names the field.
    #[error("value of `{0}` is out of range")]
    OutOfRange(&'static str),
    /// The zone of the login burst is not the player's zone.
    #[error("burst for zone {announced}, player is in zone {player}")]
    ZoneMismatch {
        /// The player's zone.
        player: i32,
        /// The zone the burst would announce.
        announced: i32,
    },
    /// A text is not ASCII, the form the client's ANSI strings take (names follow K97); names the
    /// field.
    #[error("text of `{0}` is not ASCII")]
    NotAscii(&'static str),
    /// A stored item names an item the content does not have.
    #[error("unknown item {0}")]
    UnknownItem(i32),
    /// A stored item lies outside the character's containers or slots.
    #[error("item {serial} in container {container} slot {slot} has no place")]
    ItemPlace {
        /// The item's serial.
        serial: i64,
        /// Its container.
        container: i16,
        /// Its slot.
        slot: i32,
    },
    /// The stored items do not form an inventory (two items in one slot, a serial twice).
    #[error(transparent)]
    Item(ItemError),
}

impl From<ItemError> for PlayerError {
    fn from(error: ItemError) -> Self {
        match error {
            ItemError::UnknownItem(item) => Self::UnknownItem(item),
            ItemError::NoPlace {
                serial,
                container,
                slot,
            } => Self::ItemPlace {
                serial,
                container,
                slot,
            },
            ItemError::StoredValue(column) => Self::OutOfRange(column),
            ItemError::WeightOverflow => Self::OutOfRange("item_weight"),
            other => Self::Item(other),
        }
    }
}

/// The most entries `SkillShortCutDb` holds on the client (`MMOPlayerController_C`, count 80 =
/// `SKILLBAR_BARS` x `SKILLBAR_SLOTS`; peer RE `peer-re-movement-skillbar.md` section 2).
pub const SKILL_BAR_MAX: usize = 80;

/// The skill bar of the 0x31 full sync from the stored rows: the rows in the order given, the
/// two alignment bytes zero. A row outside the client's bars and slots or a second row for a
/// bar/slot already taken is dropped and logged, never an error (a stored value is not trusted
/// blindly, R-PROTO-7). The kept rows have distinct places among `SKILLBAR_BARS` x
/// `SKILLBAR_SLOTS`, which is [`SKILL_BAR_MAX`], so the bar never holds more than the client
/// (test `the_skill_bar_max_is_every_place_of_the_bars`).
pub fn skill_bar_from_rows(
    character: CharacterId,
    rows: &[CharacterShortcut],
) -> Vec<SkillShortcut> {
    let mut bar: Vec<SkillShortcut> = Vec::with_capacity(rows.len().min(SKILL_BAR_MAX));
    for row in rows {
        let place = u8::try_from(row.bar)
            .ok()
            .filter(|b| i16::from(*b) < SKILLBAR_BARS)
            .zip(
                u8::try_from(row.slot)
                    .ok()
                    .filter(|s| i16::from(*s) < SKILLBAR_SLOTS),
            );
        let reason = match place {
            None => Some("outside the bars and slots"),
            Some((column, slot)) if bar.iter().any(|e| (e.column, e.slot) == (column, slot)) => {
                Some("bar and slot already taken")
            }
            Some(_) => None,
        };
        match (reason, place) {
            (None, Some((column, slot))) => bar.push(SkillShortcut {
                column,
                slot,
                fill: [0, 0],
                skill: row.magic_id,
            }),
            (reason, _) => tracing::warn!(
                character_id = character.0,
                bar = row.bar,
                slot = row.slot,
                reason = reason.unwrap_or("no place"),
                "stored skill bar row dropped"
            ),
        }
    }
    bar
}

/// A character in an instance.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// Position, facing and vitals (maximum HP and MP are the effective values).
    pub unit: Unit,
    /// Where the character entered the zone: the PlayerController's `SpawnLocation` and the
    /// camera of `ClinetLoginPlayerController` (`character:spawnLocation`). The unit's position at
    /// entry; the unit moves on, this stays.
    pub spawn_location: Vec3,
    /// The character id.
    pub character: CharacterId,
    /// The account.
    pub account: AccountId,
    /// Character name.
    pub name: String,
    /// Nation.
    pub nation: Nation,
    /// Race (race, class family and sex in one value).
    pub race: Race,
    /// Stored class.
    pub class: PlayerClass,
    /// Level.
    pub level: i32,
    /// Experience.
    pub exp: Exp,
    /// Coins carried.
    pub gold: Gold,
    /// Saved appearance.
    pub appearance: Appearance,
    /// The zone the character is in (its main number).
    pub zone: ZoneId,
    /// The room it is in (Phase 7 Task 4a); every save then writes the place it came from
    /// ([`crate::world::RoomSeat::home`]). `None` on a channel.
    pub room: Option<crate::world::RoomSeat>,
    /// The channel of `zone` the character is on: the instance's (set at entry,
    /// `zone::tcp_session::enter`); saved with the character (K127).
    pub channel: u16,
    /// The server's local time, in which the records name the end of a timed thing (a setting, set at
    /// entry by `zone::tcp_session::enter`).
    pub server_zone: ServerZone,
    /// The account's GM level; both client carriers (0x03/0x01 full and 0x31) take it from here
    /// (K94 P4).
    pub authority: Authority,
    /// The in-session GM mode (`EGmModeType`; `NoGmMode` at the entry, guessed). Phase 2 Task 29
    /// sets it from `Server_GmChangeGmMode`, for a full GM only; until then it stays `NoGmMode`.
    pub gm_mode: EGmModeType,
    /// The attack a GM added to this character's hits (`Server_UpdateForceAttackDamageGMEvent`, Phase 8 Task
    /// 22c, [`crate::gm::target`]): added to `m_sTotalHit`, 0 at the entry; in memory only, never saved
    /// (guessed from the name).
    pub gm_added_attack: i32,
    /// The runtime actor id of this entry (K94 P5).
    pub actor_id: ActorId,
    /// Base stats.
    pub stats: Stats,
    /// Unspent stat points.
    pub stat_points: i32,
    /// `skill_point0` (unspent) .. `skill_point10`.
    pub skill_points: [i32; SKILL_POINT_COLUMNS],
    /// The skills unlocked by a skill quest (`MMO_Native_Player.SkillQuest`, `+0x29A0`) that are open now: the
    /// part of [`Self::skill_unlocks`] (loaded with the entry from `game.character_skill_quest`, K295, Phase 5
    /// Task 16) of the present class and nation. The login tells the client this list.
    pub unlocked_skills: Vec<ro_content::MagicId>,
    /// Maximum MP before the item bonuses (the first 0x08/0x01 of the login burst).
    pub base_max_mana: i32,
    /// Combat and bonus values.
    pub combat: CombatStats,
    /// What the last stat recalc wrote ([`stats::recalc`]): the fields the damage body reads.
    pub derived: DerivedStats,
    /// The ranks the character holds, `(ranking, grade)` ([`titles::HeldTitles`]).
    pub titles: Vec<(ro_protocol::enums::EPlayerRankingGroups, i32)>,
    /// The king's title it holds.
    pub king_title: Option<ro_content::KingTitleId>,
    /// The king's title whose bonuses the last recalc took; `None` while the external titles are off.
    pub king_title_used: Option<ro_content::KingTitle>,
    /// The bonuses of [`Self::titles`] and [`Self::king_title_used`] the last recalc took; the damage body
    /// and the gains read them too.
    pub external: crate::combat::stats::ExternalBonuses,
    /// What the bonus events add where the player stands ([`crate::gain`]); written by the instance before
    /// each tick is applied, never stored.
    pub area_rates: crate::gain::AreaRates,
    /// When the next worn item, rune or clan bonus ends, in Unix seconds ([`Self::gear_expired`]).
    gear_expires_at: Option<i64>,
    /// Weights.
    pub weight: Weight,
    /// National points.
    pub loyalty: i64,
    /// National points of the month.
    pub loyalty_monthly: i64,
    /// The season [`Self::loyalty_monthly`] belongs to ([`Self::open_season`]); `None` = not known yet.
    pub loyalty_period: Option<crate::world::ranking::RankingPeriodId>,
    /// Awakening level.
    pub awake_level: i32,
    /// Action points.
    pub action_points: i32,
    /// Verify rank.
    pub verify_rank: i16,
    /// The gate name of the resurrection point it chose (`Escape`); `None`: the town (K242 (4)).
    pub resurrection_gate_name: Option<String>,
    /// Rankings and titles.
    pub ranks: Ranks,
    /// Display options and pawn states.
    pub display: Display,
    /// `m_isBlinking`: the spawn protection of a zone with `ZF_BlinkEnabled` ([`AbnormalType`]).
    pub abnormal_type: AbnormalType,
    /// When the spawn protection ends; set at the self spawn (`abnormal` module).
    spawn_protection_until: Option<Instant>,
    /// What the player is doing.
    pub activity: Activity,
    /// The pet out and the projection of the registered mounts and pets (Phase 4 Task 13,
    /// [`crate::animal`]); the ridden mount is [`Activity::mount_item`].
    pub animals: crate::animal::Animals,
    /// The time of the player helper (Phase 4 Task 33, [`crate::helper`]).
    pub helper: crate::helper::HelperTime,
    /// The places in the daily sign-in lists (Phase 7 Task 27, [`crate::daily::sign_in`]).
    pub sign_ins: crate::daily::sign_in::SignIns,
    /// The account's bingo cards (Phase 7 Task 29, [`crate::daily::bingo`]).
    pub bingo: crate::daily::bingo::BingoCards,
    /// The professions and the running craft (Phase 4 Task 32, [`crate::craft`]).
    pub professions: crate::craft::Professions,
    /// Repair warnings.
    pub repair: RepairAlerts,
    /// The items the character holds: equipment, inventory, bags and its account's bank. They change only through item
    /// transactions ([`crate::item`], spec 11.4); the writers project them into the wire records
    /// ([`Self::wire_equipment`], [`Self::wire_items`]).
    pub inventory: Inventory,
    /// The exchanges that wait for their database commit; their slots and gold are locked in
    /// `inventory` ([`Self::has_pending_txn`]).
    pending: Vec<PendingTxn>,
    /// The account bank's coins ([`crate::item::bank`]); its items lie in [`Self::inventory`].
    pub bank_money: Gold,
    /// The hash of the account's item protection password ([`crate::item::service::protect`], Phase 4
    /// Task 11c); `None` until its first protection was committed.
    pub seal_password: Option<ro_db::PasswordHash>,
    /// The account's premiums and the active one (Phase 4 Task 14, [`crate::premium`]).
    pub premiums: crate::premium::Premiums,
    /// What the player is punished with (Phase 6 Task 19, [`crate::moderation`]); World replaces it after a
    /// GM's change.
    pub punishments: std::sync::Arc<crate::moderation::punishment::Punishments>,
    /// The skill bar.
    pub skill_bar: Vec<SkillShortcut>,
    /// The auto-loot filter (Phase 4 Task 35, [`crate::options`]).
    pub auto_loot: crate::options::KeptAutoLoot,
    /// Whether others may look at the equipment (Phase 8 Task 35, [`crate::options`]).
    pub equipment_info: crate::options::KeptEquipmentInfo,
    /// The quests: accepted, finished, and what of them is not saved yet (Phase 5 Task 8).
    pub quests: crate::quest::log::QuestLog,
    /// Every quest skill the character has unlocked, of each class and nation it had (Phase 5 Task 16);
    /// [`Self::unlocked_skills`] is the part of it that is open now.
    pub skill_unlocks: crate::quest::unlocks::SkillUnlocks,
    /// The rewards given in memory or just delivered (Phase 7 Task 7, [`crate::reward::ledger`]).
    pub rewards: crate::reward::ledger::RewardLedger,
    /// Session values.
    pub session: PlayerSession,
    /// Total play time stored with the character.
    pub game_total_seconds: i32,
    /// Time of the last logout.
    pub logged_out_at: Option<Timestamp>,
    /// The buffs the last final save kept (Phase 3 Task 28, K158, [`crate::buff::saved`]), with
    /// the time each has left: replayed once the player's client is ready, then emptied.
    pub restore: Vec<crate::buff::Pending>,
    /// The HP the entry's clamp to the unbuffed maximum took off while [`Self::restore`] waits (review
    /// I-3): a save before the replay writes it back, the replay gives it back up to the restored
    /// maximum, so a saved maximum-HP buff neither heals nor costs HP across an entry.
    pub restore_health: i32,
    /// The items whose duration changed in memory since the entry (K171 (1): durability wear is
    /// written with the character save, never per hit); every save writes their current durations.
    durations_changed: std::collections::BTreeSet<ro_util::ItemSerial>,
    /// The items a used item repaired since the entry ([`Self::repaired_by_use`]).
    repaired_by_use: std::collections::BTreeSet<ro_util::ItemSerial>,
    /// The items that lost uses since the entry ([`Self::uses_changed`]).
    uses_changed: std::collections::BTreeSet<ro_util::ItemSerial>,
    /// The items whose duration a queued transaction sets (a repair, a restore, a deposit), each
    /// with that transaction, until its answer is settled (final re-review N-2 follow-up): no save
    /// writes their durations meanwhile ([`Self::hold_durations`]).
    durations_held: Vec<(TxnId, ro_util::ItemSerial)>,
    /// The items whose rune flags changed in memory since the entry (Phase 4 Task 27, a timed rune that
    /// ended): every save writes their four flags ([`Self::changed_rune_flags`]).
    rune_flags_changed: std::collections::BTreeSet<ro_util::ItemSerial>,
    /// The pieces of consumables used in memory and not written yet (K173 (1),
    /// [`crate::item::consumed`]): an item transaction that touches their stack carries them, a
    /// save writes the rest.
    consumed: crate::item::ConsumeLedger,
    /// The database may hold other premiums than memory: a web shop delivery that writes premiums was
    /// answered, and memory has not followed it (Phase 4 Task 28). No save writes the premiums then
    /// ([`Self::doubt_premiums`]).
    premiums_in_doubt: bool,
    /// What the database holds of the battle points (Phase 6 Task 12).
    points: points::PointLedger,
    /// The player's trade window is open, or its Exchange waits (Phase 4 Task 10, [`crate::trade`]).
    trading: bool,
    /// The party the player is in, as World last told its instance (Phase 5 Task 7, [`crate::party`]).
    pub party: Option<crate::party::PartyTag>,
    /// Nothing of this stay is written (Phase 7 Task 17, [`Self::is_detached`]).
    detached: bool,
    /// The clan the player is in, as the clans' owner last told its instance (Phase 6 Task 4,
    /// [`crate::social::clan`]): none until it answered the entry.
    pub clan: Option<std::sync::Arc<crate::social::ClanTag>>,
    /// What the clan gave at the last recalc ([`Self::refresh_stats`] follows its ends).
    pub clan_bonuses: stats::ClanBonuses,
    /// What stands above the player's stall ([`crate::stall`], Phase 6 Task 16a); empty without one.
    pub(crate) stall_preview: Vec<ro_protocol::structs::PazarPreview>,
    /// The player's entry on the party board, as the board last told its instance (Phase 6 Task 8,
    /// [`crate::social::finder`]).
    pub seeking: crate::social::finder::SeekState,
    guessed: Vec<&'static str>,
}

impl Player {
    /// Whether an exchange of this player waits for its database commit. The player does not
    /// leave its instance while it does (handover barrier, spec 11.4).
    pub fn has_pending_txn(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The exchanges that wait for their commit, oldest first.
    pub fn pending_txns(&self) -> &[PendingTxn] {
        &self.pending
    }

    /// Keeps an exchange whose commit is awaited (apply phase).
    pub(crate) fn push_pending(&mut self, pending: PendingTxn) {
        self.pending.push(pending);
    }

    /// Takes the pending exchange `id` out, when its commit reply arrived (apply phase).
    pub(crate) fn take_pending(&mut self, id: TxnId) -> Option<PendingTxn> {
        let index = self.pending.iter().position(|p| p.txn.id() == id)?;
        Some(self.pending.remove(index))
    }

    /// Whether the player is doing something that keeps it from an NPC's service, the one predicate
    /// every NPC gate shares: a merchant stall (`MerchantState`), gathering (`PlayerResHpType` 3 to
    /// 10, mining to farming; the client's own checks test `m_bResHpType` in 3..=10, `fpl` §6.2) or
    /// a pending Exchange (its slots and gold are locked until its commit), and a trade (Phase 4
    /// Task 10).
    pub fn is_busy(&self) -> bool {
        self.busy_besides_trading() || self.trading
    }

    /// [`Self::is_busy`] without the trade: a stall, gathering or a pending Exchange.
    pub fn busy_besides_trading(&self) -> bool {
        self.is_occupied() || self.has_pending_txn()
    }

    /// Whether the player runs a stall or gathers: [`Self::busy_besides_trading`] without the pending
    /// Exchanges.
    pub fn is_occupied(&self) -> bool {
        let gathering = matches!(
            self.activity.posture,
            PlayerResHpType::PlayerUserIsMining
                | PlayerResHpType::PlayerUserIsWood
                | PlayerResHpType::PlayerUserIsFish
                | PlayerResHpType::PlayerUserIsFarm1
                | PlayerResHpType::PlayerUserIsFarm2
                | PlayerResHpType::PlayerUserIsFarm3
                | PlayerResHpType::PlayerUserIsFarm4
                | PlayerResHpType::PlayerUserIsFarm5
        );
        self.activity.merchant != MerchantState::MerchantStateNone || gathering
    }

    /// Whether the player may rearrange its items: equip, take off, move, sort or destroy them. The dead
    /// and whoever keeps a stall may not. The official body of the bag requests refuses both, and the
    /// gathering too (`0x1457B52A0`, `docs/phase-4/re-bags.md`); the bodies of these requests were not
    /// read, so a player that gathers, trades or waits for an Exchange may (`guessed`, registered: the
    /// slots an Exchange or a trade holds are locked one by one).
    pub fn may_arrange_items(&self) -> bool {
        !self.is_dead() && self.activity.merchant == MerchantState::MerchantStateNone
    }

    /// Whether the player's trade window is open or its Exchange waits.
    pub fn trading(&self) -> bool {
        self.trading
    }

    /// The player's trade window opens or closes (apply phase, `instance::trade`).
    pub(crate) fn set_trading(&mut self, trading: bool) {
        self.trading = trading;
    }

    /// Whether the player is dead (its unit's life or its posture).
    pub fn is_dead(&self) -> bool {
        matches!(self.unit.life, Life::Dead { .. })
            || self.activity.posture == PlayerResHpType::PlayerUserDead
    }

    /// `EquipmentArray` as the wire carries it: one record per equipment slot, the empty record
    /// where the slot holds nothing ([`tcp_out::empty_equipment`]).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of an item does not fit its field.
    pub fn wire_equipment(&self) -> Result<Vec<ItemSlot>, PlayerError> {
        let mut records = tcp_out::empty_equipment();
        for entry in self.inventory.entries(Container::Equipment) {
            let record = records
                .get_mut(usize::from(entry.at.index()))
                .ok_or(PlayerError::OutOfRange("equipment_slot"))?;
            *record = wire_slot(entry, self.server_zone)?;
        }
        Ok(records)
    }

    /// The filled slots of `container` as wire records, by slot.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of an item does not fit its field.
    pub fn wire_items(&self, container: Container) -> Result<Vec<ItemSlot>, PlayerError> {
        self.inventory
            .entries(container)
            .map(|entry| wire_slot(entry, self.server_zone))
            .collect()
    }
}

/// `RemainingRentalTime` on the wire: the end of a binding in the server's local time, any other value as
/// the item holds it.
fn rental_time(item: &crate::item::ItemInstance, zone: ServerZone) -> i32 {
    crate::item::bound::end(item).map_or(item.remaining_rental_time, |end| {
        zone.wire_end(i64::from(end))
    })
}

/// The `InventorySlotInfo` of an item in its slot: the projection of the canonical item
/// (R-ARCH-4). A plain stack (a kind that stacks, no flag) is sent with serial 0
/// (item_instance.md section 4, observed); the alignment bytes are zero.
pub(crate) fn wire_slot(entry: Entry<'_>, zone: ServerZone) -> Result<ItemSlot, PlayerError> {
    let item = entry.item;
    Ok(ItemSlot {
        item_num: item.item.0,
        amount: i32::try_from(item.amount).map_err(|_| PlayerError::OutOfRange("amount"))?,
        slot_number: i32::from(entry.at.index()),
        duration: item.duration,
        remaining_rental_time: rental_time(item, zone),
        // The server's local time, 0 = never (item_instance.md).
        expiration_time: item
            .expires_at
            .map_or(NO_EXPIRY, |end| zone.wire_end(end.as_second())),
        runes: item.runes,
        serial: if entry.is_stack && item.flag == ItemFlag::ItemFlagNone {
            PLAIN_STACK_SERIAL
        } else {
            item.serial.0
        },
        flag: u8::from(item.flag),
        fill: SlotFill::default(),
    })
}

fn whole_cm(value: f32, field: &'static str) -> Result<i32, PlayerError> {
    let t = f64::from(value).trunc();
    if t.is_finite() && t >= f64::from(i32::MIN) && t <= f64::from(i32::MAX) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "finite, integral and inside the i32 range: checked above"
        )]
        Ok(t as i32)
    } else {
        Err(PlayerError::OutOfRange(field))
    }
}
