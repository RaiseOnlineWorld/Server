# U13 teleport-event + U16 pazarMessage socket.io shapes (2026-12-25)

LIVE-UNSERVED U13/U16. Resolved from the catalog `socketio/events.toml` + the 2026-12-06 official social
capture (clan/auction records). **The capture holds real player/clan/server values (PII) — only the JSON
*structure* is recorded here; no names, ids, or server names.** Field shapes only.

## U16 — `pazarMessage` (player-market list open/close)  ✅ resolved
**c2s request** (one event, three shapes): `{ MessageType:i32, PazarType?:i32, RightClickedPlayerId?:string|number, ZoneId?:i32 }`
- `MessageType` = what to do: **0 = close** (server sends no reply), **1 = open** (server replies).
- `PazarType` = which stall list is wanted (i32; the market category/tab). Optional on close.
- `RightClickedPlayerId` = the clicked character's id, only for the "player stall" type (open a specific
  player's stall). Optional.
- `ZoneId` = the zone the list is for. Optional.
Three observed shapes: MessageType alone; MessageType+PazarType+ZoneId; MessageType+PazarType+
RightClickedPlayerId+ZoneId.

**s2c reply** (to MessageType 1): same event name `pazarMessage`,
`{ data:[ { PlayerID:i32, ZoneID:i32, MerchantInfo:string, UnixTime:i32 } ], opType:"GetAllItems", PazarType:i32 }`
- `data` = one entry per open stall: the stall owner (`PlayerID`), its zone (`ZoneID`), the packed stall
  contents (`MerchantInfo` string), and when it opened (`UnixTime`). Empty list = no stalls.
- `opType` fixed `"GetAllItems"`; `PazarType` echoes the request's.
⇒ U16 fully RE'd (request MessageType/PazarType/RightClickedPlayerId/ZoneId; reply data[]/opType/PazarType). The
capture refined the per-stall reply fields (PlayerID/ZoneID/MerchantInfo/UnixTime) beyond the catalog's "empty
data" stub.

## U13 — `teleport-event` (cross-server / global teleport menu)  ✅ resolved from capture
**c2s request**: `{ action:string, self:string }` — observed `action:"servers", self:"gate"`.
- `action` = which teleport list: `"servers"` (the global server list) — the peer also noted `"globalmenu"`.
- `self` = the source/context, e.g. `"gate"` (requested from a teleport gate).
**s2c reply**: rides the generic `message` event: `{ type:"success", results:[…], event:"global-server", self:string }`
- `results` = the list of destinations/servers (empty in the capture = none available then); `event` tags the
  reply kind (`"global-server"` for the server list); `self` echoes the request's context.
⇒ U13 RE'd: `teleport-event {action, self}` → `message {type, results[], event, self}`. `action` selects the
list (servers / globalmenu); the reply is a `message` with `event:"global-server"` and a `results[]` array.

## Related events seen in the same capture (context)
- `get-server` (c2s `{}`) → the social handshake: `message {type:"success", event:"character",
  sub_type:"handshake_login", character:{…}, clan:{…}}` then `message {event:"server", server:…}`.
- `get-members` (c2s `{}`) — clan member list request (reply not in this capture).
- `shout-iteminfo` (s2c) `{ base_zoneid, item_num, player_name, proc_idx, room_type, shout_type, target_name,
  zone_id, zone_name }` — a server-wide item-shout broadcast.
- `lucky` / `lucky-message` — lucky-draw status (already catalogued).

## Still unresolved (need the client BP socket.io handlers — not in this capture)
U8 get-clan (self=dungeon), U9 get-clans (type=ranking), U10 guild-boss, U11 guild-boss-control, U12
party-seek (new), U14 item-recovery, U15 item-failed-pool — **not triggered in the 2026-12-06 capture**, so
their request keys + reply shapes must come from the client's socket.io emit/`on` handlers (the clan/party
WBP kismet). Deferred to a BP-decode pass (cue4parse `kismet` on the clan/party widgets).

---
Rows: U16 pazarMessage (request MessageType 0=close/1=open + PazarType/RightClickedPlayerId/ZoneId; reply
data[{PlayerID,ZoneID,MerchantInfo,UnixTime}]/opType="GetAllItems"/PazarType) + U13 teleport-event
({action,self}→message{type,results[],event:"global-server",self}) RE'd. U8-U12/U14/U15 need the client BP
handlers (not captured). Evidence: catalog socketio/events.toml + 2026-12-06 official social capture (structure
only). No player data (shapes only), no network addresses, no keys.
