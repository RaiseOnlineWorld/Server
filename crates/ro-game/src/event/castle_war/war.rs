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
//!   for [`CastleWarConfig::hold_minutes`] without a capture wins the castle (official, PN 12.0.1). The owner's side
//!   defends with the same clock, counted from the fight's start or its last capture (K410 (10), PN 12.0.1, forum
//!   thread 20959: "the defending team must defend the monument for 30 minutes"). When the time is up the clan that
//!   destroyed the crystal last wins
//!   (official: forum thread 20959, PN 10.0.0; `docs/phase-9/world-events-plan.md`), else the owner keeps it.
//! - **A castle without an owner** has no side to defend it: every clan attacks, and nobody owns it if none holds the
//!   monument long enough.
//! - **The two sides** (official, PN 12.0.0 and PN 12.0.1): the clan that holds the castle and its allied clan defend;
//!   every other clan is a friend of every other and attacks only them ([`CastleWarView::side_of`]). Who holds the
//!   castle is the clan at the monument, else the owner; a clan of the holder's alliance never takes the monument from
//!   it. The alliance of a clan is what its players' clans say when they enter (the clans refuse a change while the war
//!   runs, K353 (2)), so the owner's alliance of the stored row gives way to the one its players bring. A clan the
//!   stored alliance let in as the owner's ally that attacks then, and is not among the first of the ranking, takes no
//!   part any more: its players are put out ([`CastleWar::take_put_out`]) and its next one is refused (`guessed`,
//!   `docs/phase-11/guessed-values-b26.md`). The same befalls the owner's former allies outside the ranking when the
//!   owner's clan disbands during the war (K424 (5), [`CastleWar::owner_disbanded`]).
//!
//! A stop of the server ends the war and leaves the castle to its owner (`world/event/restart.rs`).

use std::collections::BTreeMap;
use std::time::Duration;

use jiff::Timestamp;
use ro_content::event::config::CastleWarConfig;
use ro_protocol::enums::ECastleDefenseWarStatement;
use ro_util::ClanId;

use crate::event::side::EventSide;

const SECONDS_PER_MINUTE: u64 = 60;
/// The team of the side that holds the castle ([`EventSide::Team`]): the holder and its allied clan.
pub const DEFENDERS: u8 = 1;
/// The team of every other clan of the war: friends of each other (PN 12.0.1).
pub const ATTACKERS: u8 = 2;

/// A player's clan as the sides read it: the clan, and the clan that leads its alliance (the own one when it leads it;
/// `None` = no ally), as `ClanTag::alliance` says.
pub type SideClan = (ClanId, Option<ClanId>);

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
    /// The clan that leads the alliance of the holder ([`WarStatus::holder`]); `None` = the holder has no ally.
    pub holder_alliance: Option<ClanId>,
}

impl CastleWarView {
    /// Whether a player of `clan` stands on the side of the clan that holds the castle now: the holder itself, or a
    /// clan of its alliance (PN 12.0.0). Nobody without a holder, and no player without a clan.
    pub fn is_holder_side(&self, clan: Option<SideClan>) -> bool {
        let (Some((id, alliance)), Some(holder)) = (clan, self.status.holder) else {
            return false;
        };
        id == holder || (alliance.is_some() && alliance == self.holder_alliance)
    }

    /// The side a player of `clan` fights on in the war's room (PN 12.0.0, PN 12.0.1): while the fight runs the
    /// holder's side is [`DEFENDERS`] and every other clan [`ATTACKERS`], friends of each other; a player without a
    /// clan (a GM who looks on) fights nobody. During the preparation nobody fights (`guessed`: as in every other
    /// event's room; the official texts do not say). `None` = no war runs: the zone's rule decides. The caller asks
    /// only where the war runs ([`Self::runs_on`]).
    pub fn side_of(&self, clan: Option<SideClan>) -> Option<EventSide> {
        match self.status.statement {
            ECastleDefenseWarStatement::Running => {}
            ECastleDefenseWarStatement::WaitingPrepare => return Some(EventSide::Peace),
            _ => return None,
        }
        if clan.is_none() {
            return Some(EventSide::Peace);
        }
        let team = if self.is_holder_side(clan) {
            DEFENDERS
        } else {
            ATTACKERS
        };
        Some(EventSide::Team(team))
    }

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
    /// When the owner's side wins while it holds the monument (no `holder`): the fight's start or its last capture,
    /// and [`CastleWarConfig::hold_minutes`] (K410 (10)).
    defender_wins_at: Timestamp,
    /// The clans that took part, with their alliance and their players inside.
    clans: BTreeMap<ClanId, Party>,
    /// The clans put out since the director last asked ([`Self::take_put_out`]).
    put_out: Vec<ClanId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Party {
    /// The clan that leads its alliance, as its last player that entered said.
    alliance: Option<ClanId>,
    /// Its place in the ranking, the best one its players brought ([`best_place`]); `None` = none.
    place: Option<u32>,
    inside: u16,
    /// It takes no part any more: it came in on the owner's side, the owner's alliance turned out another one, and it
    /// is not among the first of the ranking. Its players inside still count for the seats until they are gone.
    is_out: bool,
}

/// How long a side must hold the monument to win ([`CastleWarConfig::hold_minutes`]).
fn hold_of(config: &CastleWarConfig) -> Duration {
    Duration::from_secs(u64::from(config.hold_minutes.get()).saturating_mul(SECONDS_PER_MINUTE))
}

/// The better of two ranking places, the lower number; a place over none. A clan's place is the best one its players
/// brought (`guessed`): each player brings the place the ranking service last told it, so a new member or one not told
/// yet brings none, and the clan's place must not depend on which of them entered last.
fn best_place(known: Option<u32>, brought: Option<u32>) -> Option<u32> {
    match (known, brought) {
        (Some(known), Some(brought)) => Some(known.min(brought)),
        (known, brought) => known.or(brought),
    }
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
        let fight_at = after(now, preparation.min(length));
        let defender_wins_at = after(fight_at, hold_of(&config));
        Self {
            config,
            owner: owner.map(|(clan, _)| clan),
            alliance: owner.and_then(|(_, alliance)| alliance),
            phase: Phase::Preparation,
            fight_at,
            ends_at: after(now, length),
            holder: None,
            defender_wins_at,
            clans: BTreeMap::new(),
            put_out: Vec::new(),
        }
    }

    /// Whether a clan of the ranking place `place` is among the first [`CastleWarConfig::maximum_clans`].
    fn is_ranked(&self, place: Option<u32>) -> bool {
        let most = u32::from(self.config.maximum_clans.get());
        place.is_some_and(|place| place <= most)
    }

    /// Whether `clan` stands on the owner's side.
    pub fn defends(&self, clan: &WarClan) -> bool {
        self.defends_with(clan.id, clan.alliance)
    }

    fn defends_with(&self, clan: ClanId, alliance: Option<ClanId>) -> bool {
        self.owner == Some(clan)
            || (self.owner.is_some() && self.alliance.is_some() && self.alliance == alliance)
    }

    /// Whether a player of `clan` says that the owner leads its alliance while no player of the owner has said the
    /// owner's alliance yet, and the owner's alliance as the war knows it is another one. The owner leads an alliance
    /// then, so the stored row is stale and gives way (`guessed`, like the owner's players' word, review event-3).
    fn shows_owners_alliance(&self, clan: &WarClan) -> bool {
        let Some(owner) = self.owner else {
            return false;
        };
        clan.id != owner
            && clan.alliance == Some(owner)
            && self.alliance != Some(owner)
            && !self.clans.contains_key(&owner)
    }

    /// Whether the clan `clan` of `party` attacks the owner's side.
    fn attacks(&self, clan: ClanId, party: &Party) -> bool {
        !self.defends_with(clan, party.alliance)
    }

    /// Whether `clan` (of `alliance`) stands on the side that holds the monument now: the attacker at it and its
    /// alliance, else the owner's side.
    fn holds(&self, clan: ClanId, alliance: Option<ClanId>) -> bool {
        match self.holder {
            Some(holder) => {
                let holder_alliance = self.alliance_of(holder.clan);
                clan == holder.clan || (alliance.is_some() && alliance == holder_alliance)
            }
            None => self.defends_with(clan, alliance),
        }
    }

    /// The clan that leads the alliance of `clan`, as its players said when they entered; the owner's alliance for
    /// the owner. `None` = it has no ally, or it took no part.
    pub fn alliance_of(&self, clan: ClanId) -> Option<ClanId> {
        if self.owner == Some(clan) {
            return self.alliance;
        }
        self.clans.get(&clan).and_then(|party| party.alliance)
    }

    /// The clan that leads the alliance of the clan that holds the castle now ([`WarStatus::holder`]).
    pub fn holder_alliance(&self) -> Option<ClanId> {
        self.status().holder.and_then(|clan| self.alliance_of(clan))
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
        let known = self.clans.get(&clan.id).copied();
        let place = best_place(known.and_then(|party| party.place), clan.place);
        let shows_owners_alliance = self.shows_owners_alliance(&clan);
        if !self.defends(&clan) && !shows_owners_alliance && !self.is_ranked(place) {
            return Err(WarRefusal::Rank);
        }
        let inside: u32 = self.clans.values().map(|p| u32::from(p.inside)).sum();
        if inside >= u32::from(self.config.maximum_players.get()) {
            return Err(WarRefusal::Full);
        }
        let own = known.map_or(0, |party| party.inside);
        if own >= self.config.clan_seats.get() {
            return Err(WarRefusal::ClanFull);
        }
        // The owner's players say its alliance now (PN 12.0.0: the alliance of the clan counts when the war begins).
        let is_owners_word = self.owner == Some(clan.id) && self.alliance != clan.alliance;
        if is_owners_word || shows_owners_alliance {
            self.alliance = clan.alliance;
            self.put_out_former_allies();
        }
        self.clans.insert(
            clan.id,
            Party {
                alliance: clan.alliance,
                place,
                inside: own.saturating_add(1),
                is_out: false,
            },
        );
        Ok(())
    }

    /// The owner's alliance turned out another one: every clan that attacks now without being among the first of the
    /// ranking takes no part any more (PN 10.0.0 names who enters; what becomes of such a clan is `guessed`). Each clan
    /// came in among the first or on the owner's side, and the best place only gets better, so these are the clans the
    /// former alliance let in.
    fn put_out_former_allies(&mut self) {
        let out: Vec<ClanId> = self
            .clans
            .iter()
            .filter(|(clan, party)| {
                !party.is_out && self.attacks(**clan, party) && !self.is_ranked(party.place)
            })
            .map(|(clan, _)| *clan)
            .collect();
        for clan in &out {
            if let Some(party) = self.clans.get_mut(clan) {
                party.is_out = true;
            }
        }
        self.put_out.extend(out);
    }

    /// The clans the war took no part of any more since the last call: the director sends their players out of the
    /// war's zone. Each is told once.
    pub fn take_put_out(&mut self) -> Vec<ClanId> {
        std::mem::take(&mut self.put_out)
    }

    /// A player of `clan` is gone. Its clan still takes part.
    pub fn leave(&mut self, clan: ClanId) {
        if let Some(party) = self.clans.get_mut(&clan) {
            party.inside = party.inside.saturating_sub(1);
        }
    }

    /// The clan that owns the castle in this war; `None` = nobody, or its clan was disbanded.
    pub const fn owner(&self) -> Option<ClanId> {
        self.owner
    }

    /// The owner's clan is disbanded: the castle is free, and its former allies attack like everybody else. Those not
    /// among the first of the ranking take no part any more, as with an alliance change (K424 (5)); so does the
    /// disbanded clan's own party when it came in without a place (a player without a clan never takes part, PN 10.0.0).
    pub fn owner_disbanded(&mut self) {
        self.owner = None;
        self.alliance = None;
        self.put_out_former_allies();
    }

    /// A player of `clan` takes the monument. `false` = nothing changes: no fight runs, the clan takes no part, or its
    /// side (its own clan or a clan of its alliance, PN 12.0.0) has it already.
    pub fn captured(&mut self, clan: ClanId, now: Timestamp) -> bool {
        self.advance(now);
        if self.phase != Phase::Fight {
            return false;
        }
        let Some(party) = self.clans.get(&clan).copied().filter(|party| !party.is_out) else {
            return false;
        };
        if self.holds(clan, party.alliance) {
            return false;
        }
        let wins_at = after(now, hold_of(&self.config));
        let holder = self
            .attacks(clan, &party)
            .then_some(Holder { clan, wins_at });
        let changes = holder.map(|new| new.clan) != self.holder.map(|old| old.clan);
        if changes {
            self.holder = holder;
            if holder.is_none() {
                // The owner's side took it back: its 30 minutes start again (K410 (10)).
                self.defender_wins_at = wins_at;
            }
        }
        changes
    }

    /// The clan that holds the monument with the moment it wins by holding it: the attacker at it, else the owner's
    /// side with its own clock. `None` = a castle without an owner that nobody holds.
    fn holding(&self) -> Option<(ClanId, Timestamp)> {
        self.holder
            .map(|holder| (holder.clan, holder.wins_at))
            .or_else(|| self.owner.map(|owner| (owner, self.defender_wins_at)))
    }

    /// Looks at the clock; whether something changed.
    pub fn advance(&mut self, now: Timestamp) -> bool {
        let before = self.phase;
        if self.phase == Phase::Preparation && self.fight_at <= now {
            let has_attacker = self
                .clans
                .iter()
                .any(|(clan, party)| !party.is_out && self.attacks(*clan, party));
            self.phase = if has_attacker {
                Phase::Fight
            } else {
                Phase::Over(WarEnd::Cancelled)
            };
        }
        if self.phase == Phase::Fight {
            let won = self
                .holding()
                .filter(|(_, wins_at)| *wins_at <= now && *wins_at <= self.ends_at);
            if let Some((clan, _)) = won {
                self.phase = Phase::Over(WarEnd::Decided(Some(clan)));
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
                    .holding()
                    .map_or(self.ends_at, |(_, wins_at)| wins_at.min(self.ends_at));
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
mod defender_tests;

#[cfg(test)]
mod sides_tests;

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
            tax_percent: None,
            maximum_tax_balance: None,
            level_path: None,
            refused_skills: Vec::new(),
            refused_on_war_objects: Vec::new(),
        }
    }

    /// `minutes` after the start of the preparation.
    fn at(minutes: i64) -> Timestamp {
        Timestamp::from_second(1_797_937_200 + minutes * 60).unwrap()
    }

    fn clan(id: ClanId, place: u32) -> WarClan {
        WarClan {
            id,
            // The clan that leads an alliance names itself (`ClanTag::alliance`).
            alliance: matches!(id, OWNER | ALLY).then_some(OWNER),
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
        // K424 (5): the former owner's side outside the ranking takes no part any more.
        assert_eq!(war.take_put_out(), [OWNER, ALLY]);
        assert!(!war.captured(ALLY, at(12)), "the former ally is out");
        assert!(war.captured(BEARS, at(12)));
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
            holder_alliance: None,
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
