# Client 17.0.0 (2026-12-17) against 17.0.1 (2026-12-23): the build-diff report in short

K339 (the move to 17.0.1), K340 (its config tables from the database file). The full report is 5 MB. It is written by:

```
ro-build-diff --from 2026-12-17 --to 2026-12-23 --from-types <object dump of 17.0.0> --to-types <object dump of 17.0.1> --builds-dir <the two snapshots>
```

It stays in `tmp/build-diff/2026-12-17_2026-12-23.md` and is not in git. This page holds its counts, the "Breaks" list and what was done for each. The work and the steps are in [../tools/build-diff.md](../tools/build-diff.md), section "This patch: 17.0.0 to 17.0.1".

## Sources

| | 17.0.0 | 17.0.1 |
|---|---|---|
| Object dump (UE5DumpUI, local, not in git) | 2026-12-23 02:05, in Narun Tower | 2026-12-25 15:47, in Dorion |
| usmap | `Ingame_17` | `Ingame_1701` |
| Package export | `uexport` 2026-12-17-v7 | `uexport` 2026-12-23 (selftest passed: 11 files equal over two runs) |
| Config tables | in-zone memory dump | the database file (`ro-gamedb`), written in the RAM form by `ro-import ram-from-gamedb` (K340) |
| Snapshot | 91 files | 91 files (`data/builds/2026-12-23/manifest.toml`) |

## Counts

| Heading | Findings |
|---|---:|
| Breaks the game or the import | 182 |
| The game runs, but plays wrong | 161 |
| New and unknown | 145 |
| Harmless | 218 |
| Not checked | 1 (134 verified messages that no list of the client holds: TCP, web, chat, clan, auction) |

What was compared: the client's own list of calls, replicated fields, structs and enums (71 changes); our catalog (4,572 records, 165 differ); the client data (77 files equal, 260 tables differ).

## Breaks: every finding and what was done

| Finding | Count | Real? | Done |
|---|---:|---|---|
| A call of `SocialSystemComponent_C` has another number | 164 | yes: two new net functions (`Client_PossesRiverMessage`, `Server_PossesRiverSlot`) move 162 calls by 1 or 2, among them `Server_PossesObject` (gathering) 135 → 136 | layer 2026-12-23 from the object dump (`cache-2026-12-23.json`, `derive_rpcs.py`); the two calls are records of the base catalog (impl none, phase 8) |
| `Replicated class SocialSystemComponent_C has other values` | 1 | yes: `net_field_count` 210 → 212 | layer 2026-12-23 |
| Classes whose numbers need reading again | 1 | the same class | done by the object dump |
| `Server_CraftingStart` has another form | 1 | yes: a parameter `CraftingExchangeInfo` (object, class `CraftingExchangeAsset`) | the base has it (meaning guessed); the layers of 2026-12-04 and 2026-12-17 remove it |
| `Client_PossesFishMessage` has another form | 1 | yes: `MessageFish` is an `FText`, no longer an `FString` | the layer of 2026-12-23 gives `MessageFish` the type `ftext_source`: the official capture shows a localized text (history Base, namespace `MMOFishingArea`, key `PossesPlayer_Log<NN>`); the refusals send their keys (`FishingStop::key`) |
| `MMOPlayerCharacter_C.TestRandomizeQuestPool` has another form | 1 | no: the parameter `isAccept` is spelled `IsAccept` | none |
| `Enum PlayerResHpType has other values` | 1 | yes: 13 values more (filling water 11 to 13, crafting 14 to 23), `_MAX` 24, so `m_bResHpType` takes 5 bits instead of 4 | the base enum has them; the older layers remove them; the layer of 2026-12-23 gives `m_bResHpType` 5 bits in the four classes |
| A replicated field of `BP_Sky_Sphere_C` (and in 25 more classes) is gone | 10 | no: the two object dumps were taken at different places. 31 classes are not loaded in Dorion (Narun Tower levels, sky sphere, Bingo) and 49 others are loaded there; `Actor` keeps every field | none. The guide asks for dumps at the same place: take the next pair in one zone |
| A quest lost fields (`Q57_1_DriveBackThePoisonousRocks`, Lunaskar and Protean) | 2 | yes: `IsTeleportableSlotQuest` is no longer set; the quest now kills Lizard Dragon 91033 to 91036 instead of Cyclops 40048 | taken over by the import (the mapping reads the field with its default) |

## Plays wrong, new, harmless: the main points

- Items: `ITEMEXT_18` to `_21`, 68 rows: class gear scores set to 0. `DT_ArmorGroupData`: 5 groups more.
- Skills: `MAGIC` 29961081 `TargetEffect` 603 → 801.
- Monsters: `RATE_INFO_MONSTER` loses rows 4013 and 4014 (monster 70037). `monster-info` has 3 rows with other `ai` or `isTargetSelectDisabled`.
- Quests: `QUEST_MANAGER` 1831 and 1832 with the two new `HolyWeaponsI` quests of Haddar and Hagard (level 75, NPCs 80108 and 80107). `IsAutoCompleteQuest` is set on three quests of `85Quest`.
- Professions: 20 rods `Enhanced_BigRodLevel3_1..10` and `Enhanced_MiddleRodLevel2_1..10`, and 10 level-2 gather objects.
- Maps:
  - spawn areas use the new filter class `SpawnAreaFilter_C`;
  - gathering nodes lose `RelativeScale3D` (the new client takes the default);
  - fishing areas have three new fields: `InfoWidgetClass`, `InfoTitle`, `InfoLocalPlayer` (UI of the new fishing window, no native default);
  - in Death Valley, `FishArea6` and `FishArea7` take the table of `FishArea5_9`;
  - gate names have spaces (`Protean Kingdom`).
- Mounts: the rider's pose (`CharacterSocketData`, dropped by the mapping).
- New enums `ERiverFillGrade` and `PlayerRiverFillState`, and new classes (river water, special region area): river fishing, not built.

`ro-import check-mappings --build 2026-12-23`: 246 mapping files valid, 0 broken rules, 0 missing files.
