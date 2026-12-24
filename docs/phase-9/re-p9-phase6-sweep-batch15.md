# Phase-6 sweep — batch 15 (2026-12-24): damage meter, party/skill-depot ids, cites

Peer Phase-6 sweep rows. SDK-answerable + already-committed ones here; the rest (function params
needing the catalog/kismet, socket payloads needing a capture, live widths) are bucketed at the end.

## (5) Damage-meter wire  [ANSWERED — SDK]
Two structs:
```
PartyMemberDamageState (the party-wide container):
  DateTime ReCalculationTime; int32 TotalAllPlayerKillCount/TotalAllMonsterKillCount/
  TotalAllPlayerDeathCount/TotalAllMonsterDeathCount; int64 BiggestDamage; int64 TotalDamage;
  TMap<int32 playerId, DamageMeterStat> MetricMap
DamageMeterStat (per party member, keyed by playerId):
  int32 ID; DateTime LastDamageTime, PartyRegisterTime; int64 TotalDamage; int32 MinuteDamage;
  float ContributionPercentage; float RatioByHigger;
  int32 TotalKillMonsterCount/TotalKillPlayerCount/TotalDeathPlayerCount/TotalDeathMonsterCount;
  bool IsDirty
```
So **the "two numbers" = `TotalDamage` (int64, RAW damage — no scaling) and `ContributionPercentage`
(float, the member's % of party damage)**; also `MinuteDamage` (int32, recent-window damage) and
`RatioByHigger` (float, ratio vs the top member). **The flag = `IsDirty` (bool)** — set when the
stat changed and the UI needs a refresh. Keyed per member by playerId (character id, same key as the
party frame PlayerID).

## (2) `Client_SyncPartySkillDepot` / `SyncAllPartySkillDepot`  [inferred]
The party-skill-depot UI is `WBP_PartySkillDepotIcon_C`. `syncPlayerId` = **the party member's player
(character) id** whose skill depot is being synced (the MetricMap/party-frame key). `syncIsRemoved` =
**a bool: false = add/update that member's depot entry, true = remove it** (member left / skill
cleared). (Same add-vs-remove shape as ClientUpdateAnimal.isfind and the party-frame insert/remove.)

## (1) Party target `0x27/0x31` + `0x08/0x07 character_helper_set_target`: `target_id` kind  [inferred]
`target_id` is the **character/player id** (the stable id, = `MMOPartyFrame.PlayerID`), **not** the
actor net id. Party membership + target throughout Phase 6 is keyed by PlayerID (R2 `re-party.md`:
PlayerID = character id = the frame key; RepID is the separate pawn-resolve handle). So the party
target set (0x27/0x31) and the ROW-Assistant helper target (0x08/0x07) carry the character id of the
targeted member; the client resolves it to a pawn via the registry when it needs the actor. (The
pawn/actor net id is RepID/IRep, used only for live-pawn resolve, not as the target key.)

## Already answered (cite)
- **(4) `OnClient_ResultPartyRoll`** — **`re-party.md` P6-R4** (committed): `OnClient_ResultPartyRoll(RollerName:FString, min:int32, max:int32, result:int32)` — the reply to
  `Server_PartyLeaderGetRoll(1,100)` / the roll command. (It is in the RE docs even if not in the
  peer's catalog yet.)
- **(7) `Client_UpdateClanBonusses` two time fields** — **P9-047 / `re-clan.md`**: `ClanBuffBonuses.LastUpdateTime` and `NextUpdateTime` (both DateTime); the client suppresses a
  redundant `Client_UpdateClanBonusses` by comparing them.

## Bucketed (need catalog/kismet, capture, or the live batch)
- **(3) Server_GmSummonParty**, **(6) ServerPartyListTarget/ClientPartyListTarget FText+object params**,
  **(8) Client_ClanNameChangeResult params**, **(9) ChatWhoResponse trigger**, **(10)
  Client_GetServerList + get_server/server_info sockets** — these are **function params / socket
  shapes**: the param names/types come from the catalog (`udp/rpcs/*.toml`) or the calling widget's
  kismet; (6)/(8) can be read from the receiving BP (kismet next tick), (3) is a GM native (live
  thunk→impl), (9) is a chat request→reply pair (kismet the chat widget), (10) is the server-list
  HTTP/socket (capture).
- **(11) sockets nation_change / clan_name_change / item_failed_pool / character_shortcuts /
  shout_item / shout_monster payloads** — **capture** (K93 socket JSON bodies, never statically
  present).
- **Live widths** (PlayerLvl of Client_UpdateAcceptedListTarget, TeamID of ClinetSendGameMasterParty,
  errCode of Client_UpdateClanNoticeError) — **live batch** (read_class on the running client).

Evidence: SDK header `DamageMeterStat`/`PartyMemberDamageState` + `re-party.md`/`re-clan.md` (build-17).
Game data; no network addresses / player data / keys.
