//! The settings of the calendar and room events (Phase 7 Task 3): what the client's room does not say
//! and an official text, the client's own text or a decision of the user does. Every key is explained
//! in `docs/data/event-configuration.md`; `ro_content::event::config` reads them.
//!
//! The same values stand in migration content/0321 for a database that was seeded before: the seed
//! never changes a row. A test compares the two.

/// The settings of one event.
#[derive(Debug)]
pub struct Settings {
    /// `configuration`, a JSON object. What the room itself says (`completion_reward_count`) is added
    /// by the seed.
    pub configuration: &'static str,
    /// Replaces the score of the room.
    pub winning_score: Option<i32>,
    pub minimum_battle_point: Option<i32>,
    /// Where the room gives none.
    pub duration_minutes: Option<i32>,
    pub preparation_minutes: Option<i32>,
    /// Appended to `row_basis`.
    pub basis: &'static str,
    /// What migrations after content 0321 added for a database seeded before, in their order; the seed adds them
    /// too.
    pub later: &'static [&'static LaterSettings],
}

/// Settings that a migration after content 0321 brought (its file holds the same text; a test compares them).
#[derive(Debug)]
pub struct LaterSettings {
    /// Merged into `configuration`, a JSON object.
    pub configuration: &'static str,
    /// Appended to `row_basis` after [`Settings::basis`].
    pub basis: &'static str,
    /// Keys taken out of `configuration` after the merge (the migration's `configuration - '<key>'`).
    pub removes: &'static [&'static str],
    /// Replaces the lowest level the calendar gives (`event_definition.minimum_level`); the last one that names it
    /// counts.
    pub minimum_level: Option<i32>,
}

/// The fields a later migration leaves alone.
const LATER: LaterSettings = LaterSettings {
    configuration: "{}",
    basis: "",
    removes: &[],
    minimum_level: None,
};

const BASE: Settings = Settings {
    configuration: "{}",
    winning_score: None,
    minimum_battle_point: None,
    duration_minutes: None,
    preparation_minutes: None,
    basis: "",
    later: &[],
};

/// Crystal Fortress War.
pub const CRYSTAL_FORTRESS_WAR: Settings = Settings {
    configuration: r#"{"gift_groups": [{"group": 1, "minimum_level": 60, "maximum_level": 69}, {"group": 2, "minimum_level": 70, "maximum_level": 79}, {"group": 3, "minimum_level": 80, "maximum_level": 85}], "match_groups": [{"minimum_level": 60, "maximum_level": 69}, {"minimum_level": 70, "maximum_level": 79}, {"minimum_level": 80, "maximum_level": 85}], "draw_minimum_score": 25, "loser_minimum_winner_percent": 50, "is_surrender_allowed": true, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}"#,
    basis: "settings: gift groups 1, 2, 3 are the levels 60-69, 70-79, 80-85, because the experience of their lists equals the official list by level (PN 5.0.1); a draw pays from 25 points (PN 2.0.9), the loser from half of the winner's score (PN 3.0.0); surrender from the room (bIsSurrenderableRoom) and PN 14.0.0; leave ban PN 4.2.0; matched by the level groups 60-69, 70-79, 80-85, free places filled from the next lower group (PN 3.1.2)",
    later: &[
        &CRYSTAL_FORTRESS_LOSER,
        &CRYSTAL_FORTRESS_RULES,
        &CRYSTAL_FORTRESS_PARTIES,
    ],
    ..BASE
};

/// The loser of Crystal Fortress War is paid from 25 points (official), content 0950: replaces PN 3.0.0's half of the
/// winner's points.
pub const CRYSTAL_FORTRESS_LOSER: LaterSettings = LaterSettings {
    configuration: r#"{"loser_minimum_score": 25}"#,
    basis: "loser paid from 25 points: the official guide F 12820 (2026 text) and the GM reward list F 31238 (24 Dec 2026), newer than PN 3.0.0's half of the winner's points (docs/research/guide/events-2026-12-29.md)",
    removes: &["loser_minimum_winner_percent"],
    ..LATER
};

/// The official rules of Crystal Fortress War the events sweep found (Phase 11 WP-A), content 0960: admission by the
/// season ranking, no player that may not attack, out after more than two logouts.
pub const CRYSTAL_FORTRESS_RULES: LaterSettings = LaterSettings {
    configuration: r#"{"admits_by_ranking": true, "refuses_attack_restricted": true, "expelled_after_logouts": 3}"#,
    basis: "admitted by the season battle-point ranking, not by the time of registration (PN 3.3.1, 9 Dec 2022; the official guide F 12820); a player punished with an attack restriction cannot enter (PN 2.0.9, 3 Aug 2022); more than two logouts during the event put the player out (PN 5.0.0, 23 Mar 2023; docs/research/guide/events-2026-12-29.md)",
    ..LATER
};

/// The server forms the parties of Crystal Fortress War's teams (Phase 11 BATCH17-A, RE E3), content 1031.
pub const CRYSTAL_FORTRESS_PARTIES: LaterSettings = LaterSettings {
    configuration: r#"{"forms_room_parties": true}"#,
    basis: "the server forms one party of each team (8) on the entry, mixed nations allowed (the official guide F 12820; PN 2.0.9; PN 9.2.0); party membership is the server's and the client shows a server-formed party as it is (RE E3, docs/phase-11/re-p11-e3-cfw-server-formed-party.md); the leader (the first in) and that the old party is not given back are guessed",
    ..LATER
};

/// Blood Valley.
pub const BLOOD_VALLEY: Settings = Settings {
    configuration: r#"{"is_nation_war": true, "match_groups": [{"minimum_level": 60, "maximum_level": 69}, {"minimum_level": 70, "maximum_level": 79}, {"minimum_level": 80, "maximum_level": 85}], "draw_minimum_score": 375, "loser_minimum_score": 375, "reward_minimum_share_percent": 5, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}"#,
    minimum_battle_point: Some(10_000),
    basis: "settings: the room's 750 points (WinningScore of the placed room, and the official guide F 13020 as edited after PN 14.0.0 of 16 Jul 2026, https://forum.riseonlineworld.com/konular/13020; the client's calendar text and PN 2.0.9 of 2022 name 1500, older); draw and loser are paid from 375 points (F 13020; PN 2.0.9 named 750 with the old 1500); 10,000 battle points from the client's calendar text; 5 percent of the best member's points (PN 5.0.0); nation against nation from the client's calendar text (the faction that reaches); leave ban PN 4.2.0; matched by the level groups 60-69, 70-79, 80-85, free places filled from the next lower group (PN 3.1.2)",
    later: &[&BLOOD_VALLEY_RULES],
    ..BASE
};

/// The official rules of Blood Valley the events sweep found (Phase 11 WP-A), content 0960: sides of 160, parties apart
/// from players alone, places by the season ranking, the reward share by the battle points gained, no player that may
/// not attack, out after more than two logouts.
pub const BLOOD_VALLEY_RULES: LaterSettings = LaterSettings {
    configuration: r#"{"team_size": 160, "parties_apart": true, "admits_by_ranking": true, "share_by_battle_points": true, "refuses_attack_restricted": true, "expelled_after_logouts": 3}"#,
    basis: "20 parties against 20 (160 against 160), a full room opens another, a party is matched with parties and a player alone with players alone, the reward share is 5 percent of the best battle-point gain of the group (the official guide F 13020, GM answer in its thread; edited after PN 14.0.0); places by the season battle points (PN 4.0.0, 23 Dec 2022); a player punished with an attack restriction cannot enter (PN 2.0.9, F 13020); more than two logouts put the player out (PN 5.0.0, 23 Mar 2023; docs/research/guide/events-2026-12-29.md)",
    ..LATER
};

/// Mount Race.
pub const MOUNT_RACE: Settings = Settings {
    configuration: r#"{"leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}"#,
    basis: "settings: leave ban PN 4.2.0",
    later: &[
        &MOUNT_RACE_COURSE,
        &MOUNT_RACE_RULES,
        &MOUNT_RACE_GIFTS,
        &MOUNT_RACE_GIFT_BOXES,
        &MOUNT_RACE_NO_LEAVE_BAN,
    ],
    ..BASE
};

/// The course of the mount race (K390 (3), docs/phase-9/mount-race-plan.md), content 0911.
pub const MOUNT_RACE_COURSE: LaterSettings = LaterSettings {
    configuration: r#"{"finish": {"center_cm": [42962, -13044, 433], "half_extent_cm": [32, 32, 32]}}"#,
    basis: "finish box: MountRace_EndPoint of L_MountRace, its middle from the level (docs/phase-7/client-event-assets.md), its BoxComponent extent 32 on each axis at scale 1 (RE docs/phase-9/re-g1-mr-mount-race.md); the race gives no mount, everybody rides its own (RE g1-mr, K390 (3))",
    ..LATER
};

/// The riders and the gate of the mount race (K390 (3), official guide F 16917), content 0917.
pub const MOUNT_RACE_RULES: LaterSettings = LaterSettings {
    configuration: r#"{"maximum_players": 20, "gate_wait_s": 30}"#,
    basis: "riders and gate: 20 riders per map, 30 s at the gate before it opens (official GM guide, forum.riseonlineworld.com/konular/binek-yarisi-mount-race.16917, 2023; K390 (3))",
    ..LATER
};

/// What a check point of the mount race gives (K390 (3), RE c1cc5c485), content 0918.
pub const MOUNT_RACE_GIFTS: LaterSettings = LaterSettings {
    configuration: r#"{"gift_items": [660001110, 660001180, 660001130, 660001140, 660001150, 660001120, 660001190, 660001270]}"#,
    basis: "check point gifts: the eight race skill use items, the class default GiveItems of GiftBox_C (RE c1cc5c485); the boxes themselves wait for the level export (K390 (3))",
    ..LATER
};

/// The check points of the mount race (K390 (3), level export v11), content 0919.
pub const MOUNT_RACE_GIFT_BOXES: LaterSettings = LaterSettings {
    configuration: r#"{"gift_boxes": [{"center_cm": [-19758, -16918, 221], "radius_cm": 247}, {"center_cm": [-19981, -7707, 221], "radius_cm": 247}, {"center_cm": [-19132, 5012, 221], "radius_cm": 247}, {"center_cm": [-11004, 19727, 263], "radius_cm": 247}, {"center_cm": [2731, 16791, 263], "radius_cm": 247}, {"center_cm": [13307, 20893, 263], "radius_cm": 247}, {"center_cm": [19771, 14538, 240], "radius_cm": 247}, {"center_cm": [15958, -4052, 241], "radius_cm": 247}, {"center_cm": [7353, -4052, 241], "radius_cm": 247}, {"center_cm": [43389, -700, 228], "radius_cm": 247}, {"center_cm": [28661, 17451, -1923], "radius_cm": 247}, {"center_cm": [38388, 23272, -1941], "radius_cm": 247}]}"#,
    basis: "check points: the 12 GiftBox_C of L_MountRace, their Sphere centres and radius 247.09 cm at scale 1 (observed, level export v11; whole centimetres; K390 (3))",
    ..LATER
};

/// Leaving the mount race is not punished (official PN 4.3.1), content 0950: the leave ban of PN 4.2.0 is taken out.
pub const MOUNT_RACE_NO_LEAVE_BAN: LaterSettings = LaterSettings {
    basis: "no leave ban: leaving the mount race is not punished since PN 4.3.1 (3 Mar 2023, https://www.riseonlineworld.com/patch-notes/4-3-1-patch-notes), newer than the ban of PN 4.2.0 (docs/research/guide/events-2026-12-29.md)",
    removes: &["leave_ban"],
    ..LATER
};

/// Inferno Temple.
pub const INFERNO_TEMPLE: Settings = Settings {
    configuration: r#"{"gift_groups": [{"group": 1, "minimum_level": 79, "maximum_level": 81}, {"group": 2, "minimum_level": 82, "maximum_level": 83}, {"group": 3, "minimum_level": 84, "maximum_level": 85}], "minimum_gear_score": 3000, "premium_types": [3, 4, 5, 6], "party": {"maximum_per_class": 2, "minimum_priests": 1, "minimum_mages": 1}, "door_interval_minutes": 10, "is_surrender_allowed": true, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}"#,
    basis: "settings: gear score, premium (Farm, XP, Battle or Craft), party and doors from the official guide F 18698; surrender from the room (bIsSurrenderableRoom) and PN 14.0.0; leave ban PN 4.2.0; gift groups 1, 2, 3 are the levels 79-81, 82-83, 84-85 (F 31140)",
    later: &[
        &INFERNO_TEMPLE_LEVEL,
        &INFERNO_TEMPLE_ROOMS,
        &INFERNO_TEMPLE_MARKET_LOCK,
    ],
    ..BASE
};

/// Deathmatch.
pub const DEATHMATCH: Settings = Settings {
    configuration: r#"{"level_path": "/Game/Maps/Deathmatch/MAP/L_DeathMatch", "maximum_players": 50, "character_level": 85, "schedule_levels": [{"schedule_number": 2, "character_level": 65}], "expelled_after_leaves": 3, "pool_minimum_kills": 10}"#,
    preparation_minutes: Some(1),
    basis: "settings: 50 players and 1 minute of preparation (PN 9.3.0); the random reward from 10 kills (PN 12.0.0, 25 Dec 2025, https://www.riseonlineworld.com/en/patch-notes/12-0-0-patch-notes); room characters of level 85, in the round of 17:00 of level 65 (PN 9.3.1, PN 15.0.0; both levels are in deathmatch_character_data); out after three leaves (PN 10.0.3)",
    later: &[&DEATHMATCH_LEVEL, &DEATHMATCH_ONE_CLASS],
    ..BASE
};

/// Inferno Temple from level 84 (official), content 0950: the client calendar's 79 is older.
pub const INFERNO_TEMPLE_LEVEL: LaterSettings = LaterSettings {
    basis: "level 84: PN 11.0.3 (29 Oct 2025), the official guide F 18698 (edited 26 May 2026) and the GM reward list F 31238 (24 Dec 2026); the client calendar's 79 is older (docs/research/guide/events-2026-12-29.md)",
    minimum_level: Some(84),
    ..LATER
};

/// Inferno Temple's rooms (official guide F 18698 and the level `L_InfernoTemple`), content 0967: nation against nation,
/// the parties made by level, the rooms of each team, the boss and the respawn points (Phase 11 events WP-B).
pub const INFERNO_TEMPLE_ROOMS: LaterSettings = LaterSettings {
    configuration: r#"{"is_nation_war": true, "parties_by_level": true, "temple": {"rooms": [{"team_a": "LunaskarRoom1", "team_b": "ProteanRoom1"}, {"team_a": "LunaskarRoom2", "team_b": "ProteanRoom2"}, {"team_a": "LunaskarRoom3", "team_b": "ProteanRoom3"}], "room_monsters": 4, "boss_point": "BossRoom", "boss_points": 100, "respawn_points": [{"room": 1, "team": 1, "center_cm": [19630, -51407, 20511]}, {"room": 2, "team": 1, "center_cm": [33026, -43182, 22190]}, {"room": 3, "team": 1, "center_cm": [24650, -29843, 23930]}, {"room": 1, "team": 2, "center_cm": [-12110, -8468, 20511]}, {"room": 2, "team": 2, "center_cm": [-25096, -16780, 22190]}, {"room": 3, "team": 2, "center_cm": [-16623, -29937, 23930]}]}}"#,
    basis: "temple: two nations through four rooms, rooms 1-3 of four monsters one set per nation, the shared boss's room 4; a room's door opens when it is clear and by itself every 10 minutes; the boss is worth 100 and the last hitter's nation wins; parties made by level, not by gear score; the rooms of one nation against itself closed (the official guide F 18698, edited 26 May 2026; PN 10.0.0; PN 11.0.3: both races in a room); the points are the level's dungeonSpawner_C (LunaskarRoom1-3, ProteanRoom1-3, BossRoom) and the LocationPoint_C past each room (Juraid_DoorNum 1-3 per nation, L_InfernoTemple, build 2026-12-23); which clock the timed doors follow is guessed (docs/research/guide/events-2026-12-29.md)",
    ..LATER
};

/// Inferno Temple's registrants may not use the market until they enter the room (F 18698), content 0968; no other event
/// locks it (K410 (8)).
pub const INFERNO_TEMPLE_MARKET_LOCK: LaterSettings = LaterSettings {
    configuration: r#"{"locks_market": true}"#,
    basis: "market closed to registrants from the Join until the room: the official guide F 18698 (edited 26 May 2026); only Inferno Temple, user decision K410 (8) (2026-12-29)",
    ..LATER
};

/// The death match from level 84 (official), content 0950: the client calendar's 70 is older.
pub const DEATHMATCH_LEVEL: LaterSettings = LaterSettings {
    basis: "level 84: PN 9.5.0 (21 Aug 2024), the official guide F 20151 and the GM reward list F 31238 (24 Dec 2026); the client calendar's 70 is older (docs/research/guide/events-2026-12-29.md)",
    minimum_level: Some(84),
    ..LATER
};

/// Every death match round plays one class for everyone (official PN 11.0.0), content 0970.
pub const DEATHMATCH_ONE_CLASS: LaterSettings = LaterSettings {
    configuration: r#"{"one_class": true}"#,
    basis: "one class: every room draws one class family and all its characters are of it (PN 11.0.0, 14 Aug 2025; PN 10.0.6 began it at 17:00; the official guide F 20151 of 2026 agrees; docs/research/guide/events-2026-12-29.md section 8), not another class after each death (PN 10.0.0 is older); which job of the class a player takes stays its own (guessed)",
    ..LATER
};

/// Death Valley's Deathmatch mode (official guide F 20151, K410 (16)), content 0971.
pub const DEATH_VALLEY_DEATHMATCH: Settings = Settings {
    configuration: r#"{"level_path": "/Game/Maps/DeathValley/L_IsleOfConquest_Revize", "character_level": 85, "open_zone": true}"#,
    basis: "settings: the death match as the mode of Death Valley (official guide F 20151, K410 (16)): whoever enters plays a prepared character of its choice, no monsters, nothing written but the battle and action points; the level 85 set (character_level 85) is guessed, the guide names no level; no fixed hour, an operator starts it",
    ..BASE
};

/// Sevenfold.
pub const SEVENFOLD: Settings = Settings {
    configuration: r#"{"monument_minutes": 30, "owner_clan_minutes": 5, "owner_nation_minutes": 5, "nation_excess_percent": 20}"#,
    duration_minutes: Some(120),
    basis: "settings: 120 minutes (PN 11.0.0); 5 minutes for the clan and 5 for its nation (PN 15.0.0); 20 percent more players (PN 12.0.0); that the monument may stand 30 minutes is guessed",
    ..BASE
};

/// Snowball War.
pub const SNOWBALL_WAR: Settings = Settings {
    configuration: r#"{"level_path": "/Game/Maps/Deathmatch/MAP/L_SnowBall"}"#,
    basis: "settings: the level, because its zone has two",
    later: &[&SNOWBALL_WAR_MODE],
    ..BASE
};

/// The Snowball War is the death match in snowball mode (PN 17.0.0, C8 sweep), content 0923.
pub const SNOWBALL_WAR_MODE: LaterSettings = LaterSettings {
    configuration: r#"{"snow_war": true}"#,
    basis: "snow war: the snowball set (DMCharacterData preset 3, RE P9-129) and the snow war mode of the zone (observed: the official 0x35 of zone 18501, recording of 2026-12-25, RE P9-143)",
    ..LATER
};

/// Abandoner's Cave.
pub const ABANDONERS_CAVE: Settings = Settings {
    configuration: r#"{"entry": {"key": {"price_gold": 10000000}}, "minimum_players": 1}"#,
    basis: "settings: one key per entry, no daily limit, 10,000,000 gold (PN 11.0.0); the number of the key is not known",
    ..BASE
};

/// Arachne's Den.
pub const ARACHNES_DEN: Settings = Settings {
    configuration: r#"{"entry": {"key": {"price_gold": 15000000}}, "minimum_players": 1}"#,
    basis: "settings: one key per entry, no daily limit, 15,000,000 gold (PN 11.0.0); the number of the key is not known",
    ..BASE
};

/// Darkness Cavern.
pub const DARKNESS_CAVERN: Settings = Settings {
    configuration: r#"{"entry": {"daily": 1}, "minimum_players": 1}"#,
    basis: "settings: one entry a day (PN 4.3.0)",
    ..BASE
};

/// Clan Boss.
pub const CLAN_BOSS: Settings = Settings {
    configuration: r#"{"entry": {"daily": 1}, "minimum_players": 8}"#,
    basis: "settings: one entry a day, at least 8 players (official guide F 17977)",
    ..BASE
};

/// The level L_ClanDungeon: its zone is Dragon's Lair.
pub const DRAGONS_LAIR: Settings = Settings {
    configuration: r#"{"entry": {"daily": 1}, "minimum_players": 8}"#,
    basis: "settings: the zone of the level is Dragon's Lair: one entry a day (PN 2.0.0), a group starts with 8 players (PN 4.0.0)",
    ..BASE
};

/// Kaleb's Dungeon.
pub const KALEBS_DUNGEON: Settings = Settings {
    configuration: r#"{"entry": {"daily": 1}, "minimum_players": 8}"#,
    basis: "settings: one entry a day (PN 7.0.0), a group starts with 8 players (PN 4.0.0)",
    later: &[&KALEB_PASS],
    ..BASE
};

/// The level L_SoloDungeon.
pub const SOLO_DUNGEON: Settings = Settings {
    configuration: r#"{"entry": {"daily": 1}, "minimum_players": 1}"#,
    basis: "settings: one entry a day is our own default (guessed): which dungeon the level is, is not proven",
    later: &[&SOLO_DUNGEON_TWICE],
    ..BASE
};

/// Svaland.
pub const SVALAND: Settings = Settings {
    configuration: r#"{"entry": {"daily": 1}, "minimum_players": 1}"#,
    basis: "settings: one entry a day is our own default (guessed): no official text names a number",
    later: &[&SVALAND_OFFICIAL],
    ..BASE
};

/// Content 1020 (WP-5.1, K411 (19)): Land of Despair allows two entries a day.
pub const SOLO_DUNGEON_TWICE: LaterSettings = LaterSettings {
    configuration: r#"{"entry": {"daily": 2}}"#,
    basis: "settings (Phase 11, K411 (19)): two entries a day, official guides F 16724 (2023-01-31) and F 16764 (2023-02-03)",
    ..LATER
};

/// Content 1020 (WP-5.1): Svaland's one entry a day gets its official source; the value stays.
pub const SVALAND_OFFICIAL: LaterSettings = LaterSettings {
    configuration: "{}",
    basis: "settings (Phase 11): one entry a day is official, guide F 18262 (2023-07-25)",
    ..LATER
};

/// Content 1020 (WP-5.1): an entry of Kaleb's Dungeon uses the Kaleb Dungeon Pass (Group), a key no merchant sells.
pub const KALEB_PASS: LaterSettings = LaterSettings {
    configuration: r#"{"entry": {"key": {"item_id": 509110002}}}"#,
    basis: "settings (Phase 11): an entry uses the Kaleb Dungeon Pass (Group) 509110002 from the quest Kaleb's Trial, official guides F 18270 (2023-07-26) and F 3398; no merchant sells it",
    ..LATER
};

/// Castle Defence War.
pub const CASTLE_DEFENCE_WAR: Settings = Settings {
    configuration: r#"{"hold_minutes": 30, "maximum_clans": 15, "clan_seats": 30, "maximum_players": 500, "tax_share_percent": 3}"#,
    basis: "settings: held for 30 minutes (PN 12.0.1), the first 15 clans of the ranking (PN 10.0.0), 500 players (K34), a tax share of 3 percent (K229); 30 seats per clan are guessed",
    later: &[
        &CASTLE_WAR_LEVEL,
        &CASTLE_TAX_CAP,
        &CASTLE_WAR_COMBAT_LIMITS,
        &CASTLE_WAR_TAX,
    ],
    ..BASE
};

/// The cap of the castle's tax balance, content 0926: the official window shows `MaxTaxGoldBalanceValue` 4,000,000,000
/// in every recorded session (2026-12-10 to 2026-12-26, builds 2026-12-04 to 2026-12-23); that it caps the balance is
/// read from its name (RE 7-18) and stays guessed.
pub const CASTLE_TAX_CAP: LaterSettings = LaterSettings {
    configuration: r#"{"maximum_tax_balance": 4000000000}"#,
    basis: "content 0926: a tax balance of at most 4,000,000,000 gold, the MaxTaxGoldBalanceValue of the official castle window in every recorded session of 2026-12-10 to 2026-12-26 (observed); that it caps the balance is guessed from its name",
    ..LATER
};

/// The castle tax of PN 10.0.6 (K409 (7)), content 0982: the Dorion tax the castle window shows; the share stays 3 % and
/// is assigned weekly (`ro_game::world::event::service` castle tax).
pub const CASTLE_WAR_TAX: LaterSettings = LaterSettings {
    configuration: r#"{"tax_percent": 5}"#,
    basis: "castle tax per PN 10.0.6 (17 May 2025, https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes) and K409 (7) (user, 2026-12-29), superseding K229 (3): the Dorion tax is 5 percent (the castle window's MinTaxPercent, MaxTaxPercent, LunaskarTaxPercent and ProteanTaxPercent were 5 in every recorded official session, observed) and the castle's share of 3 percent is assigned weekly (the week from Monday 00:00 Turkish time is guessed)",
    ..LATER
};

/// The castle war's combat limits (PN 10.0.6 item 11), content 0981: the skills refused on its map and on its gates and
/// monument (`ro_game::event::castle_war::combat`).
pub const CASTLE_WAR_COMBAT_LIMITS: LaterSettings = LaterSettings {
    configuration: r#"{"refused_skills": [30075636], "refused_on_war_objects": [30155870, 30156890, 30156982, 30159965, 30161077, 30321662, 30322646, 30322682, 30325757, 30326741]}"#,
    basis: "combat limits of PN 10.0.6 item 11 (17 May 2025, https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes): the Stealth Potion is not used on the map (its skill 30075636); Bloodlust (30159965, 30161077, 30325757, 30326741), Curse (30155870, 30156982, 30321662, 30322646) and Great Cause (30156890, 30322682) are not cast on the royal gates and the central monument (the skill ids of the 17.0.1 client's MAGIC rows of those names; the item-only Curse row 29951764 is left out); the refusal's answer is guessed",
    ..LATER
};

/// The castle war's level and room (K399 (1)), content 0921: one room of its own on L_CastleDefenceWar, an event level
/// of zone 5000, whose channels stay Narungard's.
pub const CASTLE_WAR_LEVEL: LaterSettings = LaterSettings {
    configuration: r#"{"level_path": "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar"}"#,
    basis: "K399 (1): fought in a room of its own on L_CastleDefenceWar, an event level of zone 5000 (Narungard) on Narungard's endpoint, as the room events share their numbers; 5000 is the number the level's ChatArea Zone Info says, guessed until a recording (it was the provisional zone -4)",
    ..LATER
};
