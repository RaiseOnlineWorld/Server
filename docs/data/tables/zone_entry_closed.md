# `content.zone_entry_closed` — the zones only a GM enters

| Field | Value |
|---|---|
| Kind | server-owned seed |
| Task | Phase 5 Task 5b (K219 (2)) |
| Table status | guessed (which zone is closed is our rule: the plan's line to Phase 7) |
| Approval | approved 2026-12-23 (K271) |
| Migration | `migrations/content/0310_zone_entry_closed.sql` |
| Rows | 20: 8 dungeons, 5 event arenas, Sevenfold, Exile Island and the 5 provisional zones (−1 to −5) |

K219 (2) opens every map. A dungeon or an event arena is prepared as a zone (row, default level, ground, landing, spawns) but its rules belong to a later task: who may enter, when, how often, with whom, the room, its score, its reward and the way back. Until then it is closed: a zone is closed while it has a row here.

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `zone_id` | – | integer | the closed zone (`content.zone_definition`) | no | – |
| `opened_by` | – | text | the task that opens the zone ("Phase 7 Task 11a"); a note for the operator, read by no rule | no | – |
| `row_basis` | – | text | why the zone is closed | no | – |

Primary key `(zone_id)`; foreign key to `content.zone_definition (zone_id)` `ON DELETE RESTRICT`.

**What closed means** (`ro_content::ZoneTable::is_entry_closed`):
- A gate into the zone refuses every player but a full GM with s2c 0x38 Err-11, the answer of an unserved zone (`ro_game::teleport::gate`; guessed: no official gate leads into these zones).
- A GM's order (`GmAction::Transfer`) moves anyone in, with or without a position.
- The quest wheel leaves out the monsters of a closed zone (`Content::wheel_quests`).
- A provisional zone (negative number) is closed and in addition never served: `ZoneSetup::from_content` and the boot's network check refuse it, and `wire_zone_number` gives it no wire number.

The task that opens a zone deletes its row in its own migration.

Verification: `crates/ro-content/tests/phase5_zones/closed_zones.rs`, `crates/ro-game/tests/gate.rs` (`a_closed_zone_refuses_a_gate_and_a_teleport`, `a_gm_reaches_a_closed_zone`), `crates/ro-content/tests/quests.rs` (`the_wheel_leaves_out_what_no_served_zone_has`).
