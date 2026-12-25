# RPC / GM enums — live-verified values (2026-12-21, PID 30272, local server, read-only)

Enum values read live from the loaded `UEnum` objects (reflection; account-independent).

## GM enums (peer item 16) — DONE

### `AuthorityTypes` (`/Script/RiseOnline/AuthorityTypes`) @0x7FE8DE1AB0E8
| name | value |
|---|---|
| AUTHORITY_GAME_MASTER | 0 |
| AUTHORITY_PLAYER | 1 |
| AUTHORITY_MUTED | 11 |
| AUTHORITY_ATTACK_DISABLED | 12 |
| AUTHORITY_LIMITED_GAME_MASTER | 250 |
| AUTHORITY_BANNED | 255 |
| AUTHORITY_MAX | 256 |

Confirms the `gm-authority` note (0=GM, 250=limited GM, 1=player, 255=banned) and adds **MUTED=11, ATTACK_DISABLED=12** (penalty states between player and limited-GM).

### `EGmModeType` (`/Script/RiseOnline/EGmModeType`) @0x7FE8DE1AB7E8
NoGmMode=0, HideGmMode=1, FxGmMode=2, GmMode=3, _MAX=4.

### `GMBonusEventTypes` (`/Script/RiseOnline/GMBonusEventTypes`) @0x7FE8DE1AC428
NONE=0, EXPERIENCE=1, COIN=2, BATTLEPOINT=3, GATHERINGXP=4, CRAFTINGXP=5, _MAX=6. (The GM-startable bonus-event kinds.)

### `EQuestOperationType` (`/Script/RiseOnline/EQuestOperationType`) @0x7FE8DE1B0328
None=0, **UpdateKillCounters=1**, **ResetQuests=2**, _MAX=3. (Ties to the quest task update. The third parameter of `GetUpgradeRequiredDatas_Server` is `IsOnlyGradeUpdate`, not an `IsResetQuest` flag, so it does not tie to this enum; see `re-quest-awake-structs.md`, P9-318.)

### `CraftSytemType` (`/Script/RiseOnline/CraftSytemType`) @0x7FE8DE1AA518
None=0, FishCraft=1, WoodCutter=2, FarmCraft=3, MineCraft=4, Archaeology=5, Stonemasonry=6, Skinning=7, Alchemy=8, ArmorSmithing=9, Blacksmithing=10, Carpentry=11, Cooking=12, Harvesting=13, JewelCrafting=14, Tailoring=15, WeaponCrafting=16, Leatherworking=17, Herbalism=18, MaxCraft=19, _MAX=20.
- Sibling `CraftSytemTypeNonCareering` @0x7FE8DE1AA588: None=0, XMas=1, Other=2, NoneCareeringCraftMax=3, _MAX=4.
- Sibling `CraftSytemGrup` @0x7FE8DE1AA5F8: Professions=0, Gatherings=1, _MAX=2.

## A11 — phase-5/6/7 RPC param enums + item-12 records (live `read_functions`, 2026-12-21)

Method: `read_functions(classAddr)` lists each UFunction's params with their types; `EnumProperty` = a closed enum-bound byte, plain `IntProperty`/`ByteProperty` = an open int/byte. (The catalog RPC tomls carry no param types, so this is live-only.) Key structural finding: **most phase-6/7 "event" RPCs are socket.io JSON handlers** — their only param is a `SIOJsonValue`/`SIOJsonObject` and they parse strings internally (`GetStringField`→`StringToInt`), so they have **no closed byte/int enum param** at the RPC boundary. The typed enum params live on the native gameplay RPCs.

### Item-12 named records (resolved)
- **`OnCastleDefenseWarStatusUpdate` / `Client_CastleDefenseWarStatusUpdate`** (`PlayerControllerNative`, @0x7FE8DE522438 / @0x7FE8DE51EA78) — params **`NewStatement: ECastleDefenseWarStatement(byte)`**, `NextDate: DateTime(Int64 Ticks)`, `OwnerClanName: FString`. The enum (`/Script/RiseOnline/ECastleDefenseWarStatement` @0x7FE8DE1ADA78, live): **WaitingEventTime=0, WaitingStart=1, Started=2, WaitingPrepare=3, Running=4, Paused=5, WaitingUnpause=6, Unpause=7, Finished=8, WatitingKickOut=9, Completed=10, WaitingNextEvent=11** (_MAX=12). So a castle-defense war status push carries the war phase + the next-phase timestamp + the owning clan name. This is the one item-12 record with a real enum param.
- Bonus enum found live — **`EPlayerSolaceCoinRewardType`** (`/Script/RiseOnline` @0x7FE8DE1AC888): None=0, CommonUpgradeSuccess=1, RareUpgradeSuccess=2, EpicUpgradeSuccess=3, UniqueUpgradeSuccess=4, JewelriesUpgradeSuccess=5, CommonUpgradeFailed=6, RareUpgradeFailed=7, EpicUpgradeFailed=8, UniqueUpgradeFailed=9, JewelriesUpgradeFailed=10, EventWinReward=11, EventLoseReward=12, EventDrawReward=13, PlayerKillReward=14, MonsterKillReward=15 (_MAX=16) — the Solace-coin grant reasons (upgrade outcomes, event results, PK/monster kills).
- **`CmdModifyEventScore`** (`MMOEventRoom`, @0x7FE8DE4C45D8) — `NewTeamAScore: int`, `NewTeamBScore: int` — **no enum** (GM sets the two team scores directly).
- **`CmdModifyEventTime`** (`MMOEventRoom`, @0x7FE8DE4C46B8) — `dk: int` — **no enum** (GM adjusts the event timer by an int).
- **`CR_EchoEventInfo` / `CR_EchoEventInfoExtra`** (`MMOPlayerController_C`, @0x7FEC3E4527E0 / @0x7FEC3E4528C0) — param **`Msg: SIOJsonValue`** (socket.io JSON) — **no typed enum**; the event kind/ids are parsed from JSON string fields inside (e.g. "the Hunt Event" → `WBP_TheHuntEvent_C`).
- `BP_SpecialSkillArea_C` spline / the anger gauge / `AuctionHouseUsageLimit`: see `docs/phase-7/re-pvp.md` and `re-premium.md` (A5) — the anger gauge + AuctionHouseUsageLimit are server-data/UI, not RPC enum params; `BP_SpecialSkillArea_C` is an actor (spline), not an RPC.

### Sweep conclusion
The full phase-5/6/7 UDP-RPC set (276 rows in the matrix) is dominated by (a) socket.io JSON event handlers (`SIOJsonValue` param — no boundary enum) and (b) plain int/float gameplay RPCs. **Closed enum-bound byte params at the RPC boundary are rare**; the confirmed one in the item-12 set is `OnCastleDefenseWarStatusUpdate.NewStatement`. Mount/pet uses the `MAGIC_TYPE18` path (its "type" is the magic row's exec-type, not an RPC enum param). A per-RPC exhaustive table of all 276 was not produced (each `read_functions` class dump is large and the enum-bearing ones are sparse); the method above resolves any specific RPC on request.
