# Phase 2 RE — Tasks 3–8 results (peer: RiseOnlinePOC session)

Author: RE peer (C:\riseonlinepoc toolchain). Each claim is tagged **[verified]** (read
directly from the live client reflection / Ghidra / byte-exact capture), **[observed]**
(seen in one capture or one live state, may not generalise), or **[guessed]** (inferred,
needs confirmation). Sources cited as `file:line`, live reflection as `Class.Member @addr`
(RiseOnline-Win64-Shipping.exe, pe_hash CF4180501397F000, build 3794, live PID 26452,
2026-12-10). No session keys, no pcap bytes copied, no other players' identity data (R-SEC-1).

"Catalog change" blocks are proposals for the Task 15/16 implementers to apply to
`cat/udp/...`; they are not applied here.

---

## Task 6 — Channels offline (R-06, R-07)

### Verdict
Zone-channel ("Dorion 1/2") list, numbering, per-channel rules, and the change RPC are
now **live-verified**. The only still-open items are the exact on-the-wire handoff after
the change RPC and the per-channel port split — both need a multi-channel capture (not
in any capture we have) and belong to **Task 13**.

### R-07 — numbering + naming  [verified]
- Each channel of a zone is a distinct **wire zone number**, carried per channel row in
  `ZoneNetworkChannel.m_nZoneNumber` (see struct below). The 0x35 zone card names it
  "`<Zone> n`". Mapping from the poc client 0x35 field table (Ghidra DAT_14BEEB42C,
  poc `server/components/zone-tcp-server.js:388-404`): **Dorion 1..5 → 7000..7004**,
  **Lunaskar 1..2 → 2000..2001**. So **Dorion channel 2 = zone number 7001.** [verified]
- 0x35 handler `MMOClient_Handle_0x35_ZoneInfo @0x1456422A0`; captured 0x35 decodes to
  "Dorion 1" → our only capture is channel 1. [verified name / observed ch1-only]
- **Port model** (R-07 "7001/27001"): the zone NUMBER is verified per channel; the
  client reaches an instance via the login `/servers` reply `KanalIP`/`KanalPort`, and the
  zone TCP cipher stream runs at **KanalPort + 20000** (poc zone-tcp-port-transform; our
  capture KanalPort 6000 → TCP 26000). Whether each channel is a separate port
  (TCP=zone_number, UDP=zone_number+20000 ⇒ Dorion ch2 = 7001/27001) or a shared port with
  the channel bound in the handoff token is **[observed for ch1 / guessed for the split]** —
  needs a second channel's `/servers` reply. → **Task 13.**

### R-06 — channel list, current-channel rules, change RPC  [verified]

**`zoneChannelInfo` = `TArray<ZoneNetworkChannel>`** on `SocialGameState_C @offset 5008`
(ArrayProperty, elem 40B, replicated + RepNotify `OnRep_zoneChannelInfo`). It is pushed to
the client over the UDP netconn (GameState replication) and the UI rebuilds in the RepNotify.
Live array was **count=0** in our single-channel Dorion-1 session (the list is only populated
where a zone actually has >1 channel). [verified layout / observed empty here]

**`ZoneNetworkChannel`** (`//Script/RiseOnline/ZoneNetworkChannel`, 40B) [verified]:
| field | off | type | meaning |
|---|---|---|---|
| `m_nZoneNumber` | 0 | int32 | the channel's wire zone number (7000, 7001, …) |
| `ZoneName` | 8 | FString | "Dorion 1" etc. |
| `ZoneSpesificParameters` | 24 | ChannelSpesificRulesData | per-channel rule flags |

> Note: **no user-count / MaxUser / load field** — the channel list carries only
> number + name + rule flags. Any "channel load" UI is NOT fed from this struct. [verified]

**`ChannelSpesificRulesData`** (`//Script/RiseOnline/ChannelSpesificRulesData`, 12B) [verified]:
`ChannelId:int32@0`, `IsRowEnable:bool@4`, `IsCraftingDisabled:bool@5`,
`IsFishingDisabled:bool@6`, `IsAllDropDisabled:bool@7`, `IsItemDropDisabled:bool@8`,
`IsGoldDropDisabled:bool@9`. The current channel's copy is
`SocialGameState_C.CurrentChannelSpesificRules @offset 5024`; live value this session =
`{ChannelId=1, IsRowEnable=false, …}` → current channel is **ChannelId 1** (Dorion 1). [verified struct / observed value]

**Change RPC = `MMO_Native_Player.ServerChangeChannel(ChannelNumber:int32)`** @0x7FE8DE50A6B8
(native, server exec — FUNC_Net|NetServer|Native, flags 0x04024001). The player picks a
channel from `zoneChannelInfo` and the client calls this server RPC with the target
`ChannelNumber` (the `ChannelId`, 1..n — NOT the zone number). [verified it exists + sig]

> **Do NOT confuse with chat channels.** `SocialSystemComponent_C.Server_JoinChannelID(ChannelType:byte, ChannelId:int)` @0x7FEC3E42D7E0 and the whole `SocialSystemComponent_C` channel family (`JoinGlobalChannel`, `GetGlobalChannelInfoByID`→`ChatChannelInfoDT{ID,Name,Type}`, `SetTradeChannelID`, `SetGeneralChannelID`, `GetChannelName`, `CompareChannelTypeID`) are the **EChatChannel** (General/Trade/…) system, not the zone channel. The earlier R-06 ambiguity ("Server_JoinChannelID vs ServerChangeChannel") is resolved: **zone channel = ServerChangeChannel; chat channel = Server_JoinChannelID.** [verified]

**Change gate**: `bCanChangeChannelState @149a2f4b8` (client-side flag checked before allowing
a switch). Exact conditions (combat / cooldown) **[guessed]** → Task 13.

**Handoff model** [observed symbols / guessed ordering]: `EDoTeleportType` =
`{None=0, Channel=1, Gate=2}` (`//Script/RiseOnline/EDoTeleportType`) [verified]. A channel
change is a teleport of type **Channel(1)**. Unlike the GATE path, `MMO_Native_Player` exposes
**no dedicated client channel-reply RPC** (gate has `ServerPlayerGateTeleport`,
`Client_GateTeleportCostError`, `OnClientGateTeleportCostError`, `IsBlockedTeleportUsage`,
`Client_TeleportBlockStatusRep`), so the channel handoff reuses the generic teleport/beacon
path: `ServerChangeChannel(n)` → World teleport type Channel → `BeaconTeleportUser{ ZoneKanalID=n,
ZoneAdress, ZonePort, TeleportHash }` (`cat/udp/structs.toml`) → reconnect to the channel's zone
TCP with **0x01 LoginType 2** → new 0x35 "Dorion n" (same shape as a zone change, R-05). The
exact wire sequence is NOT in any capture → **Task 13** (needs a live channel switch or the
official session).

### "Which number does Zone store?"  [verified-ish]
`CurrentChannelSpesificRules.ChannelId` is the **channel index (1..n)**, while
`ZoneNetworkChannel.m_nZoneNumber` is the **wire zone number** (7000+). The poc stores the
zone NUMBER in `game.character.zone` (= 7000 for Dorion 1; poc `/select-character`
`m_nZoneNumber:7000`). So `PlayerInfoDb.Zone` / `game.character.zone` = the **main zone's
base number** (channel folded in as number+%, i.e. 7000..7004), not a separate 1..5 index. [observed]

### Node/poc reference (2-channel model)  [Node reference, K2 — behavior not wire-authoritative]
The user confirms the real game has ≥2 Dorion channels (a live channel switch exists); our
single live session only had 1, so the Node prototype (C:\riseonlinepoc) is the multi-channel
reference:
- **Two distinct channel representations:**
  1. **Login `/servers`** returns a per-server `KanalList` whose `results[]` rows are
     `{ID, KanalID, KanalIP, KanalPort, Status, High, Name}` (poc `login-http-api.js:716-759`,
     from static analysis of `MMOInstance.uexp` — double-wrapped `results`). So **each channel
     has its own `KanalIP:KanalPort` at login time**; the client dials KanalPort (+20000 for the
     cipher stream). The shipped poc ships one kanal (KanalID 1, port 6000) but the structure +
     `zone-manager` support N. This is the login-time channel pick.
  2. **In-game `SocialGameState_C.zoneChannelInfo`** (the `ZoneNetworkChannel` array above) is the
     in-world channel-switch list; it is **UDP RepLayout handle 27** on SocialGameState_C and is
     sent **lazily at channel-open** (non-periodic; poc `zone-udp-server.js:737`,
     `state/social-game-state.js:16`).
- **Channel-change handoff (Node model):** `changeChannel(sessionKey, newChannelId)` →
  `joinZone(sameZoneId, newChannelId)` (poc `zone-manager.js:106-110`) — i.e. a re-join of the
  SAME zone to a different channel instance. Consistent with the EDoTeleportType::Channel teleport
  + reconnect model above. Trigger in the poc is `game-server.js:383`
  (`this.zones.changeChannel(session.sessionKey, data.channelId)`). [Node reference]
- **Port split, reconciled:** the in-zone identity is `m_nZoneNumber` (Dorion ch2 = 7001), while
  the login endpoint is the per-kanal `KanalPort` from `/servers`. Whether the real Dorion-ch2
  KanalPort is 7001/6001/etc is still unconfirmed (poc ships only ch1 @6000) → Task 13 needs a real
  2-kanal `/servers` capture.

### Catalog changes proposed (Tasks 15/16)
```
# cat/udp/structs.toml  (reconcile with existing :47-87)
[ZoneNetworkChannel]         # //Script/RiseOnline/ZoneNetworkChannel, 40B
  m_nZoneNumber   int32   @0     # wire zone number of the channel
  ZoneName        FString @8
  ZoneSpesificParameters ChannelSpesificRulesData @24
[ChannelSpesificRulesData]   # //Script/RiseOnline/ChannelSpesificRulesData, 12B
  ChannelId         int32 @0
  IsRowEnable       bool  @4
  IsCraftingDisabled bool @5
  IsFishingDisabled bool  @6
  IsAllDropDisabled  bool @7
  IsItemDropDisabled bool @8
  IsGoldDropDisabled bool @9

# cat/udp/classes/social_game_state_c.toml  (was :575)
  zoneChannelInfo            ArrayProperty<ZoneNetworkChannel> @5008  replicated, repnotify=OnRep_zoneChannelInfo
  CurrentChannelSpesificRules ChannelSpesificRulesData         @5024

# cat/udp/rpcs — ZONE channel change (NEW; distinct from the chat Server_JoinChannelID @:2952)
[MMO_Native_Player.ServerChangeChannel]   server-exec RPC
  ChannelNumber  int32   # target ChannelId (1..n), not the zone number
# mark cat/udp/rpcs/social_system_component_c.toml:2952 Server_JoinChannelID as CHAT (EChatChannel), not zone.

# enum
[EDoTeleportType]  None=0  Channel=1  Gate=2
```

### Task 13 checklist (still open, K113 Q1)
- [ ] Wire handoff after `ServerChangeChannel` (BeaconTeleportUser fields + reconnect 0x01 LoginType 2) — needs a live channel switch / official session.
- [ ] Per-channel **port**: is Dorion ch2 served on 7001/27001 (own port) or a shared port with channel in the token? — needs a multi-channel `/servers`.
- [ ] `bCanChangeChannelState` exact conditions (combat/cooldown) + NMT_Welcome level for channel n.
- [ ] Confirm `zoneChannelInfo` population (a real multi-channel zone) — our capture had it empty.

---

## Task 3 — relevancy distances + remote PlayerState (R-01, R-15)

### Verdict
Relevancy is **distance-based (AOI)** with a per-class cull radius; only `WorldSettings` and
`SocialGameState_C` are always-relevant (opened at join). A remote player's `MMOPlayerState_C`
is **owner-only** — other players never receive it; their name/nation/clan arrive over the zone
**TCP** (0x03/0x06), not via replication. All CDO values below are **[verified]** by live
`read_instance` on the class CDOs today (PID 26452). The open/close DISTANCE measurement from
crowded captures is **not done here** (no multi-player capture in my toolchain — that is the
peer's `peer-res` capture set); the CDO radius is the authoritative enter radius to validate
against → Task 13.

### R-01 — relevancy CDO table  [verified, live CDO]
| class | NetCullDistanceSquared | enter radius | bAlwaysRelevant | bOnlyRelevantToOwner | bNetUseOwnerRelevancy | NetUpdateFrequency | NetPriority | NetDormancy |
|---|---|---|---|---|---|---|---|---|
| `ModularPlayerCharacter_C` | 64 000 000 | **80 m** | false | false | false | 5 | 3 | DORM_Awake |
| `MMOPlayerState_C` | 64 000 000 | 80 m | false | **TRUE** | false | 2 | 3 | DORM_Awake |
| `NPC_C` (incl. merchants) | 64 000 000 | 80 m | false | false | false | 5 | 3 | DORM_Awake |
| `MerchantProxyLite_C` | 225 000 000 | **150 m** | false | false | false | 100 | 1 | DORM_Awake |
| `SocialGameState_C` | — | always | **TRUE** | false | — | — | — | — |
| `WorldSettings` | — | always | **TRUE** | false | — | — | — | — |
| AActor engine default | 225 000 000 | 150 m | false | false | false | 100 | 1 | — |

Notes:
- Pawns/NPCs/PlayerState are culled at **80 m** (the game overrides the 150 m engine default down
  to 64e6). `MerchantProxyLite_C` keeps the **150 m** engine default (a lightweight long-range
  merchant stand-in) — wider AOI than the full `NPC_C` merchant at 80 m.
- **Always-relevant (opened at join, never culled): `WorldSettings` + `SocialGameState_C` only.**
  No Dorion game-actor class is always-relevant (merchants = NPC_C live; teleport gates are
  DataTable+UI, not replicated actors — see Task 5). So the Phase-1 "open all level actors at join"
  can move to the 80 m AOI except for GameState/WorldSettings which stay always-relevant.
- Budget: pawns/NPC 5 Hz, PlayerState 2 Hz, priority 3; MerchantProxyLite 100 Hz / pri 1 (engine default, likely never actually hit since it's a proxy).

### R-15 — remote PlayerState / name tag  [verified + cross-confirmed]
- **`MMOPlayerState_C.bOnlyRelevantToOwner = TRUE`, `bAlwaysRelevant = false`** → a player's
  PlayerState replicates to its OWN owner only; **other players never receive it** (opposite of
  the UE `APlayerState` always-relevant default). Cross-confirmed by poc channel RE
  (`live-kick-investigation.md:99`: ch=4..27 peers are SimulatedProxy pawns; peer PlayerState
  channels never open; only own PlayerState (ch=20, `PlayerNamePrivate`) opens).
- **A remote player's name/nation/clan therefore does NOT come from replication.** It arrives on
  the zone **TCP**: s2c **0x03 / 0x06** `actor_spawn_compact_remote`
  (`MMOClient_Handle_0x03_ActorSpawn @0x1456410F0`, "contains charname FString"; poc
  `build0x03RemoteSpawn`, pcap frame 3419). Name FString is confirmed in that payload;
  the exact nation/clan byte fields in 0x03/06 are decoded in the Task 4 file (R-02/03). [verified name carrier; nation/clan layout → Task 4]
- Own-player identity for the local HUD: `PlayerNamePrivate` (handle 26, FString) on the own
  (owner-relevant) `MMOPlayerState_C` + 0x31 PlayerInfoDb. [verified]

### Capture-distance items (NOT measured here → peer / Task 13)
These need the crowded multi-player captures (peer `peer-res:39-40`), which I do not have; the CDO
80 m is the enter radius to validate against (R-TEST-5: record sample count + spread before measuring):
- peer-pawn OPEN distance (at the channel-open bunch) vs CLOSE distance (hysteresis).
- whether a channel close carries a `DestructionInfo` or only a close bunch (G-X-04).
- per-player visible count in the crowdiest capture (the AOI cap input).
If the measured open distance disagrees with 80 m by more than the recorded spread, the radius is a K113 Q1 point.

### Catalog changes proposed (Tasks 15/16 — relevancy facts in catalog/builds/2026-12-04/udp/)
```
ModularPlayerCharacter_C : NetCullDistanceSquared=64e6 (80m), bAlwaysRelevant=false, bOnlyRelevantToOwner=false, NetUpdateFrequency=5,  NetPriority=3
MMOPlayerState_C         : NetCullDistanceSquared=64e6 (80m), bAlwaysRelevant=false, bOnlyRelevantToOwner=TRUE,  NetUpdateFrequency=2,  NetPriority=3
NPC_C                    : NetCullDistanceSquared=64e6 (80m), bAlwaysRelevant=false, bOnlyRelevantToOwner=false, NetUpdateFrequency=5,  NetPriority=3
MerchantProxyLite_C      : NetCullDistanceSquared=225e6 (150m), bAlwaysRelevant=false, bOnlyRelevantToOwner=false, NetUpdateFrequency=100, NetPriority=1
SocialGameState_C        : bAlwaysRelevant=TRUE   (always-relevant; open at join)
WorldSettings            : bAlwaysRelevant=TRUE   (always-relevant; open at join)
# AOI rule: enter 80 m (pawns/NPC/PlayerState-owner), 150 m (MerchantProxyLite); exit = enter + hysteresis (guessed, needs capture); per-player cap guessed (needs crowdiest-capture count).
# Replication routing: do NOT replicate other players' MMOPlayerState_C (owner-only); deliver remote identity via TCP 0x03/0x06.
```

### Task 13 checklist (still open, K113 Q1/Q4)
- [ ] Measured open/exit distances + hysteresis from crowded captures (peer) vs the 80 m CDO.
- [ ] Per-player visible cap (crowdiest-capture count).
- [ ] Channel-close: `DestructionInfo` vs plain close bunch.
- [ ] 0x03/0x06 nation/clan byte fields (joint with Task 4).

---

## Task 4 — remote players on TCP + 0x02/0x02 movement broadcast (R-02, R-03)

### Verdict
The record layouts are **byte-exact verified** against the poc pcap walker. The remaining
R-02/R-03 questions (whether 0x03/0x05 is answered, the removal message, actorKind≠0 values,
0x02 timestamp re-basing, per-observer cadence) **all need a 2-client / crowded capture**, which
I do not have on my side — they go to the peer's capture analysis (`zone-20261204-141121-multi`,
crowded 22000/26000) and Task 13/15. R-PROTO-9: the server must REBUILD these from validated
`Unit` state, never forward the client blob.

### R-02 — remote players on TCP
- **s2c 0x03 / 0x06 remote spawn** [verified record]: handler
  `MMOClient_Handle_0x03_ActorSpawn @0x1456410F0` (sub-switched: 0x01 self, 0x05/0x06 list).
  List form (`PROTOCOL-SPEC:488`): `u32 entry_count`, per entry `u8 zone + u64 id` + inner sub
  (`0x01`: u32+u8; `0x03`: FString name). Carries the remote player's **name FString** — this is
  how the client learns a remote name (its MMOPlayerState_C is owner-only, R-15); the UDP pawn
  open gives appearance/equipment. poc `build0x03RemoteSpawn`.
- **Push vs request** [observed = push]: in captures 0x03/0x06 frames arrive as actors enter AOI
  (spread +17/+20/+44 s after self-spawn), not bunched after one request → the server **pushes**
  on AOI-enter. c2s **0x03/0x05** (actor-list request) exists but the poc only debug-logs it;
  whether the official server also answers 0x03/0x05 with a list is **[open]** (no request→reply
  pair isolated) → peer capture / Task 15.
- **Removal** [open]: no dedicated TCP "actor remove" opcode found; removal is almost certainly
  the **UDP actor-channel close / DestructionInfo** on AOI exit (ties to Task 3's DestructionInfo
  question), not a TCP message.
- **0x29 equip_item_visual_multicast** [verified record / observed]: server multicasts a player's
  equipment-visual change to observers; driven by c2s 0x29/01 SendEquipItem, 0x29/00 SendUnequip
  (poc `zone-tcp-server.js:1145`, ITER-60).
- **0x09 ACTOR_STATE_DELTA to observers** [verified]: `[op][u64 actorId][u8 zone][u8 stateByte]
  [u32 value]` (handler 0x145646700 → BP event 0x145634060); carries per-actor state flips incl.
  blink/spawn-protection (stateByte=3, value 4=on / 1=off). Observers get other actors' blink via 0x09.

### R-03 — s2c 0x02/0x02 movement broadcast  [layout verified byte-exact]
Handler `MMOClient_Handle_0x02_PositionBroadcast @0x145649A50`. s2c frame (type=1, ~46 B). Per-field value source for the Task 15 writer (source = canonical validated `Unit` field / server clock / constant — R-PROTO-9, no forwarding):

| off | field | type | value source |
|---|---|---|---|
| 0 | opcode 0x02 | u8 | constant |
| 1 | blobLen | u8 | computed (SmoothSync blob length) |
| 2 | actorKind | u8 | Unit kind — **0 = player [verified]**; NPC/mob/pet values [open] |
| 3 | syncFlags | u8 | server picks present fields from what changed (bits: pos0x01 rot0x02 scale0x04 vel0x08 angVel0x10 moveMode0x20 atPosRest0x40 atRotRest0x80) |
| +f64 | ownerTimestamp | f64 | sender UWorld::RealTimeSeconds — receiver orders by it; **verbatim-vs-server-rebase [open]** |
| +f64 | worldTimeSeconds | f64 | sender UWorld::TimeSeconds |
| opt | movementMode | u8 (if 0x20) | Unit.MovementMode |
| opt | x,y,z | 3×f32 (if 0x01) | Unit.Position |
| opt | yaw | u8 (if 0x02) | Unit.Rotation.Yaw, encoded b×1.40625° |
| opt | vx,vy,vz | 3×u8 (if 0x08) | Unit.Velocity, encoded (b−128)×19.68504 |
| opt | angVel | f32 (if 0x10) | Unit.AngularVelocity |

(poc `decodeSmoothSyncState`/`build0x02SmoothSyncState`; `cat/tcp/opcodes/movement.toml:203-211`.)
- **Cadence** [observed]: follows the mover's SmoothSync send rate, bounded by pawn
  NetUpdateFrequency 5 Hz (R-01); crowded captures carry 2363/2739 0x02 frames. Exact
  per-observer vs per-sender cadence not isolated → [open], 2-client capture.
- **Self-echo** [observed = none]: own pawn is AutonomousProxy (client-authoritative), server does
  not echo the player's own 0x02 back; confirm with 2-client.
- **Timestamp re-base on fan-out** [open]: verbatim sender ts vs server clock — needs a 2-client
  capture (compare mover send ts vs viewer-received ts).

### Catalog changes proposed (Task 15)
```
# cat/tcp/opcodes/movement.toml  (:203-211)  s2c 0x02/0x02 writer — field sources as table above; rebuild from Unit, never forward (R-PROTO-9).
#   actorKind: enum, 0=player [verified]; other values pending (open).
# cat/tcp/opcodes/actor.toml    (:1792-1795, :2030-2033)  0x03/0x06 list form: u32 count + per-entry {u8 zone,u64 id,[sub 0x01 u32+u8][sub 0x03 FString name]}. Push on AOI-enter.
# cat/tcp/opcodes/inventory.toml(:850)  0x29 equip_item_visual_multicast → observers, on c2s 0x29/00|01.
# 0x09 ACTOR_STATE_DELTA → observers: [op][u64 id][u8 zone][u8 stateByte][u32 value]; blink stateByte=3 value 4/1.
# Remote removal: model as UDP actor-channel close (DestructionInfo), NOT a TCP opcode (open; confirm Task 13).
```

### Crowded-capture results (decoded 22000+26000 proxy sessions)  [observed — analysis script `C:\riseonlinepoc\scripts\task4-crowd-analyze.js`]
Decoded crowded zone-TCP streams: dorion-26000 (s2c=3333, c2s=219) and lunaskar-22000 (s2c=2480,
c2s=166). The decoded frames have `{dir,op,sub,len,hex}` but **no capture timestamp** — all timing
below is from the per-frame SmoothSync `ownerTimestamp` (f64, the sender's own world clock). No player
name/id/key is reproduced (R-SEC); movers anonymised A1..An.

**0x02 layout correction** (from the poc handler `MMOClient_Handle_0x02_PositionBroadcast`): the s2c
frame is `[0]u8 0x02 [1]u8 sub(2=SmoothSync | 1=u32 move-event) [2]u8 actorKind [3..10]u64 LE actorId
[11]u8 blobLen [12..]blob`. (My earlier table omitted the **u64 actorId@3** and **blobLen@11** — the
SmoothSync fields start at offset 12. Catalog should carry actorId@3 + blobLen@11.) c2s own-move uses
sub **0x22 / 0x1f** (not 0x02).

(1) **c2s 0x03/0x05 IS sent AND s2c 0x03/0x06 is pushed** — both. Counts: c2s 0x03/0x05 = 39 (dorion) /
12 (lunaskar); s2c 0x03/0x06 = 23 / 9; s2c 0x03/0x05 = 2 / 2. Not 1:1, so the client explicitly
requests the actor list via 0x03/0x05 AND the server pushes 0x03/0x06 as actors enter AOI. [observed]

(2) **No TCP remove opcode.** Distinct s2c ops across both zones: 0x01,02,03,04,05,08,09,11,12,13,14,
15,16,18,19,20,23,27,29,35,78,80 — none is an actor-despawn. So a remote is removed by the **UDP actor-
channel close / DestructionInfo**, not a TCP message. Confirming the close frame needs the UDP netconn
capture (not in these TCP streams). [observed absence → removal is UDP-side; G-X-04/Task 13]

(3) **s2c 0x02 to observers:**
  - **actorKind**: dorion-26000 = **all 0 (player)** (2739/2739); lunaskar-22000 = **1 dominant (2339)**
    + 0 (24). So **actorKind≠0 DOES occur — kind 1** (dominant in the Lunaskar/battle zone; kind 0 = player
    in the town). Kind 1 is a non-player category (mob/summon/NPC — selects the other actor-lookup branch
    in FUN_14565FE00); exact meaning [guessed]. [observed]
  - **per-sender cadence** (ownerTimestamp deltas, excl. gaps): dorion median **0.174 s (~5.7 Hz)**,
    p10 0.105 / p90 0.187, n=2655; lunaskar median **0.253 s (~4 Hz)**, p10 0.237 / p90 0.268, n=2291.
    Dorion's ~5–6 Hz matches the pawn NetUpdateFrequency 5 Hz (Task 3); Lunaskar's tight ~4 Hz (kind-1)
    looks like a server-throttled non-player tick. [observed — strong]
  - **self-echo = NONE** in both zones: the viewer's own actorId never appears in s2c 0x02 (the own pawn is
    AutonomousProxy; server does not echo its movement). [observed — confirms R-03]
  - **timestamp re-basing**: each 0x02 carries the sender's own `ownerTimestamp` (per-sender monotonic;
    the receiver orders by it). Verbatim-vs-server-rebase on fan-out still needs a 2-client same-clock
    comparison [open], but the per-sender deltas above ARE the mover's real send cadence.

(4) **Visible (concurrent mover) count**: **33** distinct movers in dorion-26000 (30 with ≥20 frames),
**22** in lunaskar-22000 — the AOI-cap input. **Open/close DISTANCE could NOT be measured** from the TCP
capture: the own (viewer) pawn's position is absent (no self-echo; the own 0x05/0x03 init is outside the
capture window — the 0x05/0x03 self-transforms present belong to the 22 remote spawns, which match the
0x02 mover ids). So there is no viewer anchor in the TCP stream; **the 80 m cull validation needs the UDP
netconn capture** (own pawn position + actor-channel open/close positions). → Task 13 (peer UDP analysis).
No distance numbers are asserted (an earlier parse that produced them was wrong — not reported). [honest limitation]

### Task 13/15 open (needs UDP capture / 2-client)
- [ ] Remove frame = UDP actor-channel close / DestructionInfo (confirm in the UDP netconn capture).
- [ ] 0x02 actorKind 1 exact meaning (mob/summon/NPC — FUN_14565FE00 branch).
- [ ] 0x02 fan-out timestamp verbatim-vs-rebase (2-client same-clock).
- [ ] Open/close distance vs 80 m cull — needs the UDP capture with the own pawn position + channel open/close.

---

## Task 8 — chat binding + payloads, Socket.IO reconnect, GM RPC replies (R-08, R-09, R-14 GM part)

### Verdict
Chat is **Socket.IO** (not TCP 0x27); the c2s/s2c event shapes + MessageType 1/2/5/8 + value sources are
**verified from the social capture**. The GM gate + the full Server_Gm* inventory + the Get* reply RPC
NAMES are **verified**. The residual opens are all in the **WebUI/JS layer** (handshake GUID/RND/TKN,
reconnect "invalid URI"), the **social-service numbering** (MessageType 3/4/6/7), or **net-cache struct
layouts** (GM Get* reply fields) — none readable from the native client reflection. No chat text, tokens,
names or ids are reproduced here (R-SEC).

### R-08 — chat events  [verified from capture `social-records-20261206`, shapes only]
Transport = Socket.IO. Events:
| dir | event | payload | reply |
|---|---|---|---|
| c2s | `ClientRegistration` | `{clanID, zoneID}` | binds socket's clan/zone channel; no s2c reply |
| c2s | `chatMessage` | `{IRP?:[target char-ids], Message, MessageType}` | → s2c `chatMessage`, routed by type |
| c2s | `pmBlock` | `{action?}` ("unblock" / {}) | updates whisper block-list; no s2c reply |
| s2c | `chatMessage` | `{PlayerId, PlayerName, PlayerNation, channelId, isGM, MessageType, Message, address}` | broadcast/echo |

- **MessageType**: 1 whisper (IRP = target char-id list, channelId "0"), 2 general/shout (global, channelId
  "0", the bulk of the capture), 5 clan (channelId = clan id), 8 party. [verified 1/2/5/8]
- **Value sources** (server fills, NOT trusted from client): `PlayerId/PlayerName/PlayerNation/isGM` from the
  acting character+account (`isGM = account.authority==0`); `channelId` = clan id for type 5 else "0";
  `MessageType/Message` echoed from c2s; `address` = sender socket ip:port. [verified]
- **IRP** = whisper recipient char-id list; absent for non-whisper. Routing: whisper → IRP targets + sender
  echo; clan → same-clan sockets; general/party → broadcast. [verified]
- **General scope**: server-wide (channelId "0") in the capture; truly cross-zone vs single-instance is
  [open] (K113 Q5 default server-wide). [observed]
- **MessageType 3/4/6/7**: NOT in the capture. The native enums are `EChatChannelType`{Say,Yell,Emote,Party,
  Guild,Whisper,Reply,General,Trade,Notice,GMMessage} and `EChatMessageType`{System,Say,Yell,Emote,Party,
  Guild,Whisper,Reply,Global,MOTD,GMMessage,Notice} [verified], BUT the Socket.IO wire `MessageType` (1/2/5/8)
  is a SEPARATE social-service numbering, not these ordinals → 3/4/6/7 map to social-service values that live
  in the WebUI/social code, not the native binary. [open — decode+log, no delivery guess]
- **Handshake `GUID`/`RND`/`TKN` + socket→character binding**: carried in the Socket.IO connect URL query
  (WebUI/JS), resolved by the server via the login/World token. Exact meaning [open — WebUI/JS connect URL].
- **TCP 0x27 chat subs**: catalogued (`other.toml:478-542`) but never captured; captured chat is all
  Socket.IO → client most likely does NOT send TCP 0x27 for normal chat. [guessed not-used — decode+log only]
- **E2E2-2 payload variant** (G-P2-13): one chat payload variant mismatched the poc decoder; exact shape
  [open — re-examine the raw frame, shape only].

### R-09 — Socket.IO reconnect "invalid URI"  [open — WebUI/JS]
After a social-server restart the client's reconnect fails with "invalid URI". The Socket.IO client that
rebuilds the reconnect URL is in the **WebUI/JS layer (VaRest/WebBrowser), NOT the native binary** — Ghidra
confirms the native chat strings are only in-game throttle knobs (`PrivateChatQueueSendLimit`,
`FPlayerPlayerPrivateChatSendOpen`), not the connect URL. So the query-key diff (connect vs reconnect)
needs the WebUI/JS sio code or a live reconnect capture (restart the social server with the client
connected, diff the two connect URLs). Server fix: answer a fresh EIO handshake on reconnect, not 400. [open]

### R-14 (GM part) — GM panel RPCs + replies
- **Gate [verified]**: GameRAP panel opens with **Alt+J** only for a full GM (`m_bAuthority==0`, `isGMBp
  @0x145585880`); `Server_GmChangeGmMode(EGmModeType)` toggles in-session. The server MUST send
  `authority = 0` on BOTH carriers (TCP 0x03/01/01 `m_bAuthority` AND 0x31 `PlayerInfoDb.Authority`) or the
  anti-cheat quits (gm-authority). authority 0=GM / 250=limited GM / 1=player / 255=penalty; it is
  ACCOUNT-level.
- **Server_Gm* inventory [verified names]**: UserPage (GmGetUserInfo, GmGetUserInventory,
  GmGetActiveZoneList, GmTeleport, GmUpdateUserPositionByValue, GmSummonParty, GmKillPlayer,
  GmDisconnectPlayer, GmChangeLevel/Class/Race/Nation, GmChangeGmMode, GmUpdatePlayerAuthority,
  GmResetPlayerStatSkill, GmQuestOperation, GmGiveRewardItem/Ex, RecastSavedMagic,
  UpdateForceAttackDamageGMEvent, UpdateForceDamageGMEvent), ServerPage (GmNotice, GmNoticeGlobal,
  GmActiveGameBonusEvent, GmGlobalActiveGameBonusEvent, GmGetGameTime, RankReset,
  SocialCommand_GetMapCount, SocialCommand_ReloadMagic), MonsterPage (GmSpawnMonster, GmKillNpc,
  DropTestRequest). Catalogued under `social_system_component_c.toml`. **Note:** a live read of
  SocialSystemComponent_C's DECLARED functions did NOT list the Server_Gm* set — they are inherited/live on
  another class (likely `MMO_Native_Player` or a GM component); their **param structs still need the
  net-cache/BP decode** [open]. (No game needed — static.)
- **Replies**:
  - Action RPCs reply via normal gameplay paths [mechanism verified]: GmTeleport / GmUpdateUserPositionByValue
    → s2c 0x05/0x03 self-transform + 0x02 to the moved player (+ 0x02 broadcast to observers); GmDisconnectPlayer
    → UDP close/kick; GmKillPlayer → death path 0x14/0x84; GmChange*/ResetPlayerStatSkill → state resync (0x31/0x03).
  - **Get* reply RPC names [verified, Ghidra]**: `Server_GmGetUserInfo` → `ClientGetUserInfo` (@149e091a0) /
    `ClientGetUserInfoFailed` (@149e0ea90); `Server_GmGetActiveZoneList` → `Client_GetActiveZoneList`
    (@149ed3600); `Server_GmGetUserInventory` → a JSON payload (`GetUserInventoryJson`/`GetUserInventoryData`
    @149dd7538/@149dce380); `Server_GmGetGameTime` → game time (`GetGameTimeInSeconds`). GM event multicasts:
    `Client_GMAddAttackDamageEvent`, `Client_GMForceDamageEvent`, `OnClient_GMMonsterSpawn`
    (@149eecda0/@149eee2b8/@149ee3bb0). **Field structs [open]** — net-cache/BP decode.
  - **GmNotice/GmNoticeGlobal** carrier: candidate s2c **0x27/0x27** (`other.toml:924`) or a `Client_*Notice`
    RPC [guessed].

### Catalog changes proposed (Tasks 15/16)
```
# cat/socketio/events.toml (:288-357)
#   c2s ClientRegistration{clanID,zoneID}, chatMessage{IRP?:[ids],Message,MessageType}, pmBlock{action?}
#   s2c chatMessage{PlayerId,PlayerName,PlayerNation,channelId,isGM,MessageType,Message,address} — server fills identity (NOT from client).
#   MessageType 1 whisper / 2 general / 5 clan / 8 party [verified]; 3/4/6/7 = decode+LOG, no delivery [open].
#   isGM = account.authority==0; channelId = clanId (type5) else "0"; address = socket ip:port.
#   reconnect: accept a fresh EIO handshake (don't 400) — R-09.
# cat/tcp/opcodes/other.toml: 0x27 chat subs = decode+LOG only (not used for normal chat; Socket.IO is the carrier).
# cat/udp/rpcs (GM): gate every Server_Gm* on account.authority==0. Replies:
#   GmGetUserInfo→ClientGetUserInfo(/Failed), GmGetActiveZoneList→Client_GetActiveZoneList,
#   GmGetUserInventory→JSON payload, GmGetGameTime→game time; action RPCs reply via 0x05/0x03+0x02 / 0x31 / death / kick.
#   GM authority = 0 on BOTH 0x03/01 m_bAuthority AND 0x31 Authority (anti-cheat quits otherwise).
```

### Task 13/15/16 open (WebUI/JS or net-cache — not native-readable)
- [ ] Handshake GUID/RND/TKN meaning + socket→character binding (WebUI/JS connect URL).
- [ ] MessageType 3/4/6/7 social-service mapping (WebUI/social code).
- [ ] Reconnect "invalid URI" query-key diff (WebUI/JS or live reconnect capture).
- [ ] GM Server_Gm* + Client_* Get-reply param STRUCT layouts (net-cache/BP decode; names verified).
- [ ] GmNotice carrier confirmation (0x27/0x27 vs Client_*Notice).

### Task 8 — SECURITY FINDING: chat broadcast leaks the sender's IP  [verified — capture]
The s2c `chatMessage` envelope carries the **sender's socket IP:port in an `address` field, broadcast to
ALL recipients**. Confirmed by `scripts/chat-ip-leak-check.js` over the social capture: **354/354 (100%)**
of s2c chatMessage records carry a populated IPv4:port in `address`; the arg keys are
`PlayerId, PlayerName, PlayerNation, channelId, isGM, MessageType, Message, address`. (The script reports
counts + a /16-masked classification only — full host octets are withheld, no IP stored.) **Verified these
are REAL player IPs, not infrastructure:** classification of the 6 distinct leaked IPs = Cloudflare 0,
game-server 0, residential/ISP 6 (all in consumer ISP ranges). So it is not a CF/cache artifact — the field
carries each sender's real public IP:port. **Impact:** any player can read every chatter's public IP → a
privacy/deanonymisation leak (and a DDoS-target vector).
**Fix for ro-social (do this):** the s2c `chatMessage` sent to other players must NOT include `address`
(or any sender IP). The poc `buildChatOut` sets `address = sender socket ip:port` — drop it (send `""` only
if the client requires the key present). Note the static TCP `SMessage` struct has NO address field, so this
leak is specific to the Socket.IO chat envelope. [verified — leak present in capture]

### Task 8 — chat data model from static PAK (CUE4Parse, no game)  [verified — static]
Exported the social Blueprints via CUE4Parse (`tools/cue4parse-quests` extended with a path-filter arg;
out `data/re/ui-bp-bytecode.jsonl`). The default export gives the **struct + enum data model** (NOT the
Kismet bytecode — see below). No chat text / ids reproduced.

**`SMessage` struct** (`AdvancedSocialSystem/Blueprints/Social/SMessage`) — the chat message record:
`Type:EMessageType(byte)`, `ChannelID:int`, `FromSocialID:int`, `PlayerName:FString`, `Message:FString`,
`Nation:enum`. This maps 1:1 to the s2c `chatMessage` fields (FromSocialID↔PlayerId, ChannelID↔channelId,
Type↔MessageType, PlayerName, Message, Nation↔PlayerNation). [verified static]
`SChannel` = `{ID:int, Name:FName, Type:byte}`. `SPlayer` = `{ID:int, Name:FString, GuildID:int, PartyID:int,
PlayerState:obj, Bilgi:struct}`.

**Chat enum taxonomy** (value = enum array index; labels from each enum's DisplayNameMap) [verified static]:
- `EMessageType` (= `SMessage.Type`): 0 System, 1 Say, 2 Yell, 3 Emote, 4 Party, 5 Guild, 6 Whisper, 7 Reply, 8 Global, 9 MOTD, 10 GmMessage, 11 Notice, 12 Alliance.
- `EChatChannel`: 0 Say, 1 Yell, 2 Emote, 3 Party, 4 Guild, 5 Whisper, 6 Reply, 7 General, 8 Trade, 9 Notice, 10 GmMessage, 11 Alliance.
- `EChannelTypes`: 0 General, 1 Trade, 2 Party, 3 Guild.
- `ECommandType`: 0 System, 1 Server, 2 Chat, 3 Emote, 4 Party, 5 Guild, 6 GM.
- `ESystemMessageType`: 0 Normal, 1 Alert, 2 Error, 3 Party, 4 Guild, 5 Friends, 6 Status, 7 Loot, 8 Experience, 9 NotifierLog.

**CORRECTED (live capture 2026-12-10 — one message per channel):** the Socket.IO wire `MessageType` IS the
`EMessageType` enum, exactly. Observed c2s `chatMessage` values: **1 = Say** (UI "all"/local), **2 = Yell**
(UI "zone"), **4 = Party**, **5 = Guild** (UI "clan"), **8 = Global**, **12 = Alliance** — all match the
EMessageType table above. (The earlier "1 whisper / 2 general / 5 clan / 8 party" was the poc emulator's guess
and is WRONG; the live wire follows EMessageType.) Still not sent live: 3 Emote, 6 Whisper, 7 Reply, 0 System,
9 MOTD, 10 GmMessage, 11 Notice (so whisper = 6, not 1). [verified live for 1/2/4/5/8/12]
- **`MessageType` is a JSON FLOAT** (`1.0`, not `1`) on the wire — **this is the G-P2-13 decode refusal**: the
  server must parse it as a number/float then cast to the enum, not require a strict integer. [verified — root cause]
- **`IRP`**: a string array of character-ids. For the proximity types **Say(1)/Yell(2)** it carries the in-range
  recipient id list INCLUDING self (observed `["3"]` = the sender's own char id, alone in the zone). For the
  membership-routed types **Party(4)/Guild(5)/Global(8)/Alliance(12)** it is ABSENT (the server routes by
  party/clan/global/alliance membership, not an id list). So IRP = explicit recipient set for proximity chat;
  for whisper (6) it would be the target id (not captured). [verified 1/2 self-inclusive; whisper inferred]
`SMessage.Type` (the TCP/replicated struct) uses the same EMessageType values.

### Task 8 follow-up (requested) — status + source located
Two items requested (GM Get*/action RPC param structs for Task 29; 0x38 TownTeleportReject reason values).
**Correction to my earlier "WebUI/JS, not native-readable" note:** the chat + GM-panel UI are **UMG
Blueprints shipped in the PAK**, not an external JS layer — so they ARE statically available. Located in the
decoded PAK tree `C:\riseonlinepoc\zendecoded`:
- **GM panel (GameRAP)**: `Content/MMO/Blueprints/UserInterface/Emre/GameRAP/WBP_RAP_UserPage.uexp`,
  `WBP_RAP_ServerPage.uexp` (+ a MonsterPage). These call the `Server_Gm*` RPCs and build their params from
  the panel's input fields.
- **Chat**: `Content/MMO/Blueprints/Chat/ChatWidget.uexp` (display); the Socket.IO connect/handshake URL is
  built from variables (GUID/RND/TKN), NOT a string literal in the widget — so the handshake/reconnect logic
  needs the bytecode, not a string grep.
- **Social RPC declarations**: `Content/MMO/AdvancedSocialSystem/Blueprints/Social/SocialSystemComponent.uexp`,
  `SocialGameState.uexp`.
**Extraction method — findings:** (a) raw `.uexp` strings → NAMES/LABELS only. (b) CUE4Parse default export
(`tools/cue4parse-quests`, extended) → the **struct + enum data model** (SMessage/SChannel/SPlayer + the
chat enums above) — this DID resolve the chat data model. (c) **Kismet BYTECODE is NOT available offline**:
this CUE4Parse version does not deserialize `ScriptBytecode` (bytecodeFuncs=0 on ChatWidget/WBP_RAP/social),
so the routing LOGIC (Socket.IO MessageType 3/4/6/7 mapping, 0x38 reason→value map, GM native-RPC param
structs, socket connect/reconnect URL) can NOT be read statically. These need the **live net-cache**
(UE5CEDumper `read_functions` for the RPC param structs) + `scripts/find_bp_callers.py` (scans LOADED BP
bytecode for the chat/GM call sites) — i.e. **a live session**. Deferred to the next game-up. [bytecode = live-only]

---

## LIVE NET-CACHE RESULTS (2026-12-10 session 2, PID 12820) — GM RPCs + correction RPCs  [verified — read_functions]

### Correction RPCs (R-04 / Task 37) — full params [verified]
- `ClientAdjustPosition` — `//Script/Engine/Character` (the STANDARD UE CharacterMovement correction, client-reliable):
  `Timestamp:float, NewLoc:Vector(3×f64), NewVel:Vector, NewBase:PrimitiveComponent*, NewBaseBoneName:Name,
  bHasBase:bool, bBaseRelativePosition:bool, ServerMovementMode:byte`. The owner is AutonomousProxy — this is
  the engine's authoritative snap-back path (SmoothSync still runs on top; this corrects the CMC).
- `ClientSetLocation` — `//Script/Engine/Controller`: `NewLocation:Vector(3×f64), NewRotation:Rotator(Pitch,Yaw,Roll 3×f64)`.
- `MulticastResetLocation` — `MMOPlayerCharacter_C` (BP, pawn MULTICAST): `SetLocation:Transform{Rotation:Quat(32B),
  Translation:Vector(24B), Scale3D:Vector(24B)}`. Multicast → all observers reset the pawn's location.
So the live correction test can now try all three (not only s2c 0x05): ClientAdjustPosition (engine CMC snap,
most likely honored by the owning client), MulticastResetLocation (hard reset to all), ClientSetLocation (controller).
**Indices 216/12:** `read_functions` returns params, not the FClassNetCache numeric RPC index — I could NOT
confirm the 216/12 numbers from this path (they need the class net-cache field ordering). Params are verified;
the numeric index confirmation is still open (needs the net-cache index dump). [params verified / index unconfirmed]

### GM RPCs (R-14 / Task 29) — resolved: they live on NATIVE class `SocialSystemNativeComponet` [verified]
(Not the BP `SocialSystemComponent_C` — that's why the earlier BP-only read missed them.) Server-exec RPC params:
```
Server_GmTeleport(strPlayerName:str, isSummon:bool)
Server_GmUpdateUserPositionByValue(strPlayerName:str, position:Vector)
Server_GmNotice(Message:str, ShowTopNotice:bool)   Server_GmNoticeGlobal(Message:str, ShowTopNotice:bool)
Server_GmDisconnectPlayer(strPlayerName:str)        Server_GmKillPlayer(strPlayerName:str)
Server_GmKillNpc(pTarget:MMO_Native_Player*, ForceKill:bool, AllSsid:bool)
Server_GmGetUserInfo(strPlayerName:str)             Server_GmGetUserInventory(strPlayerName:str)
Server_GmGetActiveZoneList(ProcessIndex:int)        Server_GmGetGameTime()
Server_GmChangeLevel(strPlayerName, NewLevel:byte, NewAwakeLevel:byte)
Server_GmChangeClass(strPlayerName, ClassIndex:int) Server_GmChangeRace(strPlayerName, RaceIndex:int)
Server_GmChangeNation(strPlayerName, NewNation:enum) Server_GmChangeGmMode(NewGmMode:enum)
Server_GmUpdatePlayerAuthority(strPlayerName, NewAuthority:enum)  Server_GmResetPlayerStatSkill(strPlayerName, bIsStat:bool)
Server_GmQuestOperation(strPlayerName, OpType:enum)  Server_GmSummonParty(strPlayerName)
Server_GmGiveRewardItem(strPlayerName, ItemId:int, iRewardCount:int, RuneSlotData:ItemRuinSlot{Slot1..4}, iRewardDuration:int, ExpirationTime:int, RentalTime:int, Flag:int)
Server_GmGiveRewardEx(strPlayerName, iRewardType:byte, iRewardCount:int64)
Server_GmSpawnMonster(ProtoID:int, Count:int, Radius:float, IsMapMonster:bool, BoxDeathTime:float, MonsterRespawnTime:float, MonsterRespawnTimeMax:float, SlotRadius:float)
Server_GmActiveGameBonusEvent(eBonusType:enum, iBonusRate:int, iMinuteDelay:int)   Server_GmGlobalActiveGameBonusEvent(same)
Server_UpdateForceDamageGMEvent(TargetUserName:str, nDamage:int)  Server_UpdateForceAttackDamageGMEvent(TargetUserName:str, nAddAttackDamage:int)
# client multicasts: OnClient_GMMonsterSpawn(pUser, ProtoID, Count, Radius, IsMapMonster, BoxDeathTime, RespawnTime, RespawnTimeMax, SlotRadius),
#   OnClient_GMForceDamageEvent/OnClient_GMAddAttackDamageEvent/Client_GMForceDamageEvent/Client_GMAddAttackDamageEvent(TargetUserName, nDamage),
#   Client_ObjectEventLogMessage(errType:enum)
```
Note: most GM actions take a **player NAME string** (not an id). `Server_GmTeleport.isSummon` = bring-to-me vs go-to.

**GM enum params [verified net-cache]:**
- `EGmModeType` (Server_GmChangeGmMode.NewGmMode + the E106F975E heartbeat context): `{NoGmMode=0, HideGmMode=1, FxGmMode=2, GmMode=3}`.
- `AuthorityTypes` (Server_GmUpdatePlayerAuthority.NewAuthority; the account authority): `{AUTHORITY_GAME_MASTER=0, AUTHORITY_PLAYER=1, AUTHORITY_MUTED=11, AUTHORITY_ATTACK_DISABLED=12, AUTHORITY_LIMITED_GAME_MASTER=250, AUTHORITY_BANNED=255}` — confirms + extends the gm-authority note (0=GM / 250=limited GM / 1=player / 255=banned) with **11=muted, 12=attack-disabled**. The GM gate (panel + GM RPCs) requires authority 0; the server must send 0 on both carriers or the anti-cheat quits.
(eBonusType / NewNation / OpType enums not isolated by name here — Task 41's catalog enum dump covers them, K124.)

### Client enum inventory (K124) — RiseOnline error/result enums [verified net-cache]
Found while chasing the 0x38 reason (these are result/reason enums for Phase-2 systems — note per K124):
- **`EObjectErrorMessageType`** (24): SuccessPosses=0, SuccessUnPosses=1, RequiredItemDataNotFound=2, RequiredItemDurationBurned=3, RequiredUseItemNotFound=4, PossesMaxUserCount=5, PossesDistanceError=6, AlreadyAnyObjectPosses=7, ObjectHasBeenDestoreyed=8, InventoryFull=9, WeightFull=10, MountError=11, AlreadyDroppedItem=12, ObjectLevelError=13, BusyOrDead=14, SystemIsDisabled=15, EquipLevelNotInRange=16, GearScoreNotEnough=17, GearScoreToMuch=18, ActionPointsNotEnough=19, ActionPointsToMuch=20, InvalidDropData=21, GrandMasterLevelNotEnough=22, GrandMasterLevelToMuch=23. (general object/possession/equip action-reject reasons.)
- **`ELootErrorCodes`** (8): LootError=0, LootSoloCoin=1, LootPartyCoinDistribution=2, LootPartyNotification=3, LootPartyItemGivenAway=4, LootPartyItemGivenToUs=5, LootNoRoom=6, LootPartyAll=7.
- **`PVPDuelError`** (9): PvpDualShopOrDeadError=0, PvpDualHPLimit=1, PvpDualDisabledZone=2, PvpDualFar=3, PvpDualalready=4, PvpDualItemError=5, PvpDualGoldError=6, PvpDualStateError=7, PvpDualEventMapError=8.
- **`EGameUpgradeErrorCodes`** (15), **`EAuctionHouseErrorCode`** (30), **`EHasQuestLevelErrorCodes`** (14), **`LuckyDrawResultType`** (17), **`ESwitchPremiumResultCode`** (7), **`ECollectionRacePlusResultCode`** (24), `ECollectionRacePlusEndReason`, `EChaseGiveUpReason` — full value lists available on request (large); these feed the loot/duel/upgrade/auction/quest/lucky/premium Phase-2 systems.

### 0x38 TownTeleportReject reason — enum search result
No dedicated "town-teleport-reject" ENUM exists (searched Town/Return/Warp/Reject/Reason/Result/Error/Recall/Portal
— 0 hits for a town/teleport reject enum). So the 0x38 `reason:u8` indexes a GENERAL error enum via the BP handler
(0x145633f30). Top candidate = **`EObjectErrorMessageType`** (the general action-reject enum above: BusyOrDead=14,
SystemIsDisabled=15, distance/level/gearscore/AP gates — exactly the "can't do this now" reasons a town-return
would hit); a system-message type is the alternative. Binding the EXACT enum to the 0x38 u8 still needs the handler
bytecode (which enum it casts to), but the reason VALUES are almost certainly EObjectErrorMessageType. [candidate verified / exact-bind needs bytecode]

### Whisper (MessageType 6) — ACCEPTED as settled (user decision)
Type 6 = Whisper is taken as confirmed (EMessageType + the live 1/2/4/5/8/12 pattern + user decision); the live c2s
JSON wasn't captured (needs a 2nd character) but the TYPE is settled. Expected shape: `{IRP:["<targetCharId>"], Message, MessageType:6.0}` (IRP = the whispered player's char-id, mirroring Say/Yell's recipient-id list). [settled]

### GM Get* reply structs — on NATIVE beacon class `MMOOnlineBeaconClientServer` [verified]
- `ClientGetUserInfo(FindOwnerSesId:int, FindOwnerId:int, UserInfo:BeaconRegisterUser{ZoneID:int, UserName:str,
  PlayerID:int, SessionId:int, ClanID:int})` — **the GetUserInfo reply struct (Task 29).**
- `ClientGetUserInfoFailed(FindOwnerSesId:int, FindOwnerId:int, Name:str)`;
  `ServerGetUserInfo(FindOwnerSesId:int, FindOwnerId:int, Name:str)` (the server-side request).
- `clinetReloadZoneInfo(NewZoneNetWork: Array<ZoneNetworkChannel>)` — **the live zone/channel-list reload** (ties to
  Task 6: this is how the server pushes the updated channel list; element = `ZoneNetworkChannel`). Also
  `clientReloadZoneRequirements(NewZoneRequirement: Array<...>)` (zone entry requirements),
  `ClientUpdateZoneBonusByZoneID(ZoneID:int, eBonusType:enum, iBonusRate:int)`.
(GmGetActiveZoneList's reply is likely `clinetReloadZoneInfo`/an active-zone-list variant; GmGetGameTime + GetUserInventory-JSON replies not isolated by name on this class — [open], next pass.)

### EDoTeleportType (re-confirmed this session): `{None=0, Channel=1, Gate=2}`. No separate TownTeleportReject reason ENUM surfaced under "Teleport" — the 0x38 reason is a plain u8 selector into a BP/UI string table (search a different name next pass). [0x38 reason values still open]

## Auth token claims — client readers (K123, Task 39)

Method: static strings scan of the login Blueprint `zendecoded/Content/MMO/Blueprints/MMOPlayerState.uexp`
for each claim/field name (a `GetStringField("<name>")`/`GetNumberField("<name>")` reader needs the name as
a literal, so presence ⇒ the client reads it, absence ⇒ it does not). No game, no token values touched
(the real `server_fullproxy*.log` tokens were NOT opened — they hold live session keys, R-SEC-1).

**Client READS these (literal present in the login BP — these are top-level `/login` RESPONSE fields):**
`token`, `token2`, `token3`, `session_key`/`sessionkey`, `user_id`/`userid`, `username`, `motherboard`,
`nation`, `character_id`, `ServerID`, `redirect`, `message`, `security`.

**Client does NOT read these (no literal anywhere in the login BP — JWT-internal-only claims):**
`world_route`, `sub`, `email`, `is_login`, `mobile_login`, `preferred_username`, `zoneId`, `server_id`,
`clan_id`, `level` (also none of them appear in any `Blueprints/` BP).

**Interpretation [verified static]:** the JWT itself is **OPAQUE to the client** — it reads the fields it
needs from the `/login` response JSON top level and re-sends the token string verbatim as the `Authorization`
header; it does NOT decode the JWT claims. So every "unexplained" claim is **server-internal** (world↔zone
routing / audit), never validated client-side. Directly answering Task 39's open questions:
- **Q1 `world_route`** (64 hex / 32 bytes, per-ticket): NOT client-read → a world↔zone routing/audit token
  the client never inspects (like `TeleportHash`, which is also not read). **32 random bytes per ticket is
  safe** (Task 39 option c); the client won't reject it. [verified not-client-read]
- **Q2 `security`**: the login BP DOES reference `security` — but as the `/login` response field + the
  `redirect == "security"` → 2FA-screen path (the BP reads `redirect`). So `security` is the **2FA/redirect
  control**, and empty = no 2FA / proceed (`redirect == "authorized"`). The JWT `security` claim itself is not
  separately decoded. [verified — security drives the 2FA redirect]
- **Q4 `sub`**: NOT client-read → opaque per-account id; a deterministic UUIDv5-from-account is safe (option a);
  the client never checks it. [verified not-client-read]
- `email`, `is_login`, `mobile_login`, `preferred_username`, `zoneId`, `server_id`, `clan_id`, `level`: all
  NOT client-read → set server-side freely; empty/synthetic/constant is safe (no client validation).
- The client's real dependencies are the **response fields** it does read: `token`+`token2`+`token3`
  (token2/token3 = zone-TCP cipher Key32/Key8), `session_key`, `user_id`, `username`, `nation`,
  `character_id`, `ServerID`, `redirect`/`message` (flow + UI). Those must be correct; the JWT claims need not.

**Native C++ check (the claims could be read in C++, not just Blueprints — checked):** searched the
**unpacked** exe in Ghidra (the pe-sieve/Themida-decrypted dump — confirmed readable: riseonlineworld URLs,
`session_key`, and the anti-cheat `BAN-Manipulation-MotherBoard` strings all resolve). Result: `session_key`
IS present and `Authorization: Bearer %s` IS present (that's **curl** — the client sends the token opaquely as
a Bearer header), but **`world_route`, `preferred_username`, `mobile_login`, `is_login` are NOT present as
string literals in the native image either.** So these claims are read in **neither Blueprint NOR native C++**
→ the server can set them freely (high confidence). `motherboard` appears only in anti-cheat/HWID-ban strings
(not JWT-claim reading). **Caveat:** Themida `.themida` section 3 (~91 MB, pure VM bytecode) stays opaque, so a
claim read ONLY inside a virtualized function would not surface — but the login/curl/anti-cheat code is
unpacked, so a reader would almost certainly be visible; absence is strong evidence, not absolute proof.
[verified static (BP + unpacked native) / VM-only paths excepted]

---

## Task 5 — zone change, gates, town return (R-05, R-12)

### Verdict
The wire request (c2s 0x05/0x03 gate GUID), the same-zone vs cross-zone handoff, the s2c
self-transform, and the 0x38 refusal are **verified** (captures + handler decompile). Today's
live reflection adds the native gate/teleport RPC surface. Open: the exact client-visible ORDER
of the completion messages and the 0x38 reason-code values (never captured / BP string table).

### R-05 — gate request  [verified wire + live RPC surface]
- **c2s 0x05/0x03 TELEPORT_REQUEST** (captured, decrypted, 4 requests across 2 zones):
  `[0]u8 0x05 [1]u8 0x03 [2]u8 strFlag=0x02 [3..4]u16LE len=35 [5..]ASCII 35-byte GATE GUID`.
  The 35-byte string is a **static gate GUID baked into the destination level asset** (FGuid text),
  NOT a per-session token — 2 distinct GUIDs across 4 requests, one sent 3× identically by 2 chars
  from 2 zones; none equals any login `TeleportHash`. Server resolves GUID → `map_gate` →
  `map_gate_destination`. [verified]
- **Live native RPC surface (new today)**: `MMO_Native_Player.ServerPlayerGateTeleport(SelectGateIndex:byte, GateGUID:FString)`
  @0x7FE8DE50B4B8 (server-exec RPC). This carries BOTH a gate index AND the GUID — richer than the
  captured TCP 0x05/0x03 (GUID only). **Reconciliation needed [open]:** either (a) the Blueprint calls
  ServerPlayerGateTeleport which then emits the TCP 0x05/0x03 (GUID only) that we captured, with
  SelectGateIndex resolved locally; or (b) a newer client build uses the UDP RPC directly. The
  CAPTURE is authoritative for what was on the wire (TCP 0x05/0x03). Implementers should accept the
  TCP 0x05/0x03 GUID form; treat ServerPlayerGateTeleport as the equivalent RPC. Confirm with a live
  gate use (which path fires) → Task 13.

### R-05 — handoff  [verified]
- **Same-zone** (destination in same zone / LevelNumber 0): connection KEPT; server emits the normal
  **s2c 0x05/0x03 self actor-init transform** (+ 0x02 position) for the own pawn. Handler
  `MMOClient_Handle_0x05_ActorInitTransform @0x145646CC0`:
  `[op 0x05][sub 0x03][u64 actorId][f64 X][f64 Y][f64 Z][4×f64 quat][3×f64 scale]`. This same message
  is the teleport arrival AND the position correction (see Task 7). [verified]
- **Cross-zone**: client reconnects to the destination zone's port and logs in with **0x01 LoginType 2**
  carrying a fresh `TeleportHash`
  (`?LoginType=2?MyUserId=…?SessionKey=…?TeleportHash=%s?MyHash=…?MySecondaryHash=…?MyClanId=…`). Zone
  port = destination zone number; cipher stream = zone port + 20000. Client shows "Teleport Wait" while
  the old instance still holds the player (`MMOGameInstance_C.OnTeleportWait/OnTeleportSuccess/OnTeleportError`). [verified login shape / observed reconnect]

### R-05 — cost / block refusals  [live-verified today]
On `MMO_Native_Player`:
- `Client_GateTeleportCostError(finalCost:int)` @0x7FE8DE4EC2D8 + `OnClientGateTeleportCostError(finalCost:int)`
  @0x7FE8DE4FF6D8 — the client-facing refusal for **insufficient gold**; `finalCost` is the gold the gate
  needs (`teleport_gate` cost, e.g. Dorion 10000). [verified RPC + param]
- `IsBlockedTeleportUsage() -> bool` @0x7FE8DE4F78D8 + `Client_TeleportBlockStatusRep(bStatus:bool)`
  @0x7FE8DE4EC8F8 — a teleport-block gate (e.g. in combat / blocked area), replicated to the client. [verified]
- `EDoTeleportType` = `{None=0, Channel=1, Gate=2}`. Gate teleport = type 2 (Channel = 1, Task 6). [verified]

### R-05 — completion sequence + BeaconTeleportUser  [open]
- `BeaconTeleportUser{TeleportError, PlayerSesIdx, ZoneKanalID, ZoneAdress, ZonePort, TeleportHash}` is a
  **world↔zone server beacon** struct — not client-visible in our captures; `ZoneKanalID` = channel target
  (Task 6). Field meanings come from the SDK/portal side, not the client. [open]
- Completion RPCs `TeleportUserSucces` (`mmo_player_state_c.toml:845`), `ReloadZoneClinet`, `SetZoneName`,
  `ClinetTravelZone` (`mmo_player_controller_c.toml:1783`), `TeleportFinishServer`
  (`modular_player_character_c.toml:5139`), `ClientCancelPendingMapChange`: the client-visible ORDER vs the
  UDP/TCP close is **not isolated** in our captures (we see request + reconnect). → Task 13: replay the 4
  captured changes as ordered sequences, or a live gate use through the server.

### R-12 — town return + same-zone  [observed/verified name]
- **`TownForce` = c2s RPC 7** (`CharacterHelperComponent_C.TownForce`; poc `c2s-rpc-registry.md:16`), poc
  stub. Server-side checks + which start point = server logic. [observed RPC id]
- **0x38 = `MMOClient_Handle_0x38_TownTeleportReject`** @0x1456420F0 (decompiled):
  `[0]u8 0x38 [1]u8 flag(==0x01 to process) [2]u8 reason [3..6]u32 value` (6 B); flag==1 → `{reason:u8,
  value:u32}` posted to BP event 0x145633f30 (shows refusal). [verified name + layout]; reason-code values
  are in the BP/UI string table [open — needs a live refusal or the UI table].
- Arrival start point: `map_start_point` + `IsAlwaysSpawnTown`/`IsResetPosition` (`map_level_setting`) +
  RandomRadius (K98 O-3) — server logic; the wire just carries the final transform in 0x05/0x03. [table-level]

### Gate tables (Step 3 — data, for Task 9)
Gate data is DataTable-driven (exported in poc `data/database`): `map_gate` (gate → GUID; GUIDs duplicate
across gates sharing a destination, `map_gate.md:85,:93`), `map_gate_destination`, `teleport_gate` (level
range, currency [guessed], cost — Dorion 10000 `teleport_gate.md:77`), `map_start_point`,
`map_level_setting`. Enumerating every gate for the 4 Phase-2 zones + the connectivity graph is a data pass
(Task 9 reads the tables directly); the RE contribution is the GUID→map_gate resolution above. Click
distance stays **2500 cm [guessed]** (K75) unless a client distance check is found.

### Catalog changes proposed (Tasks 15/16)
```
# cat/tcp/opcodes/movement.toml
#   c2s 0x05/0x03: strFlag=0x02,u16LE len=35,ASCII gate GUID (static, from level asset). Resolve via map_gate.
#   s2c 0x05/0x03 self-transform: [u64 actorId][f64 X,Y,Z][4×f64 quat][3×f64 scale] — arrival + correction.
#   0x38 TownTeleportReject: [u8 flag][u8 reason][u32 value]; process when flag==1. reason enum = BP/UI (open).
# cat/udp/rpcs
#   MMO_Native_Player.ServerPlayerGateTeleport(SelectGateIndex:byte, GateGUID:FString)  server-exec
#   MMO_Native_Player.Client_GateTeleportCostError(finalCost:int) / OnClientGateTeleportCostError(finalCost:int)
#   MMO_Native_Player.IsBlockedTeleportUsage()->bool / Client_TeleportBlockStatusRep(bStatus:bool)
#   CharacterHelperComponent_C.TownForce = c2s RPC 7
# enum EDoTeleportType None=0 Channel=1 Gate=2
# cross-zone handoff: reconnect 0x01 LoginType 2 + TeleportHash to destination zone-number port (+20000 cipher).
# same-zone: keep connection, emit s2c 0x05/0x03 self-transform (+0x02) at start point + RandomRadius.
```

### LIVE UPDATE 2026-12-10 (net-cache + wire log) — gate path, BeaconTeleportUser, portal server list
- **Gate request = TCP 0x05/0x03, CONFIRMED [verified live].** The user clicked a gate repeatedly; one c2s TCP
  opcode 0x05 arrived and NO UDP `ServerPlayerGateTeleport` was seen. So the wire gate path is the captured
  TCP 0x05/0x03 (gate GUID); ServerPlayerGateTeleport is a latent RPC the live client does not use for a gate
  click. (The 0x05 sub bytes weren't logged — the peer's decoder refused the sub; a gap being closed.)
- **`BeaconTeleportUser` struct RESOLVED [verified net-cache]** (was "SDK-side, open"): from
  `MMOOnlineBeaconClientServer.ServerGameSendToPortalTeleportUser` + the client-facing
  `clinetPortalTeleportUserSucces(TeleportInfo: BeaconTeleportUser)`:
  `{TeleportError:FString, TeleportGuid:FString, PlayerID:int, PlayerSesIdx:int, ZoneID:int, ZonePort:int,
  ZoneAdress:FString, ZoneKanalID:int}`. So the client DOES receive it (via clinetPortalTeleportUserSucces) and
  reconnects to `ZoneAdress:ZonePort`, channel `ZoneKanalID`, with `TeleportGuid`. This is the cross-zone/portal
  completion the earlier R-05 marked open.
- **The clan `teleport-event {action:"servers", self:"gate"}` = a SERVER-LIST request** (PvP-portal gates, e.g.
  Isle of Conquest / Lunaskar — matches the gate GUIDs in those .umaps). Flow [verified net-cache]:
  1. gate click → clan Socket.IO `teleport-event {action:"servers"}` ⇒ `SocialSystemNativeComponet.Server_GetServerList()` (no params).
  2. reply ⇒ **`Client_GetServerList(serverList: Array)`** → event **`OnGetServerList(serverList: Array<out>)`** — the open-PvP-server list the UI shows (ServerListInfo entries; `ServerPortalOpenPvpServer OpenServerList` log strings).
  3. the actual gate teleport still goes via **TCP 0x05/0x03** (the client sent it WITHOUT waiting for the list — so for a plain gate the server-list is non-blocking; for a PvP-portal gate it populates the server-pick UI first).
  4. join a PvP event: `clinetPortalTeleportEventJoining(UserId, RoomID, ZoneID, TeamNumber, PvPGold:str)` / `...Multi(EventUserPlayer: Array)`; register `clinetPortalTeleportRegister(UserId, UserSessionIdx, ZoneID, RegisterEvent)`; server side `ServerPortalTeleportUser(UserId, UserSessionIdx, ZoneID, RegisterEvent, TeleportType:enum, IsGM, IsGmJoinPvp)`.
  So the expected reply to teleport-event "servers" is the **Client_GetServerList / OnGetServerList server array**; the client does not block the basic gate teleport on it. [verified net-cache / UI-shape of each ServerListInfo entry = next pass]

### LIVE UPDATE session 2 (cont.)
- **`ServerListInfo` entry RESOLVED [verified]**: `{ID:int, Name:FString, IP:FString}` (`//Script/RiseOnline/ServerListInfo`, 40B). So the teleport-event "servers" reply = `Client_GetServerList(serverList: Array<ServerListInfo{ID,Name,IP}>)` — a list of {id, display name, IP} the portal UI shows.
- **GM-mode heartbeat RESOLVED [verified]**: the 15 s RPC the peer logged as `E106F975E` (idx 185) is `MMOPlayerController_C.E106F975E(ClientIsGM?:bool)` — a BP-hashed-name server-exec RPC with a single bool `ClientIsGM?`. The client reports its GM-mode state to the server every ~15 s = the GM keepalive that backs the authority=0 / GM-mode consistency check (ties to the anti-cheat GM-mode-mismatch→QuitGame, [[anticheat-surface]]).
- **0x38 reason values [open — bytecode]**: there is NO reject-reason ENUM (only an unrelated Chaos engine enum); the reason→string is hardcoded in the BP event (native 0x145633f30) / the reject UI widget, so it needs the Blueprint bytecode or the UI string table — not reachable via read_* net-cache.
- **Socket.IO reconnect URL [open]**: built at runtime in the VaRest/WebBrowser socket layer (BP/JS), not a net-cache item — needs a live reconnect capture (query string of connect vs reconnect) or the sio-client bytecode.
- **FClassNetCache numeric indices 216/12 [can't confirm via these tools]**: UE5CEDumper `read_functions` returns param layouts, NOT the FClassNetCache numeric RPC index. The params of ClientAdjustPosition / ClientSetLocation / MulticastResetLocation are verified (above); the numeric index (216/12) is the peer's build-layer derivation and I can't independently confirm it with read_* (would need the net-driver FClassNetCache field-index dump).
- **Whisper (MessageType 6) [open]**: not sent in the live batch — needs one whisper message to capture its JSON (IRP=target id expected).
- [ ] still open: 0x05/0x03 sub-opcode bytes (peer decoder gap) + completion-message order; 0x38 reason strings (bytecode); reconnect URL (live); whisper shape (user action); 216/12 numeric index (net-cache dump).

---

## Task 7 — correction message, walk/run, 0x24 (R-04, R-10, R-11)

### Verdict
0x24 layout + the walk/run native-speed model are **verified** (handler + live offsets confirmed
today). The one critical open item — WHICH correction message the owning (AutonomousProxy +
SmoothSync) client actually honours — cannot be settled by reading alone; it needs a live write
test with a bot/2nd client (Task 32 Step 2). Choice rests on handler evidence, recorded here.

### R-11 — s2c 0x24 ACTOR_MAX_WALK_SPEED_SET  [verified; offsets live-confirmed]
`[0]u8 0x24 [1..8]u64 actorId(LE) [9..12]f32 maxWalkSpeed(LE)` = 13 bytes. Handler inline in
`MMOClient_ZoneDispatcher @0x14563E780` (case 0x24): writes the f32 to the pawn's
`NativeCharacterMovementComponent.MaxWalkSpeed` (**offset 648**) and **resets `SpeedPercend`
(offset 4124) to 1.0f**. Offsets 648 / 4124 confirmed live today
(`NativeCharacterMovementComponent` instance read). The old poc label "0x24 = ACTOR_VISIBLE/alpha"
is **superseded** — it is MaxWalkSpeed, not an alpha. Sent on zone entry (set run cap) and on
run-cap change (mount/buff). [verified layout + offsets / observed trigger — never in a plain capture]
> Server rule: after any 0x24, re-apply percent modifiers (SpeedPercend was reset to 1.0) — K94 P7 speed anchor.

### R-10 — walk/run + ServerMove*  [verified native / observed absence]
- Walk vs run is a **native `MaxWalkSpeed` swap, not a wire flag**. Live offsets confirmed today on
  `NativeCharacterMovementComponent`: `MaxWalkSpeed`@648 (RUN cap), `MaxPlayerWalkSpeed`@4120 (WALK
  cap), `SpeedPercend`@4124 (×mult). CDO (MyCharacter_C base) = 600/200/1.0; the **player values are
  450 run / 150 walk** (peer live read of the player pawn). `MaxPlayerWalkSpeed` has ZERO Blueprint
  xrefs → nothing on the wire toggles it; flipped in native code. [verified]
- **CompressedMoveFlags run bit?** No evidence a custom bit encodes run; UE standard flags
  (jump/crouch + 4 custom) show nothing run-tied in what we can read. [unknown — native CMC decode]
- **Does the client send UDP `ServerMove*` (RPC 36-42)?** The ServerMove family exists in the client
  RPC table (full UE CMC signatures: ClientLoc, CompressedMoveFlags, ClientMovementMode), BUT the
  movement carrier is the custom **TCP 0x02 SmoothSync** and the pawn replicates via
  `MMORelplicationComponet` (SmoothSync), not stock CMC. **0 `ServerMove*`/`ClientAdjustPosition`
  occurrences in poc `logs/`** today → consistent with ServerMove* NOT being sent (TCP 0x02 is the
  carrier). [observed absence — poc e2e logs may be rotated; a UDP-netconn move capture would make it
  conclusive]. Server rule: treat c2s TCP 0x02 as authoritative input; decode-or-ignore ServerMove*.

### R-04 — which s2c moves the own pawn + is it honoured?  [verified placement / OPEN correction]
- **Placement/teleport/init = s2c 0x05/0x03 self actor-init transform** (`MMOClient_Handle_0x05_ActorInitTransform
  @0x145646CC0`): `[op 0x05][sub 0x03][u64 actorId][f64 X,Y,Z][4×f64 quat][3×f64 scale]`. Places the
  own pawn on login/zone-entry/teleport. [verified]
  - `actor_kind` 1 vs 3 (G-P1-32): the 0x05 has a kind/sub discriminator; the self path uses sub 0x03.
    Which kind the client treats as "my pawn, hard-set" vs "an actor init" is **[open]** — handler
    kind-branch decode or live.
- **Correction (the crux, G-P2-11/K108)** — candidates: (a) s2c 0x05/0x03 self-transform (snap to
  last-accepted), (b) s2c 0x02/0x01 (guessed, never captured), (c) UDP engine `ClientAdjustPosition`
  (`modular_player_character_c.toml:646`). The own pawn is **AutonomousProxy + client-authoritative
  SmoothSync**, so a server write to the own actor MAY be ignored by SmoothSync owner authority — in
  which case only the engine CMC `ClientAdjustPosition` forces a snap. Phase 1 never sent a correction →
  **[open, single most important live test]**: with a bot/2nd client, have the server send each
  candidate and observe which snaps the owning client's pawn. → Task 32 Step 2 / Task 13. I can watch
  the pawn's position live while the server sends a candidate (read-only), once a bot/2nd client exists.

### Catalog changes proposed (Tasks 15/16)
```
# cat/tcp/opcodes/movement.toml
#   0x24 (:518-520): [u64 actorId][f32 maxWalkSpeed] 13B → sets NativeCMC.MaxWalkSpeed@648, resets SpeedPercend@4124=1.0.
#     RELABEL from ACTOR_VISIBLE/alpha → ACTOR_MAX_WALK_SPEED_SET. Send on entry + run-cap change; re-apply % after.
#   s2c 0x05/0x03 self-transform (:396): [u64 id][f64 X,Y,Z][4×f64 quat][3×f64 scale] — placement/teleport/correction candidate.
#   s2c 0x02/0x01 (:175-177): facing/short-snap candidate (guessed, never captured).
# walk/run: native MaxWalkSpeed(648 run=450) / MaxPlayerWalkSpeed(4120 walk=150) / SpeedPercend(4124). No wire toggle.
# ServerMove* (modular_player_character_c.toml:3983, RPC 36-42): decode-or-IGNORE (TCP 0x02 is the carrier; 0 seen in poc logs).
# correction: implement s2c 0x05/0x03 self-transform to last-accepted + re-anchor speed, behind the R-04 live test; fallback ClientAdjustPosition if SmoothSync ignores it.
```

### Task 32/13 open (needs bot/2-client + a server write)
- [ ] Which correction message the owning client honours (0x05/0x03 vs 0x02/0x01 vs ClientAdjustPosition) — SmoothSync owner authority.
- [ ] 0x05 actor_kind 1 vs 3 (hard-set vs init).
- [ ] Whether the client ever emits UDP ServerMove* (move capture UDP-netconn / fresh e2e log).
- [ ] CompressedMoveFlags run bit (native CMC decode).

---

## Task 8a batch 2

### 0x38 town-return refusal — texts + codes CONFIRMED (Ghidra, unpacked dump RiseOnline-Win64-Shipping-140000000)
Handler lambda `FUN_14562EC20` (reached from the 0x38 dispatcher per C-4). Reason = byte at frame `[2]` (`param_1+8`);
value = f32 at `[3..6]` (`param_1+0xc`). The switch has EXACTLY these four cases — **no extra codes** (falls to default otherwise):

| reason | client text (verbatim, wide string) | value (f32) means | threshold const |
|---|---|---|---|
| 1 | `Your HP is not enough for town (%.1f)` | current HP | — |
| 2 | `You took damage within %1.f sec. Wait for %.1f sec.` | seconds left to wait | `DAT_14beeb554` = **3.0** |
| 3 | `You took damage within %1.f sec. Wait for %.1f sec.` | seconds left to wait | `DAT_14beeb558` = **3.0** |
| other (default) | `An error occurred while teleporting to the town [Err-%d]` | reason code (as %d) | — |

- Confirms catalog `movement.toml:544-571` (C-4): switch 1/2/3/other, value is **f32**, message built only when `frame[1]==1`.
- NEW vs catalog: the exact UI strings per reason (above), and **both damage thresholds = 3.0 s** (reasons 2 and 3 share the 3 s window — two separate recent-damage timers, likely PvE vs PvP, both 3 s). Closes Task 8a #9 (threshold values = 3.0 / 3.0).
- No reason code beyond 1/2/3 exists. Server may send any of 1/2/3; Phase 2 Task 25 picks which checks it enforces. Source: Ghidra `FUN_14562EC20`; floats read at `0x14beeb554`/`0x14beeb558` = `00004040` = 3.0f.

### Beacon completion order — session 2 captured the full handoff UDP (for the ro-pcap UDP walker)
Session 2 (official, 2026-12-10 ~20:37) did a full Dorion→Lunaskar zone change + a Dorion ch1→ch2 channel change.
The zone UDP netconns are preserved in `captures/session2-game.pcapng` (trimmed to `ip.addr==198.51.100.0/24`, UDP kept):

| zone | UDP endpoint (port = zone number) | TCP endpoint (= UDP+20000) | pkts (UDP) |
|---|---|---|---|
| Dorion ch1 | 198.51.100.41:**7000** | 198.51.100.41:27000 | ~3.2k |
| Dorion ch2 | 198.51.100.41:**7001** | 198.51.100.41:27001 | ~2.1k |
| Lunaskar | 198.51.100.42:**2000** | 198.51.100.42:22000 | ~22k |

- **Port model CONFIRMED byte-exact** (C-7): UDP port = zone number; TCP port = zone number + 20000 — now shown for a channel (7001/27001) AND a full zone (2000/22000). 
- TCP-side handoff order observed (zone-TCP decode): old zone c2s **0x05/0x03** gate request → client opens the new zone TCP (22000) → c2s **0x01 LoginType=2** (TeleportHash) → s2c 0x78 LOGIN_ACK → 0x01/0x01 self-spawn → **0x35 "Lunaskar Kingdom 1"**. Channel change is the same with c2s **0x05/0x04 [u32 destZone]** on the old zone first (see official-session.md S2.1).
- The `TeleportUserSucces` / `ReloadZoneClinet` / `SetZoneName` / UDP-close / TCP-close ORDER is in the UDP above (UE5 bit-packed, NetGUID context) → **needs the ro-pcap UDP walker** (my zone decoder is TCP-only). The capture is ready; this closes the "captured?" question (yes) and hands the ordering decode to the peer. [Task 8a item 1 / R-05 #4]

---

## Task 16b catalog blocks (ready to code — catalog edits stay peer-side, R-PROTO-4)

Status of the task-16-report.md "left unresolved / resolved-by-peer" list, as ready-to-code blocks (class, index, params+meanings, status, source).

### A. Channel & gate carriers — the two "not in the catalog" hard-stops are RESOLVED (session 2)
Verified `catalog/tcp/opcodes/movement.toml` already carries the session-2 TCP 0x05 selectors:
- **0x05/0x04 channel change** (≈:402-433): c2s `[0x05][0x04][u32 destZoneNumber]` (e.g. 7001). Source already cites official-session.md S2.1. → **`MMO_Native_Player.ServerChangeChannel(ChannelNumber)` is NOT the wire form** — the channel change is this TCP request. Mark ServerChangeChannel "superseded by TCP 0x05/0x04 (session 2)" and stop waiting on its FClassNetCache index. Arg = destination ZONE NUMBER, not a 1-based channel id.
- **0x05/0x03 gate_teleport_request** (:402): c2s `[0x05][0x03][u8 strFlag][u16 len=35][35-char GUID]`; strFlag observed as BOTH 0x02 and 0x03 (session 2). → **`ServerPlayerGateTeleport` is NOT needed** (gate rides TCP 0x05/0x03; report :108 + session 2). strFlag meaning still open (two values — compare their contexts).
- **0x05/0x01** (:396): c2s empty body = in-zone teleport ack.
Net: both "no index" blockers (ServerChangeChannel, ServerPlayerGateTeleport) close — neither is a UDP RPC.

### B. Correction RPCs — params VERIFIED (net-cache PID 12820), numeric index UNCONFIRMED
Rows exist in `catalog/builds/2026-12-04/udp/rpcs.toml`; fill params+meanings:
- **ClientSetLocation** — `//Script/Engine/Controller` on `MMOPlayerController_C` (derived idx 12): `NewLocation: Vector(3×f64), NewRotation: Rotator(Pitch,Yaw,Roll 3×f64)`.
- **ClientAdjustPosition** — `//Script/Engine/Character` on `ModularPlayerCharacter_C` (& `NPC_C`): `Timestamp: f32, NewLoc: Vector(3×f64), NewVel: Vector, NewBase: PrimitiveComponent*, NewBaseBoneName: Name, bHasBase: bool, bBaseRelativePosition: bool, ServerMovementMode: byte`. Standard UE CMC snap-back (owner AutonomousProxy).
- **MulticastResetLocation** — `MMOPlayerCharacter_C` (BP, pawn multicast, derived idx 216): `SetLocation: Transform{ Rotation: Quat(32B), Translation: Vector(24B), Scale3D: Vector(24B) }`.
- Status: params **verified** (`read_functions`); **FClassNetCache numeric index (12/216) UNCONFIRMED** (read_functions gives params, not the index ordering) → needs a net-cache INDEX dump (live) or Task 37 (a wrong index just won't execute). Source: `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md:523-537`.

### C. Server_Gm* — on NATIVE class `SocialSystemNativeComponet` (not BP `SocialSystemComponent_C`); gate on account.authority==0 [verified: net-cache + Ghidra]
Server-exec param inventory (source `:539-563`):
```
Server_GmTeleport(strPlayerName:str, isSummon:bool)   Server_GmUpdateUserPositionByValue(strPlayerName:str, position:Vector)
Server_GmNotice(Message:str, ShowTopNotice:bool)      Server_GmNoticeGlobal(Message:str, ShowTopNotice:bool)
Server_GmDisconnectPlayer(strPlayerName:str)          Server_GmKillPlayer(strPlayerName:str)
Server_GmKillNpc(pTarget:MMO_Native_Player*, ForceKill:bool, AllSsid:bool)
Server_GmGetUserInfo(str)  Server_GmGetUserInventory(str)  Server_GmGetActiveZoneList(ProcessIndex:int)  Server_GmGetGameTime()
Server_GmChangeLevel(str, NewLevel:byte, NewAwakeLevel:byte)  Server_GmChangeClass(str, ClassIndex:int)  Server_GmChangeRace(str, RaceIndex:int)
Server_GmChangeNation(str, NewNation:enum)  Server_GmChangeGmMode(NewGmMode:enum)  Server_GmUpdatePlayerAuthority(str, NewAuthority:enum)
Server_GmResetPlayerStatSkill(str, bIsStat:bool)  Server_GmQuestOperation(str, OpType:enum)  Server_GmSummonParty(str)
Server_GmGiveRewardItem(str, ItemId:int, iRewardCount:int, RuneSlotData:ItemRuinSlot{Slot1..4}, iRewardDuration:int, ExpirationTime:int, RentalTime:int, Flag:int)
Server_GmGiveRewardEx(str, iRewardType:byte, iRewardCount:int64)
Server_GmSpawnMonster(ProtoID:int, Count:int, Radius:float, IsMapMonster:bool, BoxDeathTime:float, MonsterRespawnTime:float, MonsterRespawnTimeMax:float, SlotRadius:float)
Server_GmActiveGameBonusEvent(eBonusType:enum, iBonusRate:int, iMinuteDelay:int)  Server_GmGlobalActiveGameBonusEvent(same)
Server_UpdateForceDamageGMEvent(str, nDamage:int)  Server_UpdateForceAttackDamageGMEvent(str, nAddAttackDamage:int)
```
Replies (names verified, Ghidra): GmGetUserInfo→`ClientGetUserInfo`/`ClientGetUserInfoFailed`; GmGetActiveZoneList→`Client_GetActiveZoneList`; GmGetUserInventory→JSON; GmGetGameTime→game time. **Reply STRUCT field layouts still open** (net-cache/BP). Most GM actions take a player NAME string, not an id. `isSummon` = bring-to-me vs go-to.

### D. BeaconTeleportUser — members in `catalog/udp/structs.toml:46-90`; meanings (R-05 #3, session 2-confirmed)
`TeleportError:fstr` (empty=ok), `TeleportGuid:fstr` (=TeleportHash, SECRET), `PlayerID:i32` (char id), `PlayerSesIdx:i32`, `ZoneID:i32` (dest zone number), `ZonePort:i32` (UDP; TCP=+20000), `ZoneAdress:fstr` (dest IP), `ZoneKanalID:i32` (channel id). Session 2 confirms the ZoneID/ZonePort model byte-exact (Dorion2 = 7001, Lunaskar = 2000).

### E. Still open for 16b (need the UDP walker / a live dump — NOT offline-TCP)
- **zoneChannelInfo RepLayout handle: 27 (prototype) vs 73 (build layer `classes.toml:416`)** — a UDP replication handle; session 2 captured the ch2 UDP (198.51.100.41:7001, in `captures/session2-game.pcapng`), and the zoneChannelInfo update rides that netconn → resolvable by the ro-pcap UDP walker. Not in TCP.
- Correction RPC numeric indices 12/216 (§B).
- BeaconTeleportUser completion order (8a beacon note above).
