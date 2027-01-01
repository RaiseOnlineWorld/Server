# P11 — why the force-spawned Void Portal (65016) is targetable but invisible (live BATCH20)

**Question (peer):** 65016 spawned, player can hit it (Quick Shot on NpcKey, target_npc 65016, ~500 dmg),
but it does not render. Which field/record do we send wrong?

**Answer: no field on the NPC is wrong — the server spawns the wrong CLASS.** The visible portal is a
separate actor, `BP_PortalGate_C`, that the official `PortalTimeSpawner_C` spawns. Our custom path spawned
only the killable `BP_NPC_Base_C` hit-target (via the monster-info 65016 row) and never created the
companion `BP_PortalGate_C`, so there is nothing portal-shaped to see.

## Evidence — the live 65016 body is fully render-configured
Read via the pawn's `CurrentTarget` (the reliable handle for whatever the player has selected):
- `bHidden` = **false** (actor not hidden)
- `CharacterMesh0.bVisible` = **true**
- `CharacterMesh0.SkeletalMesh` = **AteamKrital** (loaded, non-null)
- `CharacterMesh0.AnimClass` + `AnimScriptInstance` = **Karusmini_tower_Skeleton_AnimBlueprint_C** (set AND instantiated)
- `MonsterScale 3D` = **{1,1,1}** (not zero-scale), `bEnableAnimation` true, `AnimationMode` AnimationBlueprint
So the NPC we spawn is not hidden, not zero-scaled, has a loaded mesh + a running anim BP. Nothing a field
fix on the NPC would change.

## Why the mesh is not the portal visual
monster-info rows for the whole ssid-8916 RocoMoniment family are IDENTICAL and generic:
| id | name | skeletalMesh | animInstance | capsuleHeight | staticMesh | niagara |
|---|---|---|---|---|---|---|
| 65001 | Nation Crystal | AteamKrital | Karusmini_tower | 90 | None | None |
| 65014 | Acid Portal | AteamKrital | Karusmini_tower | 480 | None | None |
| 65015 | Lava Portal | AteamKrital | Karusmini_tower | 480 | None | None |
| 65016 | Void Portal | AteamKrital | Karusmini_tower | 480 | None | None |
All four share the same placeholder skeletal mesh; the row carries no portal FX. The portal's on-screen
visual is NOT in this row.

## Where the portal visual actually lives (offline kismet)
- **`PortalTimeSpawner_C`** (`MMO/AI/AIBehaviorToolkit/Blueprints/PortalTimeSpawner`) is the official spawner.
  Its `GetSpawnClass` / `SpawnAI` do `BeginDeferredActorSpawnFromClass` → **`BP_PortalGate_C`** (not a bare
  BP_NPC_Base_C). It also has slot DB load/save (`LoadSlotDb`/`SaveSlotDb`), zone/surface traces, random
  transform — the full portal lifecycle.
- **`BP_PortalGate_C`** (`MMO/MMOObje/Portal/BaseBP/BP_PortalGate`) is the visible+audible portal actor:
  `ApplyPortalPPSetting` (post-process portal effect), `S_WhisperPortal_Cue` audio, `Box` + `Meteor Area`
  overlap volumes, a child **`BP_SpawnPortal_C`** (the actual portal FX), `CallFunc_SetStaticMesh` (sets the
  gate mesh at runtime), per-element variants (BP_PortalGate_Lava…), and an `OnDeadPortal` delegate. It
  references `BP_NPC_Base_C` — i.e. the gate is PAIRED with the killable NPC body (65016) that we DID spawn.

## Fix for the server (peer side)
Spawn the portal the official way: create **`BP_PortalGate_C`** (ideally through `PortalTimeSpawner_C`, which
sets slot transform + element variant and pairs it with the NPC), instead of spawning only the 65016
`BP_NPC_Base_C` from the monster-info row. The monster-info 65016 row is just the AI/hit-target definition
(generic placeholder mesh); the portal the player sees — post-process glow, whisper audio, the BP_SpawnPortal
FX, the gate static mesh, the enter/meteor overlap boxes — is all inside `BP_PortalGate_C`, which our current
spawn never instantiates. (Same applies to 65014 Acid / 65015 Lava — spawn their BP_PortalGate variants.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---
## UPDATE — wire-level spawn/replication (peer's 3 questions)

### Q1 — Is BP_PortalGate_C replicated?  YES (server-spawned + replicated)
`BP_PortalGate_C` **Super = `boss_NPC_Base_Child_C`** (`/Game/MMO/AI/AIBehaviorToolkit/Blueprints/boss_NPC_Base_Child`),
which is in the MMO NPC/boss chain. So the gate is itself a full networked NPC Character — it has
`PawnRepComponet` (MMORelplicationComponet), `CharMoveComp` (NativeCharacterMovementComponent),
`OnRep_HP`, `OnDeathServer`, `setMonsterPlateName` (shows the "Void Portal" nameplate). It is NOT a
client-only visual. **Net class path:** `/Game/MMO/MMOObje/Portal/BaseBP/BP_PortalGate.BP_PortalGate_C`
(base) or the element variant (below).
- **Own BP-replicated property: `NumReplicatedProperties: 1` = `MeteorLocation`** (StructProperty, flags
  `Net | RepNotify` → `OnRep_MeteorLocation`). Everything else the client needs (HP, transform, monster
  id/plate) is inherited from the NPC/boss parent chain and replicates the same way every mob does.

### Q2 — Channel-open class + how the gate is paired with the NPC
- **The gate IS the NPC — there is no separate paired NPC.** Because `BP_PortalGate_C` extends the NPC/boss
  chain, the single actor is both the killable hit-target (its own HP + `OnDeathServer` + nameplate) AND
  the visual (post-process, Niagara `PortalFX/FX1/FX2`, `PortalGate` static mesh, `BP_SpawnPortal_C` child FX,
  `Box`+`Meteor Area` overlap volumes). `OnDeadPortal` is the gate's OWN death delegate (fired from its
  `OnDeathServer`), not a signal from a separate NPC.
- **Our bug:** we spawned the bare `BP_NPC_Base_C` (from the monster-info 65016 row) — that gives the NPC
  behaviour + generic placeholder mesh but NONE of the portal subclass's visuals. The server must instead
  channel-open the **`BP_PortalGate_<element>_C`** class.
- **Official spawn path:** `PortalTimeSpawner_C.SpawnAI` → `BeginDeferredActorSpawnFromClass(<gate class>)`
  → set transform (`GetSlotRandomTransform`/`RandomLocation` + zone/surface trace) → `FinishSpawning` →
  server actor, replicated to clients. Slot persistence via `LoadSlotDb`/`SaveSlotDb`. So: spawn the gate
  variant server-side with its world transform; the inherited NPC replication + the one `MeteorLocation`
  RepNotify carry the rest. Spawn-time gameplay state (`PortalIndex`, `IsActivePoral`, `InitSucces`,
  `Skill Id`, `RegionSkillTimes`, `MeteorAreaLocation/Size`) is set on the server at spawn (`SpawnInit`),
  not a client input.

### Q3 — element → BP_PortalGate_* class
| monster id | DB name | gate class | path |
|---|---|---|---|
| 65014 | Acid Portal | **BP_PortalGate_Toxic** | `/Game/MMO/MMOObje/Portal/ToxicPortal/BP_PortalGate_Toxic` |
| 65015 | Lava Portal | **BP_PortalGate_Lava01** | `/Game/MMO/MMOObje/Portal/LavaPortal/BP_PortalGate_Lava01` |
| 65016 | Void Portal | **BP_PortalGate_Void** | `/Game/MMO/MMOObje/Portal/VoidPortal/BP_PortalGate_Void` |

(Also `BP_PortalGate_Dark` (DarkPortal), `BP_PortalGate_Ice` (IcePortal) for other events.) All five extend
`BP_PortalGate_C`. The base `PortalTimeSpawner_C.GetSpawnClass` returns a **configured class variable**
(per-placement/zone config) — it is NOT a hardcoded monster-id→class switch in the base spawner — so the
server picks the variant by the portal's element. Map the DB element (Acid/Lava/Void) → the variant class
above and spawn that subclass instead of the base NPC.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
