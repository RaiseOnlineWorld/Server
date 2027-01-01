# P11-015 side-finding — the GameManager named-command registry (static), and why it is NOT the zone-opcode dispatch (2026-12-29)

Pursuing P11-015's static route ("the registration code that stores the handler pointers, read
statically"), I located a real, statically-readable handler registration table. **It is the GameManager
named-command registry, not the zone-TCP s2c opcode→handler dispatch.** The zone-opcode map (P11-013/014/015/016)
remains breakpoint-gated — see the bottom of this note. Verified by reading the descriptor names before
claiming (the names disprove the first "login handler" guess).

## How it was found
- `FUN_1455c74d0` (a record handler that uses the zone deserialize helpers `func_0x1416ce910`/`0x1416ce8e0`
  and the field readers) has only a `.pdata` xref — no static call/store that Ghidra resolves. So its address
  must be stored in a runtime-initialised data table.
- `search_byte_patterns` for its little-endian pointer `d0745c4501000000` → **one** hit at `0x149ffa2f8`,
  in `.data`/`.rdata` (NOT `.pdata`). That slot is one entry of a contiguous pointer-pair array.

## Table layout (static, image addresses — stable across runs)
- **Base `0x149ff9bf8`, end `0x149ffa388`, 122 entries, 16 bytes each:** `{ handler_fn (0x145xxxxxx), descriptor_ptr (0x149exxxx..0x149f7xxxx) }`.
- **Descriptor:** `+0x00` = ASCII command name (NUL-terminated, e.g. `"UpdateUserInventoryBeginEndDataType"`);
  `+0x28` = pointer to the record's field-descriptor array; `+0x40` = field count (observed 3 for the
  inventory record). The field descriptors are what the `FByteProperty`/`FIntProperty` readers walk.
- **Ordering is alphabetical** (`ChangeClan…` → `createCharacter…` → `DB…` → `Get…` → `Update…`), so the
  lookup is **name-keyed** (map / binary search by command name), **not opcode-indexed**. This is the
  GameManager DB/session command channel (`ConstructGameManeger`, `InitGameManeger`, `DBGameExec`,
  `DBLoginExec`), distinct from the binary zone-TCP gameplay channel.
- Several handler addresses repeat across commands (e.g. `0x14555e1a0` for ConstructGameManeger /
  DeleteClanUser / UpdateCharacterHelperSettings / UpdateSavedMagic; `0x145562680` shared by
  CleanSessionByZone / friendGetData / UpdateClanFound / updateClanMOTD / UpdateClansSkin) = generic/stub
  handlers for commands with no bespoke parse body.

## The 122 command → handler map (index\thandler\tname)
```
0  0x14555d7a0 ChangeClanAsist          1  0x145561570 ChangeClanLeader        2  0x145561680 ChangeClanMessage
3  0x1455617d0 ChangeZoneForce          4  0x145562680 CleanSessionByZone      5  0x14555e1a0 ConstructGameManeger
6  0x14556e030 createCharacterScroll    7  0x1455ca5f0 CreateClan              8  0x14556e530 DBGameExec
9  0x14556ec70 DBLoginExec             10  0x14556ec70 DbRegexMatcher          11 0x14556f010 DeleteClan
12 0x14555e1a0 DeleteClanUser          13  0x145561570 DonateClanPoints        14 0x14556f6c0 friendDelete
15 0x145562680 friendGetData           16  0x1455ca6c0 friendInsert            17 0x1455ca7d0 GetAllPremiumsInfo
18 0x145576630 GetAllZoneInfo          19  0x145576730 GetCharacterHelperSettings 20 0x145577b60 GetClanRank
21 0x145577ce0 getExternalNationalBonuses 22 0x1455ccb00 getExtrenalTitleBonuses 23 0x1455ccc20 GetGlobalSetting
24 0x14557bef0 getKingTaxValues        25  0x1455d04b0 getLogSettings          26 0x1455d05b0 getMyKingTitleId
27 0x1455d0c40 Getofflineinventory     28  0x14558eb00 GetOfflineInventorySlotItem 29 0x1455827e0 GetPazarAIinfo
30 0x145582f50 GetPlayerAnimals        31  0x1455832e0 GetPlayerAnimalsWithAINCID 32 0x1455833e0 GetPlayerCraft
33 0x1455832e0 getPlayerEventTiming    34  0x1455d18f0 GetPlayerWalletAdress   35 0x145584520 GetPremiumInfo
36 0x1455846f0 GetPremiumInfoEx        37  0x145584820 GetPunishments          38 0x145585550 GetsClanAll
39 0x14558ec10 GetsClanCape            40  0x14558ece0 GetsClanCapeAll         41 0x14558ee10 GetsClanMember
42 0x14558f0e0 GetsClanMemberAll       43  0x14558f320 GetsClanOnly            44 0x14558f3f0 GetShopItem
45 0x145589d90 GetsMonsterTablePos     46  0x14558f5b0 GetSpecialLogStatus     47 0x14558abb0 GetUserBanka
48 0x14558ce00 GetUserBankaDataJson    49  0x14558cf80 GetUserDailySignStatus  50 0x14558d100 GetUserData
51 0x14558d230 GetUserEquipmentData    52  0x14558d540 GetUserInventoryData    53 0x14558d540 GetUserInventoryDataType
54 0x14558d640 GetUserInventoryJson    55  0x14558d790 GetUserKnightsRank      56 0x14558dcb0 GetUserPersonalRank
57 0x14558dcb0 GetUserQuestData        58  0x14558deb0 GetUserQuestDataJson    59 0x14558dfc0 GetUserShortCutData
60 0x14558e1f0 GetUserSlotBackupJson   61  0x1455832e0 InitGameManeger         62 0x145564810 InitMonsterTableDbInit
63 0x1455928d0 InserClanMemmber        64  0x1455931d0 IsAccountLoginPlayer    65 0x145593ee0 IsLoginPlayer
66 0x1455964b0 IsPlayer                67  0x1455973f0 IsPlayerLoginKontrol    68 0x145597760 IsRunningCommand
69 0x1455628a0 IsTeleportSession       70  0x145598c40 IsTeleportSessionLogOut 71 0x145561680 LoadAllKingTitles
72 0x14559b200 LoadSavedMagic          73  0x14559c300 LoadSlotSpawn           74 0x14559c770 LoadZoneInfo
75 0x14559d0a0 LoadZoneInfoNetWork     76  0x14559d200 LoadZoneNetwork         77 0x14559d2d0 LogoutPlayer
78 0x14559e580 PortalRegisterServer    79  0x1455a94a0 SaveSlotSpawn           80 0x1455ad700 SaveTeleportSession
81 0x145561570 SaveUserShortCutData    82  0x14558d540 SaveZoneInfo            83 0x1455adc00 SaveZoneNetwork
84 0x1455add20 setLogSettings          85  0x14555d7a0 SetPazarAIinfo          86 0x1455bf030 SetPlayerOfflineZone
87 0x14559e580 StringToHexBlob         88  0x1455c3e20 UnPortalRegisterServer  89 0x14555e1a0 UpdateCharacterHelperSettings
90 0x1455c5050 updateCharacterNFTMint  91  0x1455d5ae0 updateCharacterPremiumInfo 92 0x1455d5bf0 UpdateClanFlag
93 0x145562680 UpdateClanFound         94  0x145562680 updateClanMOTD          95 0x1455931d0 updateClanNameChangeProc
96 0x1455d5d00 UpdateClanPlayerNP      97  0x145562680 UpdateClansSkin         98 0x14558ece0 updateKingTaxPriceOptionsProc
99 0x1455d5e30 updateMainPremiumProc  100  0x1455d5bf0 Updateofflineinventory 101 0x1455c81b0 UpdatePlayerAnimals
102 0x1455c63f0 UpdatePlayerCraft     103  0x1455c65a0 updatePlayerEventTiming 104 0x1455d5f60 UpdatePlayerRocoItem
105 0x1455c6850 UpdateRankSystem      106  0x14555e1a0 UpdateSavedMagic       107 0x14559c300 updateSkillTransferProc
108 0x1455d5d00 UpdateUserBanka       109  0x1455c6f20 UpdateUserBankaDataJson 110 0x1455c7160 UpdateUserDailySignStatus
111 0x1455c73a0 UpdateUserData        112  0x1455c74d0 UpdateUserInventoryBeginEndDataType 113 0x1455c75a0 UpdateUserInventoryDataListType
114 0x1455c76b0 UpdateUserInventoryJson 115 0x1455c7850 updateUserJobChangeProc 116 0x1455d6130 updateUserNameChangeProc
117 0x1455d5d00 updateUserNationChangeProc 118 0x1455d6240 UpdateUserQuestData 119 0x1455c7a50 UpdateUserQuestDataJson
120 0x1455c7bc0 updateUserRaceChangeProc 121 0x1455d6240 UpdateUserSlotBackupJson
```

## Cross-row value
- **P11-018 (clan name change):** `updateClanNameChangeProc @ 0x1455931d0` (shared with `IsAccountLoginPlayer`)
  is the GameManager-side proc; distinct from the client-side `Client_ClanNameChangeResult` switch already
  RE'd (bbb1aa2cf). Confirms the name-change result path crosses this GameManager channel.
- Pins the server/DB proc handlers for clan ops, premium, quests, inventory, teleport-session, king-tax, etc.,
  each statically addressable for future field-layout RE via its descriptor's field array (`+0x28`).

## Still open — the zone-TCP s2c opcode→handler map (P11-013/014/015/016)
This GameManager table is **name-keyed**, so it does NOT answer the binary zone-TCP opcode dispatch
(`switch(payload[0]-1)`), which K385 and `[[re-reb2-row1-opcode-table-false-positive]]` showed is
runtime/virtualised and not statically pinnable. The 0x8f/0xd0, 0x3f/0x46, 0x81 record layouts therefore
still need the **read-only HW breakpoint on the live recv dispatch** (K393-(2) approved). Blocked this
session: the live client did not survive the x64dbg attach (anti-cheat), and no client is currently up. The
viable low-risk path is the unpacked standalone exe (`…_unpacked_crcABCF.exe`) logged in to the peer's local
server, attached under x64dbg from launch, then a breakpoint on the recv dispatch.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
