# Phase 6 — Clan (full per-record pass)

Static kismet. **Transport split:** clan **membership** uses TCP UE-RPCs; everything else (roster, chat, notice, bonuses, cape/skin, shouts) rides the **`SocketIOClient_Clan` Socket.IO** channel. No PII.

## TCP UE-RPCs (`MMOPlayerCharacter`)
| Record | Dir | Use |
|---|---|---|
| `Server_InviteClanMember` (E180) | c2s Server Reliable | invite a player to the clan |
| `Server_ClanInviteAccepted` (E177) / `Server_ClanInviteRejected` (E178) | c2s Server Reliable | the invitee's answer |
| `Server_ClanMemberRemoved` (E179) | c2s Server Reliable | kick / leave |
| `Client_ClanInvite` (E24) | s2c Client Reliable | the invite popup to the invitee |

## Socket.IO (`SocketIOClient_Clan`, controller)
- **`ClanGenericEvent`** (E69, ~39k mem) — the big clan event router: dispatches the server's clan socket messages (creation, grades, assistants, donation, notice, bonuses, name change, applications). Sub-events keyed by a string field (same pattern as `ItemGenericEvent`'s `item-recovery`).
- `ClanMessageChat` (clan chat), `ClanUpdateDescription` (notice/description), `ShoutItemInfoClanSocket` / `ShoutMonsterSpawnInfoClanSocket` (clan shouts for rare item / boss spawn).
- Interfaces: `RecvAllClansInterface` / `RecvAllClansUpdateInterface` / `RecvAllClansMembersUpdateInterface` (roster lists/updates), `UpdateClansSkinInterface`, `GetsClanCapeAllInterface` / `…Calback` (clan cape/skin).
- Socket lifecycle via the `SocketIOClient_Clan` open/close/event bound-events in the controller.

## Full per-record pass (2026-12-21)

**Two transports, confirmed:** clan **membership** (create/join/leave/kick/leader/assistant/donate/invite) is the **TCP 0x27 `party_chat_clan` sub-opcodes**, fully decoded in `catalog/tcp/opcodes/other.toml`; everything else (roster lists, chat, notice, bonuses, cape/skin, shouts, lucky-draw) rides the **`SocketIOClient_Clan`** JSON channel. The BP `Server_*Clan*` RPCs (above) are the client entry points that the native layer serialises as these 0x27 clan sub-ops.

### Clan membership — TCP 0x27 sub-ops (catalog, field-level)

| Sub-op | Dir | Fields | Native struct |
|---|---|---|---|
| `clan_create` | c2s | `new_clan_name:str`, `motd:str` | `ServerCreateClan.NewClanName/MOTD` |
| `clan_disband` | c2s | — | — |
| `clan_leave` | c2s | — | — |
| `clan_change_leader` | c2s | `new_leader_id:i32` | `ServerChangeClanLeader.newLeaderID` |
| `clan_invite` | c2s | `target_player_id:i32` | `ServerInviteClan.targetPlayerID` (BP `Server_InviteClanMember(TargetId)`) |
| `clan_invite_accept` | c2s | `leader_player_id:i32`, `leader_session_id:i32` | `ServerAcceptClan` (BP `Server_ClanInviteAccepted`) |
| `clan_invite_decline` | c2s | `leader_player_id:i32`, `leader_session_id:i32` | `ServerDeclineClan` (BP `Server_ClanInviteRejected`) |
| `clan_kick_member` | c2s | `target_player_name:str` | `ServerKickClan.TargetPlayerName` (BP `Server_ClanMemberRemoved`) |
| `clan_set_assistant` | c2s | `is_remove:bool8`, `target_player_name:str` | `ServerAsistClan` (promote/revoke assistant) |
| `clan_donate_np` | c2s | `donate_np:i32` | `ServerDonateClan.donateNp` (national points) |
| `clan_membership_set` | s2c | `actor_id:u64`, `clan_id:i32`, `clan_authority:u8` (ECLANYETKI), `clan_name:str`, `pending_guild_invite_id:i32`, `pending_guild_invite_player_id:i32`, `pending_guild_invite_player_ses_id:i32`, `player_clan_grade:u8`, `player_cape_skin_id:u8`, `clan_alliance_id:i32` | sets the whole clan block on a PlayerState (`ClanID` @0xFFC, `PlayerClanId` @0x364, `ClanYetki` @0x38D, `ClanName` @0x390, alliance @0x368 …) — **this is the invite-popup source** (`pending_guild_invite_*`) and the accept result |

**So the accept result rides the s2c `clan_membership_set` (the pending-invite fields), not the socket.** Client-side invite popup = `Client_ClanInvite(ClanAtanPlayerId, ClanAtanPlayerName)` fed from those pending fields. **Client checks:** leader-only for disband/kick/change-leader/assistant; grade/authority (`ECLANYETKI`) gates donate/invite.

### Clan Socket.IO (`SocketIOClient_Clan`) — event table (from the `social-records` capture)

Frames are JSON keyed by an **`event`** string. Observed events + non-PII payload keys (`captures/social-records-20261206/clan-*.jsonl`):

| `event` | payload keys (non-PII) | meaning |
|---|---|---|
| `server` / `servers` / `global-server` | `self`, `type`, `action` | the clan/global server list + self registration |
| `get-members` | `self`, `type` | roster request/response (→ `RecvAllClansMembersUpdateInterface`) |
| `list` / `detail` / `participants` / `joined` | `action`, `status`, `id` | clan list / one clan's detail / event participants / join ack |
| `character` | `clan`, `sub_type`, `type` | a clan character update (grade/role) |
| `buffs` | `self` | clan buff state |
| `lucky` | `action`, `active_lucky_id`, `current_joiner`, `max_joiner`, `total_ticket` | clan lucky-draw room state |
| `lucky-message` | `action`, `lucky_status`, `notify_type`, `notify_value`, `server` | lucky-draw notifications |
| (shout frame) | `shout_type`, `target_name`, `item_num`, `zone_id`/`zone_name`, `dir`, `ts`, `sid`, `proc_idx`, `room_type` | the clan shouts (`ShoutItemInfoClanSocket` rare item / `ShoutMonsterSpawnInfoClanSocket` boss spawn) |

`ClanGenericEvent` (E69) is the router that dispatches these by the `event` string; `ClanMessageChat`/`ClanUpdateDescription` carry chat + notice. The capture is a short slice (mostly a running lucky-draw), so creation/grade-change/donate/notice/bonus/name-change/application sub-events are the same channel but not all present in this slice.

**Authoritative clan service vocabulary** (`catalog/socketio/events.toml`, service `clan` on `clan.riseonlineworld.com`, port announced in TCP 0x35; auth keys `character_id` + `session_key` + `zone_number`/`isGlobal`/`lang`; handshake `message`/`handshake_login` after connect):
- client→server: `get-server`, `get-members`, `buffs`, `teleport-event`, `lucky`, `message`.
- server→client: `message`, `lucky-message`, `shout-iteminfo`, `notice-message`.
Per the catalog note, the sub-event payloads were **never captured (K93) → modeled/guessed** (field names, not golden values).

### Live / capture needs
- The remaining `ClanGenericEvent` sub-events not in this capture slice (creation / grade-change / donate-ack / notice / bonus / name-change / application) + their payloads — a clan-ops capture.
- Clan DB tables (grades, donation ledger, bonuses) are server-side.

## #7 clan `message` sub-events — router → window map (static, 2026-12-22)
The clan socket (`SocketIOClient_Clan`) binds these generic events (from `ExecuteUbergraph_MMOPlayerController`): **`message`** (the clan state push), plus `lucky-message`, `spin-message`, `party-message`, `notice-message`, `item-recovery` (shared clan/chat socket; the non-clan ones feed daily/party/notice, see re-daily/re-party). The clan **`message`** is routed by `ClanGenericEvent` (its inner `MessageType`) to these clan windows — so the sub-event set is:
- **ClanCreate** (creation), **ClanDonate** (donate; + `DonateComplateUpdateText`, `ClanDonateInitializeResourcesLog` = donate-ack/resource log), **Buildings** (clan buildings/upgrades — the biggest branch, 5 refs), **ClanRequestList** / **ClanRequestStatus** (join applications + their status), **ClanOverview**, **ClanInfo**, **ClanName** (name-change), **ClanRankings** (clan ranking).
So creation / grade / donate-ack / notice / bonus(buildings) / name-change / application are all `MessageType` branches of the one `message` event → the listed windows. **Payloads per `MessageType` stay capture-only (K93)** — the `message` JSON shape (character+clan, 43 clan keys) is in `catalog/socketio/events.toml`; the per-sub-event field sets need a clan-ops capture. (Static part = this router map; done.)

## Alliance (clan alliance + war zones) — #19 (static, 2026-12-22)
The coverage scan flags "alliance NOT IN THE ROADMAP and has no catalog record" — but the client has alliance machinery (clan-adjacent; the war side is phase 7):
- **`NativePlayerState.UpdateClanAlliance`** @0x145576B70 — set/update a character's clan **alliance** membership (which alliance the clan belongs to; drives friend/foe + chat scope). `NativeGameMode.AllianceStatusChange` @0x14497B650 — an alliance-status change broadcast.
- **`MMOGameState.OnRep_HearthOfCrystalOwnerAllianceChange`** @0x142B92E80 — the **Hearth/Heart of Crystal** (castle objective) owner-alliance changed (replicated game-state) — i.e. which alliance holds the castle. (Ties to Castle Defence War, `re-pvp`.)
- **`AntiAllianceArea`** (a world actor): `RefreshArea`/`ScanAreaCounter` @0x14555C380 / `GetDeadCount` @0x145527D90 / `MonsterStatusChange` @0x14554E530 / `SendLogMessageInAreaPlayers` @0x14555DF30 — a PvP **"anti-alliance" zone** that counts players/kills of the opposing alliance in an area (a war/contested-zone mechanic; cross-ref `re-pvp` castle war). 
- There is **no dedicated alliance Socket.IO/TCP record** — alliance membership rides the clan state (`UpdateClanAlliance` on the PlayerState) and the game-state replication (`OnRep_HearthOfCrystalOwnerAllianceChange`); alliance chat is G-P6-09 (the 0x27 clan-chat channel scoped by alliance). So alliance = a clan-membership attribute + war-zone actors, not a separate service. Server part: track clan→alliance, replicate the castle owner-alliance, and run the `AntiAllianceArea` counters during a war.

## P6-R1 — chat identity & transport (static, 2026-12-22)
**All chat rides Socket.IO `chatMessage`, routed by wire `MessageType` — NOT zone-TCP 0x27** (the 0x27 chat sub-ops are catalogued but never observed/used; R-08). c2s `chatMessage {MessageType, Message, [IRP], [RMP]}`; s2c `chatMessage {PlayerId, PlayerName, PlayerNation, channelId, isGM(=authority==0), MessageType, Message, address}` (identity filled server-side, never trusted from client). MessageType: **1 Say** (IRP=recipient char-id list), **2 Yell** (zone), **3 Emote** (log-only), **4 Party** (membership-routed, no IRP), **5 Clan** (channelId=clan id), **6 Whisper/PM** (RMP=recipient player id + sender echo), **7 Reply** (log-only), **8 Global**, **12 Alliance** (membership-routed). (The BP `Server_CreatePrivateMessage`/`Server_EmoteMessage` → `Client_ReceivePMMessage`/`Client_ReceiveNetworkMessage` are the in-client message constructors; delivery still rides the `chatMessage` event.)
**Identity binding:** the chat socket carries **no identity** — its handshake has only opaque per-connect nonces `GUID`(32hex)/`RND`(int)/`TKN`(32hex) = `GenerateHash(UtcNow+UnixTS+LocalMyrand+ProtectionHashRand)` (anti-replay, not server-recomputable), and it announces itself with **`ClientRegistration {clanID, zoneID}`** (no reply). `RegGuidGate` (MMOInstance) only pre-registers the client's `getGUID()` with a **local companion at 127.0.0.1:8888** — that GUID is in NO zone-TCP/chat/social payload (G-P6-08). So the server binds the chat socket by **address → the authenticated clan socket** (whose handshake query carries `character_id` + `session_key` + `zone_number`, server replies `handshake_login`), plus numeric `PlayerId` + per-session token `md5(UserId+CharId+SecretKey)`; `pazarItems {character_id, session_key, hash}` authenticates the auction side. (One-shared-address housemate race = K128 production blocker.)

## P6-R2 — clan socket events + bank withdraw/disband (static, 2026-12-22)
**Hub = `ClanSubSystem` (`Blueprints/UserInterface/Emre/GameRAP/ClanSubSystem`)** holding `SocketIOClient_Clan` (clan websocket). c2s emit vocabulary: `get-clan {id, hash}` (hash = `GetMD5Sum` over the clan id with a **client-embedded secret key** — the literal key is in ClanSubSystem's bytecode; elided here), `join-clan {id}`, `get-members`/`get-requests {}`, `invite`, `update-member {character_id, role}`, `quit-clan {}` (=leave) / `{type:'kick', character_id}` (=kick), `building {}` / `building-upgrade {id}`, `get-clan-balances {type:'building'}`, `deposit {type, value, quantity}` (INTO clan), `get-warehouse {action:'list'}`, `store {action:'history', page}`, `buffs {action:'active', buff}`, `lucky {action}`, `party-seek {action, type, id}`, `nation-change {action:'price'}`, `kingdom {action}`, `alliance {action:'quit'|'remove', clan_id}`. s2c: **`message`** (the big clan-state push, fanned by `ClanGenericEvent` on an inner **MessageType** string to windows ClanCreate/ClanDonate/Buildings/ClanRequestList/Status/Overview/Info/Name/Rankings — per-MessageType payload sets **uncaptured, modeled/guessed, K93**), plus `lucky-message`, `shout-iteminfo`, `notice-message {type:'notice', message, event, position}` (banner; 1=top). **No distinct error event** (status is the `type`/`status` string in `message`; hard error form uncaptured).
**Clan membership also has a native TCP 0x27 `party_chat_clan` path:** `clan_create {new_clan_name, motd}`, `clan_disband {}`, `clan_leave {}`, `clan_change_leader {new_leader_id}`, `clan_invite/accept/decline`, `clan_kick_member {name}`, `clan_set_assistant {is_remove, name}`, `clan_donate_np {donate_np}`; s2c `clan_membership_set` (whole clan block incl. `pending_guild_invite_*` = invite-popup source, `clan_alliance_id`).
**Prices:** **cape/skin price = client DATA** (`SkinSystem/CloakSkins/DT_CloakSkinBonusTable`, 87 rows: grade/price/pay-type/class-bonuses — client prices locally, server re-checks); **building cost = SERVER-SIDE** (`DataTables/Clan/Building/DT_ClanBuildingInfo`, 227 rows, has buildings+levels+prereqs but **NO costs**).
**Alliance limits:** alliance rides the clan state (`UpdateClanAlliance` @0x145576B70 native + `OnRep_HearthOfCrystalOwnerAllianceChange`); **no alliance member/count cap in the client** → server-side.
**Bank withdraw (peer addition):** **gold/National-Points are DEPOSIT-ONLY** — `deposit` (socket) + TCP `clan_donate_np`/`ServerDonateClan.donateNp`; **no `withdraw` socket event, no withdraw TCP sub-op** for gold/NP; `get-clan-balances` only READS. **Items ARE two-way** (`ClanManage` tabs "Clan Bank/Warehouse - Deposit/Withdraw Items" via `warehouse_slot` + `store`/`deposit`/`get-warehouse`). A separate **PvP** gold pot `ClanPvp/ClanGoldWD` ("Clan Gold WithDraw" → `PvpGoldChecker(amount)`) is NOT the donation bank.
**Disband with money left (peer addition):** disband = TCP 0x27 **`clan_disband` with NO fields**; UI "Disband Clan" button. **No client-side "money left in bank" warning string exists** — no bank-balance check before disband; any leftover-balance refusal/forfeit is **server-side** (client sends the field-less disband and reacts to the returned `message`/`notice-message`). Consistent with the one-way bank (gold/NP can't be withdrawn, so only the server can enforce/forfeit a leftover).

## P6-R3 — clan rights / roles / create / ClanFlag (static, 2026-12-22)
**Assistant role = DB `5`.** Two representations: (A) the **wire/DB `role`** in the clan Socket.IO roster JSON (`ClanOverview` parses `GetNumberField('role')`): **50 = Leader, 5 = Assistant, 0/else = Member**; the client collapses it to (B) **`ECLANYETKI`** {Leader 0, Assistant 1, Member 2, NONE 3 (clanless), MAX 4} on `NativePlayerState.ClanYetki @0x38D` (wire `clan_authority`, TCP 0x27 `clan_membership_set`). Separate byte `PlayerClanGrade @0x389` = the clan's grade (0=clanless), NOT the member role. Leader bool `isPlayerClanLeader @0x38C`.
**Rights (client gating thin; server authoritative):** Invite is **LEADER-ONLY** (`Server_InviteClanMember` body opens with `popIfNot isPlayerClanLeader`, offset 0xEFD3 — supersedes the earlier "authority gates invite"). Member menu `Clan_ToolTip` exposes **ClanLeader** (change leader), **ClanAssist** (appoint/revoke assistant; label toggles "Appoint As Assistant"/"Appoint As Member" by target's current ClanYetki), **KickClan** — shown when UI `Type==1`. TCP 0x27 leader-only ops: `clan_disband`, `clan_change_leader`, `clan_kick_member`, `clan_set_assistant(is_remove:bool, name)`; lower-priv: `clan_donate_np`, `clan_invite`; any-member: `clan_leave`. The exact extra rights of an Assistant vs Member are **server-side** (no client rights table) → needs a capture.
**Clan-create = Socket.IO `create-clan`** (NOT TCP `clan_create`): `ClanCreate.CreateClanEmitServer` emits `SocketIOClient_Clan.Emit('create-clan', {name, symbol(emblem index), description(motd), application_type(join policy combo), min_point, min_level})`. The native TCP `clan_create`→`ServerCreateClan(name, motd)` exists but is **legacy/unused by the client UI** (richer socket payload is authoritative).
**`ClanFlag` = `EClanTypeFlag` accreditation TIER (ordinal, not a bitmask):** 0 None, 1 Training, 2 Promoted, 3 Accredited5, 4 Accredited4, 5 Accredited3, 6 Accredited2, 7 Accredited1, 8 Royal5, 9 Royal4, 10 Royal3, 11 Royal2, 12 Royal1, 13 _MAX. Flows as a plain param via `CLanMembersUpdate(..., ClanFlag)` from s2c `ServerGetGuildMemberInfo → ClanObject.GetClanSendClinetInfo → ClinetGetGuildMemberInfo(members, point, found, flag)`; carried, not branched on in the widgets. The field↔enum binding is **G-P6-03 (meaning flagged unknown)** → EClanTypeFlag is the strongest fit but byte-confirmation needs a capture.

## P6-R1 refinement — `generateToken` vs `generateHash` (static, 2026-12-22; answers the chat-identity question)
Read both functions in `MMOInstance` (`Blueprints/GameModes/MMOInstance`). **Two different things; the earlier P6-R1 note conflated them.**

- **`generateToken(userName, userId, CharacterID) → output`** builds a **server-recomputable per-character token**:
  - both present (userName empty, CharacterID>0): `output = MD5( str(userId) + str(CharacterID) + SecretKey )`.
  - userName non-empty: `MD5( userName + SecretKey )`.
  - else: `MD5( str(userId) + SecretKey )`.
  - **`SecretKey` is a HARDCODED CLIENT CONSTANT** (a 28-char literal compiled into the Blueprint — **treated as a secret, value kept out of this doc**, like the PAK AES key / pre-login salt). It is **NOT** a value the server hands the client at login/characters. So `md5(UserId+CharId+SecretKey)` is **recomputable by anyone who knows that constant** — which our server can, since the constant is in the client binary.
- **`generateHash(input) → output`** is a SEPARATE **anti-replay / protection hash**, not an identity: `rand = UnixTS(UtcNow) + ProtectionHashRand(++counter)`; `output = MD5(str(rand)+SALT) + str(rand) + MD5(input+SALT)` with a **different hardcoded SALT constant** (also redacted). Time-varying ⇒ **not server-recomputable** — this is what feeds the per-connect `GUID`/`RND`/`TKN` nonces (so those are anti-replay, as the original note said).

**So the chat socket does have a recomputable identity available** — `generateToken` = `md5(userId+charId+SecretKey)` with a known constant — even though the handshake's `GUID/RND/TKN` nonces (from `generateHash`) are not. (The exact handshake field that carries the `generateToken` output is built in the login/HTTP-connect flow, not in the controller/instance ubergraphs — it lands in the HTTP `Authorization` header set in `MMOInstance` (`SetHeader('Authorization', HeaderToken)`); confirming it is the `TKN` query field vs the HTTP header is the one remaining trace, flagged.)

**Answer for the K128 shared-address blocker:** our chat server can distinguish two characters behind one IP by requiring, on the chat handshake / `ClientRegistration`, the pair **(character_id, token=md5(userId+charId+SecretKey))** and **recomputing the token with the same hardcoded SecretKey** (which we hold from the client), instead of binding the chat socket by address→clan-socket. The authenticated clan socket already carries `character_id + session_key + zone_number` per connection, so the identity exists per-socket; the fix is to carry/verify it on the chat side too. (Our server must embed the same SecretKey constant — keep it out of any public doc/commit.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## P6-R1 follow-up — which handshake field carries `generateToken` (static, 2026-12-22)
The socket `.Connect` (with its auth query) is **not a Blueprint node** in `MMOPlayerController`/`MMOInstance` — the `SocketIOClient_*` components are connected via a native call with the query built from the HTTP login/`/servers` result, so the exact field assignment is not in the BP ubergraphs. From the captured auth payloads + the two hash functions, the mapping is:
- **`generateToken`** = `MD5(str(userId)+str(charId)+SecretKey)`, SecretKey a client constant → a **32-hex, server-recomputable** value. Best-matched to the **`hash`** field seen in the auction handshake **`pazarItems {character_id, hash, session_key}`** (a 32-hex md5), and to the chat/clan handshake **`TKN`** (32-hex) **if** TKN is the token rather than the anti-replay nonce.
- **`session_key`** = a **server-issued** session token (from HTTP login; opaque, not recomputable) — this is the primary per-connection credential the social services already key on (`character_id + session_key + zone_number` on the clan handshake).
- **`GUID`(32hex)/`RND`(int)** and possibly `TKN` = the **`generateHash`** anti-replay nonces (time-based, not recomputable).
**So:** the recomputable identity token (`generateToken`) travels as the **`hash`** field (auction) and is the candidate for the chat/clan **`TKN`**; `session_key` is the server-issued key. **To pin whether the chat handshake's `TKN` is `generateToken` (recomputable → solves K128) or `generateHash` (anti-replay)** needs the native socket-connect/auth-build (not a BP node) — flagged. Either way the K128 fix holds: require `character_id` + the recomputable `hash`=`md5(userId+charId+SecretKey)` on the chat side and verify it with the same constant. (Secret constant kept out of the repo.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## R2 (partial) — clan `message` event shapes from the 89 captured events (2026-12-22)
Mined all 89 clan-socket `message` events. **Captured (event, sub_type) → key set** (PII redacted; values are game data/shape only):
- `(character, handshake_login)`: `{type:success, event, sub_type, message, character{…}, clan{…}}` — the login state (character + clan objects; keys already documented).
- `(get-members, success)`: `{type, event, members:[…], params, self}` — the roster.
- `(friends, success)`: `{type, event, action(invite/…), message, results}` — friend ops (message = a localized text, e.g. "the player is not online").
- `(update-member, success)`: `{type, event, message, params{…}}` — role assign result.
- `(quit-clan, kick_clan)`: `{event, type:kick_clan, text, clan{…}}` — kick/leave (text = localized line).
- `(buy-market-blacklist, success)`: `{type, event, item_ids:[…]}`.
- `(buffs, …)`: `{event, results{…}, params, self}`.
- `(server, -)`: `{event, server}`; `(global-server, success)`: `{type, event, results, self}`; `(None, role_change)`: `{type:role_change, message}`.

**The clan WINDOWS R2 asks about — ClanCreate, ClanDonate, Buildings, ClanRequestList, Status, Overview, Info, Name, Rankings — are NOT among the 89 captured events** (that session only did login/members/friends/role/kick/blacklist/buffs). So their per-`MessageType` JSON keys must come from **each window's Blueprint** (the `GetStringField`/`GetNumberField`/`GetObjectField` calls in the ClanSystem widgets, e.g. `ClanRankings`) or a capture where those windows are opened. **R2 remains open for those specific windows → next: read the ClanSystem widget BPs' field reads (static, no capture needed).** (The handshake `clan{id,flag,nation,symbol,name,…}` already covers Info/Name/Overview basics; Create/Donate/Buildings/RequestList/Rankings need their widget reads.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## The windows of the buildings (static, 2026-12-22, Phase 6 Task 12b)

Read from the cooked Blueprints of the build of 2026-12-04: `MMOPlayerController.ClanGenericEvent`, `ClanBuildings`, `ClanBuildingsSub`, `ClanBuldingsPage`, `ClanBuldingPopap`, `BluidingInfoWindow`, `ClanWareHouse`, `ClanDonate`, `BludingAllresources`, `ClanBluildingShop`, `ClanUseSpeed`, `ClanUseSpeedBuy`, `KarakterMenusuUI`, `ClanBuffIcon`, `dialog`. Names of functions, keys and texts only. This closes R2 for the buildings and the donations, and most of R9.

**What the client writes**

| Event | Payload |
|---|---|
| `building` | an empty object |
| `building-upgrade` | `{id}`; with `type` `repair` or `cancel` |
| `get-building-levels` | `{id}` |
| `get-clan-balances` | `{type}`: `building`, `donate` or `all`; the donation window also sends an empty object |
| `deposit` | `{type, quantity}` with `type` `BP`, `CASH`, `GOLD` or `ACP`; the number without its dots and commas. A material: `{type: "ITEM", value, quantity}` |
| `get-warehouse` | an empty object, `{action: "speed"}`, or `{action: "delete", id}` (destroys an entry) |
| `store` | `{action: "history", page: "1"}`, with `SubType: "Donate"` from the donation window and `self: "clandoante"` from the clan page; `{name: "ITEM", action: "buy", id, quantity}`; `{name: "UseSpeed", action: "use", resource_id, building_id}`; `{type: "shop"}` |
| `buffs` | nothing at all, or `{action: "active", buff, self: "buffactive"}`; **`buff` is the bonus type** (`EExternalBonusTypes`), not the building |

**What the client reads.** Every answer is a `message` with `event` = the name of the request.

| `event` | Branch | Keys |
|---|---|---|
| `building` | | `results[]`: `id`, `name`, `clan_nation`, `current_level`, `next_level`, `max_level`, `is_upgradable`, `repair_required`, `current_status`, `start_time`, `total_time`, `remaining_time`, `upgrade_time`, `next_upgrade_time`, `max_speed_up`, `current_speed_up`, `requirements[]` and `repair_items[]` (`type`, `item_id`, `name`, `requirement`), `current_buffs[]`, `next_buffs[]` (`value` or `percent`), `current_passives`, `next_passives` |
| `building-upgrade` | `action_type` `upgrade` | `building_id`, `remaining_time`, `total_time` |
| `building-upgrade` | `action_type` `refund` | `building_id`: the construction stops in the window; nothing says what came back |
| `upgrade-finished` | | nothing: the client does nothing with it |
| `get-building-levels` | | `name`, `building_id`, `current_level`, `results[]` (`level`, `buffs[]`, `passives`) |
| `get-clan-balances` | `type` `donate`, `building`, `all` | `total_cash`, `total_price` (gold), `total_bp`, `total_action_point`, `total_blueprint` (texts); with `all` also `results[]` (`resource_id`, `resource_quantity`) |
| `deposit` | `action_type` `item`, or anything else | nothing more: the window asks for the balances again |
| `get-warehouse` | `action` anything, `speed`, `delete` | `warehouse_slot`, `results[]` (`type` `item` or `speed`, `id`, `resource_id`, `resource_quantity`) |
| `store` | `name` `UseSpeed` | `building_id`, `new_time` |
| `store` | `SubType` `shop` | `results[]`: `id`, `name`, `price`, `status` |
| `store` | `SubType` `Donate` or none | `results[]`: `created_at`, `character_name`, `field`, `value` (texts) |
| `buffs` | `self` anything | `results`: `buffs[]`, `passives[]`, `active_buffs[]` (`type`, `end_time`); the client builds its icons anew |
| `buffs` | `self` `buffactive` | the same object; the client only marks the running ones |

Notes:

- `remaining_time` and `total_time` are seconds; the client counts `remaining_time` down once a second.
- `requirements[].type` `GOLD` and `BP` are compared with the balances; everything else is an item and compared with the materials of `get-clan-balances` `all`.
- `current_passives` and `next_passives` are read as one object first, and as a list with one entry (`percent`) when there is no object. The object serves every building.
- `current_status` and `start_time` are stored in the widget and read by nothing found; `end_time` is stored in the icon and read by nothing found. The server leaves the three out.
- A percent bonus is read from `percent`, every other from `value`.

**Still open:** what `refund` gives back; the limit in `max_speed_up` (ours: 50, guessed); the goods of the clan shop with `price` (which currency) and `status`; the texts of `field` in the history; how Clan Premium is bought (no such text in any window of this build); how the Clan Bank is reached.

## R2 — clan-socket request events (client files, 2026-12-22)
From `WBP_RAP`/ClanSubSystem (the clan Socket.IO subsystem) + the ClanSystem windows. The clan windows emit these Socket.IO events (kebab-case) on the clan socket:
- **join-clan** (apply/join), **get-clan** (clan info: answer keys `clan`, `members`, `total_member`, `max_member`), **get-members** (member list), **get-requests** (pending applications), **invite**, **kick** (param `KickPlayerID`/`ClanID`), **quit-clan**, **update-member** (role change; handler `UpdateMember`), **update-clan** (clan fields — name/symbol/cloak rename, message/description, auto-accept), **building** + **building-upgrade** + building-speedup/stop (clan buildings), **get-clan-balances** (gold / action-points / Rise-Cash balances), **get-warehouse** (clan bank/warehouse read; deposit/withdraw ride update-clan/warehouse writes).
- The same component also carries party-seek, item-recovery, nation-change (shared SocialSystem subsystem), not clan-specific.
- Window→action map (from ClanManage labels): Change Clan Name/Symbol/Cloak = update-clan; Accept/Reject Requests = get-requests + update-member; Change Member Roles = update-member; Clan Bank Deposit/Withdraw Items = get-warehouse + warehouse write; Disband = quit-clan/update-clan; Rally for Clan Boss = building/pvp.
- Exact JSON payload keys/types per event + answer shapes are in the captured clan Socket.IO logs (logs/pcap/clan-*.jsonl: {ts,dir,sid,ev,args}); the BP gives the event names + which window sends them. No token constant/salt/names/addresses.

### Compared with the windows' bytecode and the recorded sockets (2026-12-22)
The event names above are right. Four readings are corrected, each from the function that sends or reads the event:
- **`kick` is no event.** A kick is `quit-clan {character_id, type: "kick"}` (recorded once, and `FuncUpdateKick`, `AcceptKickClanRightClick`).
- **`get-warehouse` is the Warehouse of the building materials, not the Clan Bank.** Its entries have only `type`, `id`, `resource_id`, `resource_quantity`: no serial, no durability, no runes. Its only other actions are `speed` and `delete` (`delete` with the entry's `id`, its item: the leader or an assistant destroys the material with all its pieces and nothing comes back, official F 17974; built by WP-2.9, 2026-12-29). No clan window of this build names a bank, puts an item into one or takes one out; `ClanManage` prints the two rights as text and sends nothing. **So the Clan Bank is not in this build (R9):** PN 17.0.0 opens it with a "Storage" tab of the clan page, which this build does not have. Clan Premium has no window of its own, but the clan shop can sell it (section "The clan shop sells what the server lists"). The clan object of `handshake_login` does carry `is_premium`, `premium_type`, `premium_time`, `premium_end_at` and `premium_bonuses`.
- **Applications are answered with `join-clan {request_id, type}`**, not with `update-member`.
- **There is no socket event to disband**; it is the TCP record `clan_disband`. The client only reads a message of the type `disband`.

The recorded logs hold no building, Warehouse, balance, application or alliance message.

## The other clan windows (static, 2026-12-22, Phase 6 Tasks 11 and 13)
Same way and same build as "The windows of the buildings". `ClanCreate`, `ClanRequestList`, `ClanRequestStatus`, `ClanRequestPlayerInfo`, `ClanRequestApplicationsList`, `ClanRequesPlayer`, `ClanOverview`, `ClanRankings`, `ClanSearchFitre`, `ClanDescriptions`, `Clan_Alliance`, `Cape_Wd`, `SagMenu`, `KarakterMenusuUI`, `dialog`.

**What the client writes**

| Event | Payload |
|---|---|
| `get-clans` | `{search}`; `{min_grade, min_level, min_point}`; `{type}` with `ranking`, `alliance_parent` or `alliance_child` |
| `get-clan` | `{id, hash}` |
| `join-clan` | `{id}`: apply. `{request_id, type}` with `accept` or `decline`: answer an application. `{hash}`: accept an invitation |
| `get-requests` | `{sender: "me", self: "self"}`: the own applications; `{page, limit}`, both empty: those to the own clan; `{action: "cancel", id}`: take one back |
| `update-clan` | `{application_type, min_level, min_point, requirements, description}` |
| `invite` | `{id}`: the character |
| `alliance` | `{action: "invite", character_id}`; `{action, sender, accept_hash, parent_id, child_id}` with `accept` or `denied`; `{action: "quit"}` from the clan that joined; `{action: "remove", clan_id}` from the one that leads |
| `clan-capes` | `{action: "list"}`; `{action: "buy", id, sub_type: "buy"}` |
| `clan-logs` | nothing |
| `clan-name-change`, `clan-name-change-item` | `{action: "price", self: "clanname"}`; `{name}` |

**What the client reads** (`message`, by `event`)

| `event` | Keys |
|---|---|
| `get-clans` | `SubType` `ranking`, `alliance_child`, `alliance_parent` or none; `results[]`: `id`, `name`, `flag`, `grade`, `ranking`, `min_level`, `min_point`, `application_type`, `total_member`, `max_member`, `total_bp` (text); for an ally `id`, `name`, `leadername`, `grade`, `total_bp`, `points` |
| `get-clan` | `clan`: `id`, `nation`, `leader`, `leader_name`, `points`, `grade`, `requirements`, `application_type`, `min_level`, `min_point`, `total_member`, `max_member`; `members[]`: `character_id`, `name`, `class`, `level`, `awakelevel`, `role`, `is_online` |
| `get-requests` | `self` `self`: `result[]`: `id`, `clan_name`, `status` (0 open, 1 approved, 2 rejected). Otherwise `result[]`: `id`, `name`, `class`, `level`, `is_online`, `loyalty` (text), `loyaltymonthly`, `updated_at`, `status` |
| `join-clan` | `text`, a line of the clan chat, and `clan`, the player's clan from then on |
| `quit-clan` | with the type `kick` or `kick_clan`: `text`, `clan`, and the clan page closes; otherwise `message`, `clan`, and `subType` `information`: the client forgets its clan |
| `invite` | `clan_name`, `invite_name`, `hash` |
| `alliance_request` | `message`, the question; `sender`, `accept_hash`, `parent_id`, `child_id` are sent back with the answer |
| `capes` | `sub_type` `buy`: nothing. Otherwise `clan` `{grade}` and `results[]`: `cape_id`, `type` (`gold`, `experience`, `bp`, `cash`), `price` (text), `status`: **0 hides the cape** |
| `clan-logs` | `results[]`: `text`, `created_at` |

By `type`, whatever the event: `update_clan` (`application_type`, `min_level`, `min_point`, `requirements`, `description` at the top level), `role_change`, `disband` and `error`, each with a `message` that goes into the clan chat or a dialog.

**A cape's number says its nation:** above 100 it is shown to nation 1, the others to nation 2 (`Cape_Wd`).

**Still open:** the numbers of `code` after `create-clan`; what `points` and `requirements` hold; `hash` of `get-clan`; what the client shows when an alliance has more than one other clan.

## The clan shop sells what the server lists (static, 2026-12-22, Task 12c)
`ClanBluildingShop`, `ClanBluidingShopItems`, `ClanBluildingBuy` of the build 2026-12-04.
- The list comes whole from the server: `store {type: "shop"}`, answered with `results[]` of `id`, `name`, `price`, `status`. `status` 0 hides an entry. `name` is shown as it comes, `price` as a bare number without a currency.
- **`id` only chooses the picture:** 4 is the blueprint, 5 to 12 are the speed-ups from 5 minutes to 1 day; every other number has none. The purchase sends it back: `store {name: "ITEM", action: "buy", id, quantity}`. The client reads no answer to it.
- PN 17.0.0 sells ten goods there for the clan's Rise Cash (picture 72): Clan Premium 10,000, the blueprint 1,000, the speed-ups 50, 100, 270, 500, 900, 1,600, 2,800 and 7,500. Only the leader buys, and the goods go into the Warehouse. This build can buy what the server lists. The official number of Clan Premium is not known; ours is 13 (guessed).
- **The speed-ups** are the items 607020000 to 607090000. `new_time` of `store` `UseSpeed` is the remaining time in seconds. `max_speed_up` and `current_speed_up` are percents: "You can decrease the building time {1}% at most. Current {2}%" (`ClanBuldingsPage`). The value of the limit is in no source. Built: entries 5 to 12 of the shop, the list `speed`, and `store` `UseSpeed` with its answer.

## What PN 17.0.0 adds, to be read from that build
The "Storage" tab (Clan Bank, 5 pages of 32 slots, coins of its own, a log with the filters all, deposited and withdrawn) with its messages; the number of Clan Premium in the shop; what the client reads for the animated name (`is_premium`, `premium_type`, `premium_end_at` of the clan object are likely); the free race change; the upload of a clan symbol (PNG, JPG or BMP, brought to 24x24 by the client).

## `teleport-event`: the shared PvP server (static, 2026-12-22, Task 18)
`GateWidget` (`isGlobalServer`, `ServerGetRequest_LoginGlobal`), `WBP_GlobalServer`, `MMOPlayerController`.
- `{action: "servers", self}` with `gate` or `globalmenu`. The answer is `global-server` with `results[]` of `ZoneName`, `ZonePort`, `ZonePort2`, `gold`, all texts.
- **It is no list of our channels.** The client calls these zones the global server: the PvP zones on a server that several game servers share (`g_bIsGlobalServer` of TCP 0x35). `ZonePort2` is a zone number with its channel: the client takes away the last two digits and shows the picture and the texts of the gate with that level number. `gold` is the cost.
- The gate **adds** the entries to its own places. With an empty list it shows its own places only.
- A choice is sent as `{action: "teleport", port}` with the entry's `ZonePort`. What answers it was never seen.
- `Server_GetServerList` is called by no Blueprint, and `Client_GetServerList` is shown by none.
- **So with one game server the right answer is an empty list.** An earlier reading (Phase 2, P38) took the RPC pair for the answer.

## 17.0.0: the clan in the new build (class export, 2026-12-22)
Source: `build17-net-classes.jsonl` (functions, parameters and local variables of the net classes; **no bytecode**), compared with the packages of 2026-12-04. The names of local variables show which JSON functions a body calls and how often. They do not show the keys: a key below is named only when an older reading has it.

**Corrected the same day:** the bank's moves run over the zone: `MMOPlayerCharacter_C` has seven new events of it (`OnClientClanBankaList` and others, `docs/data/official-schema-check.md` 3.1), which this comparison missed because it left that class out. Premium, symbol, and the pushes and the log of the bank run over the clan socket. New in `MMOPlayerController_C`:

| Function | What its body does |
|---|---|
| `ClanBankSocketUpdate(Payload)` | reads two texts, compares one, and passes over an event it has seen (`CB_IsDuplicateEvent`): the bank's pushes carry a number of their own |
| `CB_IsDuplicateEvent(EventId text)` | keeps the last numbers (`CB_SeenEvents`); an empty one is no duplicate |
| `ClanBankSocketLog(Payload)` | one line for the chat: an object, three texts, two numbers and one number as text that is read as 64 bits (coins). It compares five times (the kinds of moves) and names the item with its level and duration (`ClanBankItemName`) |
| `CBL_Handle(Payload)`, `LocalClanBankData` | keeps the whole answer with a running number for the window: the list or the log of the bank |
| `CB_RequestBuildingBalances()` | sends an object without any key: the balances are asked for again after a move |
| `ClanPremiumSocketUpdate(Payload)`, `ClanPremiumPushHUD` | reads an object, three numbers and a text of it, and shows the premium in the HUD |
| `CP_RequestOwnClan()`, `CP_HandleOwnClan(Payload)` | asks once for the own clan with the MD5 text of `get-clan`, and takes the object of the answer: where the HUD learns of the premium after the login |
| `CS_RequestSymbol(ClanId)`, `CS_FlushSymbolQueue()` | collects the clans of the players in view (`CS_ScanCharacters`) and asks for several symbols in one message: a list of objects with two numbers each, the clan and the version it has |
| `CS_HandleSymbolGet(Payload)` | a list of objects: two numbers (clan, version) and, when there is one, the picture as Base64 text |
| `ClanSymbolSocketResult(Payload)`, `CS_StoreUploadResult` | the answer to an upload: a state and a line |
| `ClanSymbolClanUpdate(Payload)` | a clan has another symbol: its number as text; the client asks for it again (`CS_RefreshSymbol`) |

- **The clan shop** needs nothing new here: `store {name: "ITEM", action: "buy"}` as before, if its window is unchanged.
- **The free race change:** nothing in the net classes. If the build has a request for it, it is in a window.
- **Asked for (2026-12-22):** the raw packages of `MMOPlayerController`, `UserInterface/ClanSystem/**`, `UserInterface/ClanPanel/**` and of every new clan window. With their bytecode the keys and the events can be read as those of the old build were.

## R2 addendum — Clan Premium + Clan Bank (official 17.0.0 patch notes, 2026-12-22)
- **Clan Premium** is bought in the **Clan Shop**, paid from the **clan's Rise Cash** balance (not a personal purchase) — rides get-clan-balances (the Rise-Cash balance) + the clan-shop/update-clan path.
- **Clan Bank** opens via the **"Storage" tab** of the clan window; the read is `get-warehouse` (warehouse = the clan bank/storage), deposit/withdraw are its writes. (Source: docs/research/web/2026-12-17-patch-17.0.0.md, relayed.)

## 17.0.0 clan socket events incl. Clan Bank (string-scan of new-build combined .uasset, 2026-12-22)
Method: CUE4Parse save (combined .uasset) of MMOPlayerController + ClanSubSystem (new 17.0.0 paks) → string-scan recovers the Socket.IO event names + keys (bytecode disassembly of the IoStore form is not available — kismet needs legacy .uasset+.uexp and retoc can't convert 17.0.0 — but the event/key strings are in the blob).

New-build clan socket events (kebab-case, on the clan socket):
- Bank: **`clan-bank`**, **`clan-bank-update`** (deposit/withdraw); balances via `get-clan-balances`; storage read via `get-warehouse`. Bank internals: class `ClanBankasi_C`, log prefix `[CBL]`, messages "* deposited *x * into the clan bank." / "* gold from the clan bank.".
- Symbol: **`clan-symbol`** (+ MMOPlayerController funcs CS_HandleSymbolGet / ClanSymbolSocketResult / ClanSymbolClanUpdate seen in the class export).
- Premium: bought in the Clan Shop from clan Rise Cash (patch notes) — rides the clan-shop/update path (MMOPlayerController ClanPremiumSocketUpdate).
- Buildings: `get-building-levels`, `building-upgrade`, `upgrade-finished`.
- New/other: `clan-tickets`, `clan-logs`, `nation-change`, `create-clan`, `get-clans` (clan search list).
- Carried over: `join-clan`, `get-clan`, `get-members`, `get-requests`, `quit-clan`, `update-member`, `update_clan` / `clan_update`, `clan_name_change`, `kick_clan`, `clan_start_error`.
- Window classes present: ClanOverview_C, ClanCreate_C, ClanRequestList_C, ClanRankings_C, ClanRequestStatus_C, ClanDonate_C, ClanResourcesLog_C, ClanBluildingShop_C, ClanWareHouse_C, ClanUseSpeed_C.
No names/addresses/keys.

### The two readings of 17.0.0 together (2026-12-22)
- **New on the clan socket are `clan-bank`, `clan-bank-update` and `clan-symbol`.** `nation-change`, `clan-tickets` and `clan-logs` are in the build of 2026-12-04 already. In the old router `nation-change` is a message to the client; whether the new build also sends it is open.
- **`get-warehouse` stays the Warehouse** of the building materials: `ClanWareHouse_C` is still there beside `ClanBankasi_C`. The bank has its own event.
- **Inferred, not proven:** `clan-bank-update` is what `ClanBankSocketUpdate` reads (a push with a number of its own), `clan-bank` what `CBL_Handle` reads (the log for its window). The *moves* of the bank answer over the zone (`OnClientClanBanka…` on `MMO_Native_Player`, `docs/data/official-schema-check.md` 3.1), not over the socket.
- A string found in a package is a name, not a field of a certain message: nothing is wired from it.

### String scans asked for, in this order (2026-12-22)
The file lists of the two builds were compared. Four clan windows are new, all others exist in both; a scan of an old one is worth it only for strings that the old package does not have.

| # | Package | What it answers |
|---|---|---|
| 1 | `UserInterface/Banka/ClanBankasi` | texts for "in use", the time and "closed by server"; names of the functions it calls to open, close, move and pay; whether the slot count or a price is a literal |
| 2 | `UserInterface/Banka/WBP_ClanBankLog`, `WBP_ClanBankLogRow` | keys of a row of the log, names of the filters, page or limit of the request; `DT_ClanBankLogTextStyle` is only a style |
| 3 | `UserInterface/ClanSystem/WBP_ClanSymbolUpload` | keys of the upload and of its result, limits of the file, the texts of its refusals |
| 4 | `UserInterface/ClanSystem/ClanOverview`, `ClanManage`, `Buildings/ClanBuildings`, `ClanBluildingShop`, `ClanBluidingShopItems` (new strings only) | where the "Storage" tab and the premium stand, new goods of the shop, new rights |
| 5 | `UserInterface/ClanNation/Nation_ChangingWD`, `NationWD` (new strings only) | the free race change of Clan Premium |
| 6 | `MMOPlayerCharacter`, `MMO_Native_Player` (strings beside `ClanBanka`) | names of the requests to the zone |

A scan gives names. That a key belongs to a certain event is proven only by the bytecode or a recording: **one recording of the own clan's bank on the official server (open, put in, take out, coins, log, close) would settle questions 1 to 4 of `docs/data/official-schema-check.md` section 5 at once.**

## Batch 1 — clan windows string-scan per class (17.0.0, 2026-12-22)
Method: CUE4Parse save (combined .uasset) + string-scan. Socket events kebab-case; keys as found. No names/addresses/keys.

- **Banka/ClanBankasi**: the Clan Bank window. Internals: `CB_UpdateSessionTimer`, `CB_OpenTimeout`, `CB_PremiumInfoTxt`, `BankaGoldTextLabel`; labels "Deposit/Withdraw", "Enter the amount of gold you want to transfer", "Clan bank will close in 1 minute." (the bank UI has a session timeout). Class `ClanBankasi_C`.
- **Banka/WBP_ClanBankLog**: socket event **`clan-bank`**; keys `is_premium`, `amount`; labels "Clan Premium: None/Active/-"; `CBL_DoRefresh`. (The bank log + premium state ride the `clan-bank` event.)
- **Banka/WBP_ClanBankLogRow**: log line "Player deposited 1x Item into the clan bank." → the Clan Bank stores ITEMS as well as gold.
- **ClanSystem/WBP_ClanSymbolUpload**: socket event **`clan-symbol`**; labels "Select Clan Symbol", "Clan symbol updated.".
- **ClanNation/NationWD**: socket event **`nation-change`** (ClanNation/Nation_ChangingWD is its confirm popup).
- **ClanSystem/Buildings/ClanBuildings**: socket events **`get-clan-balances`**, **`get-warehouse`**; keys `clan_nation`, `item_id`, `building_id`, `Rise Cash`. ClanBluildingShop: keys `resource_id`, `premium`.
- **ClanSystem/ClanManage**: distinguishes **Clan Bank** (Deposit/Withdraw Items) from **Warehouse** (Deposit/Withdraw Items) as SEPARATE storages, plus "Change Clan Name / Symbol / Cloak". So 17.0.0 has BOTH a Clan Bank (gold + items, premium-gated, `clan-bank` event) and a Warehouse (`get-warehouse`).
- **ClanSystem/ClanOverview**: socket events `get-clan`, `join-clan`; keys `character_id`, `nation`.
- **MMOPlayerCharacter**: bank string "{1} coins were deposited" + class ref `ClanBankasi_C`.
- WBP_CollectionRaceMain: no clan strings (collection-race; needs a collection-specific scan for the "CollectionRacePlus" set — deferred to the market/collection batch).

### What batch 1 changes for the server (2026-12-22)
- **Two storages, confirmed:** `ClanManage` names "Clan Bank - Deposit / Withdraw Items" and "Warehouse - Deposit / Withdraw Items" apart, in the build of 2026-12-04 too (C15). Ours are apart as well: `ClanRight::BankWithdraw` is of the bank only, and the Warehouse has no way out.
- **Who takes out:** the window's strings name the rights, not who has them. The official patch notes do: every member puts in, only the leader and the assistants take out (PN 17.0.0). `rights.rs` follows them; nothing changed.
- **Items and coins, only with Clan Premium:** as built.
- **The session:** "Clan bank will close in 1 minute." is a warning before the end, so a session is longer than one minute. Ours is 2 minutes (guessed); that fits, and proves no more. What `CB_OpenTimeout` waits for (probably the answer to the opening) is open.
- **`clan-bank` with `is_premium` and `amount`:** strings of the log's window. Which message carries them, and in which direction, is not proven: nothing is wired.
- Rows 1 to 5 of the list above are scanned; the names of the requests to the zone (row 6) were not among the strings. What is left needs a recording.

## Batch 3 — KarakterMenusuUI / character menu string-scan (17.0.0, 2026-12-23)
- **KarakterDialogMenu/KarakterMenusuUI** is the character-menu hub that emits clan + character socket events: `get-clans`, `clan-tickets`, `get-clan-balances`, `clan-logs`, **`clan-name-change`** (clan rename), `get-members`, `nation-change`, `quit-clan`, `get-requests`, `update-clan`, `update-member`, and **`character-shortcuts`** (skill-bar/shortcut save — new). Keys: `character_id`, `target_character_id` (inspect another player), `hideDialog`. Labels: "Character Info", "Character Details", "Life Skills", "Request Party". References SaveSkillSaveSystem_C + ClanRequestList_C/ClanRequestStatus_C.
- **KarakterDialogMenu/CDW_MainTaxMenu**: Castle-Defense-War tax menu — `character_name`, tax-rate.
- **ClanPanel/friendPlayerInfo**: friend popup → "Party Request". **ClanPanel/ClanPlayerInfo**: player-info popup (binds MMOPlayerCharacter). **KarakterDialogMenu/WBP_CareerInfo**: "Career Title".
- No dedicated `/playerinfo` inspect window in the UI packages — the inspect-other-player path uses `target_character_id` from KarakterMenusuUI + the clan/friend PlayerInfo popups (or a native window). (RE8-27 /playerinfo request/answer records likely native/UDP, not a BP widget.)
