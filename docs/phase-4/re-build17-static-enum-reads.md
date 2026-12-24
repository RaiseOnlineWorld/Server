# Four "next live sitting" UEnums — resolved from the static dump (2026-12-24)

`RE-live-queue-status.md` listed four UEnums to read live ("these enum bodies are not in the SDK
dump; read the live UEnum"). They ARE in the build-17 reflection enum dump
(`sdd/build17-live/enums.jsonl`) after all — resolved statically, no running client needed.

## EEVTRoomType  (ClientEventStartNotify.RoomType, 7-03)
```
None 0, CastleDefenseWar 1, MountRace 2, BloodValley 3, CrystalFortress 4, InfernoTemple 5,
Deathmatch 6, SnowballWar 7, NavalBattle 8,
DungeonsBase 100, SoloDungeon 101, GroupDungeon 102, SvalandDungeon 103, KalebDungeon 104,
ClanDungeon 105, OthersBase 200, ClanBoss 201, RoomTypeMax 255
```
So the event-room category byte: 1–8 = the PvP/race/war rooms, 100-block = dungeons, 201 = clan
boss. (Confirms the 7-01/7-07/7-10 room families; the gaps there were zone NUMBERS, not this type.)

## EDungeonDifficulty  (ClientEventStartNotify.Difficulty, 7-03)
```
normal 0, hard 1, hell 2, death 3, heroes 4, grade5 5, grade6 6, grade7 7, grade8 8, grade9 9
```

## EQuestTurnStatus  (quest turn-in result) — CONFIRMS the plan exactly
```
QuestSucces 0, QuestInvFullFailed 1, QuestWeightFailed 2, QuestUnkNowFailed 3,
QuestRewardSelectFailed 4, QuestHasBeenDisabled 5, QuestRequirementFailed 6
```
Matches the queued guess 1:1 (0 success / 1 inv-full / 2 weight / 3 unknown / 4 reward-class /
5 disabled / 6 requirement). So the quest turn-in reply code is this enum; the server sends 0 on
a clean turn-in and 1/2 for the two bag failures (mirrors the exchange RC pattern but a distinct
enum).

## ItemFlag (InventorySlotInfo.bFlag @0x60) — value 9 + the full map (incl. the SEALED 100-family)
`bFlag == 9` = **`ITEM_FLAG_NOT_GARBAGE`** (the item cannot be dropped/destroyed). Full enum:
```
0 NONE, 1 RENTED, 2 DUPLICATE, 3 SEALED, 4 NOT_BOUND, 5 BOUND, 6 NOT_TRADE, 7 NOT_MERCHANT,
8 NOT_SELLING, 9 NOT_GARBAGE, 10 NOT_TRADEMERCHANT, 11 NOT_BANK, 12 SOULBOUND, 13 SOULBOUNDLOCK,
14 NFT, 15 NOT_UPGRADE, 16 NOT_UPGRADETRADEMERCHANT, 17 LOCKALL, 18 WAITINGPROCESS, 19 NOSAVEITEM,
20 NOT_RUNEABLE, 21 NOT_TRADEMERCHANTBANK, 22 NOT_TRADEMERCHANT_BUT_UPGRADEABLE,
-- SEALED (protected) family --
100 SEALED_NONE, 104 SEALED_NOT_BOUND, 105 SEALED_BOUND, 106 SEALED_NOT_TRADE,
107 SEALED_NOT_MERCHANT, 108 SEALED_NOT_SELLING, 109 SEALED_NOT_GARBAGE,
110 SEALED_NOT_TRADEMERCHANT, 111 SEALED_NOT_BANK, 112 SEALED_SOULBOUND, 113 SEALED_SOULBOUNDLOCK,
114 SEALED_NFT, 115 SEALED_NOT_UPGRADE, 116 SEALED_NOT_UPGRADETRADEMERCHANT, 117 SEALED_LOCKALL,
120 SEALED_NOT_RUNEABLE, 121 SEALED_NOT_TRADEMERCHANTBANK, 122 SEALED_NOT_TRADEMERCHANT_BUT_UPGRADEABLE
```
This **confirms Q-UP-5** (the password-lock "100-family"): 100+ = the SEALED (protected) variants,
100 = `SEALED_NONE` (plain protected), 112/113 = sealed+soulbound. The tooltip's `Flag >= 100`
"** Protected Item **" test keys on exactly this SEALED block. So the two flag systems are: the
0–22 base states and the 100–122 SEALED (protection) mirror of them.

Evidence: `sdd/build17-live/enums.jsonl` (build-17 reflection enum dump). Pure enum data; no
network addresses / player data / keys. Supersedes the "verify live" markers for these four in
`RE-live-queue-status.md`.
