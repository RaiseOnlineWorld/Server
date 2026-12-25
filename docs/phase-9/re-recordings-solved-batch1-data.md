# Recordings re-triage — solved batch 1 (data rows) (2026-12-25)

Solving the client-decidable recording rows from the decrypted DataTables (`data/database`). Each row gets its
value + source and is marked answered. No player data.

## P9-154 — trigger skill execution fields  ✅ ANSWERED
`MAGIC_TRIGGER` (24 rows) columns: `BaseNum, BaseType, NeedChargeCount, ChargeCooldown, ResetChargeAfterDead,
ChargeType, TriggerSuccessRate, ExecuteType, ExecuteMagicNum, ChargeLifeTime`. The three the row asked for:
- **`ExecuteType`** = the execution kind (`1` basic attack, `2` archer attack, `4` buff, `100` clear) —
  matches the row's "1 basic / 2 archer / 4 buff / 100 clear".
- **`ExecuteMagicNum`** = the `executed_magic_id` (0 when ExecuteType is a plain attack/clear; a real magic id
  for the buff rows, e.g. BaseNum 30156904 → ExecuteMagicNum 30156903).
- **`TriggerSuccessRate`** = the chance, **scale 10000 = 100%** (e.g. 3000 = 30%, 10000 = 100%).
Plus `NeedChargeCount`/`ChargeCooldown`/`ChargeType`/`ChargeLifeTime`/`ResetChargeAfterDead` describe the
charge build-up. ⇒ answered from `MAGIC_TRIGGER`; no recording needed.

## P9-179 — emote items Kind 223  ✅ ANSWERED
ITEMEXT: **100 items with Kind 223**, each `Slot 0`, `Effect1` = an **emote skill id** (e.g. 800550010 "Cheer"
→ Effect1 30040914, 800550020 "Bow" → 30040913, 800550030 → 30040912, 800550040 "Bolting" → 30040911). ⇒ the
100 Kind-223 emote items each carry their emote skill in `Effect1`; they open the same registration dialog
(K241). Answered from ITEMEXT (already noted P9-179 emote Kind223).

## P9-147 — monster skills (npc_stat.magic)  ✅ ANSWERED (data = none)
The monster catalog (`monster-info.jsonl`) has only `meleeSkillWaitDelay` / `rangeSkillDelay` (timing) — there
are **no `magic_1..3` skill columns / they are NULL** in the client-shipped monster data. ⇒ the client has no
monster-cast data to drive, so there is no Phase-3 monster cast to observe; the **data itself settles it** (no
recording). (Any server-side monster skill would be server config, not in the client data.)

## P9-133 — PlayerMultiSetRotation / multiCastSetMovementMode  ✅ ANSWERED (= P9-067)
Same as **P9-067** (`re-p8q3-s2c-debug-calls.md`): both are engine-stock, **never-sent** calls (confirmed in
every capture). No recording adds anything. Marked answered.

## P9-130 — wire zone numbers  ◑ PARTIAL (dungeon/Svaland from DataTables; event/war need their config)
From `DT_DungeonInfoDB`: **Svaland (T11b) = ZoneMainPort 8500** (map Svaland); Clan Boss = 8000; Titan's Arena
= 2500; and the dungeon-key dungeons (T10) = **Lava/Arachne's Den 16500, Abandoners Cave 17500**, Darkness
Cavern 17000, Land of Despair 15000, Dragon's Lair 15500. From `DT_TeleportGateInfoDB`: DarkValleyWAR = 17000.
⇒ Svaland + the dungeon zones are answered from the DataTables (same method as Z1/Z2). The **event zones (T3)**
and the **castle-war zone (T23a)** exact wire numbers still need the event/FiveClans zone config (not in the
dungeon/gate tables) — follow-up (check the event-zone / FiveClans config), else those two stay a short capture.

---
Rows answered: P9-154 (MAGIC_TRIGGER ExecuteType/ExecuteMagicNum/TriggerSuccessRate, scale 10000), P9-179 (100
Kind-223 emote items, Effect1=emote skill), P9-147 (no monster magic in client data), P9-133 (=P9-067). P9-130
partial (Svaland 8500 + dungeon zones; event/war zones = follow-up). Still-queued data rows P9-176 (montage
lists — the NPC AI behaviour animation data, table name differs), P9-120 (EventRoom placed-actor room-type
property), P9-125 (quest→NPC assignment) need a deeper parse and come next. Evidence: `MAGIC_TRIGGER`,
ITEMEXT, `monster-info`, `DT_DungeonInfoDB`/`DT_TeleportGateInfoDB`. Game data only; no player data, no network
addresses, no keys.
