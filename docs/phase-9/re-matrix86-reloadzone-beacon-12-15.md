# Matrix-86 #12-15 — ReloadZoneClinet + online-beacon user info

Resolved by live read-only reflection (build 3794, in-world client). Wire shape = the UFunction
param layout; no secret values.

## #12 / #13 `ReloadZoneClinet` (s2c) — RESOLVED
Only one UFunction exists: `ChatArea_Base_C.ReloadZoneClinet` (BP, FUNC_Net NetClient). The
matrix lists it twice because `ChatAreaMaradon_C` inherits it from `ChatArea_Base_C` — **#12 and
#13 are the same function** (the Maradon subclass does not re-declare it).

One param, `Zone Info` : struct **`ZoneInfo`** (80 bytes):
- `m_zoneType` (enum, +0x08), `m_zoneFlags` i32 (+0x0C), `m_byTariff` u8, `m_byMinLevel` u8,
  `m_byMaxLevel` u8, `m_nZoneNumber` i32 (+0x14), `m_GenaralChatID` i32, `m_TradeChatIDChatID` i32,
  `ZoneName` string (+0x20), `m_LoyaltySource` i32, `m_LoyaltyTarget` i32, `m_PvpCoinDrop` bool,
  `bIsAddLoyaltyMonthly` bool, then the zone-rule flags `ZF_TradeOtherNation`, `ZF_TradeSameNation`,
  `ZF_TradePlayerMercant` (byte), `ZF_TalkOtherNation`, `ZF_TalkSameNation`, `ZF_AtackSameNation`,
  `ZF_AtackOtherNation`, `ZF_WarZone`, `ZF_FriendlyNpc`, `ZF_ClanUpdate`, `ZF_BlinkEnabled`,
  `ZF_PkZone`, `ZF_PkEventZone`, `ZF_EventZone`, `ZF_BlockPawn` (bools).
- Meaning: pushes the current zone's whole config/ruleset to the client so it reloads zone rules
  (PvP/PK/war flags, trade/talk cross-nation rules, blink-enabled, level band, chat channel ids,
  loyalty). Receiver = the owning client. Trigger = zone entry / a zone-rule change. Branchless
  (data carrier; the client applies the flags). It has a BP body on ChatArea_Base_C.

## #14 `ClientGetUserInfo` (s2c) — RESOLVED
Native `MMOOnlineBeaconClientServer.ClientGetUserInfo` (FUNC_Net NetClient). Params:
- `FindOwnerSesId` i32, `FindOwnerId` i32 (who asked — the requesting player's session/id),
- `UserInfo` : struct **`BeaconRegisterUser`** { `ZoneID` i32, `UserName` string, `PlayerId` i32,
  `SessionId` i32, `ClanID` i32 }.
- Meaning: the online beacon's answer to a cross-zone "where/who is this user" lookup — returns the
  target's zone, name, player/session ids and clan. Receiver = the requesting client. Trigger = a
  beacon user-info query resolved successfully.

## #15 `ClientGetUserInfoFailed` (s2c) — RESOLVED
Native `MMOOnlineBeaconClientServer.ClientGetUserInfoFailed`. Params: `FindOwnerSesId` i32,
`FindOwnerId` i32, `Name` string (the queried name that could not be found). The failure counterpart
of #14.

## Notes
- #14/#15 live on the native `MMOOnlineBeaconClientServer` (UE Online Beacon). The beacon transport
  is EOS-adjacent; whether it is exercised on the current server depends on the beacon being wired
  (OnlineSubsystemEOS is not compiled in — see the EAC-gate note), but the wire shape is fixed as
  above regardless. The branch dimension is N/A (success vs failure is the two separate RPCs, not
  an in-payload code).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
