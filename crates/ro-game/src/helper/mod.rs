//! The player helper, the client's "ROW Assistant" (plan Phase 4 Task 33, K112, K206 (2);
//! `docs/data/tables/character_helper.md`).
//!
//! **What it is.** A bot inside the client: `CharacterHelperComponent_C` picks targets, walks and casts
//! with the player's own pawn through the ordinary records, which the server judges like any other.
//! The server's part is the start, the time and telling the others.
//!
//! **The start** (`StartHelperServer(true)`, [`refusal`]). In this order: an active premium other than
//! Elite (captured text), a channel whose rule `IsRowEnable` is true (the captures: false on channel 1
//! of the hunting zones, true on the others), time left. The answer is s2c 0x83 ([`wire`]).
//!
//! **The time** ([`HelperTime`]). A daily period starts at 22:00 server time, UTC+3 (K219 (5)). Its first start sets the
//! free time of the premium and how long bought time may run in it. A running helper spends the free
//! time first, then Magic Puppet, then Power Up (guessed); without time left it stops. After
//! `udp.helper.daily_drop_s` in a period a running helper gets no gold and no items.
//!
//! **The status** (`ServerGetStatus`) is answered with `ClinetGetStatus`: the numbers as they were last
//! left. Captured in 2026: a player without a premium still gets the numbers of its last period.
//!
//! **The official rules** ([`rules`], P9-185): no crafting while it runs, a stop below half the health on
//! a PvP map and on damage of the other nation in Death Valley, 10 s between two starts or stops, and a
//! start in a dungeon taken and stopped at once (K409 (3)).
//!
//! **A party leader's target** (`SetParytTargetServer`): the official body (`0x1456B6B80`) sends a living target
//! of a party leader to the members of its party as s2c 0x08/0x07 (writer `0x1457C4AE0`, which returns for a
//! sender that does not lead); Phase 9 (K383) builds it in `instance::party` (`helper_party_target`).

pub mod item;
pub mod pace;
pub mod rules;
pub mod wire;

use std::time::Instant;

use ro_content::{Content, CountKey};
use ro_db::{CharacterHelper, CharacterHelperSave, HelperCharge};
use ro_protocol::enums::{EPremiumType, FmmoPlayerHelperStartMode as Mode};
use ro_protocol::facts;

use crate::game_day::game_day;
use crate::premium::Premiums;

pub use pace::HelperPace;
pub use wire::HelperCall;

const MS_PER_S: i64 = 1000;
const MS_PER_DAY: i64 = 86_400 * MS_PER_S;

/// How a fact in seconds is held; the facts are small positive numbers.
const fn seconds(fact: i64) -> u32 {
    assert!(fact >= 0 && fact <= u32::MAX as i64, "fact out of range");
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let seconds = fact as u32;
    seconds
}

/// Magic Puppet time that may run in a period.
pub const MAGIC_PUPPET_DAILY_S: u32 = seconds(facts::UDP_HELPER_MAGIC_PUPPET_DAILY_S);
/// Power Up time that may run in a period.
pub const POWER_UP_DAILY_S: u32 = seconds(facts::UDP_HELPER_POWER_UP_DAILY_S);

/// A request of the client's helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelperRpc {
    /// `StartHelperServer(NewIsStart)`.
    Start(bool),
    /// `ServerGetStatus(IsShow)`: `IsShow` was true in every capture and changes nothing here.
    Status,
    /// `SetParytTargetServer(Rowtaget)` (module documentation): the NetGUID of the object the client named, 0
    /// for none. Never trusted: the instance looks it up among the monsters the sender sees.
    PartyTarget {
        /// `Rowtaget`'s NetGUID.
        net_guid: u64,
    },
    /// `ServerPlayerHelperUpdate(itemslot)`: the item of the inventory slot adds time.
    UseItem(u8),
    /// `TownForce()`: the assistant's forced return to town (K385 section F), served as the town return of
    /// c2s 0x05/0x01 with its checks and refusals (controller ruling, `guessed`).
    TownForce,
}

/// Why the helper does not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelperRefusal {
    /// No active premium, or the Elite one.
    NoPremium,
    /// The channel does not allow it.
    Channel,
    /// No time is left.
    NoTime,
    /// A start or stop within [`rules::SWITCH_COOLDOWN`] of the last one.
    Cooldown,
    /// A hit on a PvP map left less than half the health ([`rules::stop_on_hit`]).
    LowHealth,
    /// The other nation dealt damage in Death Valley ([`rules::stop_on_hit`]).
    EnemyHit,
    /// Started in a dungeon: taken and stopped at once ([`rules::stops_at_once`], K409 (3)).
    Dungeon,
    /// The character was sent to town ([`rules::TEXT_SENT_TO_TOWN`]).
    SentToTown,
    /// A start in the Death Valley centre ([`rules::in_the_centre`], K421 (2)): refused.
    CentreZone,
}

impl HelperRefusal {
    /// The text the assistant window shows.
    pub const fn text(self) -> &'static str {
        match self {
            Self::NoPremium => facts::TCP_PLAYER_HELPER_TEXT_NO_PREMIUM,
            Self::Channel => facts::TCP_PLAYER_HELPER_TEXT_CHANNEL,
            Self::NoTime => facts::TCP_PLAYER_HELPER_TEXT_NO_TIME,
            Self::Cooldown => rules::TEXT_COOLDOWN,
            Self::LowHealth => rules::TEXT_LOW_HEALTH,
            Self::EnemyHit => rules::TEXT_ENEMY_HIT,
            Self::Dungeon => rules::TEXT_DUNGEON,
            Self::SentToTown => rules::TEXT_SENT_TO_TOWN,
            Self::CentreZone => rules::TEXT_CENTRE,
        }
    }
}

/// The free time of one period for a player with `premiums`, seconds: the hours of the active premium's
/// row where it has any, else the setting `HelperFreeDailyMinutes`; none without a premium that allows
/// the helper.
pub fn free_time_s(premiums: &Premiums, content: &Content) -> u32 {
    const SECONDS_PER_MINUTE: u32 = 60;
    const SECONDS_PER_HOUR: u32 = 3600;
    if !premium_allows(premiums) {
        return 0;
    }
    match premiums
        .modifiers(&content.premiums)
        .daily_assistant_hours()
    {
        0 => u32::try_from(content.mechanics.count(CountKey::HelperFreeDailyMinutes))
            .unwrap_or(0)
            .saturating_mul(SECONDS_PER_MINUTE),
        hours => hours.saturating_mul(SECONDS_PER_HOUR),
    }
}

/// Whether `premiums` allow the helper: an active one that is not Elite.
pub fn premium_allows(premiums: &Premiums) -> bool {
    premiums
        .active()
        .is_some_and(|active| active.kind.0 != EPremiumType::ElitePremium as u8)
}

/// The start of the daily period `now_ms` lies in (both Unix milliseconds): the game day
/// ([`crate::game_day`]) of the reset minute `reset_minute_utc`.
pub fn period_start(now_ms: i64, reset_minute_utc: u16) -> i64 {
    // No clock leaves the calendar; the end of it is as good as any day there.
    let now = jiff::Timestamp::from_millisecond(now_ms).unwrap_or(jiff::Timestamp::MAX);
    game_day(now, reset_minute_utc)
        .starts_at(reset_minute_utc)
        .as_millisecond()
}

/// Time bought with one kind of item. The two parts have two writers in the database
/// (`docs/data/tables/character_helper.md`): the item transaction adds to `bought_s`, the save writes
/// `used_s`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BoughtTime {
    /// Everything ever bought, seconds.
    pub bought_s: i64,
    /// What of it ran, seconds; at most `bought_s`.
    pub used_s: i64,
}

impl BoughtTime {
    /// What is left, seconds.
    pub fn left_s(self) -> u32 {
        let left = self.bought_s.saturating_sub(self.used_s).max(0);
        u32::try_from(left).unwrap_or(u32::MAX)
    }

    fn spend(&mut self, seconds: u32) {
        self.used_s = self.used_s.saturating_add(i64::from(seconds));
    }
}

/// The helper time of a character (Rise `MMOPlayerHelperDb`); every span in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HelperTime {
    /// The start of the period the daily numbers belong to, Unix milliseconds (the official one was
    /// not a whole second); `None`: it never ran.
    pub period_start_ms: Option<i64>,
    /// Magic Puppet time.
    pub magic_puppet: BoughtTime,
    /// Power Up time.
    pub power_up: BoughtTime,
    /// Free time left in the period.
    pub free_left_s: u32,
    /// Magic Puppet time that may still run in the period.
    pub magic_puppet_day_left_s: u32,
    /// Power Up time that may still run in the period.
    pub power_up_day_left_s: u32,
    /// How long the helper ran in the period.
    pub used_today_s: u32,
    /// What a save writes differs from the stored row: every save of this entry carries it.
    changed: bool,
}

impl HelperTime {
    /// The time stored for the character.
    pub fn from_stored(row: &CharacterHelper) -> Self {
        let span = |seconds: i32| u32::try_from(seconds).unwrap_or(0);
        let spent = &row.spent;
        Self {
            period_start_ms: spent.period_started_at.map(jiff::Timestamp::as_millisecond),
            magic_puppet: BoughtTime {
                bought_s: row.magic_puppet_bought_s,
                used_s: spent.magic_puppet_used_s,
            },
            power_up: BoughtTime {
                bought_s: row.power_up_bought_s,
                used_s: spent.power_up_used_s,
            },
            free_left_s: span(spent.free_left_s),
            magic_puppet_day_left_s: span(spent.magic_puppet_day_left_s),
            power_up_day_left_s: span(spent.power_up_day_left_s),
            used_today_s: span(spent.used_today_s),
            changed: false,
        }
    }

    /// What a save writes: `None` while nothing it writes changed. What was bought is not in it.
    pub fn save(&self) -> Option<CharacterHelperSave> {
        let span = |seconds: u32| i32::try_from(seconds).unwrap_or(i32::MAX);
        self.changed.then(|| CharacterHelperSave {
            period_started_at: self
                .period_start_ms
                .and_then(|start| jiff::Timestamp::from_millisecond(start).ok()),
            magic_puppet_used_s: self.magic_puppet.used_s,
            power_up_used_s: self.power_up.used_s,
            free_left_s: span(self.free_left_s),
            magic_puppet_day_left_s: span(self.magic_puppet_day_left_s),
            power_up_day_left_s: span(self.power_up_day_left_s),
            used_today_s: span(self.used_today_s),
        })
    }

    /// Enters the period of `now_ms` (days begin `reset_minute_utc` minutes after midnight UTC): a new one
    /// gets `free_s` free time and the daily limits. A clock that went back starts no period, so the free
    /// time is never given twice.
    ///
    /// A held period more than one day ahead was entered by a clock that ran ahead: it becomes the
    /// current one with the numbers it has (`true`), so that it does not block the days up to it. One
    /// day ahead can be a clock that went back over the reset, and waits.
    pub fn enter_period(&mut self, now_ms: i64, free_s: u32, reset_minute_utc: u16) -> bool {
        let start = period_start(now_ms, reset_minute_utc);
        if let Some(held) = self.period_start_ms
            && held >= start
        {
            let ahead = held.saturating_sub(start) > MS_PER_DAY;
            if ahead {
                self.period_start_ms = Some(start);
                self.changed = true;
            }
            return ahead;
        }
        *self = Self {
            period_start_ms: Some(start),
            free_left_s: free_s,
            magic_puppet_day_left_s: MAGIC_PUPPET_DAILY_S,
            power_up_day_left_s: POWER_UP_DAILY_S,
            used_today_s: 0,
            changed: true,
            ..*self
        };
        false
    }

    /// What the next second runs on: free time, then Magic Puppet, then Power Up; `None` without time.
    pub fn mode(&self) -> Option<Mode> {
        if self.free_left_s > 0 {
            Some(Mode::FreeMode)
        } else if self.puppet_usable_s() > 0 || self.power_usable_s() > 0 {
            Some(Mode::PremiumMode)
        } else {
            None
        }
    }

    fn puppet_usable_s(&self) -> u32 {
        self.magic_puppet.left_s().min(self.magic_puppet_day_left_s)
    }

    fn power_usable_s(&self) -> u32 {
        self.power_up.left_s().min(self.power_up_day_left_s)
    }

    /// Spends `seconds` of running, as far as time is left.
    pub fn spend(&mut self, seconds: u32) {
        let free = seconds.min(self.free_left_s);
        let rest = seconds.saturating_sub(free);
        let puppet = rest.min(self.puppet_usable_s());
        let rest = rest.saturating_sub(puppet);
        let power = rest.min(self.power_usable_s());
        self.free_left_s = self.free_left_s.saturating_sub(free);
        self.magic_puppet.spend(puppet);
        self.magic_puppet_day_left_s = self.magic_puppet_day_left_s.saturating_sub(puppet);
        self.power_up.spend(power);
        self.power_up_day_left_s = self.power_up_day_left_s.saturating_sub(power);
        let ran = free.saturating_add(puppet).saturating_add(power);
        self.used_today_s = self.used_today_s.saturating_add(ran);
        self.changed |= ran > 0;
    }

    /// Whether `charge` fits what the wire can show (an `i32` of minutes stays far above it).
    pub fn has_room(&self, charge: HelperCharge) -> bool {
        let fits = |held: BoughtTime, more: i64| {
            held.bought_s
                .checked_add(more)
                .is_some_and(|bought| bought.saturating_sub(held.used_s) <= i64::from(i32::MAX))
        };
        fits(self.magic_puppet, charge.magic_puppet_s) && fits(self.power_up, charge.power_up_s)
    }

    /// Adds what a committed item transaction bought. It changes nothing a save writes.
    pub fn charge(&mut self, charge: HelperCharge) {
        let add = |held: &mut BoughtTime, more: i64| {
            held.bought_s = held.bought_s.saturating_add(more);
        };
        add(&mut self.magic_puppet, charge.magic_puppet_s);
        add(&mut self.power_up, charge.power_up_s);
    }

    /// The seconds run today as the drop generator compares them (`LootPlayerCounterGate`).
    pub fn used_today_wire(&self) -> i32 {
        i32::try_from(self.used_today_s).unwrap_or(i32::MAX)
    }
}

/// A helper that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelperRun {
    /// The time counted so far ends here.
    pub counted_until: Instant,
}

impl HelperRun {
    /// The whole seconds that passed at `now` and are not counted yet.
    pub fn due(&self, now: Instant) -> u32 {
        let passed = now.saturating_duration_since(self.counted_until).as_secs();
        u32::try_from(passed).unwrap_or(u32::MAX)
    }
}
