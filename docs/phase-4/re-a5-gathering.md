# A5 — gathering / professions config (DB, 2026-12-23)

The "gathering answers" part of A5, from the decrypted DB. The quest/skill-transfer parts
(dialog 31 → Server_CharacterSkillTransferRequest, GetOppositeQuestedSkillBySkillNum,
QuestAreaRegion spline, FidTxtArray) are Blueprint/native (noted at the end).

## GATHERING_BONUS (18 rows) — per-profession, per-class turn-speed %  [verified]
Cols: `Id, description, gathering_type, warrior_turn_speed_percent, rogue_turn_speed_percent,
mage_turn_speed_percent, priest_turn_speed_percent`. One row per profession; the 4 columns are
the turn-speed bonus % that class gets at that profession:
| type | profession | W | R | M | P |
|---|---|--:|--:|--:|--:|
| 1 | Fishing | 5 | 10 | 5 | 5 |
| 2 | Woodcutting | 10 | 5 | 0 | 0 |
| 3 | Quarrying | 10 | 5 | 0 | 0 |
| 4 | Mining | 10 | 5 | 0 | 0 |
| 5 | Archaeology | 5 | 5 | 5 | 5 |
| 6 | Stonemasonry | 10 | 5 | 0 | 0 |
(… 18 gathering_type rows in all; the melee gathers favour Warrior, Fishing/Archaeology are
even across classes.)

## GATHERING_TOOLS (979 rows) — the tool items + their gates/bonuses  [verified]
Cols: `Id (tool item id), ItemKind (150 = gathering-tool kind), ItemQuality, ItemGrade,
ItemLevel, PlayerLevelMin/Max (1..100), GatheringLevelMin/Max (1..60), CraftingType,
SpeedBonus, XPBonus, CanUpgradeable`. Each tool is gated by player level (1-100) and gathering
skill level (1-60) and carries a SpeedBonus/XPBonus (0 on the base rows; the bonus comes via
GATHERING_TOOLBONUS by quality/grade). CraftingType links the tool to its profession.

## GATHERING_TOOLBONUS (704 rows)  [verified]
Cols: `Id, ItemKind, ItemQuality, ItemGrade, SpeedBonus, XPBonus`. The per-quality/grade bonus
table for the tools (SpeedBonus/XPBonus scale with quality+grade). Base rows show 0; higher
quality/grade rows carry the actual speed/xp %.

## For the server
Gathering config = GATHERING_BONUS (profession×class turn-speed), GATHERING_TOOLS (tool
items + level gates), GATHERING_TOOLBONUS (quality/grade speed/xp). All in the decrypted DB and
exported to `data/database/sqlite-tables-game/`. The live gather-action bonus aggregation uses
`MMOUtility.getGatheringAllBonusInfo` / `getGatheringToolBonusInfo` (reflected), reading these
tables; the authoritative gather result is server-side (same model as the skill engine).

## A5 remainder — Blueprint/native (not DB)
`dialog 31` → `Server_CharacterSkillTransferRequest` (the skill-transfer confirm; UMG dialog +
RPC — also Phase-5 T16), `GetOppositeQuestedSkillBySkillNum`, `QuestAreaRegion` spline, and the
`FidTxtArray` case are Blueprint/native paths (binary BP this pass; native ones analysis-gated).

Evidence: decrypted DB GATHERING_BONUS/TOOLS/TOOLBONUS. Names/ids are game data; no network
addresses / player data / keys.
