# Sweep — clan-shout fields belong to `shout-monsterinfo` (special-monster shout)

**Build:** 2026-12-23. **Method:** catalog socketio + capture evidence (30 recorded cards). Offline.

> **CORRECTION (2026-12-31, see `re-p11-067-correction-2026-12-31.md`):** this doc's premise is **wrong**.
> The "30 recorded cards" are **`shout-iteminfo`**, not `shout-monsterinfo` — `shout-monsterinfo` appears
> **0 times** in every capture. So the "respawn_type 1 / room_type 5 / proc_idx 1 in all 30 cards" below is a
> misattribution of the `shout-iteminfo` constants (and `shout-iteminfo` has no `respawn_type`/`ai_hpturn`
> field at all). The `shout-monsterinfo` field set is **catalog-model-only**; its captured values and its
> send trigger (appear vs kill) are **unconfirmed and need a special-monster recording**. Treat the table
> below as the catalog model, not captured evidence.

The fields `ai_hpturn` / `ai_hpturnmax` / `respawn_type` the sweep asked about are params of the
socket.io event **`shout-monsterinfo`** (param object `shout_monster`), the server-wide broadcast
that "tells every player that a special monster appeared or was killed." It is NOT a separate
clan-shout widget event — it is the special-monster announcement card shown to everyone.

Field roles (from the 30 recorded announcement cards; `string`-typed on the wire):

| json key | role | captured |
|----------|------|----------|
| `player_name` | killer's name (on a kill) | — |
| `target_name` | the monster's name | — |
| `base_zoneid` / `zone_id` / `zone_name` | where it happened (base zone / channel / display "Dorion 7") | — |
| `ai_hpturn` | which health bar the monster is on | (guessed role) |
| `ai_hpturnmax` | how many health bars it has | (guessed role) |
| `respawn_type` | the appearance kind (appeared vs killed) | **1** in all 30 cards |
| `room_type` | kind of room of the card | **5** in all 30 cards |
| `proc_idx` | announcement process index | **1** in all 30 cards |

So the shout card carries the monster, where, its health-bar position/total, and the
appearance/room kind. The wire fields and their captured constant values are confirmed; the exact
display *labels* of `ai_hpturn`/`ai_hpturnmax`/`respawn_type` (role text) stay as the
capture-derived "guessed" meanings above — the announcement-card widget renders them, and a decode
of that card widget would confirm the wording, but the wire contract (keys + captured values) is
settled.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
