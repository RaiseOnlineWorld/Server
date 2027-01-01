# Live (BATCH20) — DV monument/portal bodies + time-window

**Build:** 2026-12-23 client on the BATCH20 dev server (ec1c0d728), character in Death Valley
(L_IsleOfConquest_Revize, zone 6000). **Method:** live ue5cedumper. No debugger.

## Monument body (NPC 65001) — class identified; not standing at read time
- NPC **65001 = "Nation Crystal"**, class **`RocoMoniment_Base_C`**
  (/Game/MMO/AI/AIBehaviorToolkit/Blueprints/RocoMoniment_Base), **ssidColumn 8916** — the SAME ssid as
  Thalgor (94011); ssid 8916 is the monument/world-boss family key (confirms the shared-ssid note).
- Teleported beside `monomentSpawnernat7_0`: **no live `RocoMoniment_Base_C` instance** exists on the
  client (only the CDO; no subclass). The Nation Crystal body is **not spawned** at read time — expected
  from the spawner (RegTime 5400 = 90-min first spawn + `Moniment Type = DeadtPlayerNationSpawn(4)`,
  i.e. spawned on a nation-death condition). So the body's live replicated state (HP/nation/capture)
  needs either the 90-min first spawn to elapse or a server force-spawn of 65001. The **body class** is
  the firm deliverable: `RocoMoniment_Base_C`.

## Portal time-window — server-internal (confirmed on BATCH20)
`PortalTimeSpawner_C` placed actors still have `BeginTime=0, EndTime=0, TimeBos=false, TimeEnd=false,
TimeColdown={Ticks=0}, CurrentTime={Ticks=0}` even on BATCH20. So the portal's active window is **not
replicated onto the client spawner** — it is server-internal; the only client-observable part is the
spawned portal body (65014 Toxic / 65015 Lava / 65016 Void; Lava/Toxic RegTime 3600 = 60 min, Void
25200 = 7 h). (Portal body read pending the teleport to the portal + its first-spawn delay.)

## Net
- Monument body class = `RocoMoniment_Base_C` ("Nation Crystal", 65001, ssid 8916). Live body + state
  need the 90-min spawn or a force-spawn.
- Portal time-window is server-internal (client spawner Time fields stay 0 on BATCH20).
- (To be extended with the portal body once teleported + spawned.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---
## UPDATE — live Nation Crystal body read (force-spawned 65001)
The server force-spawned 65001 beside the character; read via the pawn's `CurrentTarget`:
- **The live body is a `BP_NPC_Base_C`** (0x…, "BP_NPC_Base_C_2147441446"), NOT `RocoMoniment_Base_C`
  directly — `RocoMoniment_Base_C` is only the **AI behaviour class** (monster-info `class`), while the
  spawned world actor is the generic **`BP_NPC_Base_C`** monster. (This is why exact-class
  `RocoMoniment_Base_C` / `NPC_C` searches returned only the CDO: all live monsters are `BP_NPC_Base_C`;
  the pawn's `CurrentTarget` @0x3A10000 is the reliable handle.)
- **Live state:** `hp` = **186,783** / `MaxHp` = **186,783** (full; the fresh force-spawn),
  `AIHpTurn` = 0 / `AIHpTurnMax` = 1 (the hp-turn/agree mechanic — matches MonsterInfoDb agreeHpTurns),
  `m_bNation` = **Nation::NONE** (enum ALL=0/KARUS=1/ELMORAD=2/NONE=3 — KO-lineage; KARUS/ELMORAD =
  Lunaskar/Protean), `MapNpc`=false, `IsNpcSleep`=false, `m_bResHpType`=STANDING.
- **Behaviour:** the Nation Crystal is a **killable mob**, not a passive capture-point — the player
  attacks and kills it (basic hits logged at 32,500 each) and on death it **drops a loot box**
  (`ModularPlayerCharacter_C.CurrentOpenLootBox` → `DropBox_C`). The server had also auto-spawned one
  (NpcKey 404) earlier, so two 65001 bodies can coexist.
- So "Nation Crystal" (65001, AI `RocoMoniment_Base_C`, ssid 8916) on BATCH20 = a BP_NPC_Base_C
  world-boss-type mob (HP ~186.8k, nation NONE) that drops a box on death. Its spawn is the
  DeadtPlayerNationSpawn(4) + RegTime-5400 gating on the spawner (confirmed above).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---
## UPDATE 2 — portals + name correction (live BATCH20)
Force-spawned the Void portal and cross-checked the DB. The DV monument/portal family (all share AI
class `RocoMoniment_Base_C` + ssid **8916**, spawned as `BP_NPC_Base_C` world actors, killable mobs):
| id | name | AI class | ssid |
|---|---|---|---|
| 65001 | **Nation Crystal** | RocoMoniment_Base_C | 8916 |
| 65014 | **Acid Portal** (corrects my earlier "Toxic") | RocoMoniment_Base_C | 8916 |
| 65015 | **Lava Portal** | RocoMoniment_Base_C | 8916 |
| 65016 | **Void Portal** | RocoMoniment_Base_C | 8916 |
- Void portal body: the newest force-spawned `BP_NPC_Base_C` (fresh, `hp=MaxHp=`**43,770**, AIHpTurn
  0/Max 1, STANDING) — high confidence it is 65016 (newest spawn at the portal coords, full HP, same
  RocoMoniment family), though absolute target-confirmation would pin it. (vs the Nation Crystal's
  186,783 — the Crystal is the heavier body.)
- monster-info carries no HP for these (NpcTable combat stats are server-only), so the live HP
  (Crystal 186,783 / Void ~43,770) is only readable from the live body — this session's gain over the
  offline data.
- All are **killable mobs** (not passive capture-points); the Nation Crystal drops a loot box on death
  (`CurrentOpenLootBox` → `DropBox_C`). Spawn is gated by the spawner (monument RegTime 5400 +
  DeadtPlayerNationSpawn(4); portals RegTime 3600 (Acid/Lava) / 25200 (Void)).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
