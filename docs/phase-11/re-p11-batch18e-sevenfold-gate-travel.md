# BATCH18-E — Sevenfold gate: event-action/sevenfold/travel_request shape + reply

**Build:** 2026-12-23. **Method:** per-call BP-kismet parse of `WBP_SevenFoldGate`. No debugger.

## The request — `event-action`, no gate/slot carried
`WBP_SevenFoldGate` emits on the **clan** socket, event **`event-action`**, with `event_name:
"sevenfold"`:
- **`SevenFoldGateRequest`** (window open): `{ event_name:"sevenfold", action:"get_info" }`.
- **`SevenFoldTravelRequest`** (the `BTravelButton`): `{ event_name:"sevenfold", action:"travel_request" }`.

**The travel request carries no gate actor and no slot** — only `{event_name:"sevenfold",
action:"travel_request"}`. The player does not choose a gate/slot; the **server** picks the
destination (the player's faction's Sevenfold gate). So the client never sends a chosen gate id.

## What comes back
- **`get_info` reply** — a socket reply the window parses, keys: **`clanname`, `factionname`,
  `factioncolortag`, `firstinterval`, `secondinterval`, `thirdinterval`** (the gate's current holder
  clan/faction + its colour tag, and the three event time windows/phases the window displays).
- **`travel_request`** — the window parses **no** travel-specific socket reply (no `status`/`zone`/
  `result`/`message` key tied to it). So the client expects a **gate-style, server-driven zone
  change**: on success the server teleports the player (the same zone-change the physical gates do),
  not a reply the window reads. A refusal is **not** a travel-reply key here — it would arrive on the
  generic system-notice/chat channel (server-side), not as a field this window decodes.

## Answer
- Request: `event-action` `{event_name:"sevenfold", action:"get_info"}` (info) and
  `{event_name:"sevenfold", action:"travel_request"}` (travel). **No gate/slot in the request.**
- `get_info` → socket reply `{clanname, factionname, factioncolortag, firstinterval, secondinterval,
  thirdinterval}`.
- `travel_request` → **gate-style server zone change** (teleport), not a parsed socket reply; any
  refusal comes via the generic notice channel, not a travel-specific key.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
