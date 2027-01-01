//! The game core: instances with their two-phase tick, units, effects, violations and the
//! navigation interface (spec sections 8–10, 13).
//!
//! An instance is one tokio task that owns all of its state (R-ARCH-3). Its tick takes inputs,
//! lets the systems propose [`effect::Effect`]s read-only, applies them in one place
//! (R-ARCH-2), then persists and replicates; nothing inside a tick awaits (R-ARCH-1).
//!
//! [`persist`] carries character saves from the tick to the database through a bounded queue and
//! one writer task (spec 11.4).
//!
//! [`world`] owns the login sessions, the zone credentials and the instance registry, and talks
//! to instances only through their inbound queues (R-ARCH-3).
//!
//! [`npc`] holds the spawned NPCs of an instance: their arena, the spawn manager and the respawn and
//! boss rules (Phase 3 Task 18); [`ai`], [`combat`], [`buff`] and [`posture`] start as the types the
//! later Phase 3 tasks fill; [`death`] is the death and revive of players and monsters (Task 26);
//! [`regen`] is HP and MP regeneration, and [`posture`] sitting (Task 29).
//!
//! [`shop`] is the NPC shop and the test shop (Phase 3 Task 23); every request that names an NPC
//! passes [`npc_interaction`]'s gate.
//!
//! [`progression`] is experience, levels and the point formulas (Phase 3 Task 27).
//!
//! [`pace`] is how fast one client may ask (Phase 4 Task 20).
//!
//! [`quest`] is the quest rules, the quest log of a player, the skill quests and the border to the quest
//! scripts (Phase 5).
//!
//! [`premium`] is the premiums of an account and what the active one changes (Phase 4 Task 14);
//! [`server_number`] is the number of this game server, which the premiums and the recipe list follow.
//!
//! [`reward`] is what an event pays, once, and how it reaches the player (Phase 7 Task 7).
//!
//! [`animal`] is the mounts and pets: their registration, the summon and the mounted speed (Phase 4
//! Task 13); [`pet`] the actor of a summoned pet and where it walks.
//!
//! [`party`] is the parties: World owns them, every instance holds a copy of its players' (Phase 5
//! Task 7).
//! [`social`] is the services that outlive an instance: clans, friends, the market (Phase 6 Task 4).
//!
//! [`daily`] is what a player may do once or a few times a day, [`event`] the rules of the events, and
//! [`fair_draw`] the chance both draw from (Phase 7). [`gain`] is the one place where every bonus on
//! experience, gold and battle points is added.
//!
//! [`audit`] names what this server does with a skill, from the engine's own functions (Phase 4 Task
//! 38a, K224): the source of the skill matrix. No tick calls it.
//!
//! [`zone`] holds the zone endpoints: the sockets of one ZonePort pair, which resolve each client's
//! credential with World and hand the connection to its instance (spec 8 "Network routing").

pub mod ai;
pub mod animal;
pub mod appearance;
pub mod audit;
pub mod awake;
pub mod broken_pool;
pub mod buff;
pub mod captcha;
pub mod cash_shop;
pub mod channel_load;
pub mod character_service;
pub mod client_report;
pub mod combat;
pub mod craft;
pub mod daily;
pub mod deadline;
pub mod death;
pub mod duel;
pub mod effect;
pub mod equipment;
pub mod event;
pub mod fair_draw;
pub mod gain;
pub mod game_day;
pub mod gathering;
pub mod gm;
pub mod hardware_id;
pub mod helper;
pub mod instance;
pub mod interest;
pub mod item;
pub mod item_recovery;
pub mod jail;
pub mod loot;
pub mod magic;
pub mod missing_link;
pub mod moderation;
pub mod movement;
pub mod nav;
pub mod npc;
pub mod npc_interaction;
pub mod options;
pub mod pace;
pub mod party;
pub mod persist;
pub mod pet;
pub mod play_event;
pub mod player;
pub mod posture;
pub mod premium;
pub mod progression;
pub mod punished_action;
pub mod quest;
pub mod random_stream;
pub mod refusal_log;
pub mod regen;
pub mod reward;
pub mod server_number;
pub mod server_zone;
pub mod shop;
pub mod social;
pub mod stall;
pub mod teleport;
pub mod trade;
pub mod unit;
pub mod upgrade;
pub mod violation;
mod violation_log;
pub mod violation_policy;
pub mod world;
pub mod zone;
pub mod zone_ranking;

/// The integration tests' capture of the log lines, for the unit tests that count lines.
#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
#[path = "../tests/common/log_lines.rs"]
mod log_lines;
