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
    /// A Collection Race Plus scenario.
    CollectionRace(CollectionRaceConfig),
    /// The Five Clan crystal.
    FiveClan(FiveClanConfig),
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
    /// Whoever leaves the game so many times during the fight is put out of it (PN 5.0.0: more than twice in
    /// Crystal Fortress War and Blood Valley); `None` = no limit.
    pub expelled_after_logouts: Option<NonZeroU8>,
    /// A player with a punishment that forbids attacks may not register (PN 2.0.9).
    pub refuses_attack_restricted: bool,
    /// The places go by the season battle-point ranking, not by the order of registration (PN 3.3.1).
    pub admits_by_ranking: bool,
    /// Parties are matched with parties and players alone with players alone (Blood Valley, F 13020).
    pub parties_apart: bool,
    /// [`Self::reward_minimum_share_percent`] measures the battle points a member gained in the room, not its event
    /// points (Blood Valley, F 13020).
    pub share_by_battle_points: bool,
    /// The rooms of Inferno Temple ([`super::temple`]); `None` = the war has no such rooms.
    pub temple: Option<super::temple::TempleConfig>,
    /// The server makes the parties by level (official for Inferno Temple, F 18698): the party rule is the target of
    /// the teams it makes, not a condition of a registration, and two teams are evened out by level, not by gear score.
    pub parties_by_level: bool,
    /// A registrant may not use the market until it enters the room (K410 (8): Inferno Temple, F 18698); trade is
    /// refused to every registrant anyway.
    pub locks_market: bool,
    /// The server forms one party of each team in the room (Crystal Fortress War: PN 9.2.0 and the official guide
    /// F 12820, automatic mixed-nation parties; RE E3: the client takes a server-formed party as it is).
    pub forms_room_parties: bool,
}

/// `mount_race` (Phase 7 Task 18, K390 (3)).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MountRaceConfig {
    /// Draws of the pool at the end of a room.
    pub completion_reward_count: Option<NonZeroU8>,
    /// `None` = leaving has no penalty.
    pub leave_ban: Option<LeaveBan>,
    /// The box of the finish line (`MountRace_EndPoint` of `L_MountRace`); `None` = the race cannot be
    /// judged and is not run. The race gives no mount: everybody rides its own (RE g1-mr).
    pub finish: Option<RaceBox>,
    /// The most riders of one race; `None` = the free-for-all setting (official guide F 16917: 20 per map).
    pub maximum_players: Option<NonZeroU8>,
    /// How long the riders wait at the gate before it opens, seconds; `None` = the event's preparation minutes
    /// (official guide F 16917: 30 s).
    pub gate_wait_s: Option<NonZeroU16>,
    /// The check points (`GiftBox_C` of `L_MountRace`, RE c1cc5c485): where each stands and how near a rider comes
    /// to take it. Empty until the level export carries them.
    pub gift_boxes: Vec<GiftBox>,
    /// What a check point gives, one of them at random: the race skills' use items (`GiveItems` of `GiftBox_C`).
    pub gift_items: Vec<i32>,
}

/// A check point of the mount race: a sphere a rider takes its gift in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GiftBox {
    /// Its middle, whole centimetres.
    pub center_cm: [i32; 3],
    /// The radius of its `Sphere`, centimetres.
    pub radius_cm: NonZeroU16,
}

/// An upright box of a level, without rotation, whole centimetres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaceBox {
    /// Its middle.
    pub center_cm: [i32; 3],
    /// From the middle to a side, each above 0.
    pub half_extent_cm: [NonZeroU16; 3],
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
    /// The room is a Snowball War: the death match in snowball mode (PN 17.0.0), whose characters are the
    /// snowball set of `deathmatch_character_data` (RE P9-129: `DMCharacterData` preset 3) and whose zone announces
    /// the snow war mode (s2c 0x35 `is_snow_war_mode_active`).
    #[serde(default)]
    pub snow_war: bool,
    /// A player who leaves this often cannot come back into the room.
    #[serde(default)]
    pub expelled_after_leaves: Option<NonZeroU8>,
    /// The kills a player needs for the draw of the pool; `None` = every player inside draws.
    #[serde(default)]
    pub pool_minimum_kills: Option<NonZeroU32>,
    /// Every room of prepared characters draws one class family at its start, and every character of it is of that
    /// class (PN 11.0.0; PN 10.0.6 began it at 17:00); `false` = any class.
    #[serde(default)]
    pub one_class: bool,
    /// The death match is a mode of the open zone the event is attached to, not a room (Death Valley's Deathmatch
    /// mode, official guide F 20151): whoever enters plays a prepared character, the zone's monsters are gone, and the
    /// players already there when it begins, and everybody when it ends, are sent out.
    #[serde(default)]
    pub open_zone: bool,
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
        /// What the key costs at the merchant, gold. `None` = no merchant sells it: Kaleb's Dungeon Pass comes from
        /// a quest (F 18270, F 3398).
        #[serde(default)]
        price_gold: Option<NonZeroU64>,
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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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
    /// The owner's share of the tax collected in Dorion, percent, assigned weekly (PN 10.0.6, K409 (7): 3).
    pub tax_share_percent: u8,
    /// The Dorion tax the castle window shows (`CDWOptions` `MinTaxPercent`, `MaxTaxPercent`, `LunaskarTaxPercent`,
    /// `ProteanTaxPercent`), percent: 5 (PN 10.0.6, K409 (7); the official window showed 5 in every recorded session);
    /// `None` = the share.
    #[serde(default)]
    pub tax_percent: Option<u8>,
    /// The most gold the tax balance of the castle grows to; `None` = no limit.
    #[serde(default)]
    pub maximum_tax_balance: Option<NonZeroU64>,
    /// The level of its zone it is fought on, in a room of its own (K399 (1): `L_CastleDefenceWar`, an event level of
    /// zone 5000, whose default level is Narungard); `None` = the zone's default level.
    #[serde(default)]
    pub level_path: Option<String>,
    /// Skills nobody uses on the war's map while the war runs, by magic id (PN 10.0.6: the Stealth Potion).
    #[serde(default)]
    pub refused_skills: Vec<i32>,
    /// Skills nobody casts on the castle's gates and its monument, by magic id (PN 10.0.6: Bloodlust, Curse and Great
    /// Cause).
    #[serde(default)]
    pub refused_on_war_objects: Vec<i32>,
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

/// `collection_race`: the scenario the race runs (K391 (1), `content.collection_race_scenario`). Its rules, gates
/// and rewards are the scenario's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectionRaceConfig {
    /// `scenario_id`.
    pub scenario_id: i32,
}

/// `five_clan`: the fight for the boss of Titan's Arena (official patch notes 10.0.0 item 32, 10.0.4 and 12.0.1, the
/// official forum post F20957 edited 27 Mar 2025; K394 with the controller note of 2026-12-28; K409 (8);
/// `docs/phase-9/world-events-plan.md`, `docs/research/guide/events-2026-12-29.md` section 7). The first clans of each
/// nation's ranking take a base and a crystal each; the boss appears a while after the map opens; a destroyed crystal
/// kills the players of its clan on the map; so many crystal losses put the clan out for so many hours (a death limit
/// for a character is optional: the official rules have none since F20957); below one share of the boss's health
/// nobody enters any more, below a second one only the clan with the most players stays; the boss's death to that
/// clan wins, and the slain boss stays away for so many hours.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FiveClanConfig {
    /// The bases of the arena, one clan each (official: 5, PN 10.0.0; the level places five).
    pub maximum_clans: NonZeroU8,
    /// The places of its own nation's clan ranking a clan needs to enter (PN 12.0.1, 2 Jan 2026: the first clan of
    /// the Lunaskar ranking and the first of the Protean ranking, so 1; PN 10.0.0's first 5 of one ranking is older).
    pub nation_places: NonZeroU8,
    /// Seats of one clan (`DungeonsInfoDT` of the arena: 5 clan players).
    pub clan_seats: NonZeroU16,
    /// The crystal losses that put a clan out (official: 3).
    pub crystal_losses: NonZeroU8,
    /// How long a clan or a character stays out, hours (official: 5).
    pub out_hours: NonZeroU16,
    /// The NPC of the crystals (4317: the `SpawnSSid` of the five `ATeam_Kristal_C` placed in `L_ClanBoss_5v5`).
    pub crystal_npc_id: i32,
    /// The deaths a character has before it is out; `None` = no limit, the official rule: F20957 (edited 27 Mar 2025)
    /// removed the 5 deaths of PN 10.0.0.
    #[serde(default)]
    pub death_rights: Option<NonZeroU8>,
    /// The boss of the arena (the level's one boss point: Balrog 21005).
    pub boss_npc_id: i32,
    /// Below this share of its health, percent, nobody enters any more (official: 50).
    pub closed_below_percent: u8,
    /// Below this share, percent, only the clan with the most players on the map stays (official: 20).
    pub last_clan_below_percent: u8,
    /// A player dead longer than this, seconds, is put out and may enter again (official: 2 minutes).
    pub dead_out_seconds: NonZeroU16,
    /// When the boss appears and the bases' doors open after the map opens, seconds: the shortest and the longest
    /// (F20957: between 5 and 7 minutes, so 300 and 420; the moment is drawn evenly between them, `guessed`).
    pub boss_delay_seconds: [u16; 2],
    /// How long the slain boss stays away, hours (PN 10.0.4: 72; K409 (8)).
    pub boss_respawn_hours: NonZeroU16,
    /// The spawn group of the boss, which no zone holds: the fight brings it when the boss is due (content 0985).
    pub boss_spawn_group: String,
    /// Skills nobody uses on the arena while the fight runs, by magic id (official forum thread 20957: Bloodlust; PN
    /// 10.0.6: the Stealth Potion; content 1045). Without the key, none.
    #[serde(default)]
    pub refused_skills: Vec<i32>,
    /// The bases in their order, base 1 first: each the placed `FiveClansTownArena_C` whose box is the base area
    /// and the `PlayerTown_C` it belongs to (level export v11).
    pub bases: Vec<FiveClanBase>,
}

/// One base of Titan's Arena (level export v11): the placed `FiveClansTownArena_C` (its `PlayerTown` property names
/// the base) and its box, the `Volume` component at scale 1.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FiveClanBase {
    /// The placed `FiveClansTownArena_C`, by its actor name.
    pub arena: String,
    /// The base's `PlayerTown_C`, by its actor name: its start point and the crystal that names it.
    pub town: String,
    /// The box's centre in the level, cm.
    pub center_cm: [i32; 3],
    /// The box's half extent along its own axes, cm.
    pub half_extent_cm: [i32; 3],
    /// The box's yaw, degrees.
    pub yaw_deg: i32,
}

impl FiveClanConfig {
    fn checked(self) -> Result<Self, EventProblem> {
        percent("closed_below_percent", self.closed_below_percent)?;
        percent("last_clan_below_percent", self.last_clan_below_percent)?;
        let most = usize::from(self.maximum_clans.get());
        if self.bases.len() > most {
            return Err(EventProblem::Configuration(format!(
                "bases: {} are more than maximum_clans {most}",
                self.bases.len()
            )));
        }
        if let Some(base) = self
            .bases
            .iter()
            .find(|base| base.half_extent_cm.iter().any(|half| *half <= 0))
        {
            return Err(EventProblem::Configuration(format!(
                "bases: the box of {} has no positive half extent",
                base.arena
            )));
        }
        let [shortest, longest] = self.boss_delay_seconds;
        if shortest > longest {
            return Err(EventProblem::Configuration(format!(
                "boss_delay_seconds: the shortest {shortest} is above the longest {longest}"
            )));
        }
        if self.boss_spawn_group.is_empty() {
            return Err(EventProblem::Configuration(
                "boss_spawn_group: empty".to_owned(),
            ));
        }
        if self.last_clan_below_percent > self.closed_below_percent {
            return Err(EventProblem::Configuration(format!(
                "last_clan_below_percent: {} is above closed_below_percent {}",
                self.last_clan_below_percent, self.closed_below_percent
            )));
        }
        Ok(self)
    }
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
                if let Some(window) = config.tax_percent {
                    percent("tax_percent", window)?;
                }
                Self::CastleWar(config)
            }
            EventModuleKind::Seasonal => Self::Seasonal(read(text)?),
            EventModuleKind::Bonus => Self::Bonus(BonusConfig::checked(read(text)?)?),
            EventModuleKind::HuntingRace => Self::HuntingRace(read(text)?),
            EventModuleKind::CollectionRace => Self::CollectionRace(read(text)?),
            EventModuleKind::FiveClan => Self::FiveClan(FiveClanConfig::checked(read(text)?)?),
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
            | Self::HuntingRace(_)
            | Self::CollectionRace(_)
            | Self::FiveClan(_) => None,
        }
    }

    /// The level the settings name, where the zone alone does not decide it.
    pub fn level_path(&self) -> Option<&str> {
        match self {
            Self::Deathmatch(c) => Some(&c.level_path),
            Self::CastleWar(c) => c.level_path.as_deref(),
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

impl DeathmatchConfig {
    /// The level of the room characters of a round of `schedule` (`event_schedule.schedule_number`; `None` = a start
    /// by an operator or a script): the level of its round in [`Self::schedule_levels`], else
    /// [`Self::character_level`]. `None` = the players keep their own character.
    pub fn character_level_of(&self, schedule: Option<i16>) -> Option<NonZeroU8> {
        schedule
            .and_then(|number| {
                self.schedule_levels
                    .iter()
                    .find(|round| round.schedule_number == number)
            })
            .map(|round| round.character_level)
            .or(self.character_level)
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
        let temple = self
            .temple
            .map(super::temple::TempleConfig::checked)
            .transpose()?;
        Ok(Self { temple, ..self })
    }
}
