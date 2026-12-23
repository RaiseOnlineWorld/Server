# R-14 (GM part) — GameRAP GM panel RPCs and their replies

Scope: the GM half of R-14 only (the appearance-RPC half is Phase 4 / K113 Q12 —
skipped). Evidence: poc `docs/gm-features.md`, `c2s-rpc-registry.md`,
`memory gm-authority`. The poc emulator does NOT serve these RPCs (logs them as
`IN actorCh … Server_Gm…`), so reply shapes are from mechanism + symbol names,
not from a served capture — marked accordingly.

## Gate (VERIFIED) — the panel only works for a full GM
- The GameRAP GM panel opens with **Alt+J** and only for a **full GM**
  (`m_bAuthority == 0`, `isGMBp` @0x145585880). `Server_GmChangeGmMode(EGmModeType)`
  toggles GM mode in-session. The client only shows/sends the GM RPCs when it
  believes it is GM, so the server MUST send `authority = 0` on BOTH carriers
  (TCP 0x03/01/01 `m_bAuthority` AND 0x31 `PlayerInfoDb.Authority`) or the
  anti-cheat quits (see the GM-authority answer / gm-authority memory). status:
  **verified**.

## The Server_Gm* RPCs the panel sends (inventory, VERIFIED names)
From `gm-features.md` (GameRAP pages):
- **UserPage**: `Server_GmGetUserInfo`, `Server_GmGetUserInventory`,
  `Server_GmGetActiveZoneList`, `Server_GmTeleport`,
  `Server_GmUpdateUserPositionByValue`, `Server_GmSummonParty`,
  `Server_GmKillPlayer`, `Server_GmDisconnectPlayer`, `Server_GmChangeLevel`,
  `Server_GmChangeClass`, `Server_GmChangeRace`, `Server_GmChangeNation`,
  `Server_GmChangeGmMode`, `Server_GmUpdatePlayerAuthority`,
  `Server_GmResetPlayerStatSkill`, `Server_GmQuestOperation`,
  `Server_GmGiveRewardItem`, `Server_GmGiveRewardEx`, `Server_RecastSavedMagic`,
  `Server_UpdateForceAttackDamageGMEvent`, `Server_UpdateForceDamageGMEvent`.
- **ServerPage**: `Server_GmNotice`, `Server_GmNoticeGlobal`,
  `Server_GmActiveGameBonusEvent`, `Server_GmGlobalActiveGameBonusEvent`,
  `Server_GmGetGameTime`, `Server_RankReset`,
  `Server_SocialCommand_GetMapCount`, `Server_SocialCommand_ReloadMagic`.
- **MonsterPage**: `Server_GmSpawnMonster`, `Server_GmKillNpc`,
  `Server_DropTestRequest`.
These are UDP RPCs on `SocialSystemComponent_C` (per `cat/udp/rpcs/
social_system_component_c.toml`). status: **verified** (names + panel grouping).

## Replies — the P2-20 subset (MECHANISM; exact reply RPC = OPEN)
The poc doesn't serve them, so the exact Client_* reply RPCs are not decoded. By
mechanism:
- `Server_GmTeleport`, `Server_GmUpdateUserPositionByValue`: **no dedicated ack** —
  the effect is a position change delivered by the normal placement path (s2c
  **0x05/0x03 self-transform** + 0x02, R-04/R-05) to the moved player; observers
  get the 0x02/0x02 broadcast. The GM's own panel may get a small success RPC
  (unconfirmed). status: **mechanism verified / exact ack open**.
- `Server_GmNotice`, `Server_GmNoticeGlobal`: a GM notice shown to the target set
  — candidate carrier s2c **0x27/0x27 (GM message)** (`other.toml:924`) or a
  `Client_*Notice` RPC. status: **guessed carrier**.
- `Server_GmGetUserInfo`, `Server_GmGetUserInventory`, `Server_GmGetActiveZoneList`,
  `Server_GmGetGameTime`, `Server_SocialCommand_GetMapCount`: **request→data-reply**
  RPCs — each must have a matching `Client_*`/response RPC that returns the queried
  data to the GM's panel. status: **open** — the reply RPC name + struct need the
  class net cache / BP decode (these are the only GM RPCs that REQUIRE a reply to
  function; the action RPCs mostly reply via normal gameplay messages).
- `Server_GmDisconnectPlayer`: disconnects the target (UDP close / kick); no reply
  to the caller expected. status: **mechanism**.
- `Server_GmKillPlayer`: target HP→0 via the combat death path (s2c 0x14/0x84).
  `Server_GmChangeLevel/Class/Race/Nation/Authority`, `ResetPlayerStatSkill`:
  deliver a player-state resync (0x31 / 0x03 / stat opcodes) to the affected
  player. status: **mechanism**.

## For the Rust server (P2-20)
- Gate every `Server_Gm*` on `account.authority == 0` (K94 P4); reject otherwise.
- Implement the ACTION RPCs via existing paths: GmTeleport/UpdatePosition →
  teleport/correction path (0x05/0x03 + speed anchor); GmDisconnect → kick;
  GmKill → death path; GmChange* → state resync (0x31). GmNotice → the GM-message
  carrier once R-14 confirms it.
- The DATA-reply RPCs (GmGetUserInfo / GetUserInventory / GetActiveZoneList /
  GetGameTime / GetMapCount) need their `Client_*` reply RPC decoded before they
  can be answered — list as the R-14 open item.

## Open points → questions
1. The `Client_*` reply RPC name + struct for each GM **Get** RPC (GmGetUserInfo,
   GetUserInventory, GetActiveZoneList, GetGameTime, GetMapCount) — class net cache
   / BP decode (these are the ones that break without a reply).
2. The GM-notice carrier (s2c 0x27/0x27 vs a Client_*Notice RPC) + its layout.
3. Whether GmTeleport returns a success ack to the GM panel or relies on the move.

## UPDATE 2026-12-10 (static, Ghidra strings) — the GM Get* reply RPCs
- `Server_GmGetUserInfo` → reply **`ClientGetUserInfo`** (@149e091a0) and failure
  **`ClientGetUserInfoFailed`** (@149e0ea90); server side `ServerGetUserInfo` +
  `ServerGetUserInfo_Validate`. status: **verified** (reply RPC names).
- `Server_GmGetActiveZoneList` → reply **`Client_GetActiveZoneList`** (string
  `Client_Client_GetActiveZoneList` @149ed3600; event `OnClient_GetActiveZoneList`).
  status: **verified**.
- `Server_GmGetUserInventory` → the inventory is returned as JSON:
  `GetUserInventoryJson` / `GetUserInventoryData` / `GetUserInventoryDataType`
  (@149dd7538 / @149dce380). status: **verified** (reply is a JSON payload).
- `Server_GmGetGameTime` → game time (`GetGameTimeInSeconds`). status: observed.
- GM event multicasts (for the force-damage / spawn GM tools): client RPCs
  `Client_GMAddAttackDamageEvent`, `Client_GMForceDamageEvent`,
  `OnClient_GMMonsterSpawn` (@149eecda0 / @149eee2b8 / @149ee3bb0). status:
  **verified** (reply/multicast RPC names).
So the GM Get* RPCs DO have matching Client_* reply RPCs — the server must answer
GetUserInfo→ClientGetUserInfo(/Failed), GetActiveZoneList→Client_GetActiveZoneList,
GetUserInventory→a JSON payload, GetGameTime→game time. Their field structs still
need the net-cache/BP decode (names verified, layouts open).
