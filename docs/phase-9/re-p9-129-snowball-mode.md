# P9-129 — snowball / death-match mode: skill bar, clothes, level (2026-12-25)

T17. Resolved the client-decidable parts from the paks + DataTables; the rest is server-assigned on mode
entry. No player data.

## Skill bar  ✅ RE'd from data
The snowball-mode skill bar is the snowball skills in `MAGIC`:
- **"Snow Ball"** = `MAGIC 30075619` (Skill 0), **UseItem `389047000`** ("Snow Ball", Kind 97 Slot 17 — the
  snowball ammo/throw item) — the primary throw.
- **Correction (research-C):** `MAGIC 29951060` is the **Snowman monster's** skill, **not** a snowball-bar
  skill — drop it from the player skill bar. The player's prepared bar in snowball mode is the Snow Ball throw
  (30075619 / item 389047000); the "explosion" visual belongs to the Snowman NPC, not a second bar slot.
Client assets: the throw animations `AM_CHAR_PF/PM/LM_*_Attack_Snowball`. ⇒ the prepared skill bar in snowball
mode is the Snow Ball throw. RE'd from `MAGIC` + ITEMEXT.

## Map + UI  ✅ found
- Map: **`L_SnowBall`** (`Content/Maps/Deathmatch/MAP/L_SnowBall*`, a landscape with Flat_Ice / Jagged_Rock /
  Stones / Tundra layers). The mode runs in the Death-Match area.
- UI: **`DeathMatchSB` / `DmScoreboard`** (the death-match scoreboard). The "character choice window" is this
  client UI family (no separate preset widget surfaced).

## Clothes + level  ✅ CLIENT DATA (DMCharacterData preset 3)
**Correction (research-C):** the fixed clothes + level of the snowball character are **client data** — the
**`DMCharacterData` preset 3** (the death-match character-data table, preset index 3 = the snowball mode), not a
server-assigned loadout. So the costume + level the snowball character wears are read from `DMCharacterData`
preset 3 on the client; our server just selects the preset, it does not push the individual costume/level. ⇒
clothes + level are RE-settleable from `DMCharacterData` preset 3 (client table), not a recording.

---
Row: P9-129 — skill bar = Snow Ball throw (30075619, item 389047000) [RE'd; 29951060 is the Snowman NPC skill,
NOT a bar slot — research-C]; map = L_SnowBall, UI = DeathMatchSB/DmScoreboard [found]; clothes + level =
DMCharacterData preset 3 (client data, research-C), not server-assigned. Evidence: `MAGIC` + ITEMEXT + DMCharacter
Data + build-17 filelist. Game data only; no player data, no network
addresses, no keys.
