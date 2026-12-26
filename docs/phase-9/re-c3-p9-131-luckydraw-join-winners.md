# C-3 / P9-131 — lucky-draw `join` and `winners` socket field names/types (2026-12-25)

Client handlers for the lucky-draw `join` request and `winners` reply, from the LuckyDraw
WBP Kismet (cue4parse), tracing the per-emit `SetField` chain and the reply `GetField`
chain ([[socketio-trace-setfield-chain]]). The transport is the **clan socket's `lucky`
client event** (catalog `socketio/events.toml`: the clan socket carries clan data + the
lucky draw; `lucky` is a client event, `lucky-message` the server event), with `join` /
`winners` as the sub-action and the reply shape. No player data (structure only; `name` is
a reply key).

## join — the request (WBP_LuckyDraw_Wnd_Details.FuncLuckyJoinEmit)

Emits event **`lucky`** with the `SetField` chain:

| key | type | meaning |
|---|---|---|
| `action` | string = `"join"` | the sub-action |
| `id` | string | the lucky-draw id being joined |
| `items` | array (`SetArrayField`) | the items the player deposits to enter the draw |

So the join request is `lucky {action:"join", id:<draw id>, items:[<deposited items>]}`.
(The draw is deposit-based: you enter by staking `items`.)

## winners — the reply (WBP_LuckyDraw_Wnd_RollResult ubergraph)

The reply parsed for the winners/roll result carries a **`winnersData`** object array
(`GetObjectArrayField "winnersData"`), each entry:

| key | getter / type | meaning |
|---|---|---|
| `name` | `GetStringField` → string | the winner's character name |
| `deposit` | `GetNumberField` → number | that winner's deposited amount/stake |
| `rewards` | `GetObjectArrayField` → array | the items/rewards that winner received |

So the winners reply shape is
`{ winnersData: [ { name: string, deposit: number, rewards: [ … ] } ] }`
(the top-level `winners` key binds this result). Each row pairs a winner with their stake
and their won rewards — the roll-result window renders one row per `winnersData` entry.

## Notes

- `join` and `winners` ride the single clan-socket `lucky` event (request `action` field
  selects the operation; the reply carries `winnersData`). This matches the catalog's
  "clan socket … lucky draw list" note.
- The `deposit` number lets the UI show each winner's stake next to their rewards (a
  deposit/pot-style draw).

**Method:** cue4parse Kismet of the LuckyDraw WBPs; per-emit `SetField` chain for the
request, ubergraph `GetField` chain for the reply. No player data, no addresses, no keys.
