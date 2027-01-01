# G9-2 — ReloadZoneClinet's ZoneInfo param = the ZoneInfo config row (2026-12-27)

Follow-up to `[[re-g9-chat-message-rpcs]]`: `ReloadZoneClinet(ZoneInfo)` pushes the **full zone-rules
config row** to the client on zone (re)load. The param is the `struct ZoneInfo : TableRowBase` from the
build-17 SDK header (the one struct named `ZoneInfo`). **Confirmed** via the `ChatArea_Base` bp-dump:
`ReloadZoneClinet(Zone Info)` where `Zone Info` is a `StructProperty` of `Class'ZoneInfo'`
(`/Script/RiseOnline`), and its `FunctionFlags = FUNC_Net | FUNC_NetMulticast | FUNC_BlueprintCallable
| FUNC_BlueprintEvent` — i.e. an **s2c NetMulticast** (server → all clients in the zone). `ChatArea_Base`
owns the zone config (functions `GetZoneID, InitZone, LoadZoneDB, ReloadClinetZone, ReloadZoneClinet,
SaveZoneDb, SetZoneFlag, UpdateZoneInfoBp, ZoneInitBp`; 66 `ZoneInfo` refs). No player data, no addresses.

## ZoneInfo (0x50) — fields
- `m_zoneType` (`ZoneAbilityType` enum) · `m_zoneFlags` (int32)
- `m_byTariff`, `m_byMinLevel`, `m_byMaxLevel` (u8) — tariff + level gating
- `m_nZoneNumber` (int32) — the zone id
- `m_GenaralChatID`, `m_TradeChatIDChatID` (int32) — the general / trade chat-channel ids for this zone
  (this is why it lives on the chat path: ReloadZoneClinet re-points the client's chat channels)
- `ZoneName` (FString)
- `m_LoyaltySource`, `m_LoyaltyTarget` (int32) · `m_PvpCoinDrop` (bool) · `bIsAddLoyaltyMonthly` (bool)
- zone-rule bools: `ZF_TradeOtherNation`, `ZF_TradeSameNation`, `ZF_TradePlayerMercant` (u8),
  `ZF_TalkOtherNation`, `ZF_TalkSameNation`, `ZF_AtackSameNation`, `ZF_AtackOtherNation`, `ZF_WarZone`,
  `ZF_FriendlyNpc`, `ZF_ClanUpdate`, `ZF_BlinkEnabled`, `ZF_PkZone`, `ZF_PkEventZone`, `ZF_EventZone`,
  `ZF_BlockPawn`.

## Meaning
On entering/reloading a zone the server sends `ReloadZoneClinet(ZoneInfo)` so the client adopts that
zone's rules: which chat channels to use (general/trade ids), level gating (min/max), tariff, and the
PvP/PK/war/event/trade/talk/attack permission flags (same-nation vs other-nation), blink-enabled,
friendly-NPC, loyalty source/target. The sender fills a `ZoneInfo` row (from the zone-config DataTable)
and the client applies it. So G9's open "ReloadZoneClinet ZoneInfo" = this struct, verbatim.
