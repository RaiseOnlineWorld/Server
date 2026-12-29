# RE-C7 — the event-trade / ready-check windows (PvP · Clan · Party · ClanDungeon)

Build 3794 (= 17.0.1). Static / file-based RE only (no Ghidra, no live, no ue5cedumper). Answers the seven
RE-C7 questions of `.superpowers/sdd/notes/sweep-C7.md` ("RE for the peer"), driven by matrix-86 records
**#52 `ReadyActivateClinetSend`** and **#53 `ReadyDecideClinetSend`** (cross-ref
`docs/phase-9/re-matrix86-modularplayer-46-59.md`, which flagged both as native-and-open).

## Headline correction to the matrix

The matrix marked #52/#53 **NATIVE (needs Ghidra)** because the grep for `OnReadyActivateClinetSend` in the
**`ModularPlayerCharacter_C`** dump was empty. That is because the receive-side `On…ClinetSend` handlers are
declared on the **parent `MMOPlayerCharacter_C`**, whose Kismet dump was not on disk at the time. This pass
re-exported it. Only the **RPC wire-send thunk** is native (on `MMO_Native_Player`); the **client receive
handler, the widget routing and the whole per-case behaviour are Blueprint** and are resolved below. The
`ReadyDecideClinetSend.TypeValue` sub-codes — the matrix's open R-PROTO-1 — are now **OBSERVED**.

## Sources

Dumped this pass with `cue4parse-export kismet` (CUE4Parse, `ReadScriptData=true`, usmap
`RiseOnline-Win64-Shipping-Ingame_1701.usmap`):

- `MMOPlayerCharacter.uasset` → `scratchpad/mmoplayerchar-kismet.jsonl` (460 funcs; `ExecuteUbergraph_
  MMOPlayerCharacter` = 2934 statements). Holds `OnReadyActivateClinetSend`, `OnReadyDecideClinetSend`,
  `OnExchangeAgreeTradeClinetSend`, `OnPvpWaitingUI`, `Client_AtanPlayerNotify` + the `ServerTrade*` send
  thunks.
- `PvpTrade / PartyVsTrade / PvPWaitting / ClanPVP / ClanDungeon / DungeonPlayerWait.uasset` →
  `scratchpad/trade-widgets-kismet.jsonl` (4762 funcs).
- Enum value sets: `catalog/enums/rise/trade_economy.toml` (`ETradeType`, `TradeStatus`). ESlateVisibility
  (engine): `0 Visible, 1 Collapsed, 2 Hidden, 4 SelfHitTestInvisible`.

**OBSERVED** = read from a bytecode token (function + statement index cited; ubergraph is
`ExecuteUbergraph_<Class>`). The pawn ubergraph is compiler-flattened and its byte-offsets are null in the
dump, so each handler was anchored on its **unique persistent-frame variable** (`K2Node_Event_<param>` with
the disambiguating suffix) and the statements that **consume** it were read. **INFERRED** = derived from the
call graph, names or UE semantics.

---

## The handler stubs (anchors)

- `MMOPlayerCharacter_C:OnReadyActivateClinetSend(TradeType: ETradeType)` — stub sets PF
  `K2Node_Event_TradeType_2`, then `ExecuteUbergraph_MMOPlayerCharacter(66677)`. *(OBSERVED.)* (17.0.1 entry
  **66677**; the sweep's "65462" is the 17.0.0 entry.)
- `MMOPlayerCharacter_C:OnReadyDecideClinetSend(Type: u8 [ByteProperty, Enum=null], TradeType: ETradeType)` —
  stub sets PF `K2Node_Event_Type_3` + `K2Node_Event_TradeType_3`, then `ExecuteUbergraph(66672)`.
  *(OBSERVED.)* (`Type` is the catalog's `TypeValue u8`.)

Both are **s2c, NetReliable | NetClient Owning** (owning connection only; the server sends a copy to each
side, so from any one client's view it is one-directional, not "to both").

---

## RE-C7-1 — `OnReadyDecideClinetSend(Type, TradeType)` routing + the `Type` sub-codes

**Routing (OBSERVED, `ExecuteUbergraph_MMOPlayerCharacter`, region stmt[1434]–[1472]).** The handler fetches
one cached widget (`GetorCreateCachedWidget` on `ExampleLayout1_C`, into `…UIBaseWidget_72`), then switches
`TradeType` and sends the widget a BP-interface message (`BI_UIEventsInterface_C`) carrying the `Type` byte:

| `TradeType` | stmt | interface function called with `Type` |
|---|---|---|
| 1 PvP   | [1471] | `PvpTradeTradeDecideUI(Type)` |
| 2 Clan  | [1464] | `ClanPVPTradeDecideUI(Type)` |
| 3 Party | [1457] | `PartyVsTradeTradeDecideUI(Type)` |

Normal (0) is **not** a case here (the plain player trade does not use the ready step). After the switch the
handler collapses the "press F" prompt (`GetExampleLayout … ExecuteEventByName('PressFCollapse')`, stmt[1476]).
*(OBSERVED.)*

Each `…TradeDecideUI` interface entry in the owning widget is a 4-statement forward stub (sets PF
`K2Node_Event_Type`, `ExecuteUbergraph_<widget>(…)`) into the widget's own event — `TradeDecideUI`
(PvpTrade) / `Trade Decide UI` (ClanPVP, PartyVsTrade, ClanDungeon). The copies of these functions in the
other widgets are empty interface stubs; only the owning widget has a body.

**The `Type` sub-codes — `PvpTrade_C::TradeDecideUI` (OBSERVED, 30 stmts, `Conv_ByteToInt(Type)` then an
integer switch 1..5):**

| `Type` | stmt | effect |
|---|---|---|
| 1 | [12] | `PlayerTradeOkeyButton.SetChecked(true)` — **own OK confirmed** |
| 2 | [14] | `TargetOkeyButton.SetChecked(true)` — **partner OK confirmed** |
| 3 | [16–17] | `Ready.SetChecked(true)` + `Ready.SetVisibility(Visible)` — **own Ready set** |
| 4 | [19–20] | `TargetReady.SetChecked(true)` + `TargetReady.SetVisibility(Visible)` — **partner Ready set** |
| 5 | [22–27] | `Ready.SetChecked(false)`, `TargetReady.SetChecked(false)`, both `SetVisibility(Visible)`, `TargetOkeyButton.SetVisibility(Collapsed)`, `PlayerTradeOkeyButton.SetVisibility(Collapsed)` — **enter the ready phase**: hide both OK buttons, reveal both Ready boxes unchecked |
| else | [11] | nothing (jump to end) |

So `Type` is a **per-side UI state index**, not the `TradeStatus` enum. Value 5 happens to coincide with
`TradeStatus::PVPREADY=5` and is the "both OK → start the ready check" transition; it is the **only** value
sent by `OnReadyActivateClinetSend` (RE-C7-2). Values 1..4 arrive through `OnReadyDecideClinetSend.Type`.
No value closes the window or starts a fight from here — closing is `OnExchangeCancelClinetSend` /
`Trade Cancel`, and the fight is driven later (RE-C7-5). *(OBSERVED.)*

**Per-widget variants (OBSERVED):**
- `PartyVsTrade_C::'Trade Decide UI'` — identical to PvP (also collapses both OK buttons on `Type==5`).
- `ClanPVP_C::'Trade Decide UI'` — same 1..5 shape but the partner button is `TargetButtonOkey`, and
  `Type==5` only unchecks + re-shows `Ready`/`TargetReady` (it does **not** collapse the OK buttons). Uses
  `SetChecked` / `SetVisibility`.
- `ClanDungeon_C::'Trade Decide UI'` — different primitive: **`SetIsEnabled`** (enable/disable), bool-only:
  `1` `PlayerTradeOkeyButton.SetIsEnabled(false)`, `2` `TargetButtonOkey.SetIsEnabled(false)`, `3`
  `Ready.SetIsEnabled(false)`, `4` `TargetReady.SetIsEnabled(false)`, `5` `Ready.SetIsEnabled(true)` +
  `TargetReady.SetIsEnabled(true)`. (ClanDungeon is reached by kind **2**, not by its own kind — see
  RE-C7-7.)

The widget variables named in the sweep's "expected shape" (`1PlayerReady` / `2PlayerReady` /
`1ClanReady` / `isTradeReady` / button captions) are **not** the variables these bodies touch in 17.0.1 —
the live names are `PlayerTradeOkeyButton`, `TargetOkeyButton` / `TargetButtonOkey`, `Ready`, `TargetReady`
(CheckBox widgets), toggled by `SetChecked` / `SetVisibility` / `SetIsEnabled` as tabulated.

## RE-C7-2 — `OnReadyActivateClinetSend(TradeType)`

**OBSERVED (`ExecuteUbergraph_MMOPlayerCharacter`, region stmt[1482]–[1520]).** Same cached widget, same
switch on `TradeType`, but it calls the **same** `…TradeDecideUI` interface function with the **constant
`byte(5)`**:

| `TradeType` | stmt | call |
|---|---|---|
| 1 PvP | [1519] | `PvpTradeTradeDecideUI(5)` |
| 2 Clan | [1512] | `ClanPVPTradeDecideUI(5)` |
| 3 Party | [1505] | `PartyVsTradeTradeDecideUI(5)` |

i.e. it drives the `Type==5` branch above — **hide the OK buttons, reveal the (unchecked) Ready boxes**: the
transition from the gold/okay phase into the ready-check phase. It does **not** show a
`UITradeMessageVisible` toast and does **not** lock the gold button itself; after the switch it reopens the
window overlay (`GetExampleLayout … PressFCollapse` + `PvpTradeOverlay.SetVisibility`, stmt[1521]–[1534]).
Acts on kinds **1–3** only (no case 0/4). One owning client. *(OBSERVED.)*

## RE-C7-3 — the buttons and which server RPC each sends

All measured in `PvpTrade_C` (the PvP window); PartyVsTrade is structurally identical, ClanPVP/ClanDungeon
differ as noted.

| Button (bound event) | path | server RPC (OBSERVED) |
|---|---|---|
| `Ready` (`BndEvt__Ready_…onButtonClick`) | stub → `ExecuteUbergraph_PvpTrade(2799)` → [432] | `MMOPlayer_Character.ServerTradeReady(byte 1 = PvP)` |
| `PlayerTradeOkeyButton` (`BndEvt__PlayerTradeOkeyButton_…onButtonClick`) | stub → `ExecuteUbergraph_PvpTrade(2692)` → [416]–[419] | `GetExchangeTargetGold` → `PvpGoldChecker(ownGold, targetGold)` **gate** [417/418] → `ServerTradeDecide(byte 1 = PvP, int 0 = PlayersCount)` [419] |
| `TradeGoldChangeButton` (`BndEvt__TradeGoldChangeButton_…`) | stub → `ExecuteUbergraph_PvpTrade(2175)` → local `Send Trade Gold` | `PvpGoldChecker(NewGold)` gate → `ServerTradeGoldBluePrint(NewGold)` |
| item grid `SendTradeItem` | direct | `MMO_Native_Player.ServerTradeItemBluePrint(DropTargetSlot.Index, Count)` |
| `TradeClose` → `TradeCancel` | direct | `ServerTradeCancel()` |

Notes (OBSERVED unless marked):
- **Order / gating.** `PvpTradeShowTrade` opens the window with the OK buttons **Visible and unchecked** and
  the `Ready`/`TargetReady` boxes **Collapsed** (RE-C7-4). The Ready box is therefore **not pressable until
  `OnReadyActivateClinetSend` (`Type==5`) reveals it** — i.e. the OK/gold step comes first, then the server's
  activate turns on the ready check. So the flow per side is: `ServerTradeDecide` (OK) → server echoes
  `ReadyDecideClinetSend` / `ReadyActivateClinetSend` → `ServerTradeReady`.
- **`PlayersCount`.** PvP sends `int 0`. For Party the widget passes the party size (sweep /
  `re-blueprint-server-bodies.md`: `GetPartyVsCount() − 2` compared server-side) — not re-derived here.
- **Item grid.** `PvpTrade_C` and `PartyVsTrade_C` own `SendTradeItem` (→ `ServerTradeItemBluePrint`) and
  `TradeItemAddSlot`; `ClanPVP_C` owns **neither** (confirmed: no `SendTradeItem` in its function set — its
  trade carries gold only). In the PvP/PartyVs windows `TradeItemAddSlot` / `TradeOkeyTarget` are present but
  are **empty stubs** (the live item drag is handled by the shared `TradeUI*` path).

## RE-C7-4 — which record opens each window (`…ShowTrade`)

**OBSERVED.** `MMOPlayerCharacter_C:OnExchangeAgreeTradeClinetSend(TargetTrader, TradeType,
TargetEmptyInventorySlot, TargetWeight, TargetMaxWeight, SelfVerifyRank, TargetVerifyRank)` →
`ExecuteUbergraph(67931)`. It switches `TradeType` and opens the matching window:

| `TradeType` | stmt | opens |
|---|---|---|
| 1 PvP | [1667] | `PvpTradeShowTrade(self, pawn)` |
| 2 Clan | [1658] | `ClanPVPShowTrade(self, pawn)` |
| 3 Party | [1649] | `PartyVsTradeShowTrade(self, pawn)` |
| 0 Normal | [1678] | `TradeUIShowTrade(self, pawn, TargetEmptyInventorySlot, TargetWeight, TargetMaxWeight, …)` |

Only the normal (0) branch consumes the weight/inventory-slot params; the event windows ignore them. There
is **no case 4** — the event-trade handshake never opens `ClanDungeon_C` (RE-C7-7).

What each `…ShowTrade` reads (OBSERVED):
- `PvpTrade_C::ShowTrade` (45 stmts): fills `TargetName`/`PlayerName`/`ClanName`/`2ClanName` from
  `Target`/`Owner` + their `MMOPlayer_State`; collapses `ClanGoldWD`; OK buttons `SetVisibility(Visible)` +
  `SetChecked(false)`; `Ready`/`TargetReady` `SetVisibility(Collapsed)`; opens `PvpTradeOverlay`
  (`SetVisibility(SelfHitTestInvisible)`); `SetInputMode_UIOnlyEx`.
- `PartyVsTrade_C::'Show Trade'` (174 stmts): clears `1PartyList` / `2PartyList` and `AddChild`s the member
  rows (the rows are populated from `ClientPartyListTarget` → `PartyVsTradeTargetListAdd`, INFERRED from the
  names); opens `PartyVsTradeOverlay`; same OK-visible / Ready-collapsed set-up.
- `ClanPVP_C::'Show Trade'` (35 stmts): opens `ClanPvpOverlay`; collapses `ClanGoldWD`; same button set-up.
  The clan rosters are filled separately by `UpdateClanMembersClanVs` / `ClanPVPUpdateClanMembersClanVs`
  (INFERRED).

## RE-C7-5 — what the client expects after both sides are ready

**OBSERVED.** The next BP-visible s2c record is `MMOPlayerCharacter_C:OnPvpWaitingUI(EventType: u8,
iResultCode: i32)` → `ExecuteUbergraph(63342)`, which `Create`s a full-screen **`PvPWaitting_C`** widget and
`AddToViewport(9999)`:

- `EventType == 4` → int `120`, string **`'Preparing...'`**, a bool `true`, and sets an `MMOPlayer_State`
  flag true (stmt[1936]–[1944]).
- `EventType ∈ {0,1,2,3}` → int `120`, string **`'Matching...'`** (stmt[1946]–[1949]).

So after the ready step the client shows the **"Matching…" / "Preparing…" 120-second queue overlay** — the
`PvpWaitingUI` matchmaking screen (ties to `re-events.md` 7-10). Its escape button
(`BndEvt__PvPWaitting_escapeBtn_…`) → `ExecuteUbergraph_PvPWaitting(1358)` → [65] **`Server_PvpEscape()`**
(c2s leave-queue). *(OBSERVED.)*

**The room/zone teleport itself is native — OPEN.** There is **no** BP function
`clinetPortalTeleportEventJoining` or `ClinetCommandModeStart` in the pawn or any of these widgets (only
`OnClinetCommandModeStop`, `ForceTeleport`, `DoForceTeleport` exist). The actual move of the pair into the
1vs1 / party-versus / clan-versus room (room id, zone, team, stake payout) is therefore driven by a native
path / a server zone-change, not decodable from BP. No `DT_…`/`ZoneMainPort` room table for a 1vs1 room is
reachable from these widgets. **Needs Ghidra/live** (unchanged from the sweep). *(INFERRED/native.)*

## RE-C7-6 — `canUse1v1Request`

**OBSERVED (call site only).** `canUse1v1Request()` is called **client-side** in the pawn ubergraph at
`ExecuteUbergraph_MMOPlayerCharacter` stmt[1781], immediately followed by `PopFlowIfNot(…ReturnValue)` — a
bool gate — inside the `SendServerTradeTarget` / trade-target dispatcher (adjacent to the party-versus guard
at stmt[1779] `ClinetWriteLogFromServer(16, "You must select at least 7 players to join your
PartyVsParty.", 2, false, 0)` and the `isTrading()` / `IsValid(TradeTargetPlayer)` pre-checks at
stmt[1783]–[1791]). So the client calls `canUse1v1Request()` to decide whether the 1v1 (kind 1) request may
be sent.

**Its body is native — no Blueprint.** The function appears only as the call token in the dump; it has no BP
body in `MMOPlayerCharacter_C` or any widget. Which zones / levels / states it refuses is **not decodable
statically here → needs Ghidra/live** (unchanged from the sweep; matches `re-player-trade.md` B3 that the
native trade bodies are empty thunks in the client).

## RE-C7-7 — `ClanDungeon_C` (kind 4)

**Which record opens it (OBSERVED).** Not the trade handshake. The pawn's
`Client_AtanPlayerNotify(TargetPlayerId, IsAccepted: bool)` → `ExecuteUbergraph(64937)` resolves the
`ClanDungeonSelect` widget (`DungeonGetClanDungeonSelect`) and pushes `(TargetPlayerId, IsAccepted)` into it
via a `BI_UIEventsInterface_C` message (pawn stmt[1726]–[1747]) — i.e. a **clan-dungeon invite /
member-assignment notify** ("Atan" = the assigner), a group-forming ready check among clan members, distinct
from `OnExchangeAgreeTradeClinetSend` (which has no case 4). The related
`GroupDungeonMatching` / `GroupDungeonPartyMatching` matchmaking calls sit in the `OnPvpWaitingUI` region
(stmt[1920]–[1922]), confirming ClanDungeon is a **PvE clan group-dungeon assembly** window, not a
clan-vs-clan trade.

**What its `Ready` button sends (OBSERVED).** `BndEvt__Ready_…onButtonClick` → `ExecuteUbergraph_ClanDungeon
(8040)` → [217] `MMOPlayer_Character.ServerTradeReady(byte 2)`. It reuses **kind 2 (Clan)**, **not 4** —
there is exactly one `ServerTradeReady` call in the whole ClanDungeon ubergraph and its argument is the
literal `byte(2)`. `Send Trade Gold` → `ServerTradeGold`; `Trade Cancel` → `ServerTradeCancel`. There is
**no `ServerTradeDecide`** in the ClanDungeon ubergraph (matches the sweep: ready + cancel only; the
`ClanLeaderOkey` button, entry 3846, is a local confirm, not a server decide).

**Why the pawn's ready handlers "skip kind 4" (RESOLVED).** They don't need a kind-4 branch because
**ClanDungeon never puts kind 4 on the wire** — its ready button emits kind **2**, so the server's
`ReadyDecide`/`ReadyActivate` echo comes back as kind 2 and is routed by #52/#53 to the **ClanPVP** widget
(`ClanPVPTradeDecideUI`). `ClanDungeon_C` carries its own `'Trade Decide UI'` (the `SetIsEnabled` variant
above), but it is only reachable if invoked directly, not through #52/#53. The matrix's "kind 4" came from
the `ClanDungeon.json` FName/DA table (the `ETradeType::Dungeon=4` enum member is present), which is **not**
what the button sends. The window is **wired and used** in 17.0.1 (opened by `Client_AtanPlayerNotify`), not
dead.

---

## Status per RE-C7 item

| # | Question | Status |
|---|---|---|
| RE-C7-1 | `OnReadyDecideClinetSend` routing + `Type` sub-codes | **RESOLVED (OBSERVED)** — routes PvP/Clan/Party → `…TradeDecideUI(Type)`; `Type` 1=ownOK 2=targetOK 3=ownReady 4=targetReady 5=enter-ready-phase. Supersedes matrix "native/open" + R-PROTO-1. |
| RE-C7-2 | `OnReadyActivateClinetSend` | **RESOLVED (OBSERVED)** — `…TradeDecideUI(5)` for kinds 1–3; hides OK, reveals Ready; one owning client; no toast / no gold lock. |
| RE-C7-3 | window buttons → server RPCs + order | **RESOLVED (OBSERVED)** — Ready→`ServerTradeReady(kind)`; OK→`PvpGoldChecker`→`ServerTradeDecide(kind,count)`; Gold→`ServerTradeGoldBluePrint`; item→`ServerTradeItemBluePrint`; Cancel→`ServerTradeCancel`. Ready hidden until the activate step. ClanPVP has no item grid. |
| RE-C7-4 | which record opens each window | **RESOLVED (OBSERVED)** — `OnExchangeAgreeTradeClinetSend` switch: 1→`PvpTradeShowTrade`, 2→`ClanPVPShowTrade`, 3→`PartyVsTradeShowTrade`, 0→`TradeUIShowTrade`. Populators cited. |
| RE-C7-5 | after both ready (`PVPREADY`) | **PARTIAL** — BP: `OnPvpWaitingUI` opens `PvPWaitting_C` "Matching…/Preparing…" 120 s queue; escape→`Server_PvpEscape`. Room/zone teleport is **native → OPEN** (needs Ghidra/live). |
| RE-C7-6 | `canUse1v1Request` | **PARTIAL** — OBSERVED client-side call site (1v1 request gate in the `SendServerTradeTarget` dispatcher). Body **native → OPEN** (refusal conditions need Ghidra/live). |
| RE-C7-7 | `ClanDungeon_C` (kind 4) | **RESOLVED (OBSERVED)** — opened by `Client_AtanPlayerNotify` (clan group-dungeon assembly); `Ready`→`ServerTradeReady(2)` (reuses kind 2, not 4); no `ServerTradeDecide`; kind 4 never hits the wire, so #52/#53 need no kind-4 branch. Window is live in 17.0.1. |

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
