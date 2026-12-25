# Phase 6 — Party (full per-record pass)

Static kismet. **Transport split:** a thin **UE-RPC** layer on `MMOPlayerCharacter` for frames/target/loot, but the **core party management rides TCP 0x27 sub-opcodes** (native; the peer's `catalog` marks the 0x27 sub-ops guessed). No PII.

## UE-RPC layer (BP, `MMOPlayerCharacter`)
| Record | Dir | Use |
|---|---|---|
| `ServerPartyListTarget` (E188) | c2s Server Reliable | set/select the party target |
| `ClientPartyListTarget` (E29) | s2c Client | the party target list push; `OnSetReceivePartyTarget` (E138, Event) |
| `PartyLootNotification` (E145) | s2c Client Reliable | loot roll / loot notification to the party |
| `UpdatePartyHP` (E218) / `UpdatePartyMP` (E219) / `UpdatePartyEquipDuration` (E217) | s2c Events | member-frame HP/MP/equip-duration updates |
| controller `PartyTabClicked` (E350), `PartyUserClick` (E351), `LocalGetPartyMenu`, `LocalGetPartyTournamentMod`, `LocalParty Frame Button Visible`; input `PartyPlayerSelectPress` | local UI | the party panel + member frames + select |

## Core ops = TCP 0x27 sub-opcodes (native, next pass)
Invite / accept / refuse / leave / kick / leader / loot-mode / roll / experience-share / party-search / damage-meter / party-skill-depot are **not named BP RPCs** (confirmed: no `PartyInvite`/`PartyLeave`/`PartyKick`/`PartyLeader` function in `MMOPlayerCharacter` or the controller). They are the **0x27 sub-opcodes** handled natively; the peer's catalog holds them (marked guessed). **Next (full) pass:** decode the 0x27 sub-op table (native dispatch) and map each op's fields.

## Full per-record pass (2026-12-21)

### UE-RPC layer — param layouts (BP preambles, `MMOPlayerCharacter`)
| Record | Dir / flags | Params (names) | Meaning | Client checks |
|---|---|---|---|---|
| `ServerPartyListTarget` | c2s Server Reliable | `(Texture, Level, PlayerName, …)` | set the selected party target for the shared target frame — carries the target's portrait `Texture`, `Level`, `PlayerName` so every member's UI can show it without a lookup | in a party; a valid target selected |
| `ClientPartyListTarget` / `OnSetReceivePartyTarget` (Event) | s2c Client | (the target list) | push the party's current target to each client | — |
| `PartyLootNotification` | s2c Client Reliable | `(ItemID, Count, Name, Slot, …)` | a party loot event: `ItemID` + `Count` dropped/awarded, `Name` = the receiving member, `Slot` = inventory slot | shown in the party loot feed |
| `UpdatePartyHP` / `UpdatePartyMP` / `UpdatePartyEquipDuration` | s2c Events | (member id + value) | member-frame HP / MP / equip-durability ticks | drive the member frames |

### Core party management = TCP **0x27** sub-opcodes — DECODED in the catalog

Party management is **not** BP RPCs; it is the **0x27 opcode `party_chat_clan`**, whose sub-ops are **fully decoded** in `catalog/tcp/opcodes/other.toml` (with client-code evidence — not guessed). The party sub-ops:

| Sub-op | Dir | Fields | Meaning |
|---|---|---|---|
| `party_invite` | c2s | `user_id:i32` | invite that player (`ServerStatePartyInvite.UserId`; not sent when == own `NativePlayerState.PlayerID` @0x2AC) |
| `party_invite_accept` | c2s | `invite_part_id:i32` | accept the pending invite (`NativePlayerState.InvitePartID` @0x3FC) |
| `party_invite_decline` | c2s | `invite_part_id:i32` | decline the pending invite |
| `party_leave` | c2s | — | leave the party |
| `party_disband` | c2s | — | disband (leader) |
| `party_kick_member` | c2s | `member_id:i32` | kick (`ServePartKickPlayer.ID`) |
| `party_change_leader` | c2s | `new_leader_id:i32` | promote (`ServerPartChangeLeader.ID`) |
| `party_set_target` | c2s | `target_id:i32` | shared target (`SendPartyTargetId.targetId`; echoed by s2c `party_target_set`) |
| `party_membership_set` | s2c | `actor_id:u64`, `party_id:i32`, `is_party_leader:bool8` | roster/leader state onto a PlayerState (`PlayerPartId` @0x3B4, `isPlayerPartLeader` @0x3BD; drives `OnClientParty`) |
| `party_seeking_set` | s2c | `actor_id:u64`, `is_party_seeking:u8` | party-search flag (`isPartySeeking` @0x388) |
| `party_target_set` | s2c | `target_id:i32` | the shared-target echo (`OnSetReceivePartyTarget.targetId`) |
| `chat_party_message` | s2c | `sender_name:str`, `message_text:str`, `party_id:i32`, `my_player_id:i32`, `user_nation:u8` | party chat line |
| `write_log_from_server` | s2c | `message_type:u8` (`EPlayerStateMessageType`: **0 PartyInvite, 1 PartyDecline, 2 PartyKick, 3 PartyLeft, 4 PartyJoin**, …), `log_text:str`, `system_message_type:u8`, `reset_pvp:bool8`, `log_window_type_group:u8` | the party system-log line (this is the invite/decline/kick/left/join feed) |

**Order (invite):** c2s `party_invite(user_id)` → server → s2c `write_log_from_server(message_type=0 PartyInvite)` + the invitee's invite popup (via its PlayerState) → invitee c2s `party_invite_accept(invite_part_id)` → server → s2c `party_membership_set(...)` onto every member + `write_log_from_server(4 PartyJoin)` → member frames then via the `UpdateParty*` events (above). **Client checks:** party not full, leader-only for kick/disband/change-leader, `user_id ≠ own PlayerID` for invite.

### Live / native needs (for the next stable client or a capture)
- `PartyLootNotification` exact field order/types on the wire (names captured; byte order from a capture) — loot-mode / loot-roll protocol.
- The **experience-share** formula and the **damage-meter** source (server-side; not a client record).
- (The 0x27 party sub-op **field layouts are already in the catalog** — no longer a gap.)

## #6 loot modes (static, 2026-12-22) — `ELootErrorCodes`
The party loot modes/results are the **`ELootErrorCodes`** enum (catalog `enums/rise/item.toml`): LootError 0, **LootSoloCoin 1** (solo gold), **LootPartyCoinDistribution 2** (party gold split), **LootPartyNotification 3** (the loot feed = `PartyLootNotification`), **LootPartyItemGivenAway 4** (an item routed to another member), **LootPartyItemGivenToUs 5** (an item routed to you), LootNoRoom 6, **LootPartyAll 7** (free-for-all / everyone-loots). So the loot-mode protocol is: the server picks the recipient per the party's loot rule and emits the matching `ELootErrorCodes` code via `PartyLootNotification` (SoloCoin/CoinDistribution for gold, ItemGivenAway/ToUs for items, PartyAll for FFA). The **exp-share formula** stays server-side (not a client enum).

## F6 — CanCheckForLoot (+13328) + the FText form of LootError (2026-12-22)
- **`CanCheckForLoot`** is the pawn loot-eligibility gate at **+13328** (0x3400); with `CurrentOpenLootBox` @+13576 it bounds the auto/magic-loot scan (see [[re-mount-pet]] §17, Magical Looter). It is a bool/short the client checks before issuing a loot request.
- **The FText form of `LootError`:** none found in the client loot BPs. `ELootErrorCodes` {SoloCoin 1, PartyCoinDistribution 2, Notification 3, ItemGivenAway 4, ToUs 5, NoRoom 6, PartyAll 7} are **loot-distribution/outcome codes, not UI error strings** — a grep over `ModularPlayerCharacter_C` and `DropBoxWidget` shows no `ELootErrorCodes`→`Format`/`text()` mapping (DropBoxWidget only sets owner labels "Open NPC"/"Pickup BOX"). So there is **no client-side FText for a loot error**; any user-facing loot message is server-pushed (the generic server-error/notice path), not a client enum→text table. → close F6 as: eligibility gate + distribution-code semantics proven; a displayed "loot error" text would be a server notice → **needs a capture** if a string is actually shown.

## Q8 — party server bodies (static, 2026-12-22; party core → Phase 5)
**Command entry:** `SocialSystemComponent_C.Server_ExecutePartyCommand(Command:name, Message:string)` (Server Reliable) → BP `PartyCommand(Command, Message)` — a **name-switch**, but **7 of 8 cases are EMPTY BP stubs**: `Invite`, `Leave`, `Promote`, `Remove`, `Disband`, `Accept`, `Decline` all fall straight to `return` (name labels only). **Only `Roll` has a body** → `Server_PartyLeaderGetRoll(1, 100)` (native). ⇒ the real create/invite/accept/leave/kick/leader/disband logic is **NOT in Blueprint** — it rides the native **TCP 0x27** party sub-ops (invite/accept/decline/leave/disband/kick/change-leader/set-target), dispatched server-side (Ghidra).
- **Roll (the one live BP path):** c2s `Server_PartyLeaderGetRoll(1,100)` (native send); s2c **`OnClient_ResultPartyRoll(RollerName, minRollValue, maxRollValue, resultValue)`** (real BP, broadcast to the party).
- **Seeking party:** `Server_RefreshSeekingPartyByFilter(FilterDetails, bGetServerList)` → `SocialGameState_C.SendRefreshSeekingPartyByFilter(...)`; `Server_RemoveSeekingParty()` → `SendRemoveSeekingPartyInfo(...)` (list mgmt native). Client mirror: `MMOPlayerState.isPartySeeking` + `OnClientSeekingPartyStatusUpdate`.

**Membership model (real BP on `MMOPlayerState_C`):** `PlayerPartId:int` (`> -1` = in a party; the gate every helper checks; RepNotify OnRep_PlayerPartId/OnRep_PartyID), `isPlayerPartLeader:bool` (leader; RepNotify OnRep_PlayerPartyLeader), and **`PartObject.PartUser[]`** = the member list (each entry has `.NativePlayerPawn` + `.GetPlayerId()`), populated natively (replicated party container). Enumerators: `GetPartyPlayer(PlayerID)` (match by GetPlayerId → NativePlayerPawn), `GetPartyPlayerList()` (all members' pawns — the loot loop uses this). Invite popup: `OnClinetStatePartyInvite(LeaderName)`; frames via Create Party Frame / OnClinetSend/Insert/RemovePartFrame + UpdatePartHp_Mp / UpdatePartyHP/MP/EquipDuration. **The server owns the party; the client mirrors it in `PartObject.PartUser[]` keyed by `PlayerPartId`.**

**Loot sharing (real BP distributor):** `MMOPlayerCharacter_C.ServerLootItemGet(Slot, DropBox)` (Server Reliable, ~4.4 KB body):
1. `LocalOpenLot.BoxLootFindItem(slot)` (native) locate item.
2. **`NpcItemGet(BoxOwnerNPC, slot, item, out Status, out bSendToLogos, out pReceiver, out SendPartyAll)`** (native) — **applies the loot rule**: picks the recipient + sets `SendPartyAll`. (The loot-mode decision lives HERE → Ghidra.)
3. single-recipient → `pReceiver.GiveItemCPPNewWithLog(...)` (native grant); **party-all** (`SendPartyAll`) → loop `GetPartyPlayerList()` × `PartyLootNotification(ItemID,Count,RecvPlayerName,Slot)` + `LootNotificationMultiCast(...)` + grant.
4. failures → `LootError(text("Loot Drop Failed"/"Rob Item Failed"/"Far Distance"/"Inv Slot Or Height"/"Loot Not Item Slot"/"Loot Error"/"Null Player"))`.

**ELootErrorCodes tie-in (reconfirms F6):** the codes {SoloCoin 1, PartyCoinDistribution 2, Notification 3, ItemGivenAway 4, ToUs 5, NoRoom 6, PartyAll 7} are **distribution/outcome codes consumed inside native `NpcItemGet`** — SoloCoin1/PartyCoinDistribution2 = gold solo vs party split (native formula), Notification3 = the PartyLootNotification feed, ItemGivenAway4/ToUs5 = the single-pReceiver branch, PartyAll7 = the GetPartyPlayerList loop. **`LootError` carries a plain FString/FText (→ GameLogsLogLootError chat log), NOT the enum — no client enum→text table** (F6 confirmed).

**Experience sharing:** NO BP split body — `OnChangeExpClinet(iExpValue)` + the gold path are **display only** (GameLogsLogGold/chat-HUD). **The kill-exp/coin split is entirely server-side (native)** → Ghidra; not reconstructable from client BPs.

**Native leaves to Ghidra (Phase 5 party core):** TCP 0x27 party sub-op dispatch + c2s sends (ServerStatePartyInvite/ServePartKickPlayer/ServerPartChangeLeader/accept/decline/leave/disband/SendPartyTargetId); `Server_PartyLeaderGetRoll`; `NpcItemGet` (loot-mode decision); `GiveItemCPPNewWithLog`/`BoxLootFindItem`; `PartObject`/`PartUser[]` population; the exp/coin split formula.

## Q9 — party natives (Ghidra, static, 2026-12-22; Phase 5 party core)
**(a) TCP 0x27 party sub-ops.** The `NativePlayerState` Server* RPCs are exec thunks that net-deserialize their int args then call `FMMOClinetSocket_Send0x27SubNN_*` (so party management = zone-TCP opcode **0x27** with a sub-op byte):
| c2s RPC | 0x27 sub | fields |
|---|---|---|
| `ServerStatePartyInvite` @0x1455665A0 | **0x03** PartyInvite | **1× int32** (invited player id) |
| `ServePartKickPlayer` @0x14555FD10 | **0x08** PartyKickMember | 1× int32 (member id) |
| `ServerPartChangeLeader` @0x145562BA0 | **0x09** PartyChangeLeader | 1× int32 (new leader id) |
| `SendPartyTargetId` @0x14555E3B0 | **0x31** PartySetTarget | 1× int32 (target id) |
| `ServerStatePartyInviteClan` @0x145566690 | (vtable+0x910) | 1× int32 |
(`ServerStatePartyInviteAccept`/`...Decline` land mid-instruction in Ghidra — same thunk shape, adjacent sub-ops in the 0x03-family; accept/decline carry the inviter id.) Each exec thunk deserializes the int(s) via the standard `func_0x1416ca0f0` net step, so the wire is `[0x27][sub][int32…]`.

**(b) PartObject / PartUser[] + PlayerPartId / isPlayerPartLeader.** These are **native, server-replicated** — the fill is NOT in client code; the client receives them through replication (RepNotify `OnRep_PlayerPartId`/`OnRep_PartyID`, `OnRep_PlayerPartyLeader` on `MMOPlayerState`, per Q8). `PlayerPartId` (`>-1`=in a party) and `isPlayerPartLeader` are written by the server party-state record; `PartObject.PartUser[]` (the member array, each `.NativePlayerPawn`+`.GetPlayerId()`) is the replicated party container. No client writer exists → the authoritative party membership is server-owned (needs the server record / a capture to see the exact fill order).

**(c) `NpcItemGet` — REAL body (not a stub), the loot/coin/exp distributor.** `@0x14554F440` is the exec thunk (deserializes 7 params) → **real body `0x1457A1520`**. It selects the recipient + applies the reward and sets the outcome code (`*param_5` = `ELootErrorCodes`):
- **1 SoloCoin** — gold to the solo looter; **2 PartyCoinDistribution** — gold split across party members **within 50.0** of the corpse and alive, mode `_DAT_14beeb6b8`: **1** = even split (`amount / memberCount`), **2/3** = weighted by each member's `+0x1051` (contribution/level). Each share then gets premium% (`g_PREMIUM_ITEM_TSet` by `+0x106e`) + rate bonuses (`DAT_14c48def2`, `+0x14b7`, `+0x1e3c`, `+0x2ac`, event `+900`) and is credited via `vtable+0x1010(self,3,amount,…)`.
- **4 ItemGivenAway** (item to another player, `pReceiver != self`) / **5 ToUs** (item to self; also sets `*param_8=1`); the recipient is re-selected via `func_0x14578aa00` if out of 50.0 range/invalid; **6 NoRoom** if `FUN_14577d6d0` (inventory room) fails; **7 PartyAll** when `cStack_114 == 0xBE` (a special all-party item). The item-grant leaf is `GiveItemCPPNewWithLog`.
→ **So the loot MODE is real and decoded; the gold/EXP split formula IS here (NpcItemGet), not a stub** — no "needs a capture" for the split.

**(d) Max party size + client pre-send checks.** The `PartyCommand` BP cases are **empty stubs** (Q8), so the client runs **no Blueprint pre-send checks** before the 0x27 sends; the `NativePlayerState.Server*` thunks just serialize the id(s) and send. The **max party size is not an inline client constant** in these bodies — it is enforced by the server party container (`PartUser[]` capacity) → **needs the server record / a capture** (the one Q9 residue; everything else is decoded).

## R1/R2/R13/Q9 corrections + P6-R8 (static, 2026-12-22)
**R1 — `InvitePartID` (`NativePlayerState +0x3FC`):** written by the s2c **`ClinetStatePartyInvite`** (@0x14551A010), which deserializes **(FString LeaderName, int32)** then calls `vtable+0x908` (the BP invite-popup event `OnClinetStatePartyInvite`). The **int32 is the party id** of the inviting party → stored as `InvitePartID`; `LeaderName` is the display name. So InvitePartID comes from that int field of the invite record (a party id, not the invitee's UserId).
**Q9 invite wire — CORRECTED:** `FMMOClinetSocket_Send0x27Sub03_PartyInvite @0x14566B200` writes exactly **`[0x27][0x03][int32]`** — **ONE int32** = the invited player's id (`param_2`); the c2s `ServerStatePartyInvite` RPC's apparent 2nd int is not placed on the wire. (My Q9 "2× int32" was wrong; the capture's single int32 is right.) Guards in the send: skip if target == self (`+0x2ac`), state `+0x168`!=3, party object present.
**R2 — party-frame receive side:** the invite notify is `ClinetStatePartyInvite(LeaderName:FString, partyId:int32)`. The member-array / leader / party-id FILLS (`PartObject.PartUser[]`, `PlayerPartId`, `isPlayerPartLeader`) arrive via **replicated properties** on the native party container (RepNotify `OnRep_*`, Q8/Q9b) — the exact member-element widths are in that replicated layout; the TCP-0x27 s2c member-set receive handler (if any) is the deferred native-dispatch item. So the member widths = the replicated `PartObject` property list (native) → still needs the native layout / a capture.
**R13 — OnDeathNative 60/100 is from the VICTIM:** in `0x1457A2840`, `MMONativePlayer_GetActorDistance(param_1, member)` uses `param_1` = the **victim** (monster branch: the dying NPC, `+0x1e0` is the is-monster flag; player branch: the dead player; `param_2` = the killer, used only for the same-kill counter `+0x3bd`/`+0x1dec`). So the share range is measured **from the victim to each candidate party member**, in both branches (corrects my Q4-pin "killer"; agrees with formulas-progression-loot §2).
**P6-R8 — NpcItemGet holds NO experience arithmetic (correction):** `NpcItemGet` body `0x1457A1520` distributes **GOLD** (Coin item 900000000, via `vtable+0x1010(x, 3, amount)` with premium/rate bonuses) + **ITEMS** only. There is **no party-EXP formula** in `0x1457A1520` nor in the visible `OnDeathNative` math (which handles quest/collection kill-credit + the same-kill anti-farm, not XP). The earlier Q9 label "loot/coin/EXP distributor" is **corrected to loot + coin (gold + items)**; the **party EXP split is a separate server path** (the exp-award function, `RecvUserExpServer`-class, not these bodies) → **close the party-exp-split as needs-a-capture / the exp-function body**.

## P6-R4 — port details of the gold/loot split (from NpcItemGet 0x1457A1520, 2026-12-22)
**Receiver choice:** `func_0x14578aa00(self, victim, itemId, amount)` returns the **top-damage owner** (`pReceiver`); if that owner is dead (`vtable+0x1060`) or `GetActorDistance(pReceiver,victim) > 50 m`, it is re-selected via the same call; invalid → no reward (`*param_5=0`).
**Gold base + bonuses (each added as `(rate × base)/100`, integer → truncated):** base = the drop gold `iVar6`. Bonuses summed: **premium%** (`g_PREMIUM_ITEM_TSet[player+0x106e]+0x18`), **event rate** (`_DAT_14bee5a00` gate, `× _DAT_14bee5a08`), and the rate fields **`DAT_14c48def2`** (global server gold-rate), **`player+0x14b7`** (byte rate), **`player+0x1e3c`** (int rate), **`player+0x2ac`** (int rate) — these are the "three/four unnamed rate fields" (all `(field×base)/100`); plus a **guild** bonus (`guildObj+0x3a4 ×base/100` when the clan is active) and an **external/booster** add `FUN_1457c84d0(self,7,0x16,base,1)`. Final credit = `vtable+0x1010(recipient, 3, base + Σbonuses + external, playerState)` (code **3** = give-gold/currency).
**Rounding / remainder:** the **party split is integer division with the remainder DROPPED** — even mode (`_DAT_14beeb6b8==1`): `share = amount / memberCount`; weighted mode (2/3): `share = (int)((member+0x1051 / Σcontrib) × amount)` (float→int truncation). No remainder redistribution; each share then gets the per-recipient bonuses above. Party members qualify only if **alive and within 50 m** of the victim.
**The 0xBE item column:** `cStack_114 == 0xBE` (the looked-up item's type byte) → sets `*param_5 = 7` (**PartyAll**) — the item is force-distributed to the whole party regardless of damage.
**Loot multicast recipients:** the party-all branch loops `GetPartyPlayerList()` (every member) calling `PartyLootNotification(ItemID,Count,RecvPlayerName,Slot)` (Client Reliable, per member) + `LootNotificationMultiCast(ItemID,Count,PlayerName)` (Multicast Reliable, all nearby clients) — from Q8.
**`OnClient_ResultPartyRoll` carrier:** s2c `OnClient_ResultPartyRoll(RollerName, minRollValue, maxRollValue, resultValue)` on `SocialSystemComponent_C` (E107), broadcast to the party after a `Server_PartyLeaderGetRoll(1,100)` — the loot-roll result display (Q8).

## P6-R5(a) — party finder (static, 2026-12-22)
Two surfaces. **(1) Seek-board (the filtered "finder"):** c2s `SocialSystemComponent_C.Server_RefreshSeekingPartyByFilter(FilterDetails:SeekingPartyFilter, bGetServerList:bool)` → native `SocialGameState_C.SendRefreshSeekingPartyByFilter`; `Server_RemoveSeekingParty()` → `SendRemoveSeekingPartyInfo`. **`SeekingPartyFilter`** (8 verified members): `userNation`(Nation 3b), `FindType`(i32), `byMinLevel`, `byMaxLevel`, `bLocationIndex`, `byClassType`, `bySearchPageStartIndex`(pagination), `ePartyType`(**EFindPartyType**: 0 Anything,1 PVE,2 PVP,3 Quest,4 GroupDungeon,5 Farm). A player "opens" a seek by registering (sets `MMOPlayerState.isPartySeeking` @0x388; s2c TCP-0x27 `party_seeking_set(actor_id:u64, is_party_seeking:u8)`, BP `OnClientSeekingPartyStatusUpdate` E92); others pull the paginated list. **No "join-from-board" RPC** — joining goes through the normal **0x27 invite** (sub03 `party_invite(int32 id)` / `party_invite_accept(int32)`). The seek-entry list payload is server-owned → needs a capture. **(2) autoParty / squad:** c2s `MMOPlayerController_C.autoParty` (no params) → s2c `ClientShowMatchMakingWidget(Msg)`; the real queue = TCP **0x41** `squad_game_find_match(squad_action:u8=1, player_count:u8 1..4, players:[{player_id, player_name}])` / `squad_game_cancel_find_match(=2)` (`SendSquadGameFindMatch` @0x145668E10 / cancel @0x145668C90); `EMatchMakingActions{None0,addPlayerToEvent1,getPlayersInEvent2,removePlayerFromEvent3,removeDisconnectedPlayerFromEvent4}` (server verb). **`seek_open`** = a key in the clan `handshake_login.character` object (socketio clan); meaning UNRESOLVED (guessed 0, sent as captured) → needs a capture. **`ClinetroomTargetMaster` is NOT the finder** — it's the s2c event-room boss/crystal HP banner on MMOPlayerState (`AIName:str, DefenseString:str, MaxHp:i32, hp:i32, Mage_SSID:i32`; BP `OnClinetroomTargetMaster` E104 renders the shared defense-room boss/crystal banner; Mage_SSID = crystal session id).

## R2 — party-frame RECEIVE side = s2c RPCs on NativePlayerState (static, 2026-12-22; resolves the "0x27 receive handler")
The member array / leader / party-id are NOT delivered by a TCP-0x27 s2c parse and NOT by raw PartObject property replication — they arrive as **reliable s2c RPCs on `NativePlayerState` (MMOPlayerState_C)**, each carrying `MMOPartyFrame` member structs:
- **`ClinetSendPartFrame(PartyID:i32, LeaderID:i32, PartyFrame:array<MMOPartyFrame>)`** (net idx 35) — the **full roster push**: party id + leader id + the whole member array.
- **`ClinetSendInsertPartFrame(PartyID:i32, PartyFrame:MMOPartyFrame)`** (idx 34) — **add one member**.
- **`ClinetRemovePartFrame(ID:i32)`** (idx 31) — **remove a member** by id.
- **`ClinetSendGameMasterParty(TeamID:u8, TeamName:fstring, PartyFrame:array)`** (idx 33) — the GM/team-party variant.
- Per-player **`PlayerPartId` (int32 @0x3B4, −1 = not in a party)** rides the TCP **0x03 compact-spawn** block (so every spawned player's party id is known); `OnClientParty(PartyId, …)` is the BP party-state event.
**`MMOPartyFrame` (the member element, 12 members, verified):** `PlayerName:fstring, PlayerID:i32, PlayerClass:i32, PlayerLevel:i32, MaxHp:i32, hp:i32, MaxMP:i32, mp:i32, RepID:i64, NeedEquipRepair:bool, NeedWeaponRepair:bool, PlayerAwakeLevel:i32`. So the client's party frame = {party id, leader id, member[]} where each member is this struct (name/class/level/HP/MP/awake + repair flags + the i64 RepID). The native 0x27 is the C2S party-command side (Q9); the s2c side is these RPCs. R2 resolved — no separate native 0x27 receive dispatch needed.

## MMOPartyFrame.RepID + PlayerID meaning (static, 2026-12-22)
**`RepID` (i64) = the member pawn's `IRep`** — i.e. `MMORelplicationComponet.IRep` (int64), Rise's own **replication id** (not a UE NetGUID, not an account id, not the character id). Evidence: udp.md:442 "Replication id (MMORelplicationComponet.IRep, int64); local-pawn `character:iRep`, peer-pawn `world:IRep`"; actor.toml:2208 — `MMORelplicationComponet { ReplicationType RepType @0xC0; int64 IRep @0xC8 }`, `ReplicationType{PlayerRep 0, AIRep 1, OtherRep 2, DisableRep 3}`, and `MMOClient_ResolveActorByRegistry @0x14565FE00` resolves an actor by this IRep. So the party widget uses `RepID` to **bind the frame to the member's live in-world pawn** (to follow HP/MP/position); **`0` = none** when the member has no replication channel (out of view). (The same i64 IRep rides the 0x03 compact-spawn and ModularPlayerCharacter_C @handle 56.)
**`PlayerID` (i32) = the character/player id** — the STABLE identity used as the frame key: the HP/MP push `UpdatePartHp_Mp(mode, PlayerId, MaxValue, Value, …)` and the roster update `ClanPVPUpdateListById(PlayerId,…)` match a frame by **PlayerId**, not by RepID. So PlayerID is the character/player id (NativePlayerState PlayerId), NOT a transient player-state object id. (Numeric confirmation against capture proxy-26000 — RepID == the member's IRep, PlayerID == the member's character id — is the capture-side check; the static roles are as above.)

## The one captured party (Phase 5 Task 7, 2026-12-22)

Capture `full-proxy-20261206-190608`, zone session of Death Valley: the recording player invites another player, who accepts. Read with `ro-pcap walk-zone` and `walk-tcp`; the roster call, which the tool only counts, was read by hand at the bit positions of the known ids. No ids or names here.

| Frame | Direction | What |
|---|---|---|
| 21937 | c2s | tcp 0x27/0x03 `party_invite`, the invited player's id |
| 22140 | s2c | udp `ClinetSendPartFrame`: party id, leader id, two `MMOPartyFrame`, **the leader first** |
| 22146 | s2c | tcp 0x27/0x06 `party_membership_set` twice, the new member first (not leader), then the leader; frame kind **plain** |
| 22787 | s2c | tcp 0x08/0x04 and 0x08/0x03 about the **other** member: the end of a buff of a member is told to the party |

**Proven by it:**
- `PlayerID` of a frame is the id `party_invite` named: the character id. `RepID` is the `actor_id` of the member's own 0x27/0x06 record. The order of the 12 members and the `array<MMOPartyFrame>` type hold.
- Three more 0x27/0x06 (17034, 18615, 21397) are about players of **other** parties, one with −1: the record goes to whoever sees the player, not only to its party.
- Between the invite and the end of the session **no** 0x27/0x15 `write_log_from_server` came to the inviter: neither type 0 (invite) nor type 4 (join). The table and the order further above say otherwise and are not followed.
- With the roster came `Client_SyncAllPartySkillDepot` and `Client_SyncPartySkillDepot` (2 calls each in the session; Phase 6).

**Not in any capture:** a decline, a kick, a leave, a disband, a change of leader, the invited player's side, a third member (`ClinetSendInsertPartFrame`), a member in another zone.

## The party board: the clan socket (Phase 6 Task 8, 2026-12-22)

Read from the cooked Blueprints of the build of 2026-12-04: `PartySekking/SekkingParty`, `SeekingPartyLineInfo`, `MMOPlayerController.SeekingGenericEvent`, `SocialSystemComponent`, `ClanSubSystem`. This closes the finder half of P6-R5 and **corrects "the seek-entry list payload needs a capture"** above.

**c2s, event `party-seek`.** Values are strings unless noted.

| `action` | Other keys | Sender |
|---|---|---|
| `list` | none; or one of `page` (from 1), `search`, `zone` ("All" or a name of the client's zone box), `min_level` with `max_level` | the window; **each filter comes alone** |
| `new` | `title` (the text with "[Member] " or "[Leader] " in the client's language before it, or the selected quest or dungeon), `type` (index of the purpose box = `EFindPartyType`), `jobs` (array with the index of the class box: 0 every class, 1 warrior, 2 rogue, 3 mage, 4 priest), `min_level`, `max_level`, `role` (number: 1 the player leads a party, else 0), `zone_id` (number), `zone` (the client's name of it), `current` ("n/8") | `SekkingPartyEmit` |
| `delete` | none | `SekkingPartyDelete` |

`my_list`, `update` and `delete` with an `id` are sent only by buttons of the GM test panel `ClanSubSystem`, with fixed test values.

**s2c, event `party-message`** (not `message`), by `action`:

| `action` | Keys read | Effect |
|---|---|---|
| `list` | `page_count`; `results[]`: `character_id`, `character_name`, `title`, `role`, `jobs`, `type`, `min_level`, `max_level`, `level`, `awakelevel`, `class`, `nation`, `zone_id`, `zone`, `current` | the board. The entry with the own name goes into its own line |
| `new` | none | the player counts as entered, sends `ServerChangeSeekParty(1 or 2)` and asks for the list |
| `delete` | none | the entry is gone, `ServerChangeSeekParty(0)`, and the list again |
| `my_list` | `seek_open` | the state itself: 0 none, else entered. **`seek_open` of `handshake_login` is the same value** |
| anything else | none | nothing |
| each of them | `message`, when it is not empty, with `type` as its title | a warning line |

- `role` 0: the button invites that player (`ServerStatePartyInvite`). `role` 1: it asks its leader, `Server_SeekPartyCanYouAddMeRequest(character_id)`. The client does either only in the same zone, and the second only without a party.
- In a war or PK zone the window hides entries of the other nation.
- `Client_SeekPartyCanYouAddMeRequest(PlayerID, PlayerName)` opens a dialog at the leader; the leader answers with a normal invitation or not at all.
- **`ServerChangeSeekParty` and `isPartySeeking`:** 0 no, 1 a leader looks for members, 2 a player looks for a party.
- `ClinetSendSeekingPartyStatusUpdate.ZoneArrayAll` is `TArray<ZoneNetWorkOnlineServer>` (type of the event's parameter in the client's `ChatWidget`). No asset calls `Server_RefreshSeekingPartyByFilter` or `Server_RemoveSeekingParty`: the RPC board is the old one.
