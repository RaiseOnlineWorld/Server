//! The damage meter of a party (plan Phase 6 Task 9): what each member did since its counting started.
//!
//! An instance holds one [`Meter`] for the party members that play in it. It counts what was **applied**
//! ([`applied`]): a blow of 500 on a monster with 30 HP counts 30, and nothing the client claims is ever
//! read. The counts live in memory only (K171): a member that leaves the party or the instance takes
//! none with it (`guessed`).
//!
//! The answer to the client is `Client_SyncDPSMeter` ([`sync`]): the SDK's `DamageMeterStat` and
//! `PartyMemberDamageState` name its numbers (RE batch 15, `docs/phase-9/re-p9-phase6-sweep-batch15.md`):
//! `TotalDamage` is the raw damage, `ContributionPercentage` a member's percent of the party's damage,
//! `RatioByHigger` its damage against the highest member's, `IsDirty` the flag that a stat changed.
//! The requests are `Server_GetPartyDPSMetrics`, `Server_UpdateDPSMeterRequest` and
//! `Server_ResetPartyDPSMetrics` ([`MeterRequest`]).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::MagicId;
use ro_util::CharacterId;

use ro_protocol::facts;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::structs::DamageMeterStat;
use ro_protocol::ue::DateTime;

use super::PartyView;
use crate::server_zone::ServerZone;

/// A request of the meter window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterRequest {
    /// `Server_GetPartyDPSMetrics` or `Server_UpdateDPSMeterRequest`: the meter as it is now (the two are
    /// answered alike, `guessed`).
    Get,
    /// `Server_ResetPartyDPSMetrics` ([`Meter::reset_by`]).
    Reset,
}

/// Percent of a whole.
const PERCENT: f32 = 100.0;

/// The most skills one member is counted for; the damage of any further one goes to
/// [`MemberDamage::other_skills`]. The table by skill is kept behind the build flag `party-meter-skills`,
/// off by default: the client's record has no field for it (K357 (8), P9-409).
#[cfg(feature = "party-meter-skills")]
pub const MAX_SKILLS: usize = 64;
/// The least time between two answers to one client (`guessed`).
const ANSWER_INTERVAL: Duration = Duration::from_secs(1);
/// Seconds in a minute: the span of [`MemberDamage::per_minute`], and the shortest time it divides by.
const MINUTE_SECONDS: i64 = 60;

/// The damage a change of HP from `before` to `after` applied: never more than the HP there was, 0 for
/// healing.
pub fn applied(before: i32, after: i32) -> i32 {
    before.max(0).saturating_sub(after.max(0)).max(0)
}

/// The two sides of a kill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// A player.
    Player,
    /// A monster.
    Monster,
}

/// What one member did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberDamage {
    /// The member.
    pub character: CharacterId,
    /// When its instance first counted it as a member of the party.
    pub joined_at: Timestamp,
    /// When its counting started: at the join, or at its last reset.
    pub counted_from: Timestamp,
    /// When it did damage last; `None`: not since the counting started.
    pub last_damage_at: Option<Timestamp>,
    /// The damage it did.
    pub damage: i64,
    /// Its damage per minute since the counting started; the first minute counts as a whole one
    /// (`guessed`). Filled by [`Meter::snapshot`].
    pub per_minute: i32,
    /// Its damage by skill; `None` is the basic attack (build flag `party-meter-skills`).
    #[cfg(feature = "party-meter-skills")]
    pub skills: BTreeMap<Option<MagicId>, i64>,
    /// The damage of the skills beyond [`MAX_SKILLS`] (build flag `party-meter-skills`).
    #[cfg(feature = "party-meter-skills")]
    pub other_skills: i64,
    /// Monsters it killed.
    pub monster_kills: i32,
    /// Players it killed.
    pub player_kills: i32,
    /// How often a monster killed it.
    pub monster_deaths: i32,
    /// How often a player killed it.
    pub player_deaths: i32,
}

impl MemberDamage {
    fn new(character: CharacterId, joined_at: Timestamp, counted_from: Timestamp) -> Self {
        Self {
            character,
            joined_at,
            counted_from,
            last_damage_at: None,
            damage: 0,
            per_minute: 0,
            #[cfg(feature = "party-meter-skills")]
            skills: BTreeMap::new(),
            #[cfg(feature = "party-meter-skills")]
            other_skills: 0,
            monster_kills: 0,
            player_kills: 0,
            monster_deaths: 0,
            player_deaths: 0,
        }
    }

    fn rate(&self, now: Timestamp) -> i32 {
        let seconds = now
            .as_second()
            .saturating_sub(self.counted_from.as_second())
            .max(MINUTE_SECONDS);
        let rate = self
            .damage
            .saturating_mul(MINUTE_SECONDS)
            .checked_div(seconds)
            .unwrap_or(0);
        i32::try_from(rate).unwrap_or(i32::MAX)
    }
}

/// The meter of a party as its members here filled it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MeterView {
    /// The members the instance counts, in the party's order.
    pub members: Vec<MemberDamage>,
    /// The damage of all of them.
    pub damage: i64,
    /// The largest damage of one member.
    pub highest_damage: i64,
    /// Monsters they killed.
    pub monster_kills: i32,
    /// Players they killed.
    pub player_kills: i32,
    /// How often a monster killed one of them.
    pub monster_deaths: i32,
    /// How often a player killed one of them.
    pub player_deaths: i32,
}

/// `Client_SyncDPSMeter` of `view` at `now` (module documentation). Its times are written in the server's local
/// time, as every time the client compares with its clock (`zone`, [`crate::server_zone`]).
/// `PartyCreationTime` is the earliest start of a member's counting here, `ReCalculationTime` `now`; each
/// member is sent with `IsDirty` set (all three `guessed`). A share of a party without damage is 0.
pub fn sync(view: &MeterView, now: Timestamp, zone: ServerZone) -> ps::ClientSyncDpsMeterParams {
    let share = |part: i64, whole: i64| {
        if whole <= 0 {
            0.0
        } else {
            // A ratio for the window: f32 is what the client keeps.
            part as f32 / whole as f32
        }
    };
    let stat = |member: &MemberDamage| DamageMeterStat {
        id: i32::try_from(member.character.0).unwrap_or_default(),
        last_damage_time: date_time(member.last_damage_at, zone),
        party_register_time: date_time(Some(member.joined_at), zone),
        total_damage: member.damage,
        minute_damage: member.per_minute,
        contribution_percentage: share(member.damage, view.damage) * PERCENT,
        ratio_by_higger: share(member.damage, view.highest_damage),
        total_kill_monster_count: member.monster_kills,
        total_kill_player_count: member.player_kills,
        total_death_player_count: member.player_deaths,
        total_death_monster_count: member.monster_deaths,
        is_dirty: true,
    };
    let formed = view.members.iter().map(|member| member.joined_at).min();
    ps::ClientSyncDpsMeterParams {
        user_dps_metrics: Some(view.members.iter().map(stat).collect()),
        party_creation_time: Some(date_time(formed, zone)),
        re_calculation_time: Some(date_time(Some(now), zone)),
        total_all_player_kill_count: Some(view.player_kills),
        total_all_monster_kill_count: Some(view.monster_kills),
        total_all_player_death_count: Some(view.player_deaths),
        total_all_monster_death_count: Some(view.monster_deaths),
        total_damage: Some(view.damage),
    }
}

/// `at` as `FDateTime` ticks of the server's local time; 0 ticks for none or one the type cannot hold.
fn date_time(at: Option<Timestamp>, zone: ServerZone) -> DateTime {
    let ticks = at.and_then(|at| {
        zone.wire_ms(at.as_millisecond())
            .checked_mul(facts::UDP_DATE_TIME_TICKS_PER_MS)?
            .checked_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS)
    });
    DateTime {
        ticks: ticks.unwrap_or(0),
    }
}

/// The damage meters of the party members in an instance.
#[derive(Debug, Default)]
pub struct Meter {
    members: BTreeMap<CharacterId, MemberDamage>,
    answered: BTreeMap<CharacterId, Instant>,
}

impl Meter {
    /// Counts exactly `members` from now on, the party members that play here: a new one starts at 0
    /// at `at`, one that is not among them any more is dropped with its counts.
    pub fn keep(&mut self, members: &BTreeSet<CharacterId>, at: Timestamp) {
        self.members
            .retain(|character, _| members.contains(character));
        self.answered
            .retain(|character, _| members.contains(character));
        for character in members {
            self.members
                .entry(*character)
                .or_insert_with(|| MemberDamage::new(*character, at, at));
        }
    }

    /// `attacker` did `damage` ([`applied`]) with `skill` (`None`: its basic attack). A player in no
    /// party is not counted.
    pub fn record(
        &mut self,
        attacker: CharacterId,
        skill: Option<MagicId>,
        damage: i32,
        at: Timestamp,
    ) {
        if damage <= 0 {
            return;
        }
        let Some(member) = self.members.get_mut(&attacker) else {
            return;
        };
        let damage = i64::from(damage);
        member.damage = member.damage.saturating_add(damage);
        member.last_damage_at = Some(at);
        #[cfg(feature = "party-meter-skills")]
        {
            let sum = if member.skills.len() < MAX_SKILLS || member.skills.contains_key(&skill) {
                member.skills.entry(skill).or_insert(0)
            } else {
                &mut member.other_skills
            };
            *sum = sum.saturating_add(damage);
        }
        // Without the build flag the skill is not counted by itself (K357 (8), P9-409).
        #[cfg(not(feature = "party-meter-skills"))]
        let _ = skill;
    }

    /// `killer` killed a `victim`.
    pub fn killed(&mut self, killer: CharacterId, victim: Side) {
        if let Some(member) = self.members.get_mut(&killer) {
            let kills = match victim {
                Side::Player => &mut member.player_kills,
                Side::Monster => &mut member.monster_kills,
            };
            *kills = kills.saturating_add(1);
        }
    }

    /// `character` died to a `killer`.
    pub fn died(&mut self, character: CharacterId, killer: Side) {
        if let Some(member) = self.members.get_mut(&character) {
            let deaths = match killer {
                Side::Player => &mut member.player_deaths,
                Side::Monster => &mut member.monster_deaths,
            };
            *deaths = deaths.saturating_add(1);
        }
    }

    /// Starts the counts of `character` again at `at`.
    pub fn reset(&mut self, character: CharacterId, at: Timestamp) {
        if let Some(member) = self.members.get_mut(&character) {
            *member = MemberDamage::new(character, member.joined_at, at);
        }
    }

    /// `Server_ResetPartyDPSMetrics` of `by`: the leader resets the whole party, any other member only
    /// itself (`guessed`). One that is no member of `view` resets nothing.
    pub fn reset_by(&mut self, by: CharacterId, view: &PartyView, at: Timestamp) {
        if !view.holds(by) {
            return;
        }
        if view.leader == by {
            for member in &view.members {
                self.reset(member.character, at);
            }
        } else {
            self.reset(by, at);
        }
    }

    /// Whether a request of `character` at `now` is answered: at most one per [`ANSWER_INTERVAL`]. A
    /// player in no party gets no answer.
    pub fn answers(&mut self, character: CharacterId, now: Instant) -> bool {
        if !self.members.contains_key(&character) {
            return false;
        }
        let due = self
            .answered
            .get(&character)
            .is_none_or(|last| now.saturating_duration_since(*last) >= ANSWER_INTERVAL);
        if due {
            self.answered.insert(character, now);
        }
        due
    }

    /// The meter of the party `view` at `now`. A member in another instance or not in the game is not in
    /// it.
    pub fn snapshot(&self, view: &PartyView, now: Timestamp) -> MeterView {
        let mut out = MeterView::default();
        for member in &view.members {
            let Some(counted) = self.members.get(&member.character) else {
                continue;
            };
            let mut counted = counted.clone();
            counted.per_minute = counted.rate(now);
            out.damage = out.damage.saturating_add(counted.damage);
            out.highest_damage = out.highest_damage.max(counted.damage);
            out.monster_kills = out.monster_kills.saturating_add(counted.monster_kills);
            out.player_kills = out.player_kills.saturating_add(counted.player_kills);
            out.monster_deaths = out.monster_deaths.saturating_add(counted.monster_deaths);
            out.player_deaths = out.player_deaths.saturating_add(counted.player_deaths);
            out.members.push(counted);
        }
        out
    }
}
