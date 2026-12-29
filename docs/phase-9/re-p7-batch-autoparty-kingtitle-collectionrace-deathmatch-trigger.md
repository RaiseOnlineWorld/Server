# Phase 7 Q-batch — autoParty response, KingTitle width, CollectionRace rewards/rules, death-match reset, trigger ChargeType (2026-12-26)

Answers to the peer's Phase-7 close questions, from the 17.0.1 SDK + the decrypted DB + the official
captures (no mount). Lucky-draw (Q2/Q6) is handled separately in the K359 sweep.

## Q1 — what the server sends after `autoParty`
`autoParty` (c2s, MMOPlayerController) fired **3×** in the 2026-12-22 capture
(`official-drop-all-20261222_…200912`, which does decode its zone TCP — 3 streams, nonce present).
In that capture **no `ClientShowMatchMakingWidget` and no TCP 0x41** follow the autoParty calls → the
auto-match found no party (empty pool), so no match-making widget was shown. The widget's payload, when a
match IS made, is `MatchMakingPlayerData` (0x50): ZoneID, PlayerId, ClanID, PartyID, Class(EPlayerClass),
Race(ClassRace), Nation, Level, MonthlyBattelPoint, PlayerName, ClanName, GearScore, str,
Difficulty(EDungeonDifficulty), RankIconIndex — i.e. a roster row per matched player. A capture with a
successful match is needed for the exact response opcode/bytes.

## Q3 — `Client_KingTitleChange.nTitleID` real width
8 bits. The replicated fields are `PlayerKingTitleID : uint8` and `KingTitleIdDB : uint8` (ByteProperty),
so the wire field is a full byte (re-duel.md is right). The value set is `EExternalTitleTag` (16 values):
None, KingTitle_King, _Queen, _Prince, _General, _Warlord, _Archmage, _Healer, _Guard_Captain,
_Bounty_Hunter, _Gatherer, _Crafter, _Gambler, _Trader, _Greedy, _Scholar. So: an 8-bit field carrying a
16-value enum — re-titles.md's "narrower enum" is the value range, not a narrower wire width. Reconciled.

## Q4 — Collection Race Plus rewards element + scenario rules (U11)
- **rewards element type** = `CollectionRacePlusRewardItem` (0x18): `Rate`, `Num` (item id), `Count`,
  `Duration`, `Flag`, `Expiration`. `CollectionRacePlusCompletedNotify.rewards : TArray<…RewardItem>`
  (the complete-result array). The richer `CollectionRacePlusReward` wraps it:
  `{ Type:ECollectionRacePlusRewardType, Rate, Item:RewardItem, Items:TArray<RewardItem> }`.
- **Scenario rules** (`CollectionRacePlusScenario`): `DurationSec`, `MaxCompletions`, `PerUserLimit`,
  `CountPerCompletion`, `CompletionNotice`; gates `Min/MaxLevel`, `Min/MaxAwakeLevel`, `Min/MaxGMLevel`,
  `Min/MaxGearScore`; and the objective arrays:
  - `KillRules[].Targets : KillTarget{ BowlOnly, Ssid, Solo, Party2..Party8 }` — kill N of an Ssid,
    the required count scaling by party size (Solo…Party8).
  - `ConsumeRules[].Targets : ConsumeTarget{ Num, Solo, Party2..Party8 }`.
  - `GatherRules[].Targets : GatherTarget{ ObjectId, Count }`.
  - `FishRules : { KillId, CatchCount, EscapeCount }`.
  - `ReqProfessions : { Profession, MinLevel, MaxLevel }`.

## Q7 — `sendDeathMatchReset`: side, class-choice, gender
`MMOPlayerController_C.sendDeathMatchReset` is **c2s** (NetServer | NetReliable; c2s-rpc-registry #141),
params **`JobID : Int, gender : Int`**. So the **client** sends it and it **is** the death-match class
choice: the player picks a job (JobID → the `DeathMatchCharacterData` preset row) and a gender; `gender`
is an int (0/1 = male/female, the game's gender convention; `DeathMatchCharacterData` has no gender field,
so appearance gender comes from this RPC). "Reset" = respawn/re-seat into the chosen class.

## Q8 — `DeathMatchEventEquipmentTable` DataTable
Already exported: `data/csv/row_DeathMatchEventEquipmentTable.csv` (columns `WarriorGroup, RogueGroup,
MageGroup, PriestGroup`, each a `DeathMatchEventEquipmentGroup{ ProteanEquipmentGroup[],
LunaskarEquipmentGroup[] }`) and `data/csv/row_DeathMatchCharacterData.csv`. The `.uasset` path for import
is pending a lookup (not in `data/raw/dt-runtime-json/`); the row CSVs are importable now.

## Q5 — TriggerExtrasID 1001–1041 ↔ pools, and ChargeType 1/2/4
`MAGIC_TRIGGER` (decrypted DB, 24 rows) is keyed by **`BaseNum`** (magic ids 30,154,864 … 30,326,718),
with columns `BaseType` (EMagicTriggerBaseType 0–6 = none/warrior/rogue/mage/priest/L-hand/R-hand),
`NeedChargeCount`, `ChargeCooldown`, `ResetChargeAfterDead`, **`ChargeType` ∈ {1,2,4}**,
`TriggerSuccessRate` (/10000), `ExecuteType`, `ExecuteMagicNum` (the skill fired), `ChargeLifeTime`.
- **`ChargeType` 1/2/4** is the charge-accumulation condition and is **independent of BaseType/class**
  (e.g. warrior rows carry 2 or 4, rogue rows carry 1/2/4). The exact meaning of each value (on-attack vs
  on-skill vs on-damage-received) is **not in reflection** — it needs the native proc code.
- **The 1001–1041 link is NOT in these tables.** `SET_ITEM.TriggerExtrasID` (1001–1041, 34 values) keys
  neither `MAGIC_TRIGGER` (BaseNum = 30M-range) nor `DT_TriggerSkillPoolWithItem` (keys 1–13;
  `TriggerSkillPool = { iSkillNum, TriggerRate }`). So 1001–1041 → pool is a computed/native lookup, still
  unresolved — it needs the client proc that reads TriggerExtrasID (Ghidra/live).
