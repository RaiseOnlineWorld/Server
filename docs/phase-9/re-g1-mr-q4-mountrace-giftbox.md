# G1-MR-Q4 — Mount-race gift boxes (random race-skill pickup)

Build 3794 (== usmap `Ingame_1701`). Resolved **offline** from the full `L_MountRace.umap`
export (CUE4Parse), the `GiftBox` BP Kismet bytecode, and the game item DB (`ITEMEXT_22`).

## Class and placement

**`GiftBox_C`** — `/Game/Blueprints/PuzzleActors/Dungeon2/GiftBox` (a generic "puzzle reward box"
reused from Dungeon2). `L_MountRace` places **12** of them (`GiftBox2_8`, `GiftBox3`…`GiftBox12`,
`GiftBox_5`). (They were absent from the v9 `level-actors.jsonl` because `GiftBox_C` was not in
ro-uexport's resolved-class list — same gap as the CastleWar classes; reading the umap directly
shows all 12.)

Components / fields:
- `Sphere` (SphereComponent) — the pickup overlap trigger.
- `ParticleSystem` — the visual.
- `GiveItems` (array<int>) — the reward item IDs. The 12 placed instances leave it **null** (→ use
  the class default). **CDO default `GiveItems` = the 8 race-skill use-items** (below).
- **No replicated/RepNotify fields.** `GiftBox_C`'s 16 functions include no `OnRep_*`; the box's
  "consumed" state is not a replicated bool — the server calls `DestroyActor` on pickup and normal
  actor-destruction replication hides it on clients.

## How a pick-up reaches the server — SERVER-SIDE overlap (IsDedicatedServer-gated)

**Corrected (2026-12-28):** `GiftBox_C` is an unowned level actor, so a client cannot send a Server
RPC on it (UE drops Server RPCs from a non-owning client). The whole overlap→reward path runs **on
the server**: the event graph gates on `KismetSystemLibrary::IsDedicatedServer` (used 3× in
`ExecuteUbergraph_GiftBox`) before granting, i.e. the server's own `Sphere` BeginOverlap drives it.
`ItemBoxServer`/`ObjecTringerServer` are invoked locally on the server (they are not a client→server
call here). Server-side overlap detection is the correct model to build.

1. On the **server**, the box's `Sphere` BeginOverlap fires (bound event
   `BndEvt__GiftBox_Sphere_…ComponentBeginOverlapSignature`).
2. The graph checks `IsDedicatedServer` (authority gate) and routes the triggering player
   (`TriggerPlayerServer`, type `MMO_Native_Player`) into `ItemBoxServer` → `GiveItem`.
   (`GiftBox_C` also has a sibling `ObjecTringerServer(TringerPlayer)` from the shared trigger
   toolkit; the gift-item path uses `ItemBoxServer`.)
3. `GiveItem` runs `canTakePuzzleActorReward(SelfChar)` (eligibility/cooldown gate)
   → `GiveItemCPPNewWithLog(...)` → then `DestroyActor`.

So the path is: **server `Sphere` BeginOverlap → `IsDedicatedServer` gate → `ItemBoxServer` (local)
→ server `GiveItem`**. The client is not the trigger; it only receives the resulting bag item and
the actor-destruction.

## How the server hands the skill — an item into the bag (not a skill-bar RPC)

`GiveItem` gives one of `GiveItems` via **`GiveItemCPPNewWithLog`** → the reward is an **item placed
into the player's inventory/bag**, *not* a skill-bar RPC. The eight race skills are **use items**
(`ITEMEXT_22`, `Kind=100`, `Slot=17`, `Countable=1`): the player receives the skill as a consumable
in the bag and uses it from there. This matches the "the eight skills need use items" hypothesis.

The CDO `GiveItems` array resolves exactly to the eight race skills:

| item ID | skill |
|---|---|
| 660001110 | Massive Slow |
| 660001180 | Slow |
| 660001130 | Thunderstruck |
| 660001140 | Swap |
| 660001150 | Freezing Bolt |
| 660001120 | Speed |
| 660001190 | Magic Barrier |
| 660001270 | Dispel |

(All `Kind=100`, `Slot=17`, `Countable=1` in `ITEMEXT_22`; they also exist in `MAGIC.jsonl` as the
underlying skills. Blink — the start skill — is not in this set, consistent with it being granted at
the start line, not from a box.)

**Random selection is server-side.** There is **no** `RandomInteger`/`Array_Get`-by-random node in
the client BP (`GiveItem` / `ExecuteUbergraph_GiftBox`): the box does not pick the skill on the
client. The server chooses which of the eight `GiveItems` to grant (the random index is server-side,
in `GiveItemCPPNewWithLog`'s caller / native code we don't have). The client only triggers the
overlap and receives the resulting bag item.

## Status

- Class: `GiftBox_C` (`PuzzleActors/Dungeon2/GiftBox`), 12 placed in `L_MountRace`; components
  `Sphere` + `ParticleSystem`; `GiveItems` int-array (default = the 8 skills); no RepNotify fields — **done**.
- Pickup path: **server-side** `Sphere` BeginOverlap, `IsDedicatedServer`-gated → `ItemBoxServer`
  (local, not a client→server RPC — the box is an unowned level actor) → server `GiveItem` — **done** (corrected 2026-12-28).
- Delivery: **item into the bag** via `GiveItemCPPNewWithLog` (the 8 skills are `ITEMEXT_22` use
  items, Kind 100 / Slot 17 / Countable), **not** a skill-bar RPC — **done**.
- Random choice among the 8 is server-side (no client random node) — **done**.
