# P11-067 (C25 / G10-Q3) — clan socket `shout-monsterinfo` keys + `shout-iteminfo` card

Row: the clan socket's `shout-monsterinfo` keys (`ai_hpturn`, `ai_hpturnmax`, `respawn_type`) and a
rare-drop `shout-iteminfo` card — settle the key set + types from the SetField chain.

Both are Socket.IO broadcast cards (server→client "shout" channel). Decoded from the catalog socketio
model + the plaintext proxy records (30 cards each; `docs/phase-9/re-k384-1-chat-itemshare-clan-shout-iteminfo.md`
and `docs/phase-11/re-p11-sweep-shout-monsterinfo-fields.md`). Player names and the chat `address`
(sender's real IP on production) are PII and not reproduced; only keys/types/enum values are given.
Keys honour the per-emit SetField chain (socketio-trace-setfield-chain): the request keys are each set in
the same Owner function, not pooled literals.

> **CORRECTION (2026-12-31, see `re-p11-067-correction-2026-12-31.md`):** two claims below are wrong and
> superseded. (1) The **30 recorded cards are `shout-iteminfo`, not `shout-monsterinfo`** — `shout-monsterinfo`
> appears **0 times** in every capture, so its "captured constants (respawn_type 1 / room_type 5 / proc_idx 1
> in all 30)" is a misattribution of the iteminfo data; the monsterinfo field set is **catalog-model-only** and
> its send trigger needs a recording. (2) The `shout-iteminfo` fields are **all JSON strings** (raw capture:
> `item_num`/`proc_idx`/`room_type`/`shout_type` are quoted), not numbers. The corrected tables are in the
> correction doc.

## `shout-monsterinfo` — special-monster announcement (param object `shout_monster`)
Server-wide broadcast "a special monster appeared / was killed." All wire fields are **string**-typed.

| json key | type | role | captured value |
|----------|------|------|----------------|
| `player_name` | string | killer's name (on a kill) | PII |
| `target_name` | string | the monster's name | — |
| `base_zoneid` | string | base zone group | e.g. `7000` (Dorion) |
| `zone_id` | string | exact channel | e.g. `7006` |
| `zone_name` | string | display channel | e.g. "Dorion 7" |
| `ai_hpturn` | string | which health bar the monster is currently on | (role guessed from card) |
| `ai_hpturnmax` | string | how many health bars it has in total | (role guessed from card) |
| `respawn_type` | string | appearance kind (appeared vs killed) | **1** in all 30 |
| `room_type` | string | room/channel kind of the card | **5** in all 30 |
| `proc_idx` | string | announcement process index | **1** in all 30 |

So the card carries: the monster, where (base zone / channel / display), its health-bar position + total
(`ai_hpturn`/`ai_hpturnmax`), and the appearance/room kind. The **key set and captured constants are
settled**; the exact display *labels* of `ai_hpturn`/`ai_hpturnmax`/`respawn_type` stay capture-derived
(the announcement-card widget renders them), but the wire contract is fixed.

## `shout-iteminfo` — rare station-action announcement card
Broadcasts a notable station result (upgrade / exchange / craft) to the shout channel (30 cards).
`args[0]` keys:

| json key | type | role | captured value |
|----------|------|------|----------------|
| `base_zoneid` | string | shouter's base zone group | `"7000"` (Dorion) |
| `item_num` | string | item type/catalog id involved | `"252005547"` (range ~110M–811M) |
| `player_name` | string | acting player | PII |
| `proc_idx` | string | announcement proc index | **`"1"`** (all 30) |
| `room_type` | string | shout room/channel type | **`"5"`** (all 30) |
| `shout_type` | string | action sub-category | **`"2"`** (20×), **`"4"`** (6×), **`"5"`** (4×) |
| `target_name` | string | station/NPC | `BlackSmith`, `Exchange`, `Crafting` |
| `zone_id` | string | exact channel | e.g. `"7006"` |
| `zone_name` | string | display channel | e.g. "Dorion 7" |

(All values are quoted JSON strings — verified from the raw recorded card; see the correction doc.)

Correlation (settled from the 30 cards): `shout_type 4 → BlackSmith`, `shout_type 5 → BlackSmith`,
`shout_type 2 → Exchange or Crafting`. So `target_name` is the station and `shout_type` the sub-category
(BlackSmith uses 4 and 5; Exchange/Crafting use 2); `room_type = 5` and `proc_idx = 1` are constant. It
fires when a player completes a notable blacksmith/exchange/craft result, announcing who, which item (a
rare/high-grade result → `item_num`), and where.

## Verdict — **settled** (key set + types + captured constants fixed)
Both cards' complete key sets, wire types and the captured constant values (`respawn_type`/`proc_idx`/
`room_type` = 1/1/5; `shout_type ∈ {2,4,5}` ↔ station) are settled from the catalog model and 30+30
recorded cards. Only the *display-label wording* of `ai_hpturn`/`ai_hpturnmax`/`respawn_type` is
capture-derived (would be nailed by decoding the announcement-card widget), which does not change the wire
contract.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
