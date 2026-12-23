# A11 — title bonuses (SPESIFIC_TITLE_BONUS, 2026-12-23)

The "titles" part of A11, from the decrypted DB table `SPESIFIC_TITLE_BONUS` (21 rows). Cols:
`Id, title, rank_idx, rank_type, description, bonus (JSON), status`.

## Structure  [verified]
`rank_type` groups the title families; `rank_idx` is the rank within the family:
* **rank_type 1 = Primary Rank**: Legend(1)/Champion(2)/Epic(3)/Master(4)/Rookie(5).
* **rank_type 2 = Secondary Rank**: same 5 tiers (identical bonuses to Primary).
* **rank_type 3 = Clan Ranking**: First(1)…Fifth(5).
* **rank_type 4 = GrandMaster Grade**: First(1)…Sixth(6).
The `bonus` column is JSON `{"titleBonuses":[{"tag":N,"value":V,"isPercent":bool}, …]}`. The
**`tag` is an `EExternalBonusTypes` value** (the same enum used by the external-bonus system):
7 MaxHpBonus, 8 MaxMpBonus, 9 PhysicalDef, 10 PhysicalAttack, 6 MpStat, 1 AllStat,
22 EarnedDropGold(%), 17 FireDamage, 18 IceDamage, 19 LightDamage, 21 BattlePoint,
24 GatheringXp, 25 CraftingXp, 30 PhysAttackAgainstMonster(%), 35 PhysDefAgainstMonster(%),
38 CraftingCostpriceReduce, 39 CraftingCooldownReduce, 40 GatheringTurnSpeedBonus,
41 CraftingProcessTime, 42 DifferentGatheringReduce, 48 GatheringDoubleDropRate,
49 GatheringDoubleXPRate, 50 CraftingDoubleXPRate. `value` is the amount, `isPercent` whether
it's a percent. (The `description` text is loose/for-display — the JSON tags+values are
authoritative; e.g. row 1's "Magic Bonus +7" is really tag 6 value 10.)

## Sample values  [verified]
* Primary **Legend** (Id 1): MaxHP +100, MaxMP +200, PhysDef +20, PhysAtk +2%, MpStat +10,
  DropGold +20%, Fire/Ice/Light dmg +20 each, AllStat +5.
* Primary **Rookie** (Id 5): AllStat +3 only.
* **Clan Ranking First** (Id 11): MaxHP +200, PhysDef +15, PhysAtk +1%, MpStat +5, DropGold
  +10%, Fire/Ice/Light +15, BattlePoint +2, vs-monster Atk +5%, vs-monster Def +5%.
* **GrandMaster Sixth** (Id 23): GatheringXp +100%, GatheringTurnSpeed +600%, CraftingXp +100%,
  CraftProcessTime +80%, CraftCostReduce +50%, CraftCooldownReduce +50%, DifferentGatherReduce
  +100%, gather/craft double-rate +40/+40/+25%.
Full 21 rows exported with the base tables to `data/database/sqlite-tables-game/SPESIFIC_TITLE_BONUS.jsonl`.

## For the server
A title grants its `titleBonuses` list (tag=EExternalBonusTypes, value, isPercent) as external
bonuses while the title is active; the client shows the `description`. Server applies the
bonuses (same external-bonus pipeline). Clan-ranking titles (rank_type 3) and GrandMaster
grades (rank_type 4) are earned by ranking/profession state.

## A11 remainder (not this table)
`Server_SetItemDropInfoOnServer` element types (= B11, live read_class — game closed),
Client_UpdateSkill rows, web-shop HASH length, and the GM-window number rounding are
reflection/BP/live-gated (the GM command list itself is in re-a1-chat-commands-emotes.md).

Evidence: decrypted DB SPESIFIC_TITLE_BONUS + EExternalBonusTypes enum (build17-live). Title
names/values are game data; no network addresses / player data / keys.
