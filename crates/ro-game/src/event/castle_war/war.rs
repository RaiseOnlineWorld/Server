//! The Castle Defence War as a state machine without instances, clans and database (Phase 7 Task 23a). **Not wired:**
//! the monument (`BP_CastleDefenseWarCrystal_C`), the doors and the way in are not among the classes of our level export, and how a hit
//! on the monument reaches the server is not known. One war runs for all channels, so its owner is the director.
//!
//! - **Who enters** (official, PN 10.0.0): the first [`CastleWarConfig::maximum_clans`] clans of the ranking, and the
//!   owner's side: its clan and the clans of its alliance. A player without a clan never does. The client shows no way
//!   to register: a clan takes part by a member that enters (`guessed`), during the preparation or later.
//! - **Seats.** So many for each clan (`guessed`: the owner's side counts clan by clan too), so many for the war.
//! - **The preparation** is part of the length. When it ends without a clan that attacks, the war is cancelled.
//! - **The monument** belongs to the owner's side at the start. The clan that takes it last holds it; whoever holds it
//!   for [`CastleWarConfig::hold_minutes`] without a capture wins the castle (official, PN 12.0.1). Taken by the
//!   owner's side, nobody attacks with a clock. When the time is up the clan that destroyed the crystal last wins
//!   (official: forum thread 20959, PN 10.0.0; `docs/phase-9/world-events-plan.md`), else the owner keeps it.
//! - **A castle without an owner** has no side to defend it: every clan attacks, and nobody owns it if none holds the
//!   monument long enough.
//!
//! A stop of the server ends the war and leaves the castle to its owner (`world/event/restart.rs`).

use std::collections::BTreeMap;
use std::time::Duration;

use jiff::Timestamp;
use ro_content::event::config::CastleWarConfig;
use ro_protocol::enums::ECastleDefenseWarStatement;
use ro_util::ClanId;

const SECONDS_PER_MINUTE: u64 = 60;

/// The clan of a player that wants to enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarClan {
    /// The clan.
    pub id: ClanId,
    /// The clan that leads its alliance, itself if it does.
    pub alliance: Option<ClanId>,
    /// Its place in the ranking, 1 = the first; `None` = it has none.
    pub place: Option<u32>,
}

/// Why a player stays outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WarRefusal {
    /// No war runs.
    #[error("no war runs")]
    Closed,
    /// A punishment forbids it to the player.
    #[error("punished")]
    Punished,
    /// The player has no clan.
    #[error("no clan")]
    NoClan,
    /// Its clan is not among the first of the ranking.
    #[error("the clan is not among the first of the ranking")]
    Rank,
    /// The seats of its clan are taken.
    #[error("the seats of the clan are taken")]
    ClanFull,
    /// The war is full.
    #[error("the war is full")]
    Full,
}

/// How a war ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarEnd {
    /// Nobody attacked: it did not take place. The owner stays.
    Cancelled,
    /// The castle belongs to this clan now; the owner before, when nobody won it. `None` = to nobody.
    Decided(Option<ClanId>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Preparation,
    Fight,
    Over(WarEnd),
}

/// Who holds the monument against the owner's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Holder {
    clan: ClanId,
    wins_at: Timestamp,
}

/// What the client shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarStatus {
    /// The state.
    pub statement: ECastleDefenseWarStatement,
    /// When it changes by itself; `None` = the war is over.
    pub next_change: Option<Timestamp>,
    /// The attacker at the monument, else the owner.
    pub holder: Option<ClanId>,
}

/// What every client is told of the war (`Client_CastleDefenseWarStatusUpdate`, K390 (3)), with the zone it is fought
/// in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastleWarView {
    /// The status.
    pub status: WarStatus,
    /// The name of the clan the status names (the holder, else the owner); empty when it is not known.
    pub owner_clan_name: String,
    /// The zone of the war (zone 5000, K399 (1)); `None` = the definition names none.
    pub zone: Option<ro_util::ZoneId>,
    /// The level of the zone it is fought on (`L_CastleDefenceWar`, in a room of its own); `None` = every level of the
    /// zone.
    pub level_path: Option<String>,
}

impl CastleWarView {
    /// Whether the war runs (its preparation or its fight) in an instance of `zone` on the level `level_path`: Narungard's
    /// channels share the zone number with the war's room, not its level (K399 (1)).
    pub fn runs_on(&self, zone: ro_util::ZoneId, level_path: &str) -> bool {
        let is_running = matches!(
            self.status.statement,
            ECastleDefenseWarStatement::WaitingPrepare | ECastleDefenseWarStatement::Running
        );
        is_running
            && self.zone == Some(zone)
            && self
                .level_path
                .as_deref()
                .is_none_or(|level| level == level_path)
    }
}

/// One war.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastleWar {
    config: CastleWarConfig,
    owner: Option<ClanId>,
    /// The clan that leads the owner's alliance.
    alliance: Option<ClanId>,
    phase: Phase,
    fight_at: Timestamp,
    ends_at: Timestamp,
    holder: Option<Holder>,
    /// The clans that took part, with whether they attack and their players inside.
    clans: BTreeMap<ClanId, Party>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Party {
    attacks: bool,
    inside: u16,
}

fn after(at: Timestamp, length: Duration) -> Timestamp {
    at.checked_add(length).unwrap_or(Timestamp::MAX)
}

impl CastleWar {
    /// The preparation begins at `now`. `length` is the whole war with it. `owner` = the clan the castle belongs to and
    /// the clan that leads its alliance.
    pub fn begin(
        config: CastleWarConfig,
        preparation: Duration,
        length: Duration,
        owner: Option<(ClanId, Option<ClanId>)>,
        now: Timestamp,
    ) -> Self {
        Self {
            config,
            owner: owner.map(|(clan, _)| clan),
            alliance: owner.and_then(|(_, alliance)| alliance),
            phase: Phase::Preparation,
            fight_at: after(now, preparation.min(length)),
            ends_at: after(now, length),
            holder: None,
            clans: BTreeMap::new(),
        }
    }

    /// Whether `clan` stands on the owner's side.
    pub fn defends(&self, clan: &WarClan) -> bool {
        self.owner == Some(clan.id)
            || (self.owner.is_some() && self.alliance.is_some() && self.alliance == clan.alliance)
    }

    /// A player of `clan` comes in; its clan takes part from now on. `is_punished` = a punishment keeps the player out
    /// now ([`crate::moderation::punishment::Forbidden::CastleWar`]).
    ///
    /// # Errors
    /// [`WarRefusal`]; nothing changed then.
    pub fn enter(&mut self, clan: Option<WarClan>, is_punished: bool) -> Result<(), WarRefusal> {
        if matches!(self.phase, Phase::Over(_)) {
            return Err(WarRefusal::Closed);
        }
        if is_punished {
            return Err(WarRefusal::Punished);
        }
        let clan = clan.ok_or(WarRefusal::NoClan)?;
        let defends = self.defends(&clan);
        let most = u32::from(self.config.maximum_clans.get());
        if !defends && clan.place.is_none_or(|place| place > most) {
            return Err(WarRefusal::Rank);
        }
        let inside: u32 = self.clans.values().map(|p| u32::from(p.inside)).sum();
        if inside >= u32::from(self.config.maximum_players.get()) {
            return Err(WarRefusal::Full);
        }
        let own = self.clans.get(&clan.id).map_or(0, |party| party.inside);
        if own >= self.config.clan_seats.get() {
            return Err(WarRefusal::ClanFull);
        }
        self.clans.insert(
            clan.id,
            Party {
                attacks: !defends,
                inside: own.saturating_add(1),
            },
        );
        Ok(())
    }

    /// A player of `clan` is gone. Its clan still takes part.
    pub fn leave(&mut self, clan: ClanId) {
        if let Some(party) = self.clans.get_mut(&clan) {
            party.inside = party.inside.saturating_sub(1);
        }
    }

    /// The owner's clan is disbanded: the castle is free, and its former allies attack like everybody else.
    pub fn owner_disbanded(&mut self) {
        self.owner = None;
        self.alliance = None;
        for party in self.clans.values_mut() {
            party.attacks = true;
        }
    }

    /// A player of `clan` takes the monument. `false` = nothing changes: no fight runs, the clan takes no part, or its
    /// side has it already.
    pub fn captured(&mut self, clan: ClanId, now: Timestamp) -> bool {
        self.advance(now);
        if self.phase != Phase::Fight {
            return false;
        }
        let Some(party) = self.clans.get(&clan) else {
            return false;
        };
        let holder = party.attacks.then(|| Holder {
            clan,
            wins_at: after(
                now,
                Duration::from_secs(
                    u64::from(self.config.hold_minutes.get()).saturating_mul(SECONDS_PER_MINUTE),
                ),
            ),
        });
        let changes = holder.map(|new| new.clan) != self.holder.map(|old| old.clan);
        if changes {
            self.holder = holder;
        }
        changes
    }

    /// Looks at the clock; whether something changed.
    pub fn advance(&mut self, now: Timestamp) -> bool {
        let before = self.phase;
        if self.phase == Phase::Preparation && self.fight_at <= now {
            self.phase = if self.clans.values().any(|party| party.attacks) {
                Phase::Fight
            } else {
                Phase::Over(WarEnd::Cancelled)
            };
        }
        if self.phase == Phase::Fight {
            let won = self
                .holder
                .filter(|holder| holder.wins_at <= now && holder.wins_at <= self.ends_at);
            if let Some(holder) = won {
                self.phase = Phase::Over(WarEnd::Decided(Some(holder.clan)));
            } else if self.ends_at <= now {
                // The last destroyer wins when the time is up; without one the owner keeps the castle.
                let last = self.holder.map(|holder| holder.clan).or(self.owner);
                self.phase = Phase::Over(WarEnd::Decided(last));
            }
        }
        self.phase != before
    }

    /// How it ended; `None` = it runs.
    pub const fn end(&self) -> Option<WarEnd> {
        match self.phase {
            Phase::Over(end) => Some(end),
            Phase::Preparation | Phase::Fight => None,
        }
    }

    /// What the client shows.
    pub fn status(&self) -> WarStatus {
        let (statement, next_change) = match self.phase {
            Phase::Preparation => (
                ECastleDefenseWarStatement::WaitingPrepare,
                Some(self.fight_at),
            ),
            Phase::Fight => {
                let next = self
                    .holder
                    .map_or(self.ends_at, |h| h.wins_at.min(self.ends_at));
                (ECastleDefenseWarStatement::Running, Some(next))
            }
            Phase::Over(_) => (ECastleDefenseWarStatement::Finished, None),
        };
        WarStatus {
            statement,
            next_change,
            holder: self.holder.map(|holder| holder.clan).or(self.owner),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use std::num::{NonZeroU8, NonZeroU16};

    use super::*;

    const OWNER: ClanId = ClanId(1);
    const ALLY: ClanId = ClanId(2);
    const WOLVES: ClanId = ClanId(3);
    const BEARS: ClanId = ClanId(4);

    fn config() -> CastleWarConfig {
        CastleWarConfig {
            hold_minutes: NonZeroU16::new(30).unwrap(),
            maximum_clans: NonZeroU8::new(15).unwrap(),
            clan_seats: NonZeroU16::new(2).unwrap(),
            maximum_players: NonZeroU16::new(5).unwrap(),
            tax_share_percent: 3,
            maximum_tax_balance: None,
            level_path: None,
        }
    }

    /// `minutes` after the start of the preparation.
    fn at(minutes: i64) -> Timestamp {
        Timestamp::from_second(1_797_937_200 + minutes * 60).unwrap()
    }

    fn clan(id: ClanId, place: u32) -> WarClan {
        WarClan {
            id,
            alliance: (id == ALLY).then_some(OWNER),
            place: Some(place),
        }
    }

    fn war() -> CastleWar {
        let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
        let owner = Some((OWNER, Some(OWNER)));
        CastleWar::begin(config(), minutes(10), minutes(60), owner, at(0))
    }

    /// A war with the owner, its ally and two attackers, in the fight.
    fn fight() -> CastleWar {
        let mut war = war();
        for (id, place) in [(OWNER, 99), (ALLY, 99), (WOLVES, 1), (BEARS, 15)] {
            war.enter(Some(clan(id, place)), false).unwrap();
        }
        assert!(war.advance(at(10)));
        war
    }

    #[test]
    fn clan_sixteen_is_refused() {
        let mut war = war();
        assert_eq!(war.enter(None, false), Err(WarRefusal::NoClan));
        assert_eq!(
            war.enter(Some(clan(WOLVES, 16)), false),
            Err(WarRefusal::Rank)
        );
        let unranked = WarClan {
            place: None,
            ..clan(WOLVES, 1)
        };
        assert_eq!(war.enter(Some(unranked), false), Err(WarRefusal::Rank));
        assert_eq!(war.enter(Some(clan(WOLVES, 15)), false), Ok(()));
        // The owner's side needs no place.
        assert_eq!(war.enter(Some(clan(ALLY, 99)), false), Ok(()));
    }

    #[test]
    fn full_war_refuses_entry() {
        let mut war = fight();
        assert_eq!(war.enter(Some(clan(WOLVES, 1)), false), Ok(()));
        assert_eq!(
            war.enter(Some(clan(BEARS, 15)), false),
            Err(WarRefusal::Full)
        );
        war.leave(OWNER);
        assert_eq!(
            war.enter(Some(clan(WOLVES, 1)), false),
            Err(WarRefusal::ClanFull)
        );
        assert_eq!(war.enter(Some(clan(BEARS, 15)), false), Ok(()));
    }

    #[test]
    fn a_war_nobody_attacks_is_cancelled() {
        let mut war = war();
        war.enter(Some(clan(OWNER, 1)), false).unwrap();
        assert!(!war.advance(at(9)));
        assert!(war.advance(at(10)));
        assert_eq!(war.end(), Some(WarEnd::Cancelled));
        assert_eq!(
            war.enter(Some(clan(WOLVES, 1)), false),
            Err(WarRefusal::Closed)
        );
    }

    #[test]
    fn holding_time_restarts_when_the_holder_changes() {
        let mut war = fight();
        assert!(war.captured(WOLVES, at(12)));
        assert!(!war.captured(WOLVES, at(20)), "its own time runs on");
        assert_eq!(war.status().next_change, Some(at(42)));
        assert!(war.captured(BEARS, at(25)));
        assert!(!war.advance(at(54)));
        assert!(war.advance(at(55)));
        assert_eq!(war.end(), Some(WarEnd::Decided(Some(BEARS))));
    }

    #[test]
    fn ally_cannot_attack_the_defender() {
        let mut war = fight();
        assert!(!war.captured(ALLY, at(11)), "its side has the monument");
        assert!(war.captured(WOLVES, at(12)));
        assert!(war.captured(ALLY, at(30)));
        assert_eq!(war.status().holder, Some(OWNER));
        war.advance(at(60));
        assert_eq!(war.end(), Some(WarEnd::Decided(Some(OWNER))));
    }

    #[test]
    fn the_last_destroyer_wins_when_the_time_is_up() {
        let mut war = fight();
        // Too late to hold it for half an hour.
        assert!(war.captured(WOLVES, at(31)));
        assert_eq!(war.status().next_change, Some(at(60)));
        // Looked at late: the end counts, not the look.
        assert!(war.advance(at(90)));
        assert_eq!(war.end(), Some(WarEnd::Decided(Some(WOLVES))));
        assert!(!war.captured(BEARS, at(91)));
        // The last moment is in time.
        let mut war = fight();
        war.captured(WOLVES, at(30));
        war.advance(at(90));
        assert_eq!(war.end(), Some(WarEnd::Decided(Some(WOLVES))));
    }

    #[test]
    fn disbanded_owner_leaves_the_castle_free() {
        let mut war = fight();
        war.owner_disbanded();
        assert!(!war.defends(&clan(ALLY, 1)));
        assert_eq!(war.status().holder, None);
        assert!(war.captured(ALLY, at(12)), "the former ally is alone");
        assert!(war.captured(WOLVES, at(40)));
        war.advance(at(60));
        assert_eq!(war.end(), Some(WarEnd::Decided(Some(WOLVES))));
        // Nobody destroyed it: the castle stays free.
        let mut war = fight();
        war.owner_disbanded();
        war.advance(at(60));
        assert_eq!(war.end(), Some(WarEnd::Decided(None)));
    }

    #[test]
    fn a_stranger_takes_nothing() {
        let mut war = war();
        war.enter(Some(clan(WOLVES, 1)), false).unwrap();
        assert!(!war.captured(WOLVES, at(5)), "the preparation runs");
        assert!(!war.captured(ClanId(77), at(12)));
    }

    #[test]
    fn a_punished_player_stays_outside_and_its_clan_takes_no_part() {
        let mut war = war();
        let wolves = Some(clan(WOLVES, 1));
        assert_eq!(war.enter(wolves, true), Err(WarRefusal::Punished));
        let mut without = war.clone();
        assert_eq!(without.enter(wolves, false), Ok(()));
        war.advance(at(10));
        without.advance(at(10));
        assert_eq!((war.end(), without.end()), (Some(WarEnd::Cancelled), None));
    }

    /// K399 (1): the war runs on its own level of zone 5000, not on Narungard's channels of the same number; a view
    /// without a level runs on every level of its zone, and a war that is over runs nowhere.
    #[test]
    fn a_war_runs_on_its_level_of_its_zone() {
        const CASTLE: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";
        const NARUNGARD: &str = "/Game/Maps/Narungard/L_Narungard";
        let zone = ro_util::ZoneId(5000);
        let view = |statement, level: Option<&str>| CastleWarView {
            status: WarStatus {
                statement,
                next_change: None,
                holder: None,
            },
            owner_clan_name: String::new(),
            zone: Some(zone),
            level_path: level.map(str::to_owned),
        };
        let running = view(ECastleDefenseWarStatement::Running, Some(CASTLE));
        assert!(running.runs_on(zone, CASTLE));
        assert!(!running.runs_on(zone, NARUNGARD), "Narungard's channels");
        assert!(
            !running.runs_on(ro_util::ZoneId(7000), CASTLE),
            "another zone"
        );
        let preparing = view(ECastleDefenseWarStatement::WaitingPrepare, Some(CASTLE));
        assert!(preparing.runs_on(zone, CASTLE), "the preparation");
        let anywhere = view(ECastleDefenseWarStatement::Running, None);
        assert!(anywhere.runs_on(zone, NARUNGARD), "no level: every level");
        let over = view(ECastleDefenseWarStatement::Finished, Some(CASTLE));
        assert!(!over.runs_on(zone, CASTLE), "the war is over");
    }
}
