//! Golden fixtures and the vacuum guard (Task 16).
//!
//! `ro-pcap convert` turns the Node prototype's pcap-derived corpora into the committed fixtures
//! under `tests/golden/<build>/`. Real play sessions are the source, so every credential and
//! identity is replaced in memory (same byte length, same original maps to the same synthetic
//! value; a character or clan name gets the fixed name form [`is_name_placeholder`] describes,
//! any other value keeps its character classes) before anything is written; see [`convert`] and
//! the `[sanitization]` table of `fixtures.toml`. `ro-pcap convert-http` does the same for the
//! official login HTTP API bodies ([`convert_http`], the `[http]` tables).
//!
//! **The fixtures are a test corpus only.** Nothing in production code may read them
//! (R-PROTO-9, no replay): only tests use [`load_fixture`] and [`assert_non_vacuous`].
//!
//! With [`UdpOptions`], `convert` also writes the UDP fixtures of the zone captures
//! (`udp-packets.jsonl`, `udp-bunches.jsonl`; see the `udp` module).
//!
//! `ro-pcap walk-zone` ([`walk_zone`]) is a research tool: it walks the zone UDP sessions of one
//! capture and prints what the zone and channel changes carry and how level actors close and
//! open again (Phase 2 Task 16b). It writes no file and prints no secret and no player identity;
//! it does print the official servers' addresses and the names of level actors, so its output is
//! local evidence and is not committed.
//!
//! `ro-pcap convert-death` ([`convert_death`]) writes the s2c `DeathNotify` and `RespawnClient`
//! fields of a zone capture (`udp-death.jsonl`, the `[udp-death]` tables; Phase 3 Task 26).
//! `ro-pcap convert-teleport` ([`convert_teleport`]) writes the zone change answers
//! `TeleportUserSucces` of a zone capture (`udp-teleport.jsonl`, the `[udp-teleport]` tables), the
//! secret and identity members replaced in place by placeholders of the same length; `ro-pcap
//! convert-sio-chat` ([`convert_sio_chat`]) writes the chat Socket.IO payloads of a proxied official
//! session and of the development wire log (`sio-chat.jsonl`, the `[sio-chat]` tables);
//! `ro-pcap convert-gate-text` ([`convert_gate_text`]) writes the official answers to level-refused
//! gate requests of a zone capture, its zone TCP decrypted in memory with the nonce of its own
//! nonce frames (`tcp-gate-text.jsonl`, the `[tcp-gate-text]` tables). Each writer replaces only
//! its own tables of `fixtures.toml`, in place with the comment line above them (appended the
//! first time), so a committed `fixtures.toml` is a fixed point of every writer of its directory
//! whichever runs later; `convert` writes its own tables first and keeps every other writer's.
//!
//! Phase 3 Task 15a adds the combat evidence: `ro-pcap convert-combat` ([`convert_combat`]) cuts
//! the zone TCP records a frame manifest names (the monster kills of the official captures) into
//! sanitized fixtures (`combat-<tag>.jsonl` and the `[combat-<tag>]` tables of the `fixtures.toml`
//! of their own directory); `ro-pcap walk-tcp` ([`walk_tcp`]) is the TCP counterpart of
//! `walk-zone`: per stream the counts and frame ranges per opcode and sub-opcode and, for a frame
//! range, the catalog record of each frame with its decoded fields. `walk-zone` also prints the
//! parameters of the catalogued loot, gold, shop, experience and death RPCs and names the
//! archetype of every actor channel open and close.
//!
//! Phase 3 Task 17 adds `ro-pcap convert-opens` ([`convert_opens`]): the dynamic opens of the spawned
//! NPCs (`BP_NPC_Base_C`) and the loot boxes (`DropBox_C`) of a zone capture, each actor's initial
//! property tape bit for bit, a box owner's name replaced in place (`udp-opens.jsonl` and the
//! `[udp-opens]` tables of the `fixtures.toml` of their own directory). `walk-zone` lists every
//! loot box channel's open and close with the time between them and the archetype checksums.
//!
//! Phase 3 Task 27 adds `ro-pcap convert-progression` ([`convert_progression`]): the s2c experience
//! and level RPC fields of a player's pawn of a zone capture (`udp-progression.jsonl`, the
//! `[udp-progression]` tables).
//! Phase 3 Task 30 adds `ro-pcap convert-loot` ([`convert_loot`]): the s2c loot answers of a zone
//! capture (`OpenLootContainer`, `DropItemSucces`, `ClientReceiveLoot`, the gold picked up), each
//! field bit for bit (`udp-loot.jsonl` and the `[udp-loot]` tables of the `fixtures.toml` of their
//! own directory).
//!
//! Phase 4 Task 22 adds the item records: `convert-combat` with a manifest of `[[item]]` sections
//! cuts item requests and their answers (the 0x30 move pair, the 0x29 equip and unequip pairs), the
//! item serials replaced; `ro-pcap convert-rob-item` ([`convert_rob_item`]) writes the s2c
//! `UpdateInventoryNativeRobItemClinet` fields of a zone capture (`udp-rob-item.jsonl`, the
//! `[udp-rob-item]` tables).
//!
//! Phase 4 Task 33 adds `ro-pcap convert-player-helper` ([`convert_player_helper`]): the official
//! server's answers to the player helper (`player-helper.jsonl`, the `[player-helper]` tables).

mod combat;
mod convert;
mod death;
mod fixture;
mod gate_text;
mod guard;
mod http;
mod input;
mod loot;
mod mask;
mod npc_updates;
mod opens;
mod output;
mod player_helper;
mod progression;
mod rob_item;
mod sanitize;
mod sio_chat;
mod tcp_walk;
mod teleport;
mod udp;
mod zone_walk;

pub use combat::{
    CombatConvertOptions, CombatConvertSummary, MIN_SAMPLES_COMBAT, PLACEHOLDER_ACTOR_BASE,
    PLACEHOLDER_SERIAL_BASE, convert_combat,
};
pub use convert::{
    ConvertError, ConvertOptions, ConvertSummary, ExpectedCounts, MIN_SAMPLES_NMT, MIN_SAMPLES_TCP,
    convert,
};
pub use death::{DeathConvertOptions, DeathConvertSummary, MIN_SAMPLES_DEATH, convert_death};
pub use fixture::{Fixture, FixtureError, assert_non_vacuous, load_fixture, load_fixture_from};
pub use gate_text::{
    GateTextConvertOptions, GateTextConvertSummary, MIN_SAMPLES_GATE_TEXT, convert_gate_text,
};
pub use guard::{check_capture, check_input_path};
pub use http::{HttpConvertOptions, HttpConvertSummary, MIN_SAMPLES_HTTP, convert_http};
pub use loot::{LootConvertOptions, LootConvertSummary, MIN_SAMPLES_LOOT, convert_loot};
pub use npc_updates::{
    MIN_SAMPLES_NPC_UPDATES, NpcUpdatesConvertOptions, NpcUpdatesConvertSummary,
    convert_npc_updates,
};
pub use opens::{MIN_SAMPLES_OPENS, OpensConvertOptions, OpensConvertSummary, convert_opens};
pub use player_helper::{
    MIN_SAMPLES_PLAYER_HELPER, PlayerHelperConvertOptions, PlayerHelperConvertSummary,
    convert_player_helper,
};
pub use progression::{
    MIN_SAMPLES_PROGRESSION, ProgressionConvertOptions, ProgressionConvertSummary,
    convert_progression,
};
pub use rob_item::{
    MIN_SAMPLES_ROB_ITEM, RobItemConvertOptions, RobItemConvertSummary, convert_rob_item,
};
pub use sanitize::tcp::tcp_name_texts;
pub use sanitize::{holds_no_identity, is_name_placeholder};
pub use sio_chat::{
    MIN_SAMPLES_SIO_CHAT, SioChatConvertOptions, SioChatConvertSummary, convert_sio_chat,
};
pub use tcp_walk::walk_tcp;
pub use teleport::{
    MIN_SAMPLES_TELEPORT, TeleportConvertOptions, TeleportConvertSummary, convert_teleport,
};
pub use udp::{JOIN_WINDOW_NS, UdpExpected, UdpOptions, UdpSummary};
pub use zone_walk::{WalkOptions, walk_zone, walk_zone_with};
