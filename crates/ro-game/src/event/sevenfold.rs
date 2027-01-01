//! Sevenfold (Phase 7 Task 22): who may enter the Sevenfold zone, as a state machine without the instances, the
//! clans and the database. The director runs it (`world/event/service/world_events.rs`); the instance of its level asks
//! for every player's place (`instance/event/sevenfold_entry.rs`, P11-098).
//!
//! - **The monument.** It stands from the start of the occurrence. Whoever lands the last hit wins the zone for
//!   its clan and its nation (official, PN 11.0.1). Nobody within [`SevenfoldConfig::monument_minutes`]: the
//!   occurrence is cancelled (the length is `guessed`).
//! - **The doors** (official, PN 15.0.0), counted from the fall: the owner's clan first, then its nation too, then
//!   everybody, until the occurrence is over.
//! - **An owner without a clan** has nobody who could enter in the minutes of the clan (`guessed`: the literal
//!   reading; the official text speaks of clans only).
//! - **The larger nation** may exceed the other by [`SevenfoldConfig::nation_excess_percent`] (official, PN
//!   12.0.0). It is asked only while both may enter: before that the other nation has nobody inside. A nation that
//!   is not ahead always finds an open door, or an empty zone would stay empty (`guessed`).
//!
//! The states are the client's (`ESevenFoldState`). `Destroyed` and `Completed` are passed in the moment they are
//! reached (`guessed`): no source gives them a length.

pub mod slot;

use std::time::Duration;

use jiff::Timestamp;
use ro_content::Nation;
use ro_content::event::config::SevenfoldConfig;
use ro_protocol::enums::ESevenFoldState;
use ro_util::ClanId;

const SECONDS_PER_MINUTE: u64 = 60;
const PERCENT: u64 = 100;

/// Who won the zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    /// The clan of the last hit; `None` = the player had none.
    pub clan: Option<ClanId>,
    /// Its nation.
    pub nation: Nation,
}

/// Where the occurrence stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Monument,
    Clan(Owner),
    Nation(Owner),
    Everybody(Owner),
    Over,
    Cancelled,
}

/// Why a player stays outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryRefusal {
    /// A punishment forbids it to the player.
    Punished,
    /// The zone is closed.
    Closed,
    /// Only the clan of the owner enters now.
    OwnerClanOnly,
    /// Only the nation of the owner enters now.
    OwnerNationOnly,
    /// Too many of the player's nation are inside.
    NationIsLarger,
}

impl EntryRefusal {
    /// The line a player reads whom the gate window's travel is refused (BATCH18-G). Our own words (`guessed`): the
    /// official texts are not known.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Punished => "A punishment keeps you out of Sevenfold.",
            Self::Closed => "Sevenfold is closed now.",
            Self::OwnerClanOnly => "Only the clan that holds Sevenfold may enter now.",
            Self::OwnerNationOnly => "Only the nation that holds Sevenfold may enter now.",
            Self::NationIsLarger => "Too many players of your nation are in Sevenfold now.",
        }
    }
}

/// What the client shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SevenfoldStatus {
    /// The state.
    pub state: ESevenFoldState,
    /// When it changes next; `None` = nothing is planned.
    pub next_change: Option<Timestamp>,
    /// Who won the zone.
    pub owner: Option<Owner>,
}

/// What every client is told of the occurrence (`Client_SevenFoldStatusUpdate`, K390 (3)): its status and the name
/// of the clan that owns the zone, empty for none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SevenfoldView {
    /// The status.
    pub status: SevenfoldStatus,
    /// The name of the owner's clan.
    pub owner_clan_name: String,
    /// The level of the Sevenfold zone (`event_definition.level_path`); `None` = the occurrence names none.
    pub level_path: Option<String>,
}

impl SevenfoldView {
    /// Whether the occurrence decides who stands on the level `level_path` (P11-098, punishment kind 29): its own
    /// level, from the monument's wait to the end of the last door. Before the fall the zone is closed (PN 11.0.0), so a
    /// player there is put out. An occurrence without a level is nowhere; a completed or cancelled one asks nothing
    /// (whether the official server puts the players out at the end is not known, so nobody is put out then).
    pub fn guards(&self, level_path: &str) -> bool {
        let is_running = matches!(
            self.status.state,
            ESevenFoldState::WaitingDestroy
                | ESevenFoldState::JoinableOnlyOwnerClan
                | ESevenFoldState::JoinableOnlyOwnerNation
                | ESevenFoldState::JoinableAllPlayers
        );
        is_running && self.level_path.as_deref() == Some(level_path)
    }
}

/// What the Sevenfold gate window shows (`event-action` `get_info`, RE 9ec40555f): every key a text the window shows as
/// it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateInfo {
    /// The name of the clan that holds the zone; empty for none.
    pub clan_name: String,
    /// The name of the nation that holds the zone; empty for none.
    pub faction_name: String,
    /// The rich-text colour tag the window writes the nation's name with; empty for none.
    pub faction_color_tag: String,
    /// The three doors after the fall: the owner's clan, its nation, everybody.
    pub intervals: [String; 3],
}

/// The nation's name as the window shows it (the client's names of the nations, as the registration's team names).
const fn nation_name(nation: Nation) -> &'static str {
    match nation {
        Nation::Karus => "Lunaskar",
        Nation::Elmorad => "Protean",
        Nation::All | Nation::None => "",
    }
}

/// The rich-text colour tag of a nation's name (`guessed`: RE 9ec40555f says the key is a rich-text tag such as
/// `<Red>`, but not which style the official server names for each nation).
const fn nation_color_tag(nation: Nation) -> &'static str {
    match nation {
        Nation::Karus => "<Red>",
        Nation::Elmorad => "<Blue>",
        Nation::All | Nation::None => "",
    }
}

/// The doors of `config` as the window shows them, in minutes after the monument's fall, in an occurrence open
/// `open_minutes` after the fall (`None` = without an end). The form "0-5 min" is ours (`guessed`): the window shows any
/// text it gets (RE 9ec40555f).
fn door_texts(config: &SevenfoldConfig, open_minutes: Option<u32>) -> [String; 3] {
    let clan = u32::from(config.owner_clan_minutes.get());
    let nation_end = clan.saturating_add(u32::from(config.owner_nation_minutes.get()));
    let cap = |minutes: u32| open_minutes.map_or(minutes, |open| minutes.min(open));
    let (clan, nation_end) = (cap(clan), cap(nation_end));
    let last = open_minutes.map_or_else(
        || format!("{nation_end} min-"),
        |open| format!("{nation_end}-{open} min"),
    );
    [
        format!("0-{clan} min"),
        format!("{clan}-{nation_end} min"),
        last,
    ]
}

/// What the gate window shows for the occurrence the director last told (`view`; `None` = none since the start of the
/// server) of an event with `config` and `open_minutes` (`event_definition.duration_minutes`).
pub fn gate_info(
    view: Option<&SevenfoldView>,
    config: &SevenfoldConfig,
    open_minutes: Option<u32>,
) -> GateInfo {
    let owner = view.and_then(|view| view.status.owner);
    let nation = owner.map_or(Nation::None, |owner| owner.nation);
    GateInfo {
        clan_name: match (view, owner) {
            (Some(view), Some(_)) => view.owner_clan_name.clone(),
            _ => String::new(),
        },
        faction_name: nation_name(nation).to_owned(),
        faction_color_tag: nation_color_tag(nation).to_owned(),
        intervals: door_texts(config, open_minutes),
    }
}

/// One occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sevenfold {
    config: SevenfoldConfig,
    /// How long the zone is open after the fall of the monument.
    open_for: Duration,
    phase: Phase,
    /// The end of the present phase.
    next_change: Option<Timestamp>,
}

/// `length` after `at`; a length no calendar holds is the end of the calendar.
fn after(at: Timestamp, length: Duration) -> Timestamp {
    at.checked_add(length).unwrap_or(Timestamp::MAX)
}

fn minutes(minutes: std::num::NonZeroU16) -> Duration {
    Duration::from_secs(u64::from(minutes.get()).saturating_mul(SECONDS_PER_MINUTE))
}

impl Sevenfold {
    /// The monument stands since `now`. The zone is open for `open_for` after its fall.
    pub fn begin(config: SevenfoldConfig, open_for: Duration, now: Timestamp) -> Self {
        Self {
            config,
            open_for,
            phase: Phase::Monument,
            next_change: Some(after(now, minutes(config.monument_minutes))),
        }
    }

    /// The occurrence whose monument fell to `owner` at `fell_at`, taken up again after a restart; the next
    /// [`Self::advance`] brings it to the present.
    pub fn resume(
        config: SevenfoldConfig,
        open_for: Duration,
        owner: Owner,
        fell_at: Timestamp,
    ) -> Self {
        let mut resumed = Self::begin(config, open_for, fell_at);
        resumed.monument_fell(owner, fell_at);
        resumed
    }

    /// The monument falls to the last hit of `owner`. `false` = it does not stand: a second kill in another channel
    /// changes nothing.
    pub fn monument_fell(&mut self, owner: Owner, now: Timestamp) -> bool {
        let stands =
            self.phase == Phase::Monument && self.next_change.is_none_or(|limit| now < limit);
        if stands {
            self.phase = Phase::Clan(owner);
            self.next_change =
                Some(self.end_of_phase(now, minutes(self.config.owner_clan_minutes)));
        }
        stands
    }

    /// The end of a phase of `length` that begins at `at`.
    fn end_of_phase(&self, at: Timestamp, length: Duration) -> Timestamp {
        after(at, length.min(self.open_for))
    }

    /// Looks at the clock; whether something changed.
    pub fn advance(&mut self, now: Timestamp) -> bool {
        let before = self.phase;
        while let Some(due) = self.next_change.filter(|due| *due <= now) {
            let clan = minutes(self.config.owner_clan_minutes);
            let nation = minutes(self.config.owner_nation_minutes);
            (self.phase, self.next_change) = match self.phase {
                Phase::Monument => (Phase::Cancelled, None),
                Phase::Clan(owner) => (Phase::Nation(owner), Some(after(due, nation))),
                Phase::Nation(owner) => {
                    let left = self.open_for.saturating_sub(clan.saturating_add(nation));
                    (Phase::Everybody(owner), Some(after(due, left)))
                }
                Phase::Everybody(_) => (Phase::Over, None),
                Phase::Over | Phase::Cancelled => (self.phase, None),
            };
        }
        self.phase != before
    }

    /// An operator ends it: before the fall it is cancelled, later the zone closes.
    pub fn stop(&mut self) {
        self.phase = match self.phase {
            Phase::Monument | Phase::Cancelled => Phase::Cancelled,
            _ => Phase::Over,
        };
        self.next_change = None;
    }

    /// Whether nothing happens any more.
    pub const fn is_over(&self) -> bool {
        matches!(self.phase, Phase::Over | Phase::Cancelled)
    }

    /// What the client shows.
    pub const fn status(&self) -> SevenfoldStatus {
        let (state, owner) = match self.phase {
            Phase::Monument => (ESevenFoldState::WaitingDestroy, None),
            Phase::Clan(owner) => (ESevenFoldState::JoinableOnlyOwnerClan, Some(owner)),
            Phase::Nation(owner) => (ESevenFoldState::JoinableOnlyOwnerNation, Some(owner)),
            Phase::Everybody(owner) => (ESevenFoldState::JoinableAllPlayers, Some(owner)),
            Phase::Over => (ESevenFoldState::Completed, None),
            Phase::Cancelled => (ESevenFoldState::Cancelled, None),
        };
        SevenfoldStatus {
            state,
            next_change: self.next_change,
            owner,
        }
    }

    /// Whether a player of `clan` and `nation` may enter now, with `own` players of its nation and `other` of the
    /// other one inside.
    /// `is_punished` = a punishment keeps the player out now ([`crate::moderation::punishment::Forbidden::Sevenfold`]).
    ///
    /// # Errors
    /// The rule that keeps the player out.
    pub fn may_enter(
        &self,
        clan: Option<ClanId>,
        nation: Nation,
        own: u32,
        other: u32,
        is_punished: bool,
    ) -> Result<(), EntryRefusal> {
        if is_punished {
            return Err(EntryRefusal::Punished);
        }
        match self.phase {
            Phase::Monument | Phase::Over | Phase::Cancelled => Err(EntryRefusal::Closed),
            Phase::Clan(owner) if owner.clan.is_some() && owner.clan == clan => Ok(()),
            Phase::Clan(_) => Err(EntryRefusal::OwnerClanOnly),
            Phase::Nation(owner) if owner.nation == nation => Ok(()),
            Phase::Nation(_) => Err(EntryRefusal::OwnerNationOnly),
            Phase::Everybody(_) => {
                let most = u64::from(other).saturating_mul(
                    PERCENT.saturating_add(self.config.nation_excess_percent.into()),
                ) / PERCENT;
                if own <= other || u64::from(own).saturating_add(1) <= most {
                    Ok(())
                } else {
                    Err(EntryRefusal::NationIsLarger)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
