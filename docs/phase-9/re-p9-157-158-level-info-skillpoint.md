# P9-157 / P9-158 — ClinetSendPlayerLevel / SendMyInfo / SendSkillPoint shapes (2026-12-25)

G-P3-100 / G-P3-101. The rows said these s2c RPCs "are not sent" and need a capture or the client's handler.
The **shapes** (what the client's handler decodes) are in the catalog net-field-tables (`class-net-field-
tables.json`), so the client half is resolved; only the server's send-trigger stays server-side. No player
data.

## P9-157 — `MMOPlayerState_C.ClinetSendPlayerLevel` (s2c)  ✅ SHAPE RESOLVED
Params: **`ID : i32`** (the player whose level is sent), **`NewPlayerLvel : u8`** (new level),
**`NewPlayerAwakeLvel : u8`** (new awakening level). ⇒ the level-up broadcast carries the actor id + the new
level + the new awake level, all small ints; the client handler updates that player's displayed level/awake
level. Our server emits it on a level-up with `(ID, NewLvl, NewAwakeLvl)`. (Only "the server sends it at a
level-up" was the open part; the shape is pinned.)

## P9-158 — `SendMyInfo` + `SendSkillPoint` (s2c, ModularPlayerCharacter_C)  ✅ SHAPES RESOLVED
- **`SendMyInfo`**: `StatSta:u8, StatStr:u8, StatCha:u8, StatDex:u8, StatInt:u8, exp:FString, MaxExp:FString,
  StatPoint:i32, …` — the full character-info block (the five base stats as bytes, exp/max-exp as strings,
  free stat points as i32). The client fills the character/stat window from it.
- **`SendSkillPoint`**: `SkillPoint:TArray<u8>` (the skill points **per category**, one byte each), `Class:u8`,
  then `ServerBagProcess` … — the client fills the skill-point display per category for the class.
⇒ both shapes are decoded by the client's reflected handlers; what remains is only the server's trigger (a
character-window request / class change / skill reset for SendMyInfo & SendSkillPoint). The client half is
resolved — no recording needed for the shapes.

---
Rows answered (shapes): P9-157 ClinetSendPlayerLevel(ID i32, NewPlayerLvel u8, NewPlayerAwakeLvel u8). P9-158
SendMyInfo(StatSta/Str/Cha/Dex/Int u8, exp/MaxExp FString, StatPoint i32, …) + SendSkillPoint(SkillPoint
array:u8 per category, Class u8, …). Only the server send-trigger is server-side. Evidence: catalog
`udp/rpcs/mmo_player_state_c.toml` + `modular_player_character_c.toml` (class-net-field-tables). Game data
only; no player data, no network addresses, no keys.
