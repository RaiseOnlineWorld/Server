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

## R2 — clan-socket request events (client files, 2026-12-22)
From `WBP_RAP`/ClanSubSystem (the clan Socket.IO subsystem) + the ClanSystem windows. The clan windows emit these Socket.IO events (kebab-case) on the clan socket:
- **join-clan** (apply/join), **get-clan** (clan info: answer keys `clan`, `members`, `total_member`, `max_member`), **get-members** (member list), **get-requests** (pending applications), **invite**, **kick** (param `KickPlayerID`/`ClanID`), **quit-clan**, **update-member** (role change; handler `UpdateMember`), **update-clan** (clan fields — name/symbol/cloak rename, message/description, auto-accept), **building** + **building-upgrade** + building-speedup/stop (clan buildings), **get-clan-balances** (gold / action-points / Rise-Cash balances), **get-warehouse** (clan bank/warehouse read; deposit/withdraw ride update-clan/warehouse writes).
- The same component also carries party-seek, item-recovery, nation-change (shared SocialSystem subsystem), not clan-specific.
- Window→action map (from ClanManage labels): Change Clan Name/Symbol/Cloak = update-clan; Accept/Reject Requests = get-requests + update-member; Change Member Roles = update-member; Clan Bank Deposit/Withdraw Items = get-warehouse + warehouse write; Disband = quit-clan/update-clan; Rally for Clan Boss = building/pvp.
- Exact JSON payload keys/types per event + answer shapes are in the captured clan Socket.IO logs (logs/pcap/clan-*.jsonl: {ts,dir,sid,ev,args}); the BP gives the event names + which window sends them. No token constant/salt/names/addresses.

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

## Batch 3 — KarakterMenusuUI / character menu string-scan (17.0.0, 2026-12-23)
- **KarakterDialogMenu/KarakterMenusuUI** is the character-menu hub that emits clan + character socket events: `get-clans`, `clan-tickets`, `get-clan-balances`, `clan-logs`, **`clan-name-change`** (clan rename), `get-members`, `nation-change`, `quit-clan`, `get-requests`, `update-clan`, `update-member`, and **`character-shortcuts`** (skill-bar/shortcut save — new). Keys: `character_id`, `target_character_id` (inspect another player), `hideDialog`. Labels: "Character Info", "Character Details", "Life Skills", "Request Party". References SaveSkillSaveSystem_C + ClanRequestList_C/ClanRequestStatus_C.
- **KarakterDialogMenu/CDW_MainTaxMenu**: Castle-Defense-War tax menu — `character_name`, tax-rate.
- **ClanPanel/friendPlayerInfo**: friend popup → "Party Request". **ClanPanel/ClanPlayerInfo**: player-info popup (binds MMOPlayerCharacter). **KarakterDialogMenu/WBP_CareerInfo**: "Career Title".
- No dedicated `/playerinfo` inspect window in the UI packages — the inspect-other-player path uses `target_character_id` from KarakterMenusuUI + the clan/friend PlayerInfo popups (or a native window). (RE8-27 /playerinfo request/answer records likely native/UDP, not a BP widget.)
