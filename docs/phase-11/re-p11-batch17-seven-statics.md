# BATCH17 — seven static follow-ups (showroom, king tax, Inferno doors, event score, Thalgor, portals)

**Build:** 2026-12-23. **Method:** per-call BP-kismet arg parse + cue4parse `export` (Function/Property
flags) + SDK header + level-actors. No debugger. Static where marked; live/server-only where marked.

## Q1 — Showroom (RE-1.1): the buy/fetch call, in full
`WBP_WingPreview`. The web shop is a **GET query API on `api.php`** reached through a `CallURL` BP node
(not SetURL/ProcessRequest, no JSON body):
- **Endpoint:** `<base>/api.php?session_key=<MySessionKey>` + the query. `<base>` comes from the
  `ShopUrl()` BP function (`.Url`), overridable by the member **`ShopBaseOverride`** (browser links use
  `GetURLToBrowserByType`).
- **BuyConfirm** builds the query `order&id=<id>&quantity=1` (literals `"order&id="`, `"&quantity=1"`).
- **HTTP method:** GET (everything is in the query string). **Headers:** none special. **Session
  proof:** the **`session_key` query parameter** (= `MySessionKey`, the login session key) — that is the
  only auth on the shop call.
- **ShopFetch** hits the same `api.php?session_key=` base with the list query (store/`glory` lists),
  paged via `page_count`.
- **`id` is the store product/listing id**, not the game item id. `OnShopProducts` stores the product
  JSON's `id` → member **`ShopProdIds`**, while `item_id`/`item_id_1` → `ShopItemIds`/`ShopItemIds2`
  (the game items granted, shown for preview). `BuyConfirm` orders `ShopProdIds[BuyProd]`; the HP-vs-Def
  choice selects *which product/listing* (`BuyProd`), and its `ShopProdIds` id is what `order&id=` sends.
- **JSON types:** `success` is a pass/fail flag (bool/int — gates "Purchase complete"/"Purchase
  failed"); `balance` is a **number** (Rise Cash, formatted via `FmtCash` into "Rise Cash: …"). The
  exact wire primitive isn't recoverable from the BP getter, but balance is numeric and success boolean.

## Q2 — Tax display (A9): KingSystemTaxInfo is NOT sent to the client; notice_limit = characters
`KingSystemTaxInfo { TotalTaxPrice, RepairTaxPrice, GateTaxPrice, NpcBuyTaxPrice }` is a struct with
**no class field** and **no king-socket key**: `KingWD`'s king reply keys are `tax`, `min_tax`,
`max_tax`, `send_gold_limit`, `notice`, `notice_message`, `notice_time`, `notice_limit` — there is **no
`repair_tax`/`gate_tax`/`npc_buy_tax` key**. So the per-kind tax breakdown is **server-side accounting,
never delivered to the client**; the king window shows only the aggregate rate (`tax`) and the settable
range (`min_tax`/`max_tax`).
**`notice_limit` counts characters**, not notices: `ExecuteUbergraph_KingWD` compares it with
`Len(notice_message)` (`Len` + `Less_Int`/`GreaterEqual`) — it is the max length of the notice text.

## Q3 — Repair/gate tax (A9): the client computes neither
No client BP computes a repair tax or a gate tax. `RepairTaxPrice`/`GateTaxPrice` exist only inside the
server-side `KingSystemTaxInfo`. The repair-NPC and gate costs the client shows are **server-quoted**
(any king tax is already applied server-side); the client adds no tax line. (`TaxPrice`@0x08 belongs to
`RewindableUpgradeMaterialData` — the undo-upgrade scroll, unrelated to repair/gate.)

## Q4 — RE-B17-1: Inferno BP_Door_C
Asset `RiseOnline/Content/Maps/Inferno/BP/BP_Door` (class `BP_Door_C`). Functions: `OpenTheDoor` →
`OpenDoorMultiCast` → `Timeline_0` (animated open), `ModifyTown`, `ReceiveBeginPlay`.
- **Net cache: YES.** BP_Door_C has a replicated property **`IsOpened?`** (`Net`, Edit/BlueprintVisible)
  and a net function **`OpenDoorMultiCast`** = `FUNC_Net | FUNC_NetReliable | FUNC_NetMulticast |
  FUNC_BlueprintCallable | FUNC_BlueprintEvent` — a **reliable server→all multicast**.
- **OpenDoorMultiCast parameters: none** (parameterless; it just runs the door's open Timeline). Its
  **net-cache index** is its slot in BP_Door_C's own function block — it is the class's sole
  BP-declared net function, so **index 0 of the BP block** (after the inherited Actor net functions);
  the exact numeric wire index needs the full `FClassNetCache` build (same method as the
  network-checksum work).
- *Partial:* the per-instance door **actor names and their sublevel** are not in the offline
  level-actors export (the Inferno doors are placed in a streaming sublevel that wasn't captured, or
  spawned) — enumerate them with a sublevel export or a live read.

## Q5 — RE-B17-2: OnPointChange / CheckDoors
`CheckDoors` compares the event score to **4, 8, 12** (int consts 4/8/12, door stages 1/2/3) → opens
door 1 at 4, door 2 at 8, door 3 at 12. `OnPointChange` is a **thin client-side handler**
(EX_LetValueOnPersistentFrame + one call) for a **server-pushed** score: the server runs
`CmdModifyEventScore` → `ClientOnScoreChanged` → `OnPointChange` → `CheckDoors`. **The increment amount
and whether player kills count are server-authoritative** — they are *not* in the client BP; the client
only reacts to the score the server sets. The thresholds being multiples of 4 (4/8/12) are consistent
with **+1 per room monster over three waves of four**, but that (and any PvP-kill exclusion) is a
server rule, not a client computation.

## Q6 — RE-B17-3: Thalgor 94011 spawner — LIVE/server-only
Cannot be resolved statically. Thalgor's spawner `SIDSlotAIList.SSid = 8916` is DB-populated at
runtime, **ssid 8916 is shared by the 650xx monuments/portals** (so ssid alone does not isolate it),
and monster id **94011 is not placed in the static level actors** (the lone "94011" match was a
`RelativeLocation.Y=94011.04` in `L_LunaskarKingdomNew`, a static mesh — not Thalgor). Its zone / spawn
point / time need a **live read in Thalgor's zone** (find the `bossSpawner_C`/`monomentSpawner_C` whose
SSid resolves to 94011) or the **server spawn table**.

## Q7 — RE-B17-4: PortalTimeSpawner runtime + DeadtPlayerNationSpawn boss
- **Runtime BeginTime/EndTime: LIVE-only.** On the placed actors these are 0 (`TimeBos`/`TimeEnd`
  false, `TimeColdown`/`CurrentTime` 0); the active window is supplied by the server clock at runtime,
  so it needs a live read while a portal cycle is active. The client `PortalTimeSpawner_C` has **no
  wave-threshold fields** (only `TimeBos/BeginTime/EndTime/TimeColdown/CurrentTime` + `SIDSlotAIList`
  RegTime/Disappear/MaxRegTime) → **wave thresholds are server-side**.
- **DeadtPlayerNationSpawn boss-per-nation:** each nation has its **own** monument spawner
  (`monomentSpawnernatN`); `Moniment Type = DeadtPlayerNationSpawn(4)` means that on a player's death
  the *dead player's-nation* monument spawns its boss. The per-nation boss = each `natN` monument's
  `SIDSlotAIList.SSid`. Only **nat7 → 65001** was read live this session; the full nation→boss table
  needs a live read of each `natN` monument (or the server config). Statically one spawner = one SSid;
  the nation routing is server logic, not two SSids in one spawner.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
