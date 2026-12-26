# P9-301 + P9-163 — c2s 0x33 mount-change + LootNotificationMultiCast audience (2026-12-25)

Two low-priority rows the client code settles outright. From the 17.0.0 TCP catalog + the UDP class-net-field
tables (client disassembly evidence). No player data.

## P9-301 — c2s 0x33 `player_change_mount_request` is a dead/refused opcode
Opcode 0x33 has two forms (`tcp/opcodes/character.toml`):
- **s2c `player_change_mount`** (handler 0x14563FF50, **3 fields, 13 bytes**, recorded 40× official 2026-12-22)
  — the *used* one: the server tells clients a player mounted/dismounted.
- **c2s `player_change_mount_request`** — sender `FUN_145668120` writes `[0x33][Type]`, where `Type` is a value
  **passed through from Blueprint unchanged**; the only caller is the exec `SendPlayerChangeMount` (0x14555E8E0,
  class `MMOClinetObjectMng`), and **no shipped Blueprint calls it**. ⇒ the client **never sends** c2s 0x33 in
  practice; if it did, the server **decodes `Type` and refuses it with a violation** (Phase 4 Task 13). ⇒
  P9-301 settled from client code: the c2s 0x33 request layout is `[0x33][Type:u?]` (one BP-passed arg), it is
  **unused/dead** (no caller), and mounting actually happens another way (item use → the s2c 0x33 broadcast).
  No register row is needed for a request the client does not emit.

## P9-163 — `LootNotificationMultiCast` audience = the net-relevancy set (all nearby)
`LootNotificationMultiCast` is a **NetMulticast** RPC on `ModularPlayerCharacter_C` (confirmed in the class
multicast list, re-p9-066). A NetMulticast is **broadcast by the server to every client for which the owning
actor is net-relevant** — i.e. **all players in range of the looter** (the standard relevancy radius), not a
targeted recipient list and not just the looter. ⇒ P9-163 settled: the audience is the **nearby-player
relevancy set** of the looting character (everyone who can see them loot), which is why 0 targeted calls were
captured — it rides the multicast channel. So our server emits `LootNotificationMultiCast` to the looter's
relevancy set on a notable loot (rare/boss drop), exactly like the other `ModularPlayerCharacter_C` multicasts
(DeathNotify, Multi_PlaySound, the MultiCastHide* cosmetics). The *trigger condition* (which loots notify) is a
server rule; the **audience is client-settled = multicast relevancy**.

---
Rows: P9-301 — c2s 0x33 player_change_mount_request = `[0x33][Type]`, no shipped BP caller → client never sends
it, server refuses it; the used form is s2c 0x33 player_change_mount (3 fields). P9-163 — LootNotificationMulti
Cast audience = NetMulticast relevancy set (all nearby players), not a targeted list. Evidence: tcp/opcodes/
character.toml (0x33 handlers FUN_145668120 / 0x14563FF50) + modular_player_character_c.toml multicast table.
Game data only; no player data, no network addresses, no keys.
