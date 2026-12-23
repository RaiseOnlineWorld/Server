# `content.item_set_extra` — additional set bonuses that depend on the upgrade level

Mapping: `docs/data/mapping/item_set_extra.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14b |
| Table status | guessed (4 of 98 columns) |
| Approval | approved 2026-12-07 (K57, K58, K59; `docs/data/tables/_approvals.md`) |
| Extractor | none: plain JSONL, written into the snapshot by the permanent RAM table extraction tool (Task 13b), which reads a full client process dump on every client patch |
| Rows | 1976 → 1976 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `SET_ITEMEXTRA` | column names and declared types | verified |
| RAM rows | `dump_ram_SET_ITEMEXTRA.jsonl` (1976 rows, 98 keys), `ram-table-extraction` (memory dump of the client) | all rows | verified |
| Live RAM rows | `live_ram_SET_ITEMEXTRA.jsonl` | cross-check only, identical | verified |
| SDK struct | `SET_ITEMS` (shared with `SET_ITEM`) | member names | verified |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Figures, basis |
|---|---|---|---|---|---|---|---|---|
| `item_set_extra_id` | `SetIndex` | integer | upgrade level and set_extra_number and worn pieces packed into one number | — | — | no | verified | 134955026..168561170, 1976 distinct |
| `set_real_id` | `SetRealID` | integer | set number, equals item.set_extra_number | — | — | no | verified | 180..191, 12 distinct |
| `set_name` | `SetName` | text | internal name; names the pieces that are worn, or the item | — | — | no | verified | 0 empty, longest 63 |
| `health_bonus` | `HPBonus` | integer | maximum HP bonus | — | — | no | verified | always 0 |
| `mana_bonus` | `MPBonus` | integer | maximum MP bonus | — | — | no | verified | always 0 |
| `strength_bonus` | `StrengthBonus` | integer | strength bonus | — | — | no | verified | always 0 |
| `stamina_bonus` | `StaminaBonus` | integer | stamina bonus | — | — | no | verified | always 0 |
| `dexterity_bonus` | `DexterityBonus` | integer | dexterity bonus | — | — | no | verified | always 0 |
| `intelligence_bonus` | `IntelBonus` | integer | intelligence bonus | — | — | no | verified | always 0 |
| `charisma_bonus` | `CharismaBonus` | integer | charisma bonus | — | — | no | verified | always 0 |
| `flame_resistance` | `FlameResistance` | integer | fire resistance bonus | — | — | no | verified | always 0 |
| `glacier_resistance` | `GlacierResistance` | integer | ice resistance bonus | — | — | no | verified | always 0 |
| `lightning_resistance` | `LightningResistance` | integer | lightning resistance bonus | — | — | no | verified | always 0 |
| `poison_resistance` | `PoisonResistance` | integer | poison resistance bonus | — | — | no | verified | always 0 |
| `magic_resistance` | `MagicResistance` | integer | magic resistance bonus | — | — | no | verified | always 0 |
| `curse_resistance` | `CurseResistance` | integer | curse resistance bonus | — | — | no | verified | always 0 |
| `experience_bonus_percent` | `XPBonusPercent` | integer | experience bonus | percent_x1 | — | no | verified | always 0 |
| `coin_bonus_percent` | `CoinBonusPercent` | integer | coin bonus | percent_x1 | — | no | verified | always 0 |
| `attack_bonus_percent` | `APBonusPercent` | integer | attack power bonus | percent_x1 | — | no | verified | 0..9, 8 distinct, 1368 zero |
| `attack_bonus_class_type` | `APBonusClassType` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | always 0. used by one test row only (value 2) |
| `attack_bonus_class_percent` | `APBonusClassPercent` | integer | attack power bonus against the class in ap_bonus_class_type | percent_x1 | — | no | verified | always 0 |
| `defense_bonus` | `ACBonus` | integer | physical defense bonus | — | — | no | verified | always 0 |
| `defense_bonus_class_type` | `ACBonusClassType` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | always 0. used by one test row only (value 2) |
| `defense_bonus_class_percent` | `ACBonusClassPercent` | integer | defense bonus against the class in ac_bonus_class_type | percent_x1 | — | no | verified | always 0 |
| `maximum_weight_bonus` | `MaxWeightBonus` | integer | maximum weight bonus | — | — | no | verified | always 0 |
| `national_point_bonus` | `NPBonus` | integer | bonus to national points | — | — | no | guessed | always 0. NP is not spelled out in the schema or the SDK; national points is the KO meaning (HDKO), so the name is guessed |
| `attack_bonus_family_1` | `FamilyAp1` | integer | monster family of attack bonus 1; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | always 0 |
| `attack_bonus_against_family_1` | `FamilyApBonus1` | integer | attack bonus against the family in attack_bonus_family_1 | unresolved | — | no | verified | always 0 |
| `attack_bonus_family_2` | `FamilyAp2` | integer | monster family of attack bonus 2; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | always 0 |
| `attack_bonus_against_family_2` | `FamilyApBonus2` | integer | attack bonus against the family in attack_bonus_family_2 | unresolved | — | no | verified | always 0 |
| `attack_bonus_family_3` | `FamilyAp3` | integer | monster family of attack bonus 3; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | always 0 |
| `attack_bonus_against_family_3` | `FamilyApBonus3` | integer | attack bonus against the family in attack_bonus_family_3 | unresolved | — | no | verified | always 0 |
| `attack_bonus_family_4` | `FamilyAp4` | integer | monster family of attack bonus 4; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | always 0 |
| `attack_bonus_against_family_4` | `FamilyApBonus4` | integer | attack bonus against the family in attack_bonus_family_4 | unresolved | — | no | verified | always 0 |
| `defense_bonus_family_1` | `FamilyAc1` | integer | monster family of defense bonus 1; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | always 0 |
| `defense_bonus_against_family_1` | `FamilyAcBonus1` | integer | defense bonus against the family in defense_bonus_family_1 | unresolved | — | no | verified | always 0 |
| `defense_bonus_family_2` | `FamilyAc2` | integer | monster family of defense bonus 2; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | always 0 |
| `defense_bonus_against_family_2` | `FamilyAcBonus2` | integer | defense bonus against the family in defense_bonus_family_2 | unresolved | — | no | verified | always 0 |
| `defense_bonus_family_3` | `FamilyAc3` | integer | monster family of defense bonus 3; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | always 0 |
| `defense_bonus_against_family_3` | `FamilyAcBonus3` | integer | defense bonus against the family in defense_bonus_family_3 | unresolved | — | no | verified | always 0 |
| `defense_bonus_family_4` | `FamilyAc4` | integer | monster family of defense bonus 4; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | always 0 |
| `defense_bonus_against_family_4` | `FamilyAcBonus4` | integer | defense bonus against the family in defense_bonus_family_4 | unresolved | — | no | verified | always 0 |
| `all_family_attack_bonus` | `FamilyAllApBonus` | integer | attack bonus against all monster families | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `all_family_defense_bonus` | `FamilyAllACBonus` | integer | defense bonus against all monster families | unresolved | — | no | verified | always 0 |
| `boss_attack_bonus` | `FamilyBossApBonus` | integer | attack bonus against bosses | unresolved | — | no | verified | always 0 |
| `boss_defense_bonus` | `FamilyBossACBonus` | integer | defense bonus against bosses | unresolved | — | no | verified | always 0 |
| `warrior_attack_bonus` | `WarriorApBonus` | integer | attack bonus against warriors | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `warrior_defense_bonus` | `WarriorACBonus` | integer | defense bonus against warriors | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `rogue_attack_bonus` | `RougueApBonus` | integer | attack bonus against rogues | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `rogue_defense_bonus` | `RougueACBonus` | integer | defense bonus against rogues | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `mage_attack_bonus` | `MageApBonus` | integer | attack bonus against mages | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `mage_defense_bonus` | `MageACBonus` | integer | defense bonus against mages | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `priest_attack_bonus` | `PrestApBonus` | integer | attack bonus against priests | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `priest_defense_bonus` | `PrestACBonus` | integer | defense bonus against priests | unresolved | — | no | verified | 0..9, 8 distinct, 1672 zero |
| `health_drain_bonus` | `HPDrainBonus` | integer | HP drain bonus | unresolved | — | no | verified | always 0 |
| `mana_drain_bonus` | `MPDrainBonus` | integer | MP drain bonus | unresolved | — | no | verified | always 0 |
| `mana_damage_bonus` | `MPDamageBonus` | integer | MP damage bonus | unresolved | — | no | verified | always 0 |
| `increase_drop_rate` | `IncDropRate` | integer | drop rate increase | unresolved | — | no | verified | always 0 |
| `increase_speed_debuff_rate` | `IncSpeedDebuffRate` | integer | increase of own speed debuffs | unresolved | — | no | verified | always 0 |
| `decrease_speed_debuff_rate` | `DecSpeedDebuffRate` | integer | decrease of received speed debuffs | unresolved | — | no | verified | always 0 |
| `increase_health_regeneration_value` | `IncHPRegenValue` | integer | HP regeneration amount | — | — | no | verified | always 0 |
| `increase_health_potion_recovery_success_rate` | `IncHPPotionRecoverySuccessRate` | integer | chance of inc_hp_potion_recovery | unresolved | — | no | verified | always 0 |
| `increase_health_potion_recovery` | `IncHPPotionRecovery` | integer | extra HP from potions | unresolved | — | no | verified | always 0 |
| `increase_mana_regeneration_value` | `IncMPRegenValue` | integer | MP regeneration amount | — | — | no | verified | always 0 |
| `increase_mana_potion_recovery_success_rate` | `IncMPPotionRecoverySuccessRate` | integer | chance of inc_mp_potion_recovery | unresolved | — | no | verified | always 0 |
| `increase_mana_potion_recovery` | `IncMPPotionRecovery` | integer | extra MP from potions | unresolved | — | no | verified | always 0 |
| `increase_damage_success_rate` | `IncDamageSuccessRate` | integer | chance of inc_damage_rate | unresolved | — | no | verified | always 0 |
| `increase_damage_rate` | `IncDamageRate` | integer | damage increase | unresolved | — | no | verified | always 0 |
| `increase_mount_speed` | `IncMountSpeed` | integer | mount speed increase | — | — | no | verified | always 0 |
| `increase_health_regeneration_success_rate` | `IncHPRegenSuccessRate` | integer | chance of HP regeneration | unresolved | — | no | verified | always 0 |
| `increase_health_regeneration_rate` | `IncHPRegenRate` | integer | HP regeneration rate | unresolved | — | no | verified | always 0 |
| `increase_mana_regeneration_success_rate` | `IncMPRegenSuccessRate` | integer | chance of MP regeneration | unresolved | — | no | verified | always 0 |
| `increase_mana_regeneration_rate` | `IncMPRegenRate` | integer | MP regeneration rate | unresolved | — | no | verified | always 0 |
| `increase_upgrade_rate` | `IncUpgradeRate` | integer | upgrade success increase | unresolved | — | no | verified | always 0 |
| `increase_rewindable_upgrade_rate` | `IncRewindableUpgradeRate` | integer | rewindable upgrade success increase | unresolved | — | no | verified | always 0 |
| `increase_dungeon_monster_damage_rate` | `IncDungeonMonsterDamageRate` | integer | damage increase against dungeon monsters | unresolved | — | no | verified | always 0 |
| `increase_party_member_experience_rate` | `IncreaseXPPartyMemberRate` | integer | experience increase for party members | unresolved | — | no | verified | always 0 |
| `trigger_extras_id` | `TriggerExtrasID` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | always 0. values 1001..1041 resolve neither to DT_TriggerSkillPoolWithItem nor to MAGIC_TRIGGER |
| `use_skill_at_health_10` | `UseSkillHP10` | integer | magic used when health falls to 10 %; magic_id (content.magic), 0 = none | — | — | no | verified | always 0 |
| `use_skill_at_health_20` | `UseSkillHP20` | integer | magic used when health falls to 20 %; magic_id (content.magic), 0 = none | — | — | no | verified | always 0 |
| `receive_damage_skill_monster` | `ReceiveDamageSkillMonster` | integer | effect when damage is received from or to a monster: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000; 0 = none | — | — | no | verified | always 0 |
| `receive_damage_success_rate_monster` | `ReceiveDamageSuccessRateMonster` | integer | chance of receive_damage_skill_monster | unresolved | — | no | verified | always 0 |
| `receive_damage_skill_player` | `ReceiveDamageSkillPlayer` | integer | effect when damage is received from or to a player: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000; 0 = none | — | — | no | verified | always 0 |
| `receive_damage_success_rate_player` | `ReceiveDamageSuccessRatePlayer` | integer | chance of receive_damage_skill_player | unresolved | — | no | verified | always 0 |
| `cause_damage_skill_monster` | `CauseDamageSkillMonster` | integer | effect when damage is caused from or to a monster: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000; 0 = none | — | — | no | verified | always 0 |
| `cause_damage_success_rate_monster` | `CauseDamageSuccessRateMonster` | integer | chance of cause_damage_skill_monster | unresolved | — | no | verified | always 0 |
| `cause_damage_skill_player` | `CauseDamageSkillPlayer` | integer | effect when damage is caused from or to a player: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000; 0 = none | — | — | no | verified | always 0 |
| `cause_damage_success_rate_player` | `CauseDamageSuccessRatePlayer` | integer | chance of cause_damage_skill_player | unresolved | — | no | verified | always 0 |
| `use_automatic_anti_defense_skill` | `UseAutomaticAntiDefSkill` | integer | magic used automatically; magic_id (content.magic), 0 = none | — | — | no | verified | always 0 |
| `reduce_debuff_duration_percent` | `ReduceDebuffDurationPct` | integer | debuff duration reduction | percent_x1 | — | no | verified | always 0 |
| `health_leech_success_rate` | `HPLeechSuccessRate` | integer | chance of HP drain; default 10000 | unresolved | — | no | verified | always 10000 |
| `mana_leech_success_rate` | `MPLeechSuccessRate` | integer | chance of MP drain; default 10000 | unresolved | — | no | verified | always 10000 |
| `mana_burn_success_rate` | `MPBurnSuccessRate` | integer | chance of MP damage; default 10000 | unresolved | — | no | verified | always 10000 |
| `gathering_bonus_group` | `GatheringBonusGroup` | integer | gathering type the bonus applies to (GATHERING_BONUS.gathering_type 1..18); one row holds 100 | — | — | no | verified | always 0 |
| `gathering_bonus_rate` | `GatheringBonusRate` | integer | gathering bonus | unresolved | — | no | verified | always 0 |
| `gathering_double_drop_rate` | `GatheringDoubleDropRate` | integer | chance of double gathering drop; schema CHECK 0..10000 | unresolved | — | no | verified | always 0 |
| `gathering_double_experience_rate` | `GatheringDoubleXPRate` | integer | chance of double gathering experience; schema CHECK 0..10000 | unresolved | — | no | verified | always 0 |
| `crafting_double_experience_rate` | `CraftingDoubleXPRate` | integer | chance of double crafting experience; schema CHECK 0..10000 | unresolved | — | no | verified | always 0 |

### 2a. Guessed and observed columns

| Column | Status | Why |
|---|---|---|
| `attack_bonus_class_type` | guessed | used by one test row only (value 2) |
| `defense_bonus_class_type` | guessed | used by one test row only (value 2) |
| `national_point_bonus` | guessed | NP is not spelled out in the schema or the SDK; national points is the KO meaning (HDKO), so the name is guessed |
| `trigger_extras_id` | guessed | values 1001..1041 resolve neither to DT_TriggerSkillPoolWithItem nor to MAGIC_TRIGGER |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_set_extra_pkey` | `(item_set_extra_id)` | primary key in the schema; 1976 distinct values |

## 4. Decisions

**Key:** `item_set_extra_id = major x 2^24 + minor x 2^20 + set_extra_number x 2^12 + sum of the weights of the worn pieces`, where `major.minor` is the upgrade level (8.0 to 8.6, 9.0 to 9.10, 10.0). All 1976 rows fit (19 levels with 104 rows each). Weights: table in `item_set.md`; only armor occurs.

Example: level +8.0, `set_extra_number` 180, helmet and pauldron: 8 x 2^24 + 180 x 4096 + 2 + 16 = 134955026.

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table although the columns equal `item_set` | two tables in the source with different keys | K33, N-5 |
| 2 | All 98 columns are kept; 85 hold one value only | a client patch can fill them | K33 |

`COMMENT` on every column: `Rise: <original>`, plus unit and enum (N-24).

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Which level counts when the worn pieces have different levels?~~ **The level of the first worn piece in slot order**, read from its name (client `0x1457BF640`, `0x14574C970`; Phase 4 Task 12) | – | closed |
| 2 | Units as in `item_set` | stat calculation | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `item_set_extra_id = 134955026` (+8.0, helmet and pauldron)
- **Mapping vs migration:** the mapping's columns and types equal `information_schema.columns`.
- **Enum values:** This table binds no enum.
- **Done in the design step (throwaway validator, all rows and columns):** coverage, types, ranges, key uniqueness and enum values pass.
