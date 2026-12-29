# The event trade windows (K398 (4))

K398 (4) (2026-12-28) has the event trade windows built now: the stake windows of the 1vs1 PvP (`ETradeType::PvP` 1,
widget `PvpTrade_C`), the clan PvP (`Clan` 2, `ClanPVP_C`) and the party-versus fight (`Party` 3, `PartyVsTrade_C`).
This replaces K384 (4)'s refusal of `ServerTradeReady`. The client side is read from the 17.0.1 bytecode in
[re-c7-event-trade-windows.md](re-c7-event-trade-windows.md) (RE-C7-1 .. 7, the RE peer, 2026-12-28), which also
corrects the matrix's "native, open" reading of `ReadyActivateClinetSend` and `ReadyDecideClinetSend`. Code:
`ro_game::trade::event` (the rules per kind), `ro_game::instance::trade` (the same machine as the player trade).

## The flow

| Step | Client (RE-C7) | Server |
|---|---|---|
| request | `SendServerTradeTarget(target, kind)`; the client gates kind 1 with the native `canUse1v1Request`: `CurrentRomType == RoomType::None` and two native flags clear (RE-C7-6, `re-r16-p9008-c7-6-native.md`) | the player trade's checks; a 1vs1 only in a zone of no room (`RoomType::None`; the two flags are the open request or trade and the duel the server refuses anyway); a Clan window needs two clan leaders of two clans, a Party window two party leaders of two parties (`guessed`); kind 4 is refused (it never reaches the wire, RE-C7-7) |
| question | `TradeKabulPencere(asker, kind)` | sent with the kind |
| window | `ExchangeAgreeTradeClinetSend(partner, kind, …)` opens `PvpTrade_C` / `ClanPVP_C` / `PartyVsTrade_C` with both OK buttons shown and both Ready boxes hidden (RE-C7-4) | sent with the kind to both |
| stakes | gold: `ServerTradeGoldBluePrint`; items: PvP and Party windows only, the clan window has no item grid (RE-C7-3) | held in memory as in the player trade; an item offer in a clan window is refused; nothing is written |
| OK | `ServerTradeDecide(kind, PlayersCount)` after the client's `PvpGoldChecker` | each side hears `ReadyDecideClinetSend(1, kind)` for its own OK and `(2, kind)` for the partner's (RE-C7-1); the party window checks no party size (`guessed`) |
| both OK | `ReadyActivateClinetSend(kind)` hides the OK buttons and shows the Ready boxes (RE-C7-2) | sent to both once both gave their OK (the waiting for both is `guessed`); no Exchange |
| Ready | `ServerTradeReady(kind)` (shown only after the step above) | counts once both OKs are in; each side hears `ReadyDecideClinetSend(3, kind)` for its own Ready and `(4, kind)` for the partner's; a second press changes nothing |
| both Ready | the client's next screen is the 120 s "Matching…" window `PvpWaitingUI` (RE-C7-5) | **not built**: the move into the fight's room (room, zone, team, who wins the stake) is native and open (RE-C7-5) |
| end | `ServerTradeCancel`, `OnExchangeCancelClinetSend` | the player trade's ends (cancel, death, leave, distance, zone change): every offer goes back (`ClinetTradeItemlerVerildi(IsBack)`) |

Nothing of a stake leaves a bag. A stake that moves to a winner needs the fight (RE-C7-5) and the stake table of
Phase 7 Task 14b (P18 `game.event_stake`, container 102), a proposal that needs the user's yes before it is built.

**The clan dungeon window** (`ClanDungeon_C`) is no trade window: `Client_AtanPlayerNotify` opens it as the
assembly of a clan group dungeon, and its Ready button sends `ServerTradeReady(2)` without a decide (RE-C7-7).
Without an open clan window that request is ignored; the clan dungeon assembly is a system of its own.

## Still open

- RE-C7-5: the move of both ready sides into the fight's room (native; Ghidra or live).
- The party window's size check (`PlayersCount` against the party-versus count of the official server half).
