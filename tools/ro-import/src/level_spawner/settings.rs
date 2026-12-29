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
}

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
    ..BASE
};

/// Blood Valley.
pub const BLOOD_VALLEY: Settings = Settings {
    configuration: r#"{"is_nation_war": true, "match_groups": [{"minimum_level": 60, "maximum_level": 69}, {"minimum_level": 70, "maximum_level": 79}, {"minimum_level": 80, "maximum_level": 85}], "draw_minimum_score": 375, "loser_minimum_score": 375, "reward_minimum_share_percent": 5, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}"#,
    minimum_battle_point: Some(10_000),
    basis: "settings: the room's 750 points (WinningScore of the placed room, and the official guide F 13020 as edited after PN 14.0.0 of 16 Jul 2026, https://forum.riseonlineworld.com/konular/13020; the client's calendar text and PN 2.0.9 of 2022 name 1500, older); draw and loser are paid from 375 points (F 13020; PN 2.0.9 named 750 with the old 1500); 10,000 battle points from the client's calendar text; 5 percent of the best member's points (PN 5.0.0); nation against nation from the client's calendar text (the faction that reaches); leave ban PN 4.2.0; matched by the level groups 60-69, 70-79, 80-85, free places filled from the next lower group (PN 3.1.2)",
    ..BASE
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
    ],
    ..BASE
};

/// The course of the mount race (K390 (3), docs/phase-9/mount-race-plan.md), content 0911.
pub const MOUNT_RACE_COURSE: LaterSettings = LaterSettings {
    configuration: r#"{"finish": {"center_cm": [42962, -13044, 433], "half_extent_cm": [32, 32, 32]}}"#,
    basis: "finish box: MountRace_EndPoint of L_MountRace, its middle from the level (docs/phase-7/client-event-assets.md), its BoxComponent extent 32 on each axis at scale 1 (RE docs/phase-9/re-g1-mr-mount-race.md); the race gives no mount, everybody rides its own (RE g1-mr, K390 (3))",
};

/// The riders and the gate of the mount race (K390 (3), official guide F 16917), content 0917.
pub const MOUNT_RACE_RULES: LaterSettings = LaterSettings {
    configuration: r#"{"maximum_players": 20, "gate_wait_s": 30}"#,
    basis: "riders and gate: 20 riders per map, 30 s at the gate before it opens (official GM guide, forum.riseonlineworld.com/konular/binek-yarisi-mount-race.16917, 2023; K390 (3))",
};

/// What a check point of the mount race gives (K390 (3), RE c1cc5c485), content 0918.
pub const MOUNT_RACE_GIFTS: LaterSettings = LaterSettings {
    configuration: r#"{"gift_items": [660001110, 660001180, 660001130, 660001140, 660001150, 660001120, 660001190, 660001270]}"#,
    basis: "check point gifts: the eight race skill use items, the class default GiveItems of GiftBox_C (RE c1cc5c485); the boxes themselves wait for the level export (K390 (3))",
};

/// The check points of the mount race (K390 (3), level export v11), content 0919.
pub const MOUNT_RACE_GIFT_BOXES: LaterSettings = LaterSettings {
    configuration: r#"{"gift_boxes": [{"center_cm": [-19758, -16918, 221], "radius_cm": 247}, {"center_cm": [-19981, -7707, 221], "radius_cm": 247}, {"center_cm": [-19132, 5012, 221], "radius_cm": 247}, {"center_cm": [-11004, 19727, 263], "radius_cm": 247}, {"center_cm": [2731, 16791, 263], "radius_cm": 247}, {"center_cm": [13307, 20893, 263], "radius_cm": 247}, {"center_cm": [19771, 14538, 240], "radius_cm": 247}, {"center_cm": [15958, -4052, 241], "radius_cm": 247}, {"center_cm": [7353, -4052, 241], "radius_cm": 247}, {"center_cm": [43389, -700, 228], "radius_cm": 247}, {"center_cm": [28661, 17451, -1923], "radius_cm": 247}, {"center_cm": [38388, 23272, -1941], "radius_cm": 247}]}"#,
    basis: "check points: the 12 GiftBox_C of L_MountRace, their Sphere centres and radius 247.09 cm at scale 1 (observed, level export v11; whole centimetres; K390 (3))",
};

/// Inferno Temple.
pub const INFERNO_TEMPLE: Settings = Settings {
    configuration: r#"{"gift_groups": [{"group": 1, "minimum_level": 79, "maximum_level": 81}, {"group": 2, "minimum_level": 82, "maximum_level": 83}, {"group": 3, "minimum_level": 84, "maximum_level": 85}], "minimum_gear_score": 3000, "premium_types": [3, 4, 5, 6], "party": {"maximum_per_class": 2, "minimum_priests": 1, "minimum_mages": 1}, "door_interval_minutes": 10, "is_surrender_allowed": true, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}"#,
    basis: "settings: gear score, premium (Farm, XP, Battle or Craft), party and doors from the official guide F 18698; surrender from the room (bIsSurrenderableRoom) and PN 14.0.0; leave ban PN 4.2.0; gift groups 1, 2, 3 are the levels 79-81, 82-83, 84-85 (F 31140)",
    ..BASE
};

/// Deathmatch.
pub const DEATHMATCH: Settings = Settings {
    configuration: r#"{"level_path": "/Game/Maps/Deathmatch/MAP/L_DeathMatch", "maximum_players": 50, "character_level": 85, "schedule_levels": [{"schedule_number": 2, "character_level": 65}], "expelled_after_leaves": 3, "pool_minimum_kills": 10}"#,
    preparation_minutes: Some(1),
    basis: "settings: 50 players and 1 minute of preparation (PN 9.3.0); the random reward from 10 kills (PN 12.0.0, 25 Dec 2025, https://www.riseonlineworld.com/en/patch-notes/12-0-0-patch-notes); room characters of level 85, in the round of 17:00 of level 65 (PN 9.3.1, PN 15.0.0; both levels are in deathmatch_character_data); out after three leaves (PN 10.0.3)",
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
    ..BASE
};

/// The level L_SoloDungeon.
pub const SOLO_DUNGEON: Settings = Settings {
    configuration: r#"{"entry": {"daily": 1}, "minimum_players": 1}"#,
    basis: "settings: one entry a day is our own default (guessed): which dungeon the level is, is not proven",
    ..BASE
};

/// Svaland.
pub const SVALAND: Settings = Settings {
    configuration: r#"{"entry": {"daily": 1}, "minimum_players": 1}"#,
    basis: "settings: one entry a day is our own default (guessed): no official text names a number",
    ..BASE
};

/// Castle Defence War.
pub const CASTLE_DEFENCE_WAR: Settings = Settings {
    configuration: r#"{"hold_minutes": 30, "maximum_clans": 15, "clan_seats": 30, "maximum_players": 500, "tax_share_percent": 3}"#,
    basis: "settings: held for 30 minutes (PN 12.0.1), the first 15 clans of the ranking (PN 10.0.0), 500 players (K34), a tax share of 3 percent (K229); 30 seats per clan are guessed",
    later: &[&CASTLE_WAR_LEVEL],
    ..BASE
};

/// The castle war's level and room (K399 (1)), content 0921: one room of its own on L_CastleDefenceWar, an event level
/// of zone 5000, whose channels stay Narungard's.
pub const CASTLE_WAR_LEVEL: LaterSettings = LaterSettings {
    configuration: r#"{"level_path": "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar"}"#,
    basis: "K399 (1): fought in a room of its own on L_CastleDefenceWar, an event level of zone 5000 (Narungard) on Narungard's endpoint, as the room events share their numbers; 5000 is the number the level's ChatArea Zone Info says, guessed until a recording (it was the provisional zone -4)",
};
