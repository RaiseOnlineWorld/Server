# Widths of byte parameters (enum behind a `ByteProperty`)

Phase 4, 2026-12-22. The object dump does not say which enum stands behind a byte parameter of a function. With an enum the parameter takes fewer than 8 bits on the wire, so a wrong guess shifts everything behind it.

Short names: `MPC` ModularPlayerCharacter_C, `NPC` NPC_C, `PC` MMOPlayerController_C, `PS` MMOPlayerState_C, `SSC` SocialSystemComponent_C.

## Rule

`FByteProperty::GetMaxNetSerializeBits` (UE 5.8.2, `PropertyByte.cpp:484`) and the same in `EnumProperty.cpp:643`: with an enum `min(8, CeilLogTwo(MaxEnumValue + 1))`, where the highest value includes `_MAX`; without one 8.

## Sources

| Source | Build | What it gives |
|---|---|---|
| cooked `.uexp` of MyCharacter, MMOCharacter, MMOPlayerCharacter, ModularPlayerCharacter, MMOPlayerController, MMOPlayerState, SocialSystemComponent (prototype, `zendecoded/`) | 2026-12-04, the catalog's | every parameter of a function the Blueprint declares or overrides, with its enum |
| `build17-net-classes.jsonl` (prototype, `exports/build17-net/`) | 17.0.0 | the same for the new client; without MyCharacter and AICharacter |

Where both have a parameter they agree, without exception. The export names the enum of a parameter but holds no enum entries: the values used here are those of the older build (catalog enums). An enum that grew in 17.0.0 can need one bit more, so the type list of the new client has to confirm them.

## How a width is judged

| Status | Evidence |
|---|---|
| verified | **own**: the RPC itself is in the Blueprint |
| observed | **event**: the RPC is native; the event it raises (`Client_X` to `OnX`) has the same parameter |
| as its twin | the same native function, seen on `NPC_C` |

The event is one step indirect. The step was tested on the parameters whose type the catalog has from another source: 60 enums (59 in the older build) and 19 bytes (18 verified, 1 observed), no disagreement.

`verified` and `observed` speak of the width. A parameter whose **meaning** is guessed keeps `guessed`; its note then says what is known of the width.

## Wrong until now

| Parameter | Phase | Was | Is | Values |
|---|---|---|---|---|
| `MPC.multiCastSetMovementMode.NewMovementMode` | 8 | u8, 8 bits | `EMovementMode`, 3 bits | 0 to 6, engine enum |
| `MPC.serverSetMovementMode.NewMovementMode` | 8 | u8, 8 bits | `EMovementMode`, 3 bits | 0 to 6, engine enum |
| `SSC.Client_CreateMessage.TypeValue` | 8 | u8, 8 bits | `EChatChannel`, 4 bits | 0 to 11, catalog enum |
| `SSC.Client_ReceiveLocalMessage.TypeValue` | 8 | u8, 8 bits | `EMessageType`, 4 bits | 0 to 12, catalog enum |
| `SSC.Server_JoinChannelID.ChannelType` | 6 | u8, 8 bits | `MMO_EChannelTypes`, 3 bits | 0 General, 1 Trade, 2 Party, 3 Guild |

None of the five was ever captured. The Phase 6 row is not changed here (see below). The two movement mode functions are not in the 17.0.0 export of ModularPlayerCharacter.

## Rows of Phase 6 (not changed here)

| Parameter | Width | Evidence |
|---|---|---|
| `PS.ClinetSendGameMasterParty.TeamID` | 8 bits | event MMOPlayerState |
| `PS.ServerChangeSeekParty.seekPartyState` | open | native, no event |
| `MPC.Client_ClanCapeSkinUpdate.nCapeSkinID` | 8 bits | event ModularPlayerCharacter |
| `MPC.Client_ClanGradeUpdate.nClanGrade` | 8 bits | event ModularPlayerCharacter |
| `MPC.Client_UpdateAcceptedListTarget.PlayerLvl` | 8 bits | own MMOPlayerCharacter |
| `MPC.ClinetPazarSatinAlNativeFailed.ErrorNe` | 8 bits | event ModularPlayerCharacter |
| `NPC.Client_ClanCapeSkinUpdate.nCapeSkinID` | 8 bits | event ModularPlayerCharacter |
| `SSC.Client_UpdateClanNoticeError.errCode` | 8 bits | event SocialSystemComponent |
| `SSC.ClinetGetGuildMemberInfo.GuildInfoFlag` | 8 bits | own SocialSystemComponent |
| `SSC.Server_JoinChannelID.ChannelType` | **3 bits**, `MMO_EChannelTypes` | own SocialSystemComponent |

## Resolved by the live read (C2, 2026-12-23)

Every row below is a **plain uint8, 8 bits, without an enum**: a live `read_class` of the 17.0.0 client found `FByteProperty.Enum` null on all of them, calibrated on `Server_JoinChannelID.ChannelType`, whose enum it names ([re-c2-enum-widths.md](re-c2-enum-widths.md)). The catalog notes say so. The status is `verified` where the meaning has a source and `guessed` where only the meaning is still a guess (the rule above): `MPC.ChangePlayerLevelMulticast.NewAwakeValue`, `MPC.PointChangeClinet.newTypeValue`, `PC.ServerPlayerAnFx.*`, `SSC.Server_ExchangeItemRun.RequiredSlot`, `SSC.Server_GmChangeLevel.*`, `SSC.Server_GmGiveRewardEx.iRewardType`. The text that follows is the state before the read.

### Before the read

**The type list of 17.0.0 does not answer them** (looked up 2026-12-23 in the object dump of the running client, all 23 rows). It confirms the type of each: a `ByteProperty`. But the dumper names the enum only for class and struct members, never for a parameter: of 7,060 byte and enum parameters none has one, `Server_JoinChannelID.ChannelType` too, whose enum the cooked Blueprint proves. So a missing name is no evidence for 8 bits. What can answer: the parameter's descriptor in the program (Ghidra), or a recorded call. No enum the messages use changed its width in 17.0.0.

Native functions whose parameter no Blueprint repeats. They kept 8 bits, `guessed`, until the read above. A type list of the new client has to name them (function, parameter, enum or none):

| Declared by | Parameter | Phase | State |
|---|---|---|---|
| MMO_Native_Player | `MPC.ChangePlayerLevelMulticast.NewAwakeValue` | 3 | implemented |
| MMO_Native_Player | `NPC.ChangePlayerLevelMulticast.NewAwakeValue` | 8 | none |
| MMO_Native_Player | `MPC.ClinetUpdateAngerGauge.byAngerGauge` | 7 | none |
| MMO_Native_Player | `NPC.ClinetUpdateAngerGauge.byAngerGauge` | 8 | none |
| MMO_Native_Player | `MPC.PointChangeClinet.TypeValue` | 3 | implemented |
| MMO_Native_Player | `MPC.PointChangeClinet.newTypeValue` | 3 | implemented |
| MMO_Native_Player | `NPC.PointChangeClinet.TypeValue` | 8 | none |
| MMO_Native_Player | `NPC.PointChangeClinet.newTypeValue` | 8 | none |
| MMO_Native_Player | `MPC.PointChangeServer.TypeValue` | 3 | implemented |
| MMO_Native_Player | `NPC.PointChangeServer.TypeValue` | 8 | none |
| MMO_Native_Player | `MPC.ahmedtest.TypeValue` | 8 | none |
| MMO_Native_Player | `NPC.ahmedtest.TypeValue` | 8 | none |
| NativePlayerState | `PS.ServerChangeSeekParty.seekPartyState` | 6 | none |
| PlayerControllerNative | `PC.NativeServerNftEquip.TypeValue` | 8 | none |
| PlayerControllerNative | `PC.NativeServerPlayerSkillQuest.ItemGroup` | 5 | none |
| PlayerControllerNative | `PC.ServerPlayerAnFx.BaseType` | 8 | none |
| PlayerControllerNative | `PC.ServerPlayerAnFx.TypeValue` | 8 | none |
| PlayerControllerNative | `PC.ServerPlayerAnimalExchange.itemslot` | 4 | implemented |
| PlayerControllerNative | `PC.ServerPlayerRocoItem.itemslot` | 8 | none |
| SocialSystemNativeComponet | `SSC.Server_ExchangeItemRun.RequiredSlot` | 3 | implemented |
| SocialSystemNativeComponet | `SSC.Server_GmChangeLevel.NewLevel` | 3 | implemented |
| SocialSystemNativeComponet | `SSC.Server_GmChangeLevel.NewAwakeLevel` | 3 | implemented |
| SocialSystemNativeComponet | `SSC.Server_GmGiveRewardEx.iRewardType` | 8 | none |

`PC.InitNpcClinet` (both bytes) and `PC.Server_SwitchPremiumType.PremiumIndex` have no Blueprint evidence either, but their 8 bits were settled before (G-P1-04, R3-11). The byte parameters of the engine's `Character` come from its header.

## Real records

Only three of the calls are in the captured records: `ChangeGoldClinetSend` (18 records), `ChangePlayerLevelMulticast` (1) and `InitNpcClinet` (85). The first two are goldens, read with 8-bit bytes to the last bit; `NewAwakeValue` was absent in the one record, so it proves nothing for that byte. The corrected parameters have no record.
