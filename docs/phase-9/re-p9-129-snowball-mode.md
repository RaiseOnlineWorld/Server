# P9-129 — snowball / death-match mode: skill bar, clothes, level (2026-12-25)

T17. Resolved the client-decidable parts from the paks + DataTables; the rest is server-assigned on mode
entry. No player data.

## Skill bar  ✅ RE'd from data
The snowball-mode skill bar is the snowball skills in `MAGIC`:
- **"Snow Ball"** = `MAGIC 30075619` (Skill 0), **UseItem `389047000`** ("Snow Ball", Kind 97 Slot 17 — the
  snowball ammo/throw item) — the primary throw.
- **"Snowball Explosion"** = `MAGIC 29951060` (Skill 1, UseItem 1) — the area/explosion variant.
Client assets: the throw animations `AM_CHAR_PF/PM/LM_*_Attack_Snowball`. ⇒ the prepared skill bar in snowball
mode is these snowball skills (the normal class skills are replaced by the snowball throw + explosion). RE'd
from `MAGIC` + ITEMEXT.

## Map + UI  ✅ found
- Map: **`L_SnowBall`** (`Content/Maps/Deathmatch/MAP/L_SnowBall*`, a landscape with Flat_Ice / Jagged_Rock /
  Stones / Tundra layers). The mode runs in the Death-Match area.
- UI: **`DeathMatchSB` / `DmScoreboard`** (the death-match scoreboard). The "character choice window" is this
  client UI family (no separate preset widget surfaced).

## Clothes + level  ◑ SERVER-ASSIGNED (not in client data)
The fixed **clothes (costume)** and **level** of the snowball character are **not** in a dedicated client BP or
DataTable — they are set by the server on mode entry (a fixed loadout for balance; the client renders what the
server equips/sets). Candidate costume items `650005180` / `650005220` "Snowball" (Kind 95 Slot 17) exist but
are exchange-kind items (like the chest kind), not a confirmed mode costume. ⇒ the exact clothes + level values
are server-held; a live 19:00 snowball session (or the server's mode-entry loadout) settles those two. The
skill bar + map + UI are RE'd from the client.

---
Row: P9-129 — skill bar = Snow Ball (30075619, item 389047000) + Snowball Explosion (29951060) [RE'd]; map =
L_SnowBall, UI = DeathMatchSB/DmScoreboard [found]; clothes + level = server-assigned on mode entry [recording
for the values]. Evidence: `MAGIC` + ITEMEXT + build-17 filelist. Game data only; no player data, no network
addresses, no keys.
