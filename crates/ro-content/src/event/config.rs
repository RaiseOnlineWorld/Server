//! The settings of an event's module: `event_definition.configuration` (JSON), one typed struct per
//! module. An unknown key, a wrong type or a missing required key stops the boot, so a typing error of
//! the operator never runs as a default. The keys, their sources and what is guessed:
//! `docs/data/event-configuration.md`.

use std::num::{NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64};

use ro_protocol::enums::EPremiumType;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::EventProblem;
use super::bonus::BonusConfig;
use super::definition::EventModuleKind;

/// The version of the settings this server reads (`event_definition.configuration_version`).
pub const CONFIGURATION_VERSION: i16 = 1;
const PERCENT_MAXIMUM: u8 = 100;

/// The settings of an event, by module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventConfig {
    /// A boss at fixed hours: everything is in the schedule.
    BossTime,
    /// The bosses of the shared hour window: everything is in the schedule.
    BossHourWindow,
    /// Two teams.
    TeamWar(TeamWarConfig),
    /// The lucky draw: its rounds have tables of their own.
    LuckyDraw,
    /// The mount race.
    MountRace(MountRaceConfig),
    /// Everybody against everybody.
    Deathmatch(DeathmatchConfig),
    /// The gate of the Sevenfold zone.
    Sevenfold(SevenfoldConfig),
    /// A dungeon.
    Dungeon(DungeonConfig),
    /// The Castle Defence War.
    CastleWar(CastleWarConfig),
    /// A seasonal event: spawn groups, and what holds for its monsters.
    Seasonal(SeasonalConfig),
    /// A bonus for a time.
    Bonus(BonusConfig),
    /// The most kills of a week.
    HuntingRace(HuntingRaceConfig),
}

/// The official rule for leaving a running event: whoever leaves it `leaves` times within
/// `window_days` is barred from its next `barred_events` runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaveBan {
    /// Leaves that bring the ban.
    pub leaves: NonZeroU8,
    /// The days in which they count together.
    pub window_days: NonZeroU8,
    /// Runs of the event the player is barred from.
    pub barred_events: NonZeroU8,
}

/// The levels of one gift group (`event_completion_reward.gift_group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GiftGroup {
    /// The group number of the reward rows.
    pub group: NonZeroU8,
    /// Its lowest level.
    pub minimum_level: u8,
    /// Its highest level.
    pub maximum_level: u8,
}

/// The levels that are matched with each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchGroup {
    /// The lowest level.
    pub minimum_level: u8,
    /// The highest level.
    pub maximum_level: u8,
}

/// Which party may register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartyRule {
    /// The most members of one class.
    pub maximum_per_class: NonZeroU8,
    /// The fewest priests.
    pub minimum_priests: u8,
    /// The fewest mages.
    pub minimum_mages: u8,
}

/// `team_war`: Crystal Fortress War, Blood Valley, Inferno Temple, the arenas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TeamWarConfig {
    /// Draws of the pool at the end of a room (`MatchCompleteGiftRewardCount`).
    pub completion_reward_count: Option<NonZeroU8>,
    /// The score both teams need for the reward of a draw; `None` = no such rule.
    pub draw_minimum_score: Option<NonZeroU32>,
    /// The score the losing team needs for its reward; `None` = no such rule.
    pub loser_minimum_score: Option<NonZeroU32>,
    /// The share of the winner's score the losing team needs for its reward, percent.
    pub loser_minimum_winner_percent: Option<NonZeroU8>,
    /// The share of the best member's points a player needs for any reward, percent.
    pub reward_minimum_share_percent: Option<NonZeroU8>,
    /// The levels of the gift groups; empty = the groups are no level groups.
    pub gift_groups: Vec<GiftGroup>,
    /// The level groups the rooms are made of, from the lowest to the highest; empty = levels do not count.
    pub match_groups: Vec<MatchGroup>,
    /// The gear score needed to register.
    pub minimum_gear_score: Option<NonZeroU32>,
    /// Registering needs one of these premiums (`EPremiumType`); empty = none needed.
    pub premium_types: Vec<u8>,
    /// The most players of a team; `None` = `EventTeamSize`.
    pub team_size: Option<NonZeroU8>,
    /// The fewest players of a team; `None` = `EventMinimumTeamSize`.
    pub minimum_team_size: Option<NonZeroU8>,
    /// Nation against nation: team A is Karus, team B El Morad. Else both nations mix.
    pub is_nation_war: bool,
    /// Which party may register.
    pub party: Option<PartyRule>,
    /// Doors open every so many minutes, also when no monster was killed.
    pub door_interval_minutes: Option<NonZeroU16>,
    /// The team may vote to give up (`bIsSurrenderableRoom`).
    pub is_surrender_allowed: bool,
    /// `None` = leaving has no penalty.
    pub leave_ban: Option<LeaveBan>,
}

/// `mount_race`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MountRaceConfig {
    /// Draws of the pool at the end of a room.
    pub completion_reward_count: Option<NonZeroU8>,
    /// `None` = leaving has no penalty.
    pub leave_ban: Option<LeaveBan>,
}

/// The level of the room characters in the rounds of one schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleLevel {
    /// `event_schedule.schedule_number`.
    pub schedule_number: i16,
    /// The level of the room characters (`deathmatch_character_data.level`).
    pub character_level: NonZeroU8,
}

/// `deathmatch`: Deathmatch and Snowball War, two levels of one zone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeathmatchConfig {
    /// The level the room loads: the zone has one per event and no default.
    pub level_path: String,
    /// Draws of the pool at the end of a room.
    #[serde(default)]
    pub completion_reward_count: Option<NonZeroU8>,
    /// The most players of a room.
    #[serde(default)]
    pub maximum_players: Option<NonZeroU16>,
    /// The level of the room characters; `None` = the players keep their own character.
    #[serde(default)]
    pub character_level: Option<NonZeroU8>,
    /// Rounds with another level.
    #[serde(default)]
    pub schedule_levels: Vec<ScheduleLevel>,
    /// A player who leaves this often cannot come back into the room.
    #[serde(default)]
    pub expelled_after_leaves: Option<NonZeroU8>,
    /// The kills a player needs for the draw of the pool; `None` = every player inside draws.
    #[serde(default)]
    pub pool_minimum_kills: Option<NonZeroU32>,
}

/// `seasonal`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SeasonalConfig {
    /// While the event runs, only a basic attack hurts these monsters: no skill, no damage over time.
    pub basic_attack_only: Vec<i32>,
    /// What every basic hit takes from them, whoever strikes; `None` = what the hit is worth.
    pub basic_attack_damage: Option<NonZeroU16>,
    /// The classes of gathering nodes that stand only while the event runs.
    pub gathering_nodes: Vec<String>,
}

/// `sevenfold`: who may enter the zone after its monument fell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SevenfoldConfig {
    /// The event is cancelled when the monument stands this long.
    pub monument_minutes: NonZeroU16,
    /// The minutes only the clan of the last hit enters.
    pub owner_clan_minutes: NonZeroU16,
    /// The minutes after them only its nation enters.
    pub owner_nation_minutes: NonZeroU16,
    /// A nation may have this many percent more players inside than the other.
    pub nation_excess_percent: u8,
}

/// How a dungeon counts entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DungeonEntryRule {
    /// So many entries a day and account (K229 (1)); the day begins at the dungeon reset (K226 (1)).
    Daily(NonZeroU8),
    /// No limit, one key per entry.
    Key {
        /// The key. `None` = its number is not known: players cannot enter.
        item_id: Option<i32>,
        /// What the key costs at the merchant, gold.
        price_gold: NonZeroU64,
    },
}

/// `dungeon`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DungeonConfig {
    /// How entries are counted.
    pub entry: DungeonEntryRule,
    /// The fewest players of a group at the start.
    pub minimum_players: NonZeroU8,
}

/// `castle_war`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CastleWarConfig {
    /// The holder of the monument wins after this many minutes without a capture.
    pub hold_minutes: NonZeroU16,
    /// The first clans of the ranking that may enter.
    pub maximum_clans: NonZeroU8,
    /// Seats of one clan.
    pub clan_seats: NonZeroU16,
    /// Seats of the war.
    pub maximum_players: NonZeroU16,
    /// The owner's share of the tax collected in Dorion, percent (K229 (3)).
    pub tax_share_percent: u8,
    /// The most gold the tax balance of the castle grows to; `None` = no limit.
    #[serde(default)]
    pub maximum_tax_balance: Option<NonZeroU64>,
}

/// `hunting_race`. The prizes are the placement rows of the event in `content.event_completion_reward`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HuntingRaceConfig {
    /// The lowest level that takes part.
    pub minimum_level: NonZeroU8,
    /// How many levels a monster may be below the player.
    pub levels_below: u8,
    /// The kills a player needs for a place.
    pub minimum_kills: NonZeroU32,
}

/// A module without settings: only `{}` is right.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoSettings {}

fn read<T: DeserializeOwned>(text: &str) -> Result<T, EventProblem> {
    // Through a map first: a struct could also be read from a JSON array.
    serde_json::from_str::<Map<String, Value>>(text)
        .and_then(|object| serde_json::from_value(Value::Object(object)))
        .map_err(|e| EventProblem::Configuration(e.to_string()))
}

fn percent(key: &str, value: u8) -> Result<(), EventProblem> {
    if value > PERCENT_MAXIMUM {
        return Err(EventProblem::Configuration(format!(
            "{key}: {value} is above {PERCENT_MAXIMUM}"
        )));
    }
    Ok(())
}

impl EventConfig {
    /// Reads the settings of an event of `module`.
    pub fn read(module: EventModuleKind, text: &str) -> Result<Self, EventProblem> {
        Ok(match module {
            EventModuleKind::BossTime => {
                read::<NoSettings>(text)?;
                Self::BossTime
            }
            EventModuleKind::BossHourWindow => {
                read::<NoSettings>(text)?;
                Self::BossHourWindow
            }
            EventModuleKind::TeamWar => Self::TeamWar(TeamWarConfig::checked(read(text)?)?),
            EventModuleKind::LuckyDraw => {
                read::<NoSettings>(text)?;
                Self::LuckyDraw
            }
            EventModuleKind::MountRace => Self::MountRace(read(text)?),
            EventModuleKind::Deathmatch => Self::Deathmatch(read(text)?),
            EventModuleKind::Sevenfold => {
                let config: SevenfoldConfig = read(text)?;
                percent("nation_excess_percent", config.nation_excess_percent)?;
                Self::Sevenfold(config)
            }
            EventModuleKind::Dungeon => Self::Dungeon(read(text)?),
            EventModuleKind::CastleWar => {
                let config: CastleWarConfig = read(text)?;
                percent("tax_share_percent", config.tax_share_percent)?;
                Self::CastleWar(config)
            }
            EventModuleKind::Seasonal => Self::Seasonal(read(text)?),
            EventModuleKind::Bonus => Self::Bonus(BonusConfig::checked(read(text)?)?),
            EventModuleKind::HuntingRace => Self::HuntingRace(read(text)?),
        })
    }

    /// Draws of the pool at the end of a room; `None` = the event has no pool.
    pub fn completion_reward_count(&self) -> Option<NonZeroU8> {
        match self {
            Self::TeamWar(c) => c.completion_reward_count,
            Self::MountRace(c) => c.completion_reward_count,
            Self::Deathmatch(c) => c.completion_reward_count,
            Self::BossTime
            | Self::BossHourWindow
            | Self::LuckyDraw
            | Self::Sevenfold(_)
            | Self::Dungeon(_)
            | Self::CastleWar(_)
            | Self::Seasonal(_)
            | Self::Bonus(_)
            | Self::HuntingRace(_) => None,
        }
    }

    /// The level the settings name, where the zone alone does not decide it.
    pub fn level_path(&self) -> Option<&str> {
        match self {
            Self::Deathmatch(c) => Some(&c.level_path),
            _ => None,
        }
    }

    /// The schedules the settings name.
    pub(crate) fn schedule_numbers(&self) -> Vec<i16> {
        match self {
            Self::Deathmatch(c) => c
                .schedule_levels
                .iter()
                .map(|s| s.schedule_number)
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl TeamWarConfig {
    /// The gift group of a character of `level`, if the groups are level groups.
    pub fn gift_group(&self, level: u8) -> Option<NonZeroU8> {
        self.gift_groups
            .iter()
            .find(|g| (g.minimum_level..=g.maximum_level).contains(&level))
            .map(|g| g.group)
    }

    /// The number of the match group of a character of `level`, 1 = the lowest; 0 = none.
    pub fn match_group(&self, level: u8) -> u8 {
        self.match_groups
            .iter()
            .position(|g| (g.minimum_level..=g.maximum_level).contains(&level))
            .and_then(|index| u8::try_from(index).ok()?.checked_add(1))
            .unwrap_or(0)
    }

    fn checked(self) -> Result<Self, EventProblem> {
        for (key, share) in [
            (
                "reward_minimum_share_percent",
                self.reward_minimum_share_percent,
            ),
            (
                "loser_minimum_winner_percent",
                self.loser_minimum_winner_percent,
            ),
        ] {
            if let Some(share) = share {
                percent(key, share.get())?;
            }
        }
        if let Some(bad) = self
            .premium_types
            .iter()
            .find(|t| !EPremiumType::try_from(**t).is_ok_and(|p| p != EPremiumType::None))
        {
            return Err(EventProblem::Configuration(format!(
                "premium_types: {bad} is no premium"
            )));
        }
        if let (Some(least), Some(most)) = (self.minimum_team_size, self.team_size)
            && least > most
        {
            return Err(EventProblem::Configuration(format!(
                "minimum_team_size {least} is above team_size {most}"
            )));
        }
        let is_ascending = self
            .match_groups
            .windows(2)
            .all(|pair| matches!(pair, [low, high] if low.maximum_level < high.minimum_level));
        let is_a_range = |g: &MatchGroup| g.minimum_level <= g.maximum_level;
        if !is_ascending || !self.match_groups.iter().all(is_a_range) {
            return Err(EventProblem::Configuration(
                "match_groups: the levels do not rise from group to group".to_owned(),
            ));
        }
        for (index, group) in self.gift_groups.iter().enumerate() {
            let overlaps = self.gift_groups.iter().skip(index + 1).any(|other| {
                group.group == other.group
                    || (group.minimum_level <= other.maximum_level
                        && other.minimum_level <= group.maximum_level)
            });
            if overlaps || group.minimum_level > group.maximum_level {
                return Err(EventProblem::Configuration(format!(
                    "gift_groups: the levels of group {} are not its own",
                    group.group
                )));
            }
        }
        Ok(self)
    }
}
