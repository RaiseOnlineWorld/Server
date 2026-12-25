# Phase 6 — Friends, whispers, ranking (full per-record pass)

Static kismet. No PII.

## CORRECTION 2026-12-22 — there IS a friends list (earlier "no friends list" finding was WRONG)
An earlier pass missed the friend RPCs (they live on `SocialSystemNativeComponet`, not under a `Friend*` BP name) and the window (under `ClanPanel`). The client **does** have a persistent friends list:
- **Window:** `Blueprints/UserInterface/ClanPanel/friendPlayerInfo` + `friendPlayerInfoNames`, and `Butonlar/LabelButton_friend` (the social/clan panel's Friends tab).
- **c2s:** `Server_FriendAddRequest` (send a friend request), `Server_RefreshFriendListRequest` @0x145567D30 (refresh the list).
- **s2c:** `OnClient_FriendAddRequest` (an incoming request), `OnClient_FriendRequestSendStatus` (your request's status), `OnClient_UpdateFriendList` (the full/updated list push).
- **native/server:** `MMO_Native_Player.AddFriendArrayUser` @0x14497B650 / `DeleteFriendArrayUser` @0x14551CB80 (apply to the pawn's friend array); `GameManeger.friendInsert` @0x14557C140 / `friendDelete` @0x14550E010 / `friendGetData` @0x14557C030 / `NativeGameMode.FriendLoadTask` @0x1455211F0 (the DB-backed friend store). The catalog's ~11 friend/status rows are these.
- Flow: `Server_FriendAddRequest(target)` → server → `OnClient_FriendAddRequest` to the target + `OnClient_FriendRequestSendStatus` to the sender → on accept, both get `OnClient_UpdateFriendList`; the list persists server-side (`friendInsert`/`friendGetData`). So friends = a real feature (add/accept/list/delete), **separate from** the whisper/block path below.

## Whispers (PM) + block (`MMOPlayerController`)
- **`AllPlayerPm`** (E8) — the PM/whisper path (send/receive private messages); `UISetPmCaches` / `LocalUISetPmCaches` cache the PM targets for the UI. Whisper text rides the **chat Socket.IO** (the general chat channel, same as the social-records capture), not a dedicated TCP opcode.
- **Block:** `SetBlockCommand` (E391), `LocalBlockAll` (E192), `LocalCommandBlock` (E198); trade-block `SendServerTradeBLock` (`MMOPlayerCharacter` E175) / `LocalSendServerTradeBlock`. These toggle ignore/block lists (chat + trade requests).

## Player ranking
- `RankTableRequest` (`MMOPlayerController` E357) — requests the ranking table; `RankTable*` widgets display it (and `WBP_RAP`/ranking icons). Likely a socket/HTTP-backed leaderboard.

## Full per-record pass (2026-12-21)

### Whisper / chat — TWO transports

**(a) In-zone chat = TCP 0x27 `party_chat_clan` sub-ops** (catalog `catalog/tcp/opcodes/other.toml`, field-level):
- c2s: `chat_say_send`, `chat_yell_send`, `chat_general_send`, `chat_clan_send`, `chat_private_send(message:str, target_player_id:i32)` (= whisper; `ServerChatPrivateMessage`), `chat_gm_notice`. All strings are `u16-LE length + bytes, no NUL`.
- s2c: `chat_say_receive`, `chat_yell_receive`, `chat_general_receive(+channel_id:i32)`, `chat_clan_receive(+clan_id:i32)`, `chat_private_receive(+target_player_id:i32)`, `chat_gm_message_27/28`, and `chat_item_link` (the big one: item id/count/duration/rental/expiration/flag/type/chat_type + **4× `RuinSlotDetails` rune slots** packed 13 bytes each → this is also where the rune-socket wire layout is defined, cross-ref `re-sets-runes`). Every receive carries `sender_name`, `message_text`, `my_player_id`, `user_nation:u8` (1 Karus / 2 Elmorad → name colour).
- So **whisper = `chat_private_send`/`chat_private_receive` with `target_player_id`**.

**(b) Socket.IO chat service** (`captures/social-records-20261206/chat-*.jsonl`) — the global/cross-zone chat + block service, JSON keyed by an **`action`**:

| `action` | payload keys (non-PII) | meaning |
|---|---|---|
| `2` (×351) | `MessageType`, `PlayerId`, `PlayerNation`, `channelId`, `isGM` | normal channel chat |
| `1` | `IRP`, `MessageType`, `PlayerId`, `PlayerNation`, `channelId`, `isGM` | a chat variant (IRP flag) |
| `5`, `8` | same | other chat/channel types (GM/announce) |
| `unblock` | `action` | **unblock** a player on the chat service |
| (frame) | `clanID`, `zoneID` | clan/zone-scoped chat routing |

### Block — `MMOPlayerController` + chat service
- Chat/ignore block: `SetBlockCommand` (E391), `LocalBlockAll` (E192), `LocalCommandBlock` (E198) toggle the ignore list; the authoritative block record on the chat service is the **`pmBlock`** client event (`catalog/socketio/events.toml`, `chat_auction` service), with the `unblock` action seen in the capture. The block list persists **server-side on the chat service** (the client only toggles + renders).
- Trade block: `MMOPlayerCharacter.SendServerTradeBLock(isTradeBlock:bool)` — a boolean toggle that refuses incoming trade requests (c2s).

### Ranking — `RankTableRequest` (`MMOPlayerController` E357)
Requests the leaderboard; the `RankTable*`/`WBP_RAP` widgets render it. No TCP record and no dedicated BP param preamble → the response is **socket/HTTP-backed** (the RAP/ranking service), consistent with the KO-lineage web leaderboard. (No persistent friends list exists — the finding above stands.)

### Live / capture needs
- The chat-service `action` numeric → channel mapping to full detail (1 IRP / 2 normal / 5 / 8), and the exact **block** (not just `unblock`) frame + where the ignore list persists on the service.
- The `RankTableRequest` response payload (socket event or HTTP route + JSON).

## CORRECTION 2026-12-22 — ranking uses `Server_GetPlayerRanking` (a UE RPC), not socket/HTTP-only
- **c2s `Server_GetPlayerRanking`** @0x145567030 (`PlayerControllerNative`) → **s2c `Client_GetPlayerRanking`** @0x145513100 / `OnGetPlayerRanking`. The `RankTableRequest` (E357) BP routes to this RPC (it is the client's ranking fetch). So ranking is a **first-class UE RPC**, not just the web/RAP leaderboard.
- Ranking indices/icons: `NativePlayerState.GetPlayerRankingIndex` @0x145531D10, `PlayerNamePlate.GetPlayerPrimaryRankingIndex`/`GetPlayerSecondaryRankingIndex` + `SetIsShowPrimary/SecondaryRankingIcon` (the nameplate rank icons). Rewards: `MMOUtility.GetRankingRewardInfo` @0x145535F20, `ServerDataBase.LoadPlayerRankingRewardsTable` @0x1455429B0, `MMOGameState.GiveRankingReward` @0x14553E4E0 (a ranking-reward DataTable + grant). So ranking has **categories (primary/secondary) + a reward table**. (Moves to phase 7 per K207.) The response payload fields need a live `read_functions` / capture, but the carrier is `Server_GetPlayerRanking`/`Client_GetPlayerRanking`, not socket-only.

## P6-R5(b) — friend flow + UserStatus + block (static, 2026-12-22)
Real persistent friends on `SocialSystemComponent_C` (native `SocialSystemNativeComponet`; UI `ClanPanel/friendPlayerInfo` + `LabelButton_friend`). **c2s:** `Server_FriendAddRequest(TargetName)`, `Server_InsertFriendVerification`, `Server_RefreshFriendListRequest` @0x145567D30, `Server_RemoveFriend`, `Server_SetStatus(IsAway:bool)`, `Server_isOnline(Name, Message)` (unreliable). **s2c:** `Client_FriendAddRequestCall(TargetName)` (incoming request to target), `Client_FriendRequestSendStatus(TargetName, bStatus)` (sender's result), `OnClient_UpdateFriendList`, `OnClient_FriendAddRequest`. **DB/native:** `AddFriendArrayUser @0x14497B650`/`DeleteFriendArrayUser @0x14551CB80`; `GameManeger.friendInsert @0x14557C140`/`friendDelete @0x14550E010`/`friendGetData @0x14557C030`; `NativeGameMode.FriendLoadTask @0x1455211F0` (DB, loaded at login). Flow: `Server_FriendAddRequest` → `Client_FriendAddRequestCall` to target + `Client_FriendRequestSendStatus` to sender → on accept both get `OnClient_UpdateFriendList`.
**UserStatus disambiguation:** the enum `UserStatus{0 DOT,1 POISON,2 SPEED,3 BLIND,4 BLACK}` (+`UserStatusBehaviour{0 Cure,1 CureAll,2 CureType4,3 Inflict}`) is a **combat status-EFFECT** enum (s2c `ClinetSendUserStatusUpdate`/TCP `OnClinetSendUserStatusUpdate(character_id, type, behaviour)`) — **NOT online/offline/busy presence.** Friend presence = **`Server_SetStatus(IsAway:bool)`** (single away/busy bool) + `Server_isOnline(Name)` + chat-socket presence; no 3-state presence enum (push payload needs a capture).
**Block:** whisper/ignore = the chat Socket.IO **`pmBlock`** client event (actions `unblock`/`{}`) — **client-owned**, service keeps only last-sent, enforces nothing (engine `APlayerController.ServerBlockPlayer` exists but is UNUSED by Rise). Trade block = c2s `MMOPlayerCharacter.SendServerTradeBLock(isTradeBlock:bool)`.

## What the client really sends: the clan socket (Phase 6 Task 14, 2026-12-22)

Read from the cooked Blueprints of the build of 2026-12-04: `KarakterMenusuUI`, `Clan_ToolTip`, `dialog`, `MMOPlayerController.ClanGenericEvent`, `SocialSystemComponent`. Names of functions, keys and texts only; no recorded value was used. This closes the friend half of P6-R5 and **corrects the RPC flow above**.

**Every friend action is the event `friends` on the clan socket.** All values are strings.

| Sender (function) | Payload | When |
|---|---|---|
| `KarakterMenusuUI.FuncListFriendsEmit` | `{action: "list"}` | the friends tab opens, after an invitation, and on `friendlist_changed` |
| `KarakterMenusuUI.FuncAddFriend` | `{action: "invite", name}` | the name typed or the player targeted |
| `dialog.friendInviteAcceptButton` | `{action: "accept", hash}` | "Okey" in the invitation; `hash` is copied from the invitation |
| `KarakterMenusuUI.FundFriendDelete`, `Clan_ToolTip.FuncFriendsDeleteEmit` | `{action: "delete", id}` | `id` is the `id` of the entry in `results` |

"Cancel" in the invitation sends nothing. There is no message for a refusal.

**What the client reads** (`message`, by its key `event`):

| `event` | Keys read | Effect |
|---|---|---|
| `friends`, no `sub_type` | `results[]`: `target_character_id`, `name`, `level`, `class`, `is_online` (1 = online), `id` | the list is cleared and built again; a message without `results` leaves it empty |
| `friends`, `sub_type` = `friendlist_changed` | none | the client asks for the list again: **this is how a friend's coming and going, an acceptance and a removal reach the window** |
| `friend` | `name`, `hash` (by the dialog) | the dialog "{name} invited you to friend"; not shown when `name` is on the client's own block list or friend requests are switched off (`IsFriendBlock`) |
| any | `message`, when it is not empty | shown as a line with `type` as its title |

- The window has no place: it writes an empty zone name and "not in a party" into every entry (`iFriendZone` holds `id`).
- The block list, `IsFriendBlock`, `PartyBlock` and the rest of `SetBlockCommand` stay in the client. Only the trade block is told to the server (`SendServerTradeBLock`).

**The RPCs.** No asset names `Server_FriendAddRequest`, `Server_InsertFriendVerification`, `Server_RefreshFriendListRequest` or `Server_RemoveFriend`: this build never sends them. Their answers (`Client_FriendAddRequest`, `Client_FriendAddRequestCall`, `Client_FriendRequestSendStatus`, `Client_UpdateFriendList`) still have handlers, but the socket carries the same.

**`Server_SetStatus(IsAway)`** is live: the chat command `Away` sends the opposite of the replicated `IsAway`. Without the property coming back the command could never switch it off.

**`Server_isOnline(Name, Message, PlayerID)`** is live too and is **not** about friends: the command that opens a whisper window (`OnCommand Pm`) sends it when it knows a player id. The official body calls `Server Command Pm`, which answers `Client_CommandPm(ID, PlayerName, false, Message, 0)`; the client opens the window for an `ID` above −1 and writes "Player Not Online" for −1. It belongs to the whispers (Task 5).

**The other two parameters of `Client_CommandPm`** (`ChatHUDLayout.NewPmWindow`, same build): `isNation` is a flag of the whisper window beside `isMyParty`, `isMyFriend` and `isMyClan`, `VerifyRank` the verification badge the chat lines have too. The official body (`Server Command Pm`) always sends false and 0. Implemented in Phase 6 Task 5; our server sends the name it knows for the id, not the one the client sent.
