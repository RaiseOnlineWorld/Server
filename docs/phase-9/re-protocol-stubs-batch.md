# Protocol stubs (implementation matrix) — client-side resolution (2026-12-25)

The implementation-matrix stub rows, resolved from the 17.0.0 catalog (`udp/rpcs/*.toml`,
`socketio/events.toml`) + SDK header. Params + direction + when-sent; where only the official server knows a
text/code it is flagged. No player data.

## subevent socket (lucky_draw / sub_event)  ✅ already catalogued
All in `socketio/events.toml` (request + reply keys present): **Server_LuckyDrawOpen / Server_LuckyDrawSession /
Server_LuckyDrawClose / Server_LuckyDrawCleanSession** (s2c, the server opens a lucky-draw session, pushes the
session state, closes and cleans it) and **Client_LuckyDrawInterplayResult / Client_LuckyDrawRollingResult /
Client_LuckyDrawResult** (s2c, the roll animation + the final result). Sub-event: **Server_SubEventAuth** →
**Client_SubEventAuthResult** (auth to enter a sub-event) + **Client_SubEventList** (the sub-event list). ⇒
resolved — the keys are the catalog params; sent during a lucky-draw session (open→roll→result→close) and on
sub-event entry. (Matches the social-sockets local-mode work.)

## rpc `ClientExternalBonusInfo` (s2c, ModularPlayerCharacter_C)
Param **`NewKingBonus` : struct `ExternalTitleBonuses`** — "ExternalTitleBonuses from king title", the national
stat-bonus set granted by holding the **King** title (the game state holds `KingNationalBonusesProtean` /
`KingNationalBonusesLunaskar` as `ExternalTitleBonusesWithCooldown`). ⇒ sent to clients when the king-title
national bonuses **change** (a new king is crowned, or the bonus set / its cooldown updates) so each player's
character applies the current king bonuses. Params resolved; the exact stat fields are the `ExternalTitleBonuses`
struct members (SDK).

## rpc `Client_ObjectEventLogMessage` (s2c, SocialSystemComponent_C)
Param **`errType` : enum `EObjectErrorMessageType`** — "why the player does not gather, or that it began or
ended". ⇒ a **gathering** status/error push: sent when a gather action **begins**, **ends**, or **fails**, with
`errType` giving the reason (e.g. tool/level/target conditions). Direction + param resolved; the enum's member
values are not in the SDK dump — the reason set is a follow-up (live `read_list_enums EObjectErrorMessageType`
or the gather code), not an official-only value.

## rpc `ServerSetSpectatorLocation` (c2s, MMOPlayerController_C)
Param **`NewLoc` : vector** — "spectator focal location (GetFocalLocation) — the PC spawn location until
possession". ⇒ the client reports its **spectator camera position** to the server **before it possesses its
pawn** (the pre-possession spectating state). The official server handling is the **engine-stock spectator**
path: it records the PC's spectator/focal location for replication & relevancy; no custom game reply. Resolved.

## nmt Failure / SecurityViolation / CloseReason
UE **NetConnection control messages**, engine-stock: **`NMT_Failure`** carries an error **string** the server
sends to reject a connection (version/auth/handshake failure) — the client shows it and disconnects. A
**security violation** (malformed/illegal control flow) makes the engine **close** the connection with an
**`ENetCloseResult`** code; **CloseReason** = that `ENetCloseResult` enum value. ⇒ the official server sends
`NMT_Failure` + a reason string on a rejected login/version mismatch, and closes with a security-violation
`ENetCloseResult` on a protocol breach. The exact strings/codes are **engine defaults** (ENetCloseResult enum),
not game-specific — a byte-exact string per case is official-server text (recording) where it is custom.

---
Rows resolved (params + direction + when-sent): subevent socket (lucky_draw/sub_event, catalogued);
ClientExternalBonusInfo {NewKingBonus: ExternalTitleBonuses} on king-bonus change; Client_ObjectEventLogMessage
{errType: EObjectErrorMessageType} on gather begin/end/fail (enum values = follow-up); ServerSetSpectatorLocation
{NewLoc: vector} = engine spectator pre-possession; nmt Failure(string)/SecurityViolation→ENetCloseResult
CloseReason = engine-stock. Evidence: catalog udp/rpcs + socketio/events.toml + SDK header. Game data only; no
player data, no network addresses, no keys.
