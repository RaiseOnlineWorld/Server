# P11 / BATCH21-L — portal spawn/FX statics (a, c, d, e)

## (a) Does a spawned BP_PortalGate_Void_C show FX/PortalActive WITHOUT the server's SpawnInit?
**No — the FX needs the server to drive it.** In the BP_PortalGate_C CDO/SCS the portal FX components are
created **hidden**: `PortalFX`, `PortalFX1`, `PortalFX2`, `NS_HangingSpark` all have **bVisible=False** (and
no bAutoActivate). They are turned on only by the SpawnInit → PortalActive path in the ubergraph
(SetVisibility / activate). So a gate spawned without the server calling SpawnInit/PortalActive is present
(collision + mesh) but **FX-dark / not "active"**. SpawnInit/PortalActive is the reliable multicast that must
run for the portal to look active.
- SpawnInit / PortalActive / MeteorSpawn / ReceiveBeginPlay are thin event stubs → ExecuteUbergraph; the
  ubergraph's SpawnInit block sets `IsActivePoral`, `InitSucces`, seeds `RegionSkillTimes` (the timed skill
  schedule used by GetRegionSkill), and drives PortalActive (SetVisibility on the FX + the PostProcess/sky).
- Params: SpawnInit takes the spawn transform/portal setup (the custom-event carries the gate's index/area);
  the exact param list is the ubergraph custom-event signature (SpawnInit then runs PortalActive). FX does
  NOT come up on BeginPlay alone.

## (c) What sets MeteorLocation, and to what?
- **MeteorLocation** is the one gate-own replicated prop (Net+RepNotify). The **server** writes it in the
  `MeteorSpawn` event (a periodic meteor drop, scheduled by `MeteorSpamnTimer` + `GetRegionSkill`), to a
  location in the gate's **Meteor Area** box; `GetRegionSkill` walks `RegionSkillTimes` vs GetTimeSeconds to
  pick the current timed skill/region.
- Replication → **`OnRep_MeteorLocation`** on clients: if `!IsDedicatedServer` it calls **`ClinetMeteor`**,
  which sets `Spawn Transform Location` and `SpawnSystemAtLocation` — i.e. plays the meteor-impact FX at the
  replicated MeteorLocation. So MeteorLocation = the server-chosen meteor impact point; clients replay the FX
  there. (Value source = a point in the Meteor Area during MeteorSpawn, gated by the GetRegionSkill schedule.)

## (d) Does monomentSpawner spawn RocoMoniment_Base_C for 65001? Should our 65001 open as that class?
**Yes.** `monomentSpawner_C` (MMO/AI/AIBehaviorToolkit/Blueprints/monomentSpawner) does
`GetSpawnClass → BeginDeferredActorSpawnFromClass(**RocoMoniment_Base_C**) → SpawnAI` (with
RegTime/DisappearTime/maxRegTime implicit casts) — the official monument (Nation Crystal 65001) is a
**RocoMoniment_Base_C** actor. The live body I read earlier as bare `BP_NPC_Base_C` was the peer's **admin
force-spawn**, not the official class — same pattern as the portals. **Our 65001 should open as
RocoMoniment_Base_C**, not bare BP_NPC_Base_C, so it carries the monument's own FX/logic.

## (e) BP_PortalGate_Ice (65012) / BP_PortalGate_Dark (65013) — own fields & functions
Both have **no own functions** — they inherit everything from BP_PortalGate_C; they only override CDO
properties (the element skin + sub-actors). Differences:
- **Ice (65012)**: `PortalIndex=4`, MeteorSpawnActor=BP_MeteorSpawn_Ice_C, PortalSpawnActor=BP_SpawnPortal_Ice_C,
  PortalSKY=T_demonicskies_bg_05, DetailEmissive cyan-blue (0083A5), DetailTextureTile 13, MaskMult 20 / MaskPower 5.
- **Dark (65013)**: `PortalIndex=2`, MeteorSpawnActor=BP_MeteorSpawn_Dark_C, PortalSpawnActor=BP_SpawnPortal_Dark_C,
  PortalSKY=T_demonicskies_bg_04, CrackEmissive 00FFFF / DetailEmissive 00D36F, BaseTextureTile 6 / CrackTextureTile 100.

### PortalIndex (element selector) — full map
| monster id | element | gate class | PortalIndex |
|---|---|---|---|
| 65016 | Void | BP_PortalGate_Void | **1** |
| 65013 | Dark | BP_PortalGate_Dark | **2** |
| 65014 | Acid/Toxic | BP_PortalGate_Toxic | **3** |
| 65012 | Ice | BP_PortalGate_Ice | **4** |
| 65015 | Lava | BP_PortalGate_Lava01 | not overridden in CDO (inherits base default, ~0) |
PortalIndex is the gate's own element index (drives FX/material/sub-actor selection), distinct from the
monster id. Each variant also points at its own BP_MeteorSpawn_<elem>_C and BP_SpawnPortal_<elem>_C.

(b) checksum 0x9f944caa accept + MeteorLocation RepLayout handle 72 = after the deploy, live — deferred.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
