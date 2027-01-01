# BATCH18-D — Dragon's Lair gate/elevator actors + showroom page/ShopCatOf

**Build:** 2026-12-23. **Method:** BP kismet/export of `Asansor` + `GateActor` family, level-actors
scan, showroom BP (`WBP_WingPreview`). No debugger. Live-only marked.

## 1. Gate & elevator actor classes + how spawned
- **Elevator = `Asansor`** (`Content/Blueprints/PuzzleActors/Asansor/Asansor`, with `Kol` = the lever
  and `ElevatorCShake`). It is a **replicated moving platform** (`bReplicates`; `OnRep_ServerLocation`,
  `OnRep_PlatformState`, `OnRep_PlayCosm`), driven server-authoritatively — **no FUNC_Net RPCs**, it
  replicates state via OnRep and moves itself with `AsansorUpTime`/`AsansorDownTime` Timelines calling
  `K2_SetActorRelativeLocation` / `K2_SetWorldLocation`. A `Sphere` overlap tracks who is on it
  (`ObjecTringerServer`/`ObjectTringerLocal`; the lever `Kol` starts it).
- **Gate = the `GateActor_Child_C` family** (`MMO/Blueprints/GateActor/GateActor` + `GateActor_Child…`
  — the same shared gate class placed in L_LunaskarKingdom, L_CastleDefenceWar, L_ClanBoss_5v5, Dorion,
  etc.). Blood Valley (A4) uses the same family.
- **How spawned:** both are **level-placed, net-startup actors** (not runtime BP-spawned) — GateActor
  children are placed per level; `Asansor` is a placed replicated platform. **Neither is in the shipped
  `L_ClanDungeon`** (confirmed: 0 Asansor and 0 GateActor exports there), so Dragon's Lair's own gate
  and elevator sit in **its own level, which is not shipped** (A6).
- **NetGUID/path + position:** for a net-startup placed actor these are deterministic from the actor's
  path in its level (the static `FNetworkGUID` + the placed transform). Because Dragon's Lair's level
  is not in the paks, the **exact NetGUID and position are not statically available — live/level-only**.
  The gate is opened by the key via `ServerRecvObjeTrigger` → server `ForceSpawn`/unlock (B17-5);
  the elevator is driven by its lever/trigger, server-moved and replicated.

## 2. Elevator destination — LIVE/level-only (it's a physical lift, not a teleport)
`Asansor` **physically moves** between its down and up stops (`AsansorDownTime`/`AsansorUpTime`
Timelines interpolating from `BeginLoc` to an offset via SetActorRelativeLocation/SetWorldLocation).
There is **no teleport and no named destination zone** — the "destination" is the platform's **up stop
position** (and back to the down stop), i.e. it raises riders to section 2's other floor **within the
same level**. The concrete up/down coordinates are the placed/Timeline values in the unshipped level
(live/level-only).

## 3. Party or user — everyone on the platform
The elevator carries **every player physically standing on it**, not a party and not a single user.
The `Sphere` overlap adds each overlapping player to a rider list on BeginOverlap and removes on
EndOverlap (`Array_RemoveItem`, `isPlayer`); the replicated platform movement carries all of them.
`IsLocallyControlled` is used only for the local player's relative-location/camera. So it is
**presence-based (whoever stands on it rides)**, server-moved and replicated to all.

## 4. ShopFetchPage first page = 1
`ShopPage` is **initialized to 1** (set near IntConst 1 in `ShopFetch` and re-set in
`OnShopProducts`), and the query sends `&page=<ShopPage>`. So the **first products request is
`page=1`** (1-indexed); the client then advances up to `page_count`. *(confidence: high — ShopPage is
explicitly set to 1 at fetch start.)*

## 5. ShopCatOf tab→value — value set known, pairing not cleanly static
`ShopCatOf` compiles to a boolean/if chain (switch on a Temp_bool), returning one of
**{ -1, 0, 1, 2, 3, 4, 5, 17, 100, 105, 110, 112, 221, 222, 252 }** (source order of the return
consts: `-1, 252, -1, 4, -1, 5, 222, 221, 17, 0, 1, 2, -1, 3, 100, 105, 112, 110`; `-1` = all/no
filter, used as several branches' default). The exact **tab-index → value** pairing is buried in the
boolean chain and is **not cleanly recoverable statically** (the compare operands don't surface as
plain int consts in the parse). The reliable way to map each tab is a **live read** — open each
showroom tab and record the `category_id` it sends. The authoritative static result is the value set
above, sent verbatim as `category_id` (per 9be702e4f).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
