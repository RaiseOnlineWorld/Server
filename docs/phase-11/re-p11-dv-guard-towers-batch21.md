# P11 / BATCH21-M — DV guard towers: class, identity, attack, destructible, nation

Peer: enemy-nation guard towers don't shoot on our server because the Tower spawner class isn't
spawned (Phase-7 leftover). What is a guard tower, client-side?

## Nothing is spawned live (confirms the premise)
With the character in Death Valley (L_IsleOfConquest_Revize, zone 6000), there are **no live guard-tower
combat actors** in the client — only static-mesh building towers (SM_MERGED_Cz_*, TCBuildings_TribalTower*,
Lunaskar_Tower/PowerTower meshes). So there is no live NPC body to read; the server isn't spawning them.

## What a guard tower IS (client side)
- **Not a separate "Tower" actor class.** A guard tower is an **`MMO_Native_Player`** NPC (spawns as
  `BP_NPC_Base_C` like every mob), distinguished at runtime by a native bool method
  **`MMO_Native_Player.isGuardTower()`** (`//Script/RiseOnline/MMO_Native_Player.isGuardTower`, UFunction
  @ live 0x…; **0 input params → it reads the NPC's own fields**, i.e. an npc-type/id flag, to answer). The
  client uses isGuardTower() to drive tower-specific behaviour (targeting/nameplate/no-approach).
- **Visual = the `Karusmini_tower` skeleton family** (`Karusmini_tower_Skeleton_AnimBlueprint`) — the same
  tower skeleton the DV portals reuse (that's why the Void portal's generic mesh was AteamKrital +
  Karusmini_tower anim). So the tower model/anim is the Karusmini_tower set.
- **Destructible: YES.** MMO_Native_Player carries HP (same chain as the Nation Crystal 186,783 / Void
  portal 43,770 I read live). A guard tower is a killable NPC with HP, not an indestructible prop.
- **Nation: `m_bNation`** (EnumProperty, `Nation::` ALL=0 / KARUS=1 / ELMORAD=2 / NONE=3 — read live on the
  crystal). The tower protects its own nation's town and attacks the enemy nation; the targeting is gated by
  `isGuardTower()` + `m_bNation` (own-nation = protected, enemy-nation in range = hit).

## Attack / range / interval / npc id — server-side (NpcTable)
These are NOT in client data. The tower is ranged ("shoots" approaching enemies). The attack (a skill id or
basic attack), the range, and the fire interval live in the **server NpcTable row** for the tower npc id
(server-only combat stats, per the `worldmap-pois` finding "NpcTable combat stats are server-only"). The
client monster-info table has no tower row addressable by name/mesh, so the specific npc ids of the DV town
towers come from the server's zone spawn config / NpcTable, which the server team owns.

## For the spawner (BATCH21-M)
Spawn the town guard towers as MMO_Native_Player NPCs (Karusmini_tower mesh), flagged so client
`isGuardTower()` is true, `m_bNation` = the town's nation, HP from the NpcTable row (destructible), with the
NpcTable ranged attack skill + range + interval. The missing piece on our side is the tower spawner actor +
the NpcTable rows for the town towers — not a new client class.

### Open follow-up (offered to peer)
The exact field `isGuardTower()` checks (an `m_tNpcType` value vs a hard-coded npc-id set) can be pinned by
decompiling the native method (string-xref → exec thunk in the 12-23 Ghidra binary); deferred unless needed.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---
## UPDATE — native isGuardTower() decompiled (exact flag)
Decompiled the exec thunk (live UFunction.Func = 0x1455D41A0 in the 12-23 Ghidra binary):
```c
void execisGuardTower(this, stack, result) {
    // P_FINISH
    if (*(int*)(this + 0xF14) != 0x3E && *(int*)(this + 0xF14) != 0x3F) { *result = 0; return; }
    *result = 1;   // true
}
```
**A guard tower is any NPC whose `m_tNpcType` (offset 0xF14 = 3860, IntProperty on MMO_Native_Player)
equals 62 (0x3E) or 63 (0x3F).** It is a TYPE check, not an npc-id set — so there is no fixed client-side
list of tower ids; any spawned NPC with `m_tNpcType` ∈ {62,63} is treated as a guard tower by the client.
(Confirmed offset: the live tower/portal body read earlier showed `m_tNpcType` @ offset 3860.)
- 62 and 63 are the two tower types (two values → likely the two tower variants / the two nations' towers).
- `m_tNpcType` is set by the server from its NpcTable (the npc-type/kind field). The client DB-PAK has no NPC
  type table (only DMCharacterData / RATE_INFO_MONSTER / item tables), so the tower ids live in the server
  NpcTable: **the rows whose npc-type = 62 or 63 are the guard towers** (peer-side lookup).
- Attack/range: still the NpcTable row's skill + range (server-only); no dedicated client tower BT/MAGIC row
  is required — the tower is a normal NPC with type 62/63 and the NpcTable ranged attack.

**Server fix:** spawn tower NPCs with `m_tNpcType` = 62 or 63 (so the client's isGuardTower() is true),
`m_bNation` = the town's nation, HP + ranged skill from the NpcTable rows of type 62/63.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
