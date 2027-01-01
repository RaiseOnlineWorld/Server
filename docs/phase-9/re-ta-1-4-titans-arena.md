# RE-TA-1..4 — Titan's Arena (L_ClanBoss_5v5) five-clan base mechanics

Build 3794. Resolved **offline** from the BP Kismet bytecode (CUE4Parse) of `FiveClansTownArena_C`,
`BP_FiveClansGameMode_C`, `ATeam_Kristal_C`, the build-17 SDK header, and the committed net cache.
Official rules referenced: PN 10.0.0 #32 (firewall closes each base while the boss lives, lifts with
2+ players inside; 120 s base limit; teleport off; a Mage can't pull players out of the safe area).

## RE-TA-1 — `FiveClansTownArena_C`

- **Replicates: yes** (`bReplicates = true`). Super is a plain `Actor` (BP class).
- **Spawned at run time by the game mode.** `BP_FiveClansGameMode_C.TownAreaClass =
  FiveClansTownArena_C`; it is not placed in `L_ClanBoss_5v5`. The spawn loop (one per base /
  `PlayerTown_C`) is in the **native `FiveClanGameMode`**, not in the BP (the BP only holds the class
  default). The map has 5 `PlayerTown_C`, consistent with one arena per base, but the exact
  per-`PlayerTown_C` spawn is native.
- **Base-area component: the `BoxComponent`** (the actor has `BoxComponent` + `SphereComponent` +
  `SceneComponent` root). `ReceiveActorBeginOverlap`/`EndOverlap` → `PlayerEnterArea`/`PlayerLeaveArea`
  track occupancy.
- **Replicated field: `CurrentGateState` (bool, RepNotify `OnRep_CurrentGateState`)** — the firewall
  state. Server-side-only state (tracked in the BP, **not** replicated): `InTownPlayersCount` (int)
  and `RegisteredPlayers` (array&lt;MMO_Native_Player&gt;).
- Functions: `CheckGate`, `OpenGate`, `CloseGate`, `OnBossDeath`, `OnBossRespawn` (firewall closes
  while the boss lives, lifts on its death), `PlayerEnterArea`/`PlayerLeaveArea`, `Show Popup Message`.
- **The 120 s limit and the 2-player rule are NOT in the BP.** No `120` literal exists anywhere in
  `FiveClansTownArena_C`, and there is no `InTownPlayersCount >= 2` comparison (the only numeric
  literals are 2.0/3.0/4.0/10.0 and jump offsets). The BP just counts players and **reflects**
  `CurrentGateState`; the 120 s timer and the 2+-player decision are **native/server** — the server
  decides and sets `CurrentGateState`, and the BP reacts.

## RE-TA-2 — the firewall

- **It is the gate on `FiveClansTownArena_C` itself, not a separate actor.** State = the replicated
  bool **`CurrentGateState`**.
- **The client learns it is up by replication, not an RPC:** `OnRep_CurrentGateState` fires on every
  client → routes through `CheckGate`.
- **It blocks movement client-side by collision.** The gate path calls **`SetCollisionEnabled`** (+
  `SetActorHiddenInGame`) on the arena's gate component, driven from `OnRep_CurrentGateState`/`CheckGate`
  — so the collision wall is toggled on each client when the replicated `CurrentGateState` changes.
  (Server sets the bool; clients mirror the collision+visibility via OnRep.)

## RE-TA-3 — `ATeam_Kristal_C` and `FiveClanCrystalVisability`

- **Yes — it opens/reads exactly like `NPC_C` / `BP_NPC_Base_C`.** Chain
  `ATeam_Kristal_C → AICharacter_C → MMOCharacter_C → MyCharacter_C → /Script/RiseOnline.MMO_Native_Player`
  — the same base as `BP_NPC_Base_C` and the CastleWar door. Live reflection (`read_instance` /
  `read_class`) works on it as on any MMO_Native_Player actor.
- **It needs no distinct property net cache for reading.** `ATeam_Kristal_C` adds **no new replicated
  properties** — its only OnRep is the inherited `OnRep_HP` (own functions are `OnDeathClinet`,
  `OnDeathServer`, `Respawn Server`, `ReceiveTick`, `getTheSkeletelMesh`). So its inherited net-cache
  block (handles 0–188, which includes `FiveClanCrystalVisability` at **handle 60**, `hp` at 54,
  `TeamID` at 48) is **build-identical to `BP_NPC_Base_C`** — reuse that block. Any own net RPCs would
  sit at 189+, but there are no new replicated fields to read.
- **`FiveClanCrystalVisability` (handle 60):** `int32`, replicated, RepNotify (native
  `OnRep_FiveClanCrystalVisability`). `ATeam_Kristal_C`'s tick reads it (compared against **0**) to
  drive the crystal's client visibility — the crystals are placed `bHidden=true` and are shown/hidden
  by this field (0 = the hidden/default state; it is made visible when the field changes). The full
  value set beyond "0 = hidden/default" needs the live client (bucketed with the other in-world-dump
  residuals).
- The crystal's **two `Box` components** (156×241×879 and the thin 131×113×2048) are its collision /
  selection volumes (the tall thin box = the click/target volume, the other = the body); they are
  components, not replicated fields.

## RE-TA-4 — teleport-off and the Mage-pull block

- **The hypothesised `ZF_BlinkEnabled` zone flag does NOT exist.** The only `bLinkEnabled` in the
  build is on `NavLinkCustomComponent` (a navigation-link enable bit), unrelated to blink/teleport.
  `ChatArea_Base_C` carries no blink/teleport zone flag.
- **Teleport-off is server-authoritative, not a replicated zone flag.** The relevant bools live on
  `MMO_Native_Player`: `m_bCanTeleport` (0x15C4), `m_bBlockTeleportSkillsUsage` (0x0A9F), and
  `FiveClanIsInTown` (0x2C30). **None of them are replicated** (none appear in the net cache; only
  `FiveClanCrystalVisability` from that region is). The arena sets them **server-side**:
  `PlayerEnterArea` (which is `IsDedicatedServer`-gated) registers the player and the server marks the
  teleport-block; the owning client is told via the popup **"You have entered/left a teleport block
  area."** A client-side bool (`m_bBlockTeleportSkillsUsage`) exists that the client can gate its
  teleport-skill UI on, but because it is not replicated the **authority is the server** — the server
  refuses the teleport.
- **The Mage-pull block is server-side.** "Can't pull players out of the safe area" keys on the
  target's `FiveClanIsInTown` (set server-side, not replicated), so the puller's client cannot see it;
  the server rejects a pull whose target is `FiveClanIsInTown`. Not a client check.

## Status

- RE-TA-1: `FiveClansTownArena_C` replicates; native-spawned (TownAreaClass), BoxComponent = base area;
  replicated `CurrentGateState` bool (OnRep); 120 s + 2-player rule are **native** (not in BP) — **done**.
- RE-TA-2: firewall = the gate on the arena actor; client learns via `OnRep_CurrentGateState`
  (replication, not RPC); blocks movement client-side via `SetCollisionEnabled` — **done**.
- RE-TA-3: `ATeam_Kristal_C` reads like `BP_NPC_Base_C`; no new replicated props → reuse the shared
  net cache; `FiveClanCrystalVisability` = int32 RepNotify@60 driving client visibility (compared vs 0);
  full value set needs the live client — **done** (value-enumeration residual flagged).
- RE-TA-4: no `ZF_BlinkEnabled`; teleport-off and Mage-pull block are **server-authoritative** (the
  gating bools `m_bCanTeleport`/`m_bBlockTeleportSkillsUsage`/`FiveClanIsInTown` are not replicated),
  client notified by popups — **done**.

---

## Correction (2026-12-28) — arena & gate are MAP-PLACED, not runtime-spawned

G5's v11 level export shows `L_ClanBoss_5v5` **places** these (my earlier "spawned at runtime by the
native game mode" was wrong — `ro-uexport` had filtered `FiveClansTownArena_C` out of the export I
read, the same OFPA/resolved-class gap seen with GiftBox/CastleWar):

- **5× `FiveClansTownArena_C`** (one per base), 5× `ATeam_Kristal_C`, 5× `PlayerTown_C`,
  **5× `GateActor_Child_C`**, plus `bossSpawner_C` and `bossPoint_C`.

So, revising RE-TA-1/RE-TA-2:
- **RE-TA-1:** `FiveClansTownArena_C` is **map-placed** (5 instances), not game-mode-spawned. It still
  `bReplicates`, still owns the replicated `CurrentGateState` bool (OnRep) and tracks
  `InTownPlayersCount`/`RegisteredPlayers` server-side; the 120 s + player-count rule are still native
  (the BP reads an external `GetFiveClanGateOpenCount` and reflects state).
- **RE-TA-2 (refined):** the firewall is a **separate placed `GateActor_Child_C`**, not the arena's own
  BoxComponent. `FiveClansTownArena_C` holds a `GateActor` (+ `GateActorFX`) reference and, on
  `CurrentGateState` (OnRep) via `OpenGate`/`CloseGate`/`CheckGate`, toggles `SetCollisionEnabled` +
  `SetActorHiddenInGame` **on that referenced GateActor** (client-side collision block, as stated).
  The open decision uses `GetFiveClanGateOpenCount` (the 2+-player count, native).
- **Native game-mode role:** since arena+crystal+gate are all placed, the native `FiveClanGameMode`
  does **not** spawn them. Whether it relinks/validates the placed instances at match start (e.g. binds
  each arena to its crystal/base, sets `CrystalClass`) is in native code, not the BP — needs Ghidra on
  `FiveClanGameMode` or a live in-arena observe to confirm.
