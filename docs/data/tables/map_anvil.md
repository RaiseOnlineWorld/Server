# `content.map_anvil` — where the upgrade anvils stand (Phase 4 Task 26, K197)

Approved 2026-12-21 (K197 (1)); proposed by Task 11b (G-P4-60), built by Task 26. Migration `migrations/content/0056_map_anvil.sql`; the column `cell` approved 2026-12-24 (K297), migration `migrations/content/0184_map_anvil_cell.sql`. The server refuses an upgrade of any of the three windows (anvil, accessory, relic and Nyra) when no anvil of the player's level is within reach; the build places one, in L_Dorion, so every other level refuses (K201).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14j (placed level actors, beside `map_replicated_actor`) |
| Table status | verified |
| Approval | 2026-12-21 (K197), `cell` 2026-12-24 (K297), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor`, part `anvil` (`tools/ro-import/src/extract/level_actor/anvil.rs`): the classes `Bp_Anvil_C` and `DorionAnvil_C`; root location as `map_replicated_actor` (its section 2c); the rotation is read and not stored; the cell from the export's `package` (export v7); every other property is dropped with one reason |
| Rows | **1** in the 65 levels of build 2026-12-04 (level export v6, section 1c); **1** in build 2026-12-17 (export v7), in a cell of L_Dorion |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level export | `data/levels/level-actors.jsonl` (`ro-uexport` levels, build 2026-12-04, export **v6** of 2026-12-21, which maps `Bp_Anvil_C` and its Blueprint subclasses; snapshot origin `uexport`) | every placed anvil: name, class chain, root transform | verified |
| Blueprint | `MMO/Blueprints/AnvilActor/Bp_Anvil` (cooked bytecode) | the client's rule: selecting and using the anvil is refused above **1500 cm** (3D distance of the two actors, `VSize`), and while the player trades or runs a stall | verified |
| Capture | `phase3-anvil-20261212-203244`, frames 13865, 14080, 14233, 14428 | `ShowAnvilFx` names `DorionAnvil_2` in L_Dorion: the actor of the level | observed |
| Level export v7 (K297) | `data/levels/level-actors.jsonl` of build 2026-12-17, `package` of every export (`docs/tools/ro-uexport.md` section 4d) | the package the anvil is stored in: client 17.0.0 cooks L_Dorion as a World Partition level and puts `DorionAnvil_2` into a cell, `/Game/Maps/Dorion/L_Dorion/_Generated_/<cell>` | verified |
| Client 17.0.0 | `ServerUpdateLevelVisibility` of the trial server's wire log, 2026-12-23 | the client streams Dorion's cells under these package names | observed |

### 1b. Inspiration (HDKO, K40)

none.

### 1c. What the levels hold

| Level | Anvils |
|---|---|
| `/Game/Maps/Dorion/L_Dorion` | **1:** `DorionAnvil_2`, class `DorionAnvil_C` (chain `DorionAnvil_C`, `Bp_Anvil_C`), location (-89691.74, -3446.0503, -308.03873), 7 m from Shael, the scroll merchant |
| the other 64 levels | **0**, among them every other served level: `L_LunaskarKingdom` (2000), `L_ProteanKingdom` (1000), `L_IsleOfConquest_Revize` (6000) and the default levels of the other zones |

The proposal's reading of an unpacked client copy (58 levels without an anvil, 7 open) is confirmed by the export for all 65.

### 1d. How the client opens the window (RE evidence, phase-4/re)

This answers "how does a player in Lunaskar/Protean open the upgrade window?" from the **client bytecode**, independently of which build the levels were read from. The cooked BP tree reverse-engineered here (`C:/riseonlinepoc/zendecoded`) is an older/partial copy — it holds only the base class `Bp_Anvil/Bp_Anvil_C` and **no** `DorionAnvil` subclass, consistent with it not being the 2026-12-04 snapshot build. The open **path** below is identical for `Bp_Anvil_C` and any subclass of it.

**The one and only opener.** `Bp_Anvil_C` is a placed, clickable world actor (it has a `Decal` component, `LeftClick`/`RightClick` input events, and a town index). Its open path:

1. `Bp_Anvil_C::LeftClick` → `ExecuteUbergraph_Bp_Anvil(569)` → `iface(LocalPlayerInterface_C <- PlayerController).LocalShowAnvilMenu(self)` — it passes **itself** as the anvil.
2. `MMOPlayerController::LocalShowAnvilMenu(Anvil)` stores `Anvil` and jumps into its ubergraph (offset `m00e3ab`).
3. The ubergraph does `K2Node_DynamicCast_AsBp_Anvil = DynamicCast<Bp_Anvil_C>(Anvil)` followed by **`popIfNot`** — if the argument is not a `Bp_Anvil_C` (or subclass), the whole handler aborts. So the opener *must* be an anvil actor.
4. On success it fetches/creates the cached dialog `/Game/MMO/Blueprints/UserInterface/DialogPopup/NPC_Default_Open.NPC_Default_Open_C`, casts to `BI_UIEventsInterface_C`, calls `NPCDefaultSetCallbackOwner(...)` then `NPCDefaultShowAnvilMenu(Bp_Anvil)`. `NPC_Default_Open` is the dialog chrome that then surfaces `AnvilUprageUI` (plus accessory/relic). The "NPC" naming is why `Bp_Anvil` carries the error text `Please Select The NPC.` and `Too far from the selected target.` — the anvil is modelled as a clickable NPC-type object.

**`AnvilActor` argument = always the clicked `Bp_Anvil_C` instance** (`self`). The accessory/relic windows send no anvil (the server takes the nearest), matching section 4.

**Every alternative the task listed is ruled out by the bytecode:**

| Candidate | Verdict | Evidence |
|---|---|---|
| An NPC's menu opens it with some `AnvilActor` | **No** | The only callers of `LocalShowAnvilMenu` in the whole BP tree are `Bp_Anvil` (real) and `BuyingPazar` (an **empty `LocalPlayerInterface` stub** — its ubergraph never touches the anvil). No NPC blueprint opens the window. The step-3 `popIfNot<Bp_Anvil_C>` would reject an NPC actor anyway. |
| An anvil spawned at run time | **No** | No `SpawnActor<Bp_Anvil…>` in `MMOPlayerController`, `ModularPlayerCharacter`, or the game mode/instance. The anvil is a placed actor (decal + `ReceiveBeginPlay` show/hide, no self-spawn). |
| A class that does **not** derive from `Bp_Anvil_C` | **No** | The hard `DynamicCast<Bp_Anvil_C>` + `popIfNot` requires a `Bp_Anvil_C`-lineage actor. `DorionAnvil_C` qualifies because it derives from `Bp_Anvil_C`. |
| An anvil placed in a streamed/World-Partition sublevel of another name, a level instance, or a child actor of a placed Blueprint | **No** (section 1e) | The cooked 2026-12-04 build was searched exhaustively: no anvil of `Bp_Anvil_C` lineage exists anywhere in Lunaskar or Protean, by any placement mechanism. |

**Conclusion.** The client has exactly one way to reach the upgrade window: the player left-clicks a **placed `Bp_Anvil_C` (or subclass) actor**, which passes itself. There is no NPC-open, no runtime spawn, and no non-anvil opener. The static search of the snapshot build (section 1e) then shows that **no such actor exists in Lunaskar or Protean by any mechanism** — not an embedded actor, not an external actor, not a level instance, not a child actor of a placed Blueprint, not a streamed sublevel. The forge in those towns is pure scenery (static meshes) plus a blacksmith *Demirci* NPC that cannot open the window. **Upgrades are therefore openable only in Dorion**, which matches decision 4 (the server check is on only where an anvil stands).

### 1e. Static search of the snapshot build (phase-4/re)

To answer the four candidate placements against the authoritative build, the cooked packages of the 2026-12-04 build (`C:/riseonlinepoc/pakunpack`, not the older `zendecoded` copy) were searched. Findings:

- **Anvil Blueprint classes in the whole build: exactly two** — `MMO/Blueprints/AnvilActor/Bp_Anvil` (base) and `MMO/Blueprints/AnvilActor/DorionAnvil` (its one subclass, used by the Dorion placed actor). **No `LunaskarAnvil`/`ProteanAnvil` or any other anvil subclass exists.** (The `Characters/Meshes/NPCs/Anvil/…` assets are a creature named "Anvil" — a skeletal mesh with eyes/teeth — unrelated to the upgrade anvil. `VFX/.../DorionAnvil/…` are the upgrade FX.)
- **The four town maps reference no anvil actor class at all.** In `L_LunaskarKingdom`, `L_LunaskarKingdomNew`, `L_ProteanKingdom` and `L_ProteanKingdomNew` the substrings `/AnvilActor/`, `DorionAnvil` and `Bp_Anvil` are all **absent**; only `L_Dorion` carries them (its placed `DorionAnvil_2`). The `Anvil` substrings that *do* appear in the town maps are static-mesh/texture scenery only — `Lu_SM_Anvil_1/2/3`, `El_Anvil*`, `SM_Forge_Anvil_1_Broken*`, `SM_PK_Prop_Anvil`, `T_Forge_Anvil_D`, `T_PK_Prop_Anvil_Toxic_Box_Sword_*` — i.e. a decorative forge, plus a blacksmith NPC (`Lunaskar_Demirci_NPC`, Protean `demirci_NPC2`; *demirci* = Turkish "blacksmith").

Against the task's four candidates:

| # | Candidate | Result |
|---|---|---|
| 1 | World-Partition external actors (`__ExternalActors__/Maps/…`) | **N/A / none.** The build has **no** `__ExternalActors__`/`__ExternalObjects__` directories anywhere; these towns are monolithic (non-WP) `.umap`s with embedded actors. No anvil among the embedded actors. |
| 2 | Level instances or packed level actors placed in those levels | **None.** The placed Blueprints in those maps are `GateActor`/`GateActor_Child2`, `BP_NPC_Base`, `BP_RiverWater`, `bossSpawner`, `BP_BehaviorComponent`, `BP_PK_LightSign`, `NativeObjectBaseActor` and `BPP_PLA_*` packed-level-actor prefabs (static-mesh merges of rocks/walls/houses). None is or contains an anvil. |
| 3 | A placed Blueprint (town prefab, forge building) carrying an anvil as a child actor component | **None.** A `ChildActorComponent` whose class is `Bp_Anvil_C`/`DorionAnvil_C` would put the `/AnvilActor/` import into the owning package; that import is absent from every town map and from every placed prefab referenced by them. No forge/smithy Blueprint exists that embeds the anvil. |
| 4 | Sublevels streamed by those levels under other names | **None.** These maps stream no separate level package that holds an anvil; the `L_Model_*`/`Luferson_map`/`LU_Castle` names are internal mesh-group folders, not streamed levels, and none references an anvil class. |

**So the anvils of Lunaskar and Protean do not exist** — not merely outside the exporter's reach. The v6 exporter is already correct: there is exactly one anvil in the build (`DorionAnvil_2`, L_Dorion), and pointing the exporter anywhere else would find nothing. If the official server offers upgrades in those towns, it does so by a server-side rule with no placed client actor (the client would still need a `Bp_Anvil_C` to click, so that seems unlikely) — a live check on the official client is the only way left to confirm, and is out of scope here.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package; = `content.zone_map.level_path` | — | — | no | verified | as `map_replicated_actor` |
| `actor_name` | `ActorName` | text | actor name in the level, as the network path names it | — | — | no | verified | `AnvilActor` of `ServerUprageItemBp` and `Anvil` of `ShowAnvilFx` name it |
| `location_x` | `Location.X` | double precision | world location X of the root component, cm | — | — | no | verified | |
| `location_y` | `Location.Y` | double precision | world location Y, cm | — | — | no | verified | |
| `location_z` | `Location.Z` | double precision | world location Z, cm | — | — | no | verified | |
| `cell` | `Cell` | text | the World Partition cell the anvil is stored in: its name under `<level_path>/_Generated_/`; NULL in the level's own package | — | — | yes | verified | the `package` of export v7 (K297). Build 2026-12-04 has no cells: NULL. The server names a cell's anvil under the cell's persistent level (section 4, decision 7) |

### 2a. Guessed columns

none. The reach is the catalog fact `udp.upgrade.anvil_range_cm` (1500, verified from the Blueprint).

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| class | every row is an anvil; the server names all of them by the checksum of `Bp_Anvil_C` |
| rotation, components, effects | nothing on the server reads them |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_anvil_pkey` | `(level_path, actor_name)` | actor names are unique in a level |
| Foreign key | none | | as `map_replicated_actor` |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A table of its own, not rows in `map_replicated_actor` | the server opens an actor channel for every row of that table, and the official server does not open the anvil: it names it by path | capture |
| 2 | Imported, never entered by hand | the client decides where it stands | R-DATA |
| 3 | The anvil window counts the anvil it names; a reference that is not an anvil of the level is refused; a request that names none (a null reference) and the other two windows count the nearest anvil | the client sends the anvil it selected; the accessory and relic requests name none | K197 |
| 4 | **A level without an anvil refuses every upgrade** (K201, 2026-12-21; K197 (1)). The build places one anvil (1c to 1e), so upgrades happen at Dorion's anvil alone; K197 (4)'s switch-off for levels without an anvil (Task 26's first version) is gone | the client opens the window only from a placed anvil (1d) | K201 |
| 5 | A refusal answers `UpgradeNoMatch` (code 4), registered as guessed; a preview out of reach is refused too | the client never sends such a request, so the answer is ours | `docs/phase-3/guessed-values.md` |
| 6 | `ShowAnvilFx` names only anvils of the table; the server gives an anvil its static NetGUID on first use | a client cannot make the server name invented actors | `ro_game::zone::anvils` |
| 7 | **An anvil in a cell** (K297): the server names it by the cell's path, `<level_path>/_Generated_/<cell>`, the level's world, `PersistentLevel`, the actor, in `ShowAnvilFx` too; the upgrade request counts it only under that cell, never under another cell or the level's own persistent level. The wire form is **guessed** until an official 17.0.0 anvil upgrade is recorded (`docs/phase-3/guessed-values.md`) | the anvil exists on the client only under its cell; the 17.0.0 client names cell actors by the cell's path (play test 2026-12-23) | K297 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Where do players of Lunaskar, Protean and the other levels upgrade on the official server? No level but Dorion places an anvil | nothing: **decided by K201** (2026-12-21): upgrades only at Dorion's anvil, every other level refuses | **Resolved (section 1e).** A placed actor of `Bp_Anvil_C` lineage is the only opener (1d), and the exhaustive static search of the 2026-12-04 build finds none anywhere in Lunaskar/Protean — not embedded, external, level-instance, child-actor, or streamed-sublevel. The v6 export is complete (1 anvil, Dorion). The only remaining unknown is whether the **official server** opens upgrades there by a server-only rule; that needs a live official-client check, out of scope. |
| 2 | Does the official 17.0.0 server name the anvil by its cell's path in `ShowAnvilFx`, as decision 7 does? | nothing; the effect may not show if not | an official 17.0.0 anvil upgrade in Dorion, recorded |

## 6. Verification

- **Parity and source:** `tools/ro-import/tests/group_14j.rs` imports the real export: 1 row with difference 0, and the rows equal every actor of the export whose class chain holds `Bp_Anvil_C`.
- **Sample row:** `L_Dorion` / `DorionAnvil_2` at its location; its name equals the one in the capture.
- **Mapping vs migration:** columns, types, nullability and `Rise:` comments equal `information_schema`; the primary key.
- **Part on hand-written lines:** `tools/ro-import/tests/replicated_actor.rs` (both classes, nothing else read; the cell of a v7 export, the level's own package, an export before v7, and the refusals).
- **The check:** `crates/ro-game/tests/upgrade/reach.rs`.
