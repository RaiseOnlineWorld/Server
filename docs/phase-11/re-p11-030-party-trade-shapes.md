# P11-030 — Party & trade flows: invite/refuse/accept/leave + trade done/cancelled (c2s/s2c shapes)

**Row (was P9-127):** Party and trade flows of the official server: invite, refuse, accept,
shared kills, leave; a trade done and one cancelled; the party-experience rule (already built:
shared by level, no bonus, K231(4)). Settle the c2s/s2c shapes + result codes from BP/catalog.

**Build:** 2026-12-23/17.0.1. **Method:** static — bulk bp-dump + `MMOPlayerCharacter`/trade
widget kismet, SDK, the phase-9 catalog/RPC docs (`re-g8-party-rpcs.md`, `re-c7-event-trade-windows.md`,
`re-p6-party-roll-loot.md`). No live. Game data only.

## Party flow — the RPCs the client sends/reads

Party RPCs live on `MMO_Native_Player` (wire thunks) + two BP events on `MMOPlayerState_C`.
The player-trade/party invite path is the **generic trade-target dispatcher** `SendServerTradeTarget`
(pawn ubergraph) gated by `canUse1v1Request()` / `isTrading()` / `IsValid(TradeTargetPlayer)`;
the party-versus guard there emits `ClinetWriteLogFromServer(16, "You must select at least 7
players to join your PartyVsParty.", 2, false, 0)`.

| Act | direction | call (client-visible) | shape / note |
|---|---|---|---|
| invite | c2s | `ServerPartyListTarget` / party-target send | targets the selected pawn; server forms/extends the party |
| invite notify / list | s2c | `ClientPartyListTarget`, `Client_UpdateAcceptedListTarget(Level)` | pushes the member rows; `Level` width is native (FText?) — **open** |
| accept / refuse | c2s | native party-accept thunk | accept adds the member; refuse drops the pending invite |
| GM-made party | s2c | `MMOPlayerState_C.OnClinetSendGameMasterParty(TeamId:byte, TeamName:str, PartyFrame:TArray<MMOPartyFrame>)` | a byte team id + name + member frames |
| roll (shared loot) | c2s/s2c | `Server_PartyLeaderGetRoll` → a roll-result s2c | which s2c carries the roll is native — **open** |
| shared kills (exp) | — | **built (K231(4))**: party exp shared by level, no bonus | server-side rule; no new client record |
| party loot | s2c | `PartyLootNotification(Slot)` | `Slot` = box-vs-inventory slot (= the loot-box slot, `re-p11-017`) |
| leave | c2s | native leave thunk; `removeAllPartyTournement` (event tear-down) | server drops the member / disbands |
| assist target (helper) | s2c | leader's target → members as **s2c 0x08/0x07** (living target, leader only; `0x1456B6B80`/`0x1457C4AE0`) | Phase-6 party helper (G-P4-133) |

The member frame struct is `MMOPartyFrame` (SDK). The party roster the trade/versus windows
show is filled from `ClientPartyListTarget` → `PartyVsTradeTargetListAdd` (`re-c7` RE-C7-4).

**Open (native bodies, not BP):** the exact wire bytes + any result codes of invite/accept/
refuse/leave and the roll-result s2c are **native thunks on `MMO_Native_Player`** — the BP side
only names them and routes the UI. Their refusal/result codes are not decodable statically
(the trade-target native bodies are empty thunks in the client, `re-c7` RE-C7-6).

## Trade flow — done and cancelled (shapes + codes, OBSERVED from BP)

The normal player trade uses `TradeUI*`; the event trades use PvpTrade/PartyVsTrade/ClanPVP.
From `re-c7-event-trade-windows.md` (kismet-observed):

- **Open:** `MMOPlayerCharacter_C.OnExchangeAgreeTradeClinetSend(TargetTrader, TradeType,
  TargetEmptyInventorySlot, TargetWeight, TargetMaxWeight, SelfVerifyRank, TargetVerifyRank)`
  → switch `TradeType` (0 Normal→`TradeUIShowTrade`, 1 PvP, 2 Clan, 3 Party). Only the Normal
  branch consumes the weight/inventory-slot params.
- **Buttons → server RPCs (OBSERVED):**
  - OK: `PvpGoldChecker(ownGold,targetGold)` gate → **`ServerTradeDecide(byte TradeType, int
    PlayersCount)`**.
  - gold: `PvpGoldChecker(NewGold)` gate → **`ServerTradeGoldBluePrint(NewGold)`**.
  - item: **`MMO_Native_Player.ServerTradeItemBluePrint(DropTargetSlot.Index, Count)`**.
  - ready: **`ServerTradeReady(byte TradeType)`**.
  - **cancel / close: `ServerTradeCancel()`** — the "one cancelled" path.
- **Ready-check s2c (OBSERVED):** `OnReadyDecideClinetSend(Type:u8, TradeType:ETradeType)` +
  `OnReadyActivateClinetSend(TradeType)`. `Type` sub-codes (per-side UI state, not TradeStatus):
  **1 = own OK, 2 = partner OK, 3 = own Ready, 4 = partner Ready, 5 = enter ready-phase**
  (hide both OK, reveal both Ready unchecked). Activate sends the constant `5`.
- **Trade done:** both sides OK → server echoes `ReadyDecide`/`ReadyActivate` → both Ready →
  server commits (item/gold writeback). For the event trades, after both-ready the client
  shows `OnPvpWaitingUI(EventType:u8, iResultCode:i32)` ("Matching…"/"Preparing…" 120 s queue;
  escape → `Server_PvpEscape()`).

**`ETradeType`** = 0 Normal, 1 PvP, 2 PartyVsParty(Clan in widgets), 3 Party, 4 Dungeon
(never on the wire — `ClanDungeon` reuses kind 2). **`TradeStatus`** enum (incl. PVPREADY=5)
is the server-side status; the only client "result code" surface is `OnPvpWaitingUI.iResultCode`
(an int the queue screen shows) and the `Type` UI-state byte above.

## Verdict

**partly.** **Settled (OBSERVED from BP):** the whole **trade** shape — open record, every
button→RPC (`ServerTradeDecide`/`ServerTradeGoldBluePrint`/`ServerTradeItemBluePrint`/
`ServerTradeReady`/`ServerTradeCancel`), the ready-check s2c `OnReadyDecide/ActivateClinetSend`
with the `Type` 1–5 sub-codes, and the done vs cancelled paths; the party RPC **names/routing**
(invite/accept/refuse/leave/roll/loot) and the GM-party + party-list s2c shapes; the party-exp
rule is already built (K231(4)). **needs recording:** the native **byte layout + numeric result
codes** of the party invite/accept/refuse/leave and roll-result wire records (thunks on
`MMO_Native_Player`, empty in the client), the `Client_UpdateAcceptedListTarget.Level` field
width, and `OnPvpWaitingUI.iResultCode`'s value set — all server-authored and not in the BP.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
