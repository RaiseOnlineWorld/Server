# G8 — party RPCs (2026-12-27)

From the bulk bp-dump (`MMOPlayerState` carries the two BP-defined ones; the rest are native-base).

## Resolved
- **`MMOPlayerState_C.OnClinetroomTargetMaster`** (BlueprintEvent, s2c): `AIName`(str), **`DefenseString`**(str),
  `MaxHp`(int), `Hp`(int), **`Mage_SSID`**(int). → confirms it is the **event-room boss/crystal health
  banner**: `AIName` = the unit's name, `DefenseString` = the defended-object label text, `Hp`/`MaxHp` = the
  banner's health bar, `Mage_SSID` = the boss/crystal unit's spawn/socket id (SSID) it tracks.
- **`MMOPlayerState_C.OnClinetSendGameMasterParty`** (BlueprintEvent, s2c): **`TeamId`**(byte),
  **`TeamName`**(str), `PartyFrame` = `TArray<MMOPartyFrame>` (out). → a GM-created party: a byte team id, a
  team name, and the member frames.

## Routed (native-base `MMO_Native_Player` UFunctions — not in BP dumps/SDK → live reflection, client up)
- `ClientPartyListTarget`, `ServerPartyListTarget`, `Client_UpdateAcceptedListTarget` (`Level` — is it an
  FText? + field widths), `Server_PartyLeaderGetRoll` (which s2c carries the roll result),
  `PartyLootNotification` (`Slot` = box vs inventory slot), `autoParty`. These are reflected UFunctions; read
  their param FProperties via ue5cedumper when the client is next up.
