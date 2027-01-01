//! The fight for the boss of Titan's Arena (the Five Clan mode) as a state machine without instances, clans and
//! database. One fight runs for all channels, so the director owns it. The rules and their sources:
//! `docs/phase-9/world-events-plan.md` and `docs/research/guide/events-2026-12-29.md` section 7 (official patch notes
//! 10.0.0 item 32, 10.0.4 and 12.0.1; the official forum post F20957, edited 27 Mar 2025; K394 with the controller note
//! that the official rules replace its guess; K409 (8)).
//!
//! - **Who enters:** a clan among the first [`FiveClanConfig::nation_places`] of its own nation's clan ranking (PN
//!   12.0.1: the first clan of each nation). A clan takes part by a member that enters (`guessed`, as the castle war)
//!   and takes the lowest free base of the [`FiveClanConfig::maximum_clans`].
//! - **The boss appears** a moment after the map opens, drawn between the two [`FiveClanConfig::boss_delay_seconds`]
//!   (F20957: 5 to 7 minutes; the even draw is `guessed`): the preparation ends and the fight begins, and the bases'
//!   doors open with it. A boss slain in an earlier fight comes back only [`FiveClanConfig::boss_respawn_hours`] after
//!   its death (PN 10.0.4: 72 h); a stop of the server forgets its death, as every boss's wait (K64 D4).
//! - **A crystal** stands before every base. Destroyed, it kills the players of its clan on the map and costs the clan
//!   a loss; at [`FiveClanConfig::crystal_losses`] the clan is out for [`FiveClanConfig::out_hours`].
//! - **Deaths** are counted; there is no death limit (F20957 removed PN 10.0.0's 5 deaths). Death rights stay a
//!   setting: a character that died [`FiveClanConfig::death_rights`] times, when they are set, is out for the same
//!   hours.
//! - **The boss:** below [`FiveClanConfig::closed_below_percent`] of its health nobody enters any more; below
//!   [`FiveClanConfig::last_clan_below_percent`] the clan with the most players on the map stays and the others are
//!   out (a tie goes to the lowest base, `guessed`); that clan's players outside may come back.
//! - **The winner:** the clan whose player kills the boss; its drops go the normal way of a monster's loot. When the
//!   time is up first, nobody wins (`guessed`). A preparation that ends without a clan cancels the run (`guessed`).
//! - Ours: a clan or character back after its time out has no losses or deaths (`guessed`).
//!
//! A stop of the server ends the fight ([`crate::world::event::restart`]).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use jiff::Timestamp;
use rand::RngExt;
use ro_content::event::config::FiveClanConfig;
use ro_util::{CharacterId, ClanId, NpcId, ZoneId};

const SECONDS_PER_HOUR: u64 = 3_600;
/// The first base; the bases count up to [`FiveClanConfig::maximum_clans`].
const FIRST_BASE: u8 = 1;

/// The class of the arena's crystals (`/Game/MMO/AI/ATeam_Kristal`): the game mode's default `CrystalClass` (RE
/// FC-CLASS) and the class of all five crystals placed in `L_ClanBoss_5v5`, one per base (level export v10).
pub const CRYSTAL_CLASS: &str = "/Game/MMO/AI/ATeam_Kristal.ATeam_Kristal_C";

/// The clan of a player that wants to enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FiveClanEntrant {
    /// The clan.
    pub id: ClanId,
    /// Its place in its own nation's clan ranking, 1 = the first; `None` = it has none.
    pub place: Option<u32>,
}

/// Why a player stays outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FiveClanRefusal {
    /// No fight runs.
    #[error("no five clan fight runs")]
    Closed,
    /// A punishment forbids it to the player.
    #[error("punished")]
    Punished,
    /// The player has no clan.
    #[error("no clan")]
    NoClan,
    /// Its clan is not among the first of its nation's ranking.
    #[error("the clan is not among the first of its nation's ranking")]
    Rank,
    /// The seats of its clan are taken.
    #[error("the seats of the clan are taken")]
    ClanFull,
    /// Its clan lost its crystal too often, or the boss's last stage left it out.
    #[error("the clan is out")]
    Out,
    /// The character has no death right left.
    #[error("the character is out")]
    NoDeathRight,
    /// The boss's health is below the share at which nobody enters.
    #[error("the boss is too weak to enter")]
    BossWeak,
    /// Every base is taken.
    #[error("every base is taken")]
    Bases,
}

/// How a fight ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FiveClanEnd {
    /// No clan came: it did not take place.
    Cancelled,
    /// The boss died to a player of this clan; `None` = the time was up first, or its killer had no clan of the fight.
    Decided(Option<ClanId>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Preparation,
    Fight,
    Over(FiveClanEnd),
}

/// A clan of the fight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Party {
    base: u8,
    inside: u16,
    losses: u8,
    /// Until when it is out; `None` = it stands.
    out_until: Option<Timestamp>,
}

impl Party {
    fn is_out(&self, now: Timestamp) -> bool {
        self.out_until.is_some_and(|until| now < until)
    }
}

/// A character's deaths in the fight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Fighter {
    deaths: u8,
    out_until: Option<Timestamp>,
}

impl Fighter {
    fn is_out(&self, now: Timestamp) -> bool {
        self.out_until.is_some_and(|until| now < until)
    }
}

/// A crystal that fell: whose it was, and what it cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrystalFall {
    /// The clan of its base.
    pub clan: ClanId,
    /// The clan's losses now.
    pub losses: u8,
    /// The clan is out now.
    pub is_out: bool,
}

/// A death in the fight and what it cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathCount {
    /// The character's deaths now.
    pub deaths: u8,
    /// The character is out now.
    pub is_out: bool,
}

/// What the boss's health changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossStage {
    /// Nobody enters any more.
    Closed,
    /// Only this clan stays; the others are out.
    LastClan(ClanId),
}

/// What the instances need of the fight: whether it runs, where, its crystal and boss, the clans by base, and who is
/// out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiveClanView {
    /// Its preparation or its fight runs.
    pub is_running: bool,
    /// Its fight runs: the boss's moment came, and the bases' doors are open (F20957).
    pub is_fighting: bool,
    /// The boss should stand: the fight runs and the boss is back from its last death (PN 10.0.4).
    pub boss_due: bool,
    /// The zone of the fight (Titan's Arena); `None` = the definition names none.
    pub zone: Option<ZoneId>,
    /// The NPC of the crystals.
    pub crystal_npc: NpcId,
    /// The boss.
    pub boss_npc: NpcId,
    /// A player dead longer than this is put out.
    pub dead_out: Duration,
    /// The standing clans, by base.
    pub bases: BTreeMap<u8, ClanId>,
    /// The clans that are out.
    pub out: BTreeSet<ClanId>,
    /// The characters that are out.
    pub out_characters: BTreeSet<CharacterId>,
}

/// One fight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiveClan {
    config: FiveClanConfig,
    phase: Phase,
    /// When the map opened.
    started: Timestamp,
    fight_at: Timestamp,
    ends_at: Timestamp,
    clans: BTreeMap<ClanId, Party>,
    fighters: BTreeMap<CharacterId, Fighter>,
    /// The boss's lowest health seen, percent.
    boss_percent: u8,
    /// The clan the boss's last stage left; `None` = not reached.
    last_clan: Option<ClanId>,
    /// When the boss was last slain, in this fight or an earlier one; `None` = not since the start of the server.
    boss_slain_at: Option<Timestamp>,
}

fn after(at: Timestamp, length: Duration) -> Timestamp {
    at.checked_add(length).unwrap_or(Timestamp::MAX)
}

/// The whole boss, percent.
const FULL_HEALTH: u8 = 100;

impl FiveClan {
    /// The preparation begins at `now`. `length` is the whole fight with it.
    pub fn begin(
        config: FiveClanConfig,
        preparation: Duration,
        length: Duration,
        now: Timestamp,
    ) -> Self {
        Self {
            config,
            phase: Phase::Preparation,
            started: now,
            fight_at: after(now, preparation.min(length)),
            ends_at: after(now, length),
            clans: BTreeMap::new(),
            fighters: BTreeMap::new(),
            boss_percent: FULL_HEALTH,
            last_clan: None,
            boss_slain_at: None,
        }
    }

    /// The same fight, its boss last slain at `at` (an earlier fight's, [`Self::boss_slain_at`]).
    #[must_use]
    pub fn after_slain(mut self, at: Option<Timestamp>) -> Self {
        self.boss_slain_at = at;
        self
    }

    /// When the boss was last slain; `None` = not since the start of the server.
    pub const fn boss_slain_at(&self) -> Option<Timestamp> {
        self.boss_slain_at
    }

    /// Draws the boss's moment, evenly between the two [`FiveClanConfig::boss_delay_seconds`] after the map opened
    /// (F20957: 5 to 7 minutes; `guessed`): the preparation ends then. Only while the preparation runs; never after
    /// the fight's end.
    pub fn draw_boss_delay(&mut self, rng: &mut impl rand::Rng) {
        if self.phase != Phase::Preparation {
            return;
        }
        let [first, second] = self.config.boss_delay_seconds;
        let seconds = rng.random_range(first.min(second)..=first.max(second));
        self.fight_at =
            after(self.started, Duration::from_secs(u64::from(seconds))).min(self.ends_at);
    }

    /// Whether the boss is back from its last death at `now` (PN 10.0.4).
    fn boss_is_back(&self, now: Timestamp) -> bool {
        let away = Duration::from_secs(
            u64::from(self.config.boss_respawn_hours.get()).saturating_mul(SECONDS_PER_HOUR),
        );
        self.boss_slain_at
            .is_none_or(|slain| after(slain, away) <= now)
    }

    fn out_for(&self) -> Duration {
        Duration::from_secs(u64::from(self.config.out_hours.get()).saturating_mul(SECONDS_PER_HOUR))
    }

    fn is_closed(&self) -> bool {
        self.boss_percent < self.config.closed_below_percent
    }

    /// The player `character` of `clan` comes in at `now`; its clan takes part from now on. `is_punished` = a
    /// punishment keeps the player out now. `Ok` is the base of its clan.
    ///
    /// # Errors
    /// [`FiveClanRefusal`]; nothing changed then.
    pub fn enter(
        &mut self,
        character: CharacterId,
        clan: Option<FiveClanEntrant>,
        is_punished: bool,
        now: Timestamp,
    ) -> Result<u8, FiveClanRefusal> {
        self.advance(now);
        if matches!(self.phase, Phase::Over(_)) {
            return Err(FiveClanRefusal::Closed);
        }
        if is_punished {
            return Err(FiveClanRefusal::Punished);
        }
        let clan = clan.ok_or(FiveClanRefusal::NoClan)?;
        let most = u32::from(self.config.nation_places.get());
        if clan.place.is_none_or(|place| place > most) {
            return Err(FiveClanRefusal::Rank);
        }
        if self
            .fighters
            .get(&character)
            .is_some_and(|fighter| fighter.is_out(now))
        {
            return Err(FiveClanRefusal::NoDeathRight);
        }
        // Below the first share nobody enters; below the second the clan that stayed may come back.
        if self.is_closed() && self.last_clan != Some(clan.id) {
            return Err(FiveClanRefusal::BossWeak);
        }
        let seats = self.config.clan_seats.get();
        let base = if let Some(party) = self.clans.get_mut(&clan.id) {
            if party.is_out(now) {
                return Err(FiveClanRefusal::Out);
            }
            if party.inside >= seats {
                return Err(FiveClanRefusal::ClanFull);
            }
            if party.out_until.is_some() {
                party.out_until = None;
                party.losses = 0;
            }
            party.inside = party.inside.saturating_add(1);
            party.base
        } else {
            let taken: BTreeSet<u8> = self.clans.values().map(|party| party.base).collect();
            let base = (FIRST_BASE..=self.config.maximum_clans.get())
                .find(|base| !taken.contains(base))
                .ok_or(FiveClanRefusal::Bases)?;
            self.clans.insert(
                clan.id,
                Party {
                    base,
                    inside: 1,
                    losses: 0,
                    out_until: None,
                },
            );
            base
        };
        if let Some(fighter) = self.fighters.get_mut(&character)
            && fighter.out_until.is_some()
        {
            *fighter = Fighter::default();
        }
        Ok(base)
    }

    /// A player of `clan` is gone. Its clan still takes part.
    pub fn leave(&mut self, clan: ClanId) {
        if let Some(party) = self.clans.get_mut(&clan) {
            party.inside = party.inside.saturating_sub(1);
        }
    }

    /// The crystal of `base` was destroyed at `now`. `None` = nothing changes: no fight runs, or no standing clan has
    /// the base.
    pub fn crystal_destroyed(&mut self, base: u8, now: Timestamp) -> Option<CrystalFall> {
        self.advance(now);
        if self.phase != Phase::Fight {
            return None;
        }
        let out_for = self.out_for();
        let most = self.config.crystal_losses.get();
        let (clan, party) = self
            .clans
            .iter_mut()
            .find(|(_, party)| party.base == base && !party.is_out(now))?;
        party.losses = party.losses.saturating_add(1);
        let is_out = party.losses >= most;
        if is_out {
            party.out_until = Some(after(now, out_for));
            party.inside = 0;
        }
        Some(CrystalFall {
            clan: *clan,
            losses: party.losses,
            is_out,
        })
    }

    /// The player `character` died on the map at `now`: it is counted, and with death rights set it costs one. `None` =
    /// no fight runs.
    pub fn died(&mut self, character: CharacterId, now: Timestamp) -> Option<DeathCount> {
        self.advance(now);
        if self.phase != Phase::Fight {
            return None;
        }
        let out_for = self.out_for();
        let rights = self.config.death_rights;
        let fighter = self.fighters.entry(character).or_default();
        if fighter.is_out(now) {
            return None;
        }
        fighter.deaths = fighter.deaths.saturating_add(1);
        let is_out = rights.is_some_and(|most| fighter.deaths >= most.get());
        if is_out {
            fighter.out_until = Some(after(now, out_for));
        }
        Some(DeathCount {
            deaths: fighter.deaths,
            is_out,
        })
    }

    /// The boss has `percent` of its health at `now`. `None` = no stage is reached by it.
    pub fn boss_health(&mut self, percent: u8, now: Timestamp) -> Option<BossStage> {
        self.advance(now);
        if self.phase != Phase::Fight || percent >= self.boss_percent {
            return None;
        }
        let was_closed = self.is_closed();
        self.boss_percent = percent;
        if percent < self.config.last_clan_below_percent && self.last_clan.is_none() {
            let out_for = self.out_for();
            let stays = self
                .clans
                .iter()
                .filter(|(_, party)| !party.is_out(now))
                .max_by(|(_, a), (_, b)| a.inside.cmp(&b.inside).then(b.base.cmp(&a.base)))
                .map(|(clan, _)| *clan)?;
            for (clan, party) in &mut self.clans {
                if *clan != stays && !party.is_out(now) {
                    party.out_until = Some(after(now, out_for));
                    party.inside = 0;
                }
            }
            self.last_clan = Some(stays);
            return Some(BossStage::LastClan(stays));
        }
        (!was_closed && self.is_closed()).then_some(BossStage::Closed)
    }

    /// The boss died to a player of `clan` at `now`: the clan wins when it takes part and stands. The boss stays away
    /// for its respawn hours from now on.
    pub fn boss_died(&mut self, clan: Option<ClanId>, now: Timestamp) -> bool {
        self.advance(now);
        if self.phase != Phase::Fight {
            return false;
        }
        self.boss_slain_at = Some(now);
        let winner =
            clan.filter(|clan| self.clans.get(clan).is_some_and(|party| !party.is_out(now)));
        self.phase = Phase::Over(FiveClanEnd::Decided(winner));
        true
    }

    /// Looks at the clock; whether something changed.
    pub fn advance(&mut self, now: Timestamp) -> bool {
        let before = self.phase;
        if self.phase == Phase::Preparation && self.fight_at <= now {
            self.phase = if self.clans.is_empty() {
                Phase::Over(FiveClanEnd::Cancelled)
            } else {
                Phase::Fight
            };
        }
        if self.phase == Phase::Fight && self.ends_at <= now {
            self.phase = Phase::Over(FiveClanEnd::Decided(None));
        }
        self.phase != before
    }

    /// How it ended; `None` = it runs.
    pub const fn end(&self) -> Option<FiveClanEnd> {
        match self.phase {
            Phase::Over(end) => Some(end),
            Phase::Preparation | Phase::Fight => None,
        }
    }

    /// When it changes by itself: the end of the preparation, then the end of the fight; `None` = it is over.
    pub const fn next_change(&self) -> Option<Timestamp> {
        match self.phase {
            Phase::Preparation => Some(self.fight_at),
            Phase::Fight => Some(self.ends_at),
            Phase::Over(_) => None,
        }
    }

    /// The base of `clan`; `None` = it takes no part.
    pub fn base_of(&self, clan: ClanId) -> Option<u8> {
        self.clans.get(&clan).map(|party| party.base)
    }

    /// What the instances need at `now`, in `zone`.
    pub fn view(&self, zone: Option<ZoneId>, now: Timestamp) -> FiveClanView {
        let mut bases = BTreeMap::new();
        let mut out = BTreeSet::new();
        for (clan, party) in &self.clans {
            if party.is_out(now) {
                out.insert(*clan);
            } else {
                bases.insert(party.base, *clan);
            }
        }
        FiveClanView {
            is_running: matches!(self.phase, Phase::Preparation | Phase::Fight),
            is_fighting: self.phase == Phase::Fight,
            boss_due: self.phase == Phase::Fight && self.boss_is_back(now),
            zone,
            crystal_npc: NpcId(self.config.crystal_npc_id),
            boss_npc: NpcId(self.config.boss_npc_id),
            dead_out: Duration::from_secs(u64::from(self.config.dead_out_seconds.get())),
            bases,
            out,
            out_characters: self
                .fighters
                .iter()
                .filter(|(_, fighter)| fighter.is_out(now))
                .map(|(character, _)| *character)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use std::num::{NonZeroU8, NonZeroU16};

    use rand::SeedableRng;
    use rand::rngs::Xoshiro256PlusPlus;

    use super::*;

    const WOLVES: ClanId = ClanId(1);
    const BEARS: ClanId = ClanId(2);
    const HAWKS: ClanId = ClanId(3);
    const ALI: CharacterId = CharacterId(11);
    const KAAN: CharacterId = CharacterId(12);

    /// The official rules (content 0913, 0985), with 3 seats per clan and the first 5 places of each nation so that the
    /// tests can seat several clans.
    fn config() -> FiveClanConfig {
        FiveClanConfig {
            maximum_clans: NonZeroU8::new(5).unwrap(),
            nation_places: NonZeroU8::new(5).unwrap(),
            clan_seats: NonZeroU16::new(3).unwrap(),
            crystal_losses: NonZeroU8::new(3).unwrap(),
            out_hours: NonZeroU16::new(5).unwrap(),
            crystal_npc_id: 4317,
            death_rights: None,
            boss_npc_id: 21005,
            closed_below_percent: 50,
            last_clan_below_percent: 20,
            dead_out_seconds: NonZeroU16::new(120).unwrap(),
            boss_delay_seconds: [300, 420],
            boss_respawn_hours: NonZeroU16::new(72).unwrap(),
            boss_spawn_group: "L_ClanBoss_5v5/titan_boss".to_owned(),
            refused_skills: Vec::new(),
            bases: Vec::new(),
        }
    }

    /// PN 10.0.0's 5 death rights, which F20957 removed: still a setting.
    fn with_death_rights() -> FiveClanConfig {
        FiveClanConfig {
            death_rights: NonZeroU8::new(5),
            ..config()
        }
    }

    /// `minutes` after the start of the preparation.
    fn at(minutes: i64) -> Timestamp {
        Timestamp::from_second(1_797_937_200 + minutes * 60).unwrap()
    }

    fn clan(id: ClanId, place: u32) -> Option<FiveClanEntrant> {
        Some(FiveClanEntrant {
            id,
            place: Some(place),
        })
    }

    /// A character of `clan`, one per call.
    fn someone(clan: ClanId, n: i64) -> CharacterId {
        CharacterId(i64::from(clan.0) * 100 + n)
    }

    fn fight() -> FiveClan {
        let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
        FiveClan::begin(config(), minutes(10), minutes(70), at(0))
    }

    /// Wolves on base 1 (two players), bears on base 2 (three), hawks on base 3 (one), in the fight.
    fn three() -> FiveClan {
        three_with(config())
    }

    /// [`three`] on `config`.
    fn three_with(config: FiveClanConfig) -> FiveClan {
        let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
        let mut five = FiveClan::begin(config, minutes(10), minutes(70), at(0));
        for (id, place, players) in [(WOLVES, 1, 2), (BEARS, 2, 3), (HAWKS, 5, 1)] {
            for n in 0..players {
                five.enter(someone(id, n), clan(id, place), false, at(1))
                    .unwrap();
            }
        }
        assert!(five.advance(at(10)));
        five
    }

    #[test]
    fn the_first_five_clans_take_the_lowest_free_bases() {
        let mut five = fight();
        assert_eq!(
            five.enter(ALI, None, false, at(1)),
            Err(FiveClanRefusal::NoClan)
        );
        assert_eq!(
            five.enter(ALI, clan(WOLVES, 6), false, at(1)),
            Err(FiveClanRefusal::Rank)
        );
        assert_eq!(
            five.enter(ALI, clan(WOLVES, 1), true, at(1)),
            Err(FiveClanRefusal::Punished)
        );
        assert_eq!(five.enter(ALI, clan(BEARS, 5), false, at(1)), Ok(1));
        assert_eq!(five.enter(KAAN, clan(WOLVES, 1), false, at(1)), Ok(2));
        for n in 0..2 {
            assert_eq!(
                five.enter(someone(BEARS, n), clan(BEARS, 5), false, at(2)),
                Ok(1)
            );
        }
        assert_eq!(
            five.enter(someone(BEARS, 9), clan(BEARS, 5), false, at(2)),
            Err(FiveClanRefusal::ClanFull)
        );
        let view = five.view(None, at(3));
        assert_eq!(view.bases, [(1, BEARS), (2, WOLVES)].into());
        assert!(view.is_running);
        assert_eq!(
            (view.crystal_npc, view.boss_npc, view.dead_out),
            (NpcId(4317), NpcId(21005), Duration::from_secs(120))
        );
    }

    #[test]
    fn a_preparation_without_a_clan_cancels_it_and_one_clan_fights() {
        let mut five = fight();
        assert!(five.advance(at(10)));
        assert_eq!(five.end(), Some(FiveClanEnd::Cancelled));
        let mut five = fight();
        five.enter(ALI, clan(WOLVES, 1), false, at(1)).unwrap();
        five.advance(at(10));
        assert_eq!(five.end(), None, "one clan fights the boss");
    }

    #[test]
    fn a_crystal_costs_its_clan_a_loss_and_three_put_it_out() {
        let mut five = three();
        assert_eq!(five.crystal_destroyed(4, at(11)), None, "a base nobody has");
        for (minute, losses) in [(11, 1), (12, 2)] {
            assert_eq!(
                five.crystal_destroyed(1, at(minute)),
                Some(CrystalFall {
                    clan: WOLVES,
                    losses,
                    is_out: false
                })
            );
        }
        assert_eq!(
            five.crystal_destroyed(1, at(13)).map(|fall| fall.is_out),
            Some(true)
        );
        assert_eq!(five.crystal_destroyed(1, at(14)), None, "it is out");
        assert_eq!(
            five.enter(ALI, clan(WOLVES, 1), false, at(14)),
            Err(FiveClanRefusal::Out)
        );
        let view = five.view(None, at(14));
        assert_eq!(view.bases, [(2, BEARS), (3, HAWKS)].into());
        assert_eq!(view.out, [WOLVES].into());
        assert_eq!(five.end(), None, "the boss decides, not the last clan");
    }

    /// PN 12.0.1: only the first clan of each nation's ranking enters (both are place 1 of their own ranking); the
    /// second of a ranking, or a clan without a place, stays out.
    #[test]
    fn only_the_first_clan_of_each_nation_enters() {
        let config = FiveClanConfig {
            nation_places: NonZeroU8::new(1).unwrap(),
            ..config()
        };
        let mut five = FiveClan::begin(
            config,
            Duration::from_secs(300),
            Duration::from_secs(3_600),
            at(0),
        );
        assert_eq!(five.enter(ALI, clan(WOLVES, 1), false, at(1)), Ok(1));
        assert_eq!(five.enter(KAAN, clan(BEARS, 1), false, at(1)), Ok(2));
        assert_eq!(
            five.enter(someone(HAWKS, 0), clan(HAWKS, 2), false, at(1)),
            Err(FiveClanRefusal::Rank)
        );
        assert_eq!(
            five.enter(
                someone(HAWKS, 1),
                Some(FiveClanEntrant {
                    id: HAWKS,
                    place: None
                }),
                false,
                at(1)
            ),
            Err(FiveClanRefusal::Rank)
        );
        assert_eq!(
            five.view(None, at(2)).bases,
            [(1, WOLVES), (2, BEARS)].into()
        );
    }

    /// F20957 (edited 27 Mar 2025): there is no death limit; every death is counted and nobody is put out for it.
    #[test]
    fn there_is_no_death_limit() {
        let mut five = three();
        let ali = someone(WOLVES, 0);
        for deaths in 1..=20 {
            assert_eq!(
                five.died(ali, at(10 + i64::from(deaths))),
                Some(DeathCount {
                    deaths,
                    is_out: false
                })
            );
        }
        assert!(five.view(None, at(31)).out_characters.is_empty());
        assert_eq!(five.enter(ali, clan(WOLVES, 1), false, at(31)), Ok(1));
    }

    #[test]
    fn the_fifth_death_puts_a_character_out_when_death_rights_are_set() {
        let mut five = fight();
        assert_eq!(five.died(ALI, at(5)), None, "the preparation runs");
        let mut five = three_with(with_death_rights());
        let ali = someone(WOLVES, 0);
        for deaths in 1..5 {
            assert_eq!(
                five.died(ali, at(10 + i64::from(deaths))),
                Some(DeathCount {
                    deaths,
                    is_out: false
                })
            );
        }
        assert_eq!(
            five.died(ali, at(20)),
            Some(DeathCount {
                deaths: 5,
                is_out: true
            })
        );
        assert_eq!(five.died(ali, at(21)), None, "out already");
        assert_eq!(five.view(None, at(21)).out_characters, [ali].into());
        assert_eq!(
            five.enter(ali, clan(WOLVES, 1), false, at(21)),
            Err(FiveClanRefusal::NoDeathRight)
        );
        // Five hours later it comes back with all its rights.
        let mut long = FiveClan::begin(
            with_death_rights(),
            Duration::from_secs(600),
            Duration::from_secs(36_000),
            at(0),
        );
        long.enter(ali, clan(WOLVES, 1), false, at(1)).unwrap();
        long.advance(at(10));
        for minute in 11..16 {
            long.died(ali, at(minute));
        }
        assert_eq!(
            long.enter(ali, clan(WOLVES, 1), false, at(15 + 299)),
            Err(FiveClanRefusal::NoDeathRight)
        );
        assert_eq!(long.enter(ali, clan(WOLVES, 1), false, at(15 + 300)), Ok(1));
        assert_eq!(long.died(ali, at(15 + 301)).map(|d| d.deaths), Some(1));
    }

    #[test]
    fn a_weak_boss_closes_the_entry_and_leaves_the_clan_with_most_players() {
        let mut five = three();
        assert_eq!(five.boss_health(60, at(11)), None);
        assert_eq!(five.boss_health(49, at(12)), Some(BossStage::Closed));
        assert_eq!(five.boss_health(45, at(12)), None, "closed once");
        assert_eq!(
            five.enter(KAAN, clan(HAWKS, 5), false, at(13)),
            Err(FiveClanRefusal::BossWeak)
        );
        assert_eq!(
            five.boss_health(70, at(13)),
            None,
            "healing changes nothing"
        );
        // The bears have three players on the map, the most.
        assert_eq!(
            five.boss_health(19, at(14)),
            Some(BossStage::LastClan(BEARS))
        );
        let view = five.view(None, at(14));
        assert_eq!(view.bases, [(2, BEARS)].into());
        assert_eq!(view.out, [WOLVES, HAWKS].into());
        five.leave(BEARS);
        assert_eq!(
            five.enter(someone(BEARS, 0), clan(BEARS, 2), false, at(15)),
            Ok(2),
            "the clan that stayed comes back"
        );
        assert_eq!(
            five.enter(someone(WOLVES, 0), clan(WOLVES, 1), false, at(15)),
            Err(FiveClanRefusal::BossWeak)
        );
    }

    #[test]
    fn a_tie_at_the_last_stage_goes_to_the_lowest_base() {
        let mut five = fight();
        for (id, place) in [(WOLVES, 1), (BEARS, 2)] {
            five.enter(someone(id, 0), clan(id, place), false, at(1))
                .unwrap();
        }
        five.advance(at(10));
        assert_eq!(
            five.boss_health(10, at(11)),
            Some(BossStage::LastClan(WOLVES))
        );
    }

    #[test]
    fn the_boss_dies_to_the_winning_clan() {
        let mut five = three();
        five.boss_health(10, at(20));
        assert!(five.boss_died(Some(BEARS), at(21)));
        assert_eq!(five.end(), Some(FiveClanEnd::Decided(Some(BEARS))));
        assert_eq!(five.next_change(), None);
        assert!(!five.boss_died(Some(BEARS), at(22)), "it is over");
        // A killer whose clan is out, or none, wins nothing.
        let mut five = three();
        five.boss_health(10, at(20));
        five.boss_died(Some(WOLVES), at(21));
        assert_eq!(five.end(), Some(FiveClanEnd::Decided(None)));
    }

    /// F20957: the boss appears, and the doors open, between 5 and 7 minutes after the map opens: the draw ends the
    /// preparation at a whole second within those bounds, different draws give different moments, and the view says
    /// the fight runs and the boss is due only from then on.
    #[test]
    fn the_boss_appears_between_five_and_seven_minutes_after_the_map_opens() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(7);
        let mut moments = BTreeSet::new();
        for _ in 0..50 {
            let mut five = FiveClan::begin(
                config(),
                Duration::from_secs(300),
                Duration::from_secs(3_600),
                at(0),
            );
            five.draw_boss_delay(&mut rng);
            let moment = five.next_change().unwrap();
            assert!(at(5) <= moment && moment <= at(7), "{moment}");
            moments.insert(moment);
        }
        assert!(moments.len() > 1, "a draw, not one fixed moment");
        let mut five = FiveClan::begin(
            config(),
            Duration::from_secs(300),
            Duration::from_secs(3_600),
            at(0),
        );
        five.enter(ALI, clan(WOLVES, 1), false, at(1)).unwrap();
        five.draw_boss_delay(&mut rng);
        let moment = five.next_change().unwrap();
        let before = five.view(None, at(4));
        assert!(before.is_running && !before.is_fighting && !before.boss_due);
        five.advance(moment);
        let after = five.view(None, moment);
        assert!(after.is_fighting && after.boss_due);
        // A draw once the fight runs changes nothing.
        five.draw_boss_delay(&mut rng);
        assert_eq!(five.next_change(), Some(at(60)));
    }

    /// PN 10.0.4 (K409 (8)): a slain boss comes back 72 hours after its death: a fight within them has no boss due; one
    /// after them has.
    #[test]
    fn a_slain_boss_comes_back_after_seventy_two_hours() {
        let mut five = three();
        assert!(five.view(None, at(11)).boss_due, "vacuum guard: due");
        assert!(five.boss_died(Some(BEARS), at(20)));
        let slain = five.boss_slain_at();
        assert_eq!(slain, Some(at(20)));
        let next = |start: i64| {
            let mut five = FiveClan::begin(
                config(),
                Duration::from_secs(300),
                Duration::from_secs(3_600),
                at(start),
            )
            .after_slain(slain);
            five.enter(ALI, clan(WOLVES, 1), false, at(start + 1))
                .unwrap();
            five.advance(at(start + 5));
            five
        };
        let hours = |hours: i64| hours * 60;
        let early = next(hours(72) + 20 - 10);
        assert!(early.view(None, at(hours(72) + 20 - 5)).is_fighting);
        assert!(!early.view(None, at(hours(72) + 20 - 5)).boss_due);
        assert!(
            early.view(None, at(hours(72) + 20)).boss_due,
            "due at the 72nd hour within the fight"
        );
        let late = next(hours(72) + 20);
        assert!(late.view(None, at(hours(72) + 25)).boss_due);
    }

    #[test]
    fn nobody_wins_when_the_time_is_up() {
        let mut five = three();
        assert_eq!(five.next_change(), Some(at(70)));
        assert!(!five.advance(at(69)));
        // Looked at late: the end counts, not the look.
        assert!(five.advance(at(500)));
        assert_eq!(five.end(), Some(FiveClanEnd::Decided(None)));
    }
}
