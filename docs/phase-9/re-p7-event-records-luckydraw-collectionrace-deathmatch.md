# Phase 7 — lucky-draw details units, Collection Race Plus records, death-match init/reset (2026-12-26)

Three Phase-7 "RE or recording" rows settled from the 17.0.1 SDK (no mount, no recording needed).

## Lucky-draw details window — time units
`LuckyDrawSettings` (0x68, `//Script/RiseOnline/LuckyDrawSettings`):
- `MaxParticipants`, `ActiveParticipants`, `PerPlayerMaxTicket`, `MaxWinnerCount` (int32 counts).
- `EventStartTime`, `EventEndTime` (int32) — **Unix epoch seconds, UTC** (same convention the sibling
  CollectionRacePlus uses with its explicit `…UnixTimeUTC` names). `DurationTime` (int32) — **seconds**.
- `Participants : TArray<LuckyDrawParticipantInfo>`, `RequiredItems : LuckyDrawParticipateItemGroupInfo`
  (the ticket cost), `WinnerRewardsArray : TArray<LuckyDrawParticipateItemGroupInfo>`,
  `EventSerial : FString`.
- `LuckyDrawStartResult { int32 Status; LuckyDrawSettings startedEventDetails }` is the open result.
So the details window renders start/end as UTC-second timestamps and duration as seconds; the 10 s
ticket cooldown (P9-271) is separate. The `Client_SetLuckyDrawDetails` / `GetLuckyDrawDetails` /
`Server_LuckyDraw*` UDP calls carry `LuckyDrawSettings`; per the p7 status they are GM-only / unused by
17.0.0 (not seen in the official capture).

## Collection Race Plus — the records' form
`CollectionRacePlusScenario` (0xC8) — the scenario definition:
- `ID`, `Title`, `DurationSec` (**seconds**), `MaxCompletions`, `PerUserLimit`, `CompletionNotice`,
  `CountPerCompletion`.
- Gates: `Min/MaxLevel`, `Min/MaxAwakeLevel`, `Min/MaxGMLevel`, `Min/MaxGearScore`.
- Rule arrays (how a completion is earned): `ReqProfessions`, `KillRules`, `ConsumeRules`, `GatherRules`,
  `FishRules` (each a TArray of its own rule struct).

`CollectionRacePlusEventState` (0x38) — the live event state (the record pushed to clients):
`EventSerial`, `MainZoneNumber`, `ScenarioId`, `Title`, `EventStartUnixTimeUTC`, `EventExpireUnixTimeUTC`,
`CompletedTotal`, `MaxCompletions`, `PerUserLimit`, `CountPerCompletion`.

On `MMOGameState`: `ActiveCollectionRace : CollectionRacePlusScenario`, `CollectionRaceStartTime`/`EndTime`
(DateTime), `CollectionRaceStartUnixTimeUTC`/`ExpireUnixTimeUTC`, `CollectionRacePlusEventSerial`,
`bCollectionRaceActive`, `CollectionRacePlusCompletedTotal`. The 12 "records" are the UDP calls that carry
these two structs + the status; the structs above are their client form (Task 31). Not fired in the
official 17.0.0/17.0.1 captures.

## Death-match init / reset
A death-match participant is initialised from a `DeathMatchCharacterData` row (TableRowBase, 0xA8):
`EventId`, `JobID`, `Type` (class name string), `Level`, `AwakeLevel`, `Skill_Point0..Skill_Point10` (the
11 per-skill-level point presets), `Cha`/`Intel`/`dex`/`Sta`/`Strong` (the five stats), and
`SkillBarData` / `InventorySlots` / `EquipSlot` / `BagSlot` (FString serialized layouts — the prepared
skill bar + the given inventory/equipment/bag). This is the "character choice window + prepared skill
bars" source (DMCharacterData preset 3 is populated).
- Equipment presets: `DeathMatchEventEquipmentTable` (TableRowBase) with `WarriorGroup`/`RogueGroup`/
  `MageGroup`/`PriestGroup`, each a `DeathMatchEventEquipmentGroup { ProteanEquipmentGroup[],
  LunaskarEquipmentGroup[] : DeathMatchEventEquipment }` — per class, per nation.
- Flags on the game state: `bIsDeathMatchEvent`, `bIsSnowWar`.
So **init** = the server seats the participant with the DeathMatchCharacterData row for their class (level,
awake, stats, skill points, skill bar, inventory/equip/bag) + the nation-specific equipment group;
**reset** = restore that preset between rounds. The init/reset UDP records carry this seating; they were
not fired in the official captures (scheduled event), so the exact per-record wire bytes stay recording-
gated, but the client form is the structs above.
