# `content.item_set` — bonuses of worn sets and of single items

Mapping: `docs/data/mapping/item_set.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14b |
| Table status | guessed (5 of 98 columns) |
| Approval | approved 2026-12-07 (K57, K58, K59; `docs/data/tables/_approvals.md`) |
| Extractor | none: plain JSONL, written into the snapshot by the permanent RAM table extraction tool (Task 13b), which reads a full client process dump on every client patch |
| Rows | 5995 → 5995 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `SET_ITEM` | column names and declared types | verified |
| RAM rows | `dump_ram_SET_ITEM.jsonl` (5995 rows, 98 keys), `ram-table-extraction` (memory dump of the client) | all rows | verified |
| Live RAM rows | `live_ram_SET_ITEM.jsonl` | cross-check only, identical | verified |
| SDK struct | `SET_ITEMS` | member names | verified |

Meanings follow from the spelled-out column names; effects were not measured.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Figures, basis |
|---|---|---|---|---|---|---|---|---|
| `item_set_id` | `SetIndex` | integer | set_number x 10000 + sum of the weights of the worn pieces, or an item_id (bonus of that single item) | — | — | no | verified | 1016384..1913121021, 5995 distinct |
| `set_real_id` | `SetRealID` | integer | SetIndex / 10000 for jewelry sets, the set number for armor sets; 0 or 8 or 23 on item rows | — | — | no | guessed | 0..212, 89 distinct, 4551 zero. the client keeps a second map keyed by it; what it selects there is not proven |
| `set_name` | `SetName` | text | internal name; names the pieces that are worn, or the item | — | — | no | verified | 0 empty, longest 62 |
| `health_bonus` | `HPBonus` | integer | maximum HP bonus | — | — | no | verified | 0..860, 76 distinct, 5652 zero |
| `mana_bonus` | `MPBonus` | integer | maximum MP bonus | — | — | no | verified | 0..648, 77 distinct, 5868 zero |
| `strength_bonus` | `StrengthBonus` | integer | strength bonus | — | — | no | verified | 0..22, 17 distinct, 5830 zero |
| `stamina_bonus` | `StaminaBonus` | integer | stamina bonus | — | — | no | verified | 0..28, 25 distinct, 5401 zero |
| `dexterity_bonus` | `DexterityBonus` | integer | dexterity bonus | — | — | no | verified | 0..28, 18 distinct, 5913 zero |
| `intelligence_bonus` | `IntelBonus` | integer | intelligence bonus | — | — | no | verified | 0..10, 7 distinct, 5888 zero |
| `charisma_bonus` | `CharismaBonus` | integer | charisma bonus | — | — | no | verified | 0..24, 16 distinct, 5836 zero |
| `flame_resistance` | `FlameResistance` | integer | fire resistance bonus | — | — | no | verified | 0..35, 20 distinct, 5685 zero |
| `glacier_resistance` | `GlacierResistance` | integer | ice resistance bonus | — | — | no | verified | 0..35, 20 distinct, 5685 zero |
| `lightning_resistance` | `LightningResistance` | integer | lightning resistance bonus | — | — | no | verified | 0..35, 19 distinct, 5685 zero |
| `poison_resistance` | `PoisonResistance` | integer | poison resistance bonus | — | — | no | verified | 0..35, 9 distinct, 5882 zero |
| `magic_resistance` | `MagicResistance` | integer | magic resistance bonus | — | — | no | verified | 0..35, 8 distinct, 5890 zero |
| `curse_resistance` | `CurseResistance` | integer | curse resistance bonus | — | — | no | verified | 0..10, 11 distinct, 5969 zero |
| `experience_bonus_percent` | `XPBonusPercent` | integer | experience bonus | percent_x1 | — | no | verified | 0..40, 23 distinct, 5381 zero |
| `coin_bonus_percent` | `CoinBonusPercent` | integer | coin bonus | percent_x1 | — | no | verified | 0..20, 20 distinct, 5551 zero |
| `attack_bonus_percent` | `APBonusPercent` | integer | attack power bonus | percent_x1 | — | no | verified | 0..7, 8 distinct, 5711 zero |
| `attack_bonus_class_type` | `APBonusClassType` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | 0..2, 2 distinct, 5994 zero. used by one test row only (value 2) |
| `attack_bonus_class_percent` | `APBonusClassPercent` | integer | attack power bonus against the class in ap_bonus_class_type | percent_x1 | — | no | verified | 0..2, 2 distinct, 5994 zero |
| `defense_bonus` | `ACBonus` | integer | physical defense bonus | — | — | no | verified | 0..60, 14 distinct, 5773 zero |
| `defense_bonus_class_type` | `ACBonusClassType` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | 0..2, 2 distinct, 5994 zero. used by one test row only (value 2) |
| `defense_bonus_class_percent` | `ACBonusClassPercent` | integer | defense bonus against the class in ac_bonus_class_type | percent_x1 | — | no | verified | 0..2, 2 distinct, 5994 zero |
| `maximum_weight_bonus` | `MaxWeightBonus` | integer | maximum weight bonus | — | — | no | verified | 0..1000, 31 distinct, 5937 zero |
| `national_point_bonus` | `NPBonus` | integer | bonus to national points | — | — | no | guessed | 0..7, 8 distinct, 5698 zero. NP is not spelled out in the schema or the SDK; national points is the KO meaning (HDKO), so the name is guessed |
| `attack_bonus_family_1` | `FamilyAp1` | integer | monster family of attack bonus 1; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | 0..28, 11 distinct, 4878 zero |
| `attack_bonus_against_family_1` | `FamilyApBonus1` | integer | attack bonus against the family in attack_bonus_family_1 | unresolved | — | no | verified | 0..25, 26 distinct, 4878 zero |
| `attack_bonus_family_2` | `FamilyAp2` | integer | monster family of attack bonus 2; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | 0..32, 4 distinct, 5839 zero |
| `attack_bonus_against_family_2` | `FamilyApBonus2` | integer | attack bonus against the family in attack_bonus_family_2 | unresolved | — | no | verified | 0..24, 24 distinct, 5839 zero |
| `attack_bonus_family_3` | `FamilyAp3` | integer | monster family of attack bonus 3; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | 0..23, 3 distinct, 5963 zero |
| `attack_bonus_against_family_3` | `FamilyApBonus3` | integer | attack bonus against the family in attack_bonus_family_3 | unresolved | — | no | verified | 0..15, 15 distinct, 5963 zero |
| `attack_bonus_family_4` | `FamilyAp4` | integer | monster family of attack bonus 4; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | 0..2, 2 distinct, 5994 zero |
| `attack_bonus_against_family_4` | `FamilyApBonus4` | integer | attack bonus against the family in attack_bonus_family_4 | unresolved | — | no | verified | 0..2, 2 distinct, 5994 zero |
| `defense_bonus_family_1` | `FamilyAc1` | integer | monster family of defense bonus 1; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | 0..31, 4 distinct, 5932 zero |
| `defense_bonus_against_family_1` | `FamilyAcBonus1` | integer | defense bonus against the family in defense_bonus_family_1 | unresolved | — | no | verified | 0..15, 15 distinct, 5932 zero |
| `defense_bonus_family_2` | `FamilyAc2` | integer | monster family of defense bonus 2; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | 0..13, 3 distinct, 5963 zero |
| `defense_bonus_against_family_2` | `FamilyAcBonus2` | integer | defense bonus against the family in defense_bonus_family_2 | unresolved | — | no | verified | 0..15, 15 distinct, 5963 zero |
| `defense_bonus_family_3` | `FamilyAc3` | integer | monster family of defense bonus 3; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | 0..2, 2 distinct, 5994 zero |
| `defense_bonus_against_family_3` | `FamilyAcBonus3` | integer | defense bonus against the family in defense_bonus_family_3 | unresolved | — | no | verified | 0..2, 2 distinct, 5994 zero |
| `defense_bonus_family_4` | `FamilyAc4` | integer | monster family of defense bonus 4; MonstersFamilyGroup, 0 = none; one test row holds 2, which is no member, so no enum is bound | — | — | no | verified | 0..2, 2 distinct, 5994 zero |
| `defense_bonus_against_family_4` | `FamilyAcBonus4` | integer | defense bonus against the family in defense_bonus_family_4 | unresolved | — | no | verified | 0..2, 2 distinct, 5994 zero |
| `all_family_attack_bonus` | `FamilyAllApBonus` | integer | attack bonus against all monster families | unresolved | — | no | verified | 0..15, 16 distinct, 5438 zero |
| `all_family_defense_bonus` | `FamilyAllACBonus` | integer | defense bonus against all monster families | unresolved | — | no | verified | 0..15, 16 distinct, 5530 zero |
| `boss_attack_bonus` | `FamilyBossApBonus` | integer | attack bonus against bosses | unresolved | — | no | verified | 0..15, 16 distinct, 5911 zero |
| `boss_defense_bonus` | `FamilyBossACBonus` | integer | defense bonus against bosses | unresolved | — | no | verified | 0..10, 5 distinct, 5941 zero |
| `warrior_attack_bonus` | `WarriorApBonus` | integer | attack bonus against warriors | unresolved | — | no | verified | 0..15, 16 distinct, 5338 zero |
| `warrior_defense_bonus` | `WarriorACBonus` | integer | defense bonus against warriors | unresolved | — | no | verified | 0..15, 16 distinct, 5502 zero |
| `rogue_attack_bonus` | `RougueApBonus` | integer | attack bonus against rogues | unresolved | — | no | verified | 0..15, 16 distinct, 5504 zero |
| `rogue_defense_bonus` | `RougueACBonus` | integer | defense bonus against rogues | unresolved | — | no | verified | 0..13, 14 distinct, 5512 zero |
| `mage_attack_bonus` | `MageApBonus` | integer | attack bonus against mages | unresolved | — | no | verified | 0..12, 13 distinct, 5424 zero |
| `mage_defense_bonus` | `MageACBonus` | integer | defense bonus against mages | unresolved | — | no | verified | 0..15, 16 distinct, 5515 zero |
| `priest_attack_bonus` | `PrestApBonus` | integer | attack bonus against priests | unresolved | — | no | verified | 0..12, 13 distinct, 5448 zero |
| `priest_defense_bonus` | `PrestACBonus` | integer | defense bonus against priests | unresolved | — | no | verified | 0..11, 12 distinct, 5776 zero |
| `health_drain_bonus` | `HPDrainBonus` | integer | HP drain bonus | unresolved | — | no | verified | 0..2, 3 distinct, 5977 zero |
| `mana_drain_bonus` | `MPDrainBonus` | integer | MP drain bonus | unresolved | — | no | verified | 0..2, 3 distinct, 5977 zero |
| `mana_damage_bonus` | `MPDamageBonus` | integer | MP damage bonus | unresolved | — | no | verified | 0..2, 2 distinct, 5978 zero |
| `increase_drop_rate` | `IncDropRate` | integer | drop rate increase | unresolved | — | no | verified | 0..100, 5 distinct, 5965 zero |
| `increase_speed_debuff_rate` | `IncSpeedDebuffRate` | integer | increase of own speed debuffs | unresolved | — | no | verified | 0..50, 8 distinct, 5937 zero |
| `decrease_speed_debuff_rate` | `DecSpeedDebuffRate` | integer | decrease of received speed debuffs | unresolved | — | no | verified | 0..50, 8 distinct, 5939 zero |
| `increase_health_regeneration_value` | `IncHPRegenValue` | integer | HP regeneration amount | — | — | no | verified | 0..700, 3 distinct, 5978 zero |
| `increase_health_potion_recovery_success_rate` | `IncHPPotionRecoverySuccessRate` | integer | chance of inc_hp_potion_recovery | unresolved | — | no | verified | 0..10, 6 distinct, 5945 zero |
| `increase_health_potion_recovery` | `IncHPPotionRecovery` | integer | extra HP from potions | unresolved | — | no | verified | 0..15, 6 distinct, 5945 zero |
| `increase_mana_regeneration_value` | `IncMPRegenValue` | integer | MP regeneration amount | — | — | no | verified | 0..700, 3 distinct, 5978 zero |
| `increase_mana_potion_recovery_success_rate` | `IncMPPotionRecoverySuccessRate` | integer | chance of inc_mp_potion_recovery | unresolved | — | no | verified | 0..10, 6 distinct, 5945 zero |
| `increase_mana_potion_recovery` | `IncMPPotionRecovery` | integer | extra MP from potions | unresolved | — | no | verified | 0..15, 6 distinct, 5945 zero |
| `increase_damage_success_rate` | `IncDamageSuccessRate` | integer | chance of inc_damage_rate | unresolved | — | no | verified | 0..10000, 4 distinct, 5971 zero |
| `increase_damage_rate` | `IncDamageRate` | integer | damage increase | unresolved | — | no | verified | 0..15, 3 distinct, 5971 zero |
| `increase_mount_speed` | `IncMountSpeed` | integer | mount speed increase | — | — | no | verified | 0..50, 4 distinct, 5972 zero |
| `increase_health_regeneration_success_rate` | `IncHPRegenSuccessRate` | integer | chance of HP regeneration | unresolved | — | no | verified | always 0 |
| `increase_health_regeneration_rate` | `IncHPRegenRate` | integer | HP regeneration rate | unresolved | — | no | verified | 0..15, 5 distinct, 5972 zero |
| `increase_mana_regeneration_success_rate` | `IncMPRegenSuccessRate` | integer | chance of MP regeneration | unresolved | — | no | verified | always 0 |
| `increase_mana_regeneration_rate` | `IncMPRegenRate` | integer | MP regeneration rate | unresolved | — | no | verified | 0..4, 4 distinct, 5972 zero |
| `increase_upgrade_rate` | `IncUpgradeRate` | integer | upgrade success increase | unresolved | — | no | verified | 0..1, 2 distinct, 5984 zero |
| `increase_rewindable_upgrade_rate` | `IncRewindableUpgradeRate` | integer | rewindable upgrade success increase | unresolved | — | no | verified | 0..1, 2 distinct, 5984 zero |
| `increase_dungeon_monster_damage_rate` | `IncDungeonMonsterDamageRate` | integer | damage increase against dungeon monsters | unresolved | — | no | verified | 0..5, 3 distinct, 5989 zero |
| `increase_party_member_experience_rate` | `IncreaseXPPartyMemberRate` | integer | experience increase for party members | unresolved | — | no | verified | 0..100, 4 distinct, 5989 zero |
| `trigger_extras_id` | `TriggerExtrasID` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | 0..1041, 35 distinct, 5954 zero. values 1001..1041 resolve neither to DT_TriggerSkillPoolWithItem nor to MAGIC_TRIGGER |
| `use_skill_at_health_10` | `UseSkillHP10` | integer | magic used when health falls to 10 %; magic_id (content.magic), 0 = none | — | — | no | verified | 0..30028744, 2 distinct, 5978 zero |
| `use_skill_at_health_20` | `UseSkillHP20` | integer | magic used when health falls to 20 %; magic_id (content.magic), 0 = none | — | — | no | verified | always 0 |
| `receive_damage_skill_monster` | `ReceiveDamageSkillMonster` | integer | effect when damage is received from or to a monster: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000; 0 = none | — | — | no | verified | always 0 |
| `receive_damage_success_rate_monster` | `ReceiveDamageSuccessRateMonster` | integer | chance of receive_damage_skill_monster | unresolved | — | no | verified | always 0 |
| `receive_damage_skill_player` | `ReceiveDamageSkillPlayer` | integer | effect when damage is received from or to a player: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000; 0 = none | — | — | no | verified | 0..30028738, 12 distinct, 5896 zero |
| `receive_damage_success_rate_player` | `ReceiveDamageSuccessRatePlayer` | integer | chance of receive_damage_skill_player | unresolved | — | no | verified | 0..800, 5 distinct, 5902 zero |
| `cause_damage_skill_monster` | `CauseDamageSkillMonster` | integer | effect when damage is caused from or to a monster: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000; 0 = none | — | — | no | verified | always 0 |
| `cause_damage_success_rate_monster` | `CauseDamageSuccessRateMonster` | integer | chance of cause_damage_skill_monster | unresolved | — | no | verified | always 0 |
| `cause_damage_skill_player` | `CauseDamageSkillPlayer` | integer | effect when damage is caused from or to a player: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000; 0 = none | — | — | no | verified | 0..30028743, 13 distinct, 5824 zero |
| `cause_damage_success_rate_player` | `CauseDamageSuccessRatePlayer` | integer | chance of cause_damage_skill_player | unresolved | — | no | verified | 0..800, 5 distinct, 5824 zero |
| `use_automatic_anti_defense_skill` | `UseAutomaticAntiDefSkill` | integer | magic used automatically; magic_id (content.magic), 0 = none | — | — | no | verified | 0..30028746, 2 distinct, 5980 zero |
| `reduce_debuff_duration_percent` | `ReduceDebuffDurationPct` | integer | debuff duration reduction | percent_x1 | — | no | verified | 0..95, 5 distinct, 5951 zero |
| `health_leech_success_rate` | `HPLeechSuccessRate` | integer | chance of HP drain; default 10000 | unresolved | — | no | verified | 0..10000, 4 distinct, 18 zero |
| `mana_leech_success_rate` | `MPLeechSuccessRate` | integer | chance of MP drain; default 10000 | unresolved | — | no | verified | 0..10000, 4 distinct, 18 zero |
| `mana_burn_success_rate` | `MPBurnSuccessRate` | integer | chance of MP damage; default 10000 | unresolved | — | no | verified | always 10000 |
| `gathering_bonus_group` | `GatheringBonusGroup` | integer | gathering type the bonus applies to (GATHERING_BONUS.gathering_type 1..18); one row holds 100 | — | — | no | verified | 0..100, 10 distinct, 5944 zero |
| `gathering_bonus_rate` | `GatheringBonusRate` | integer | gathering bonus | unresolved | — | no | verified | 0..20, 8 distinct, 5944 zero |
| `gathering_double_drop_rate` | `GatheringDoubleDropRate` | integer | chance of double gathering drop; schema CHECK 0..10000 | unresolved | — | no | verified | 0..50, 4 distinct, 5992 zero |
| `gathering_double_experience_rate` | `GatheringDoubleXPRate` | integer | chance of double gathering experience; schema CHECK 0..10000 | unresolved | — | no | verified | 0..50, 4 distinct, 5991 zero |
| `crafting_double_experience_rate` | `CraftingDoubleXPRate` | integer | chance of double crafting experience; schema CHECK 0..10000 | unresolved | — | no | verified | 0..50, 3 distinct, 5993 zero |

### 2a. Guessed and observed columns

| Column | Status | Why |
|---|---|---|
| `set_real_id` | guessed | the client keeps a second map keyed by it; what it selects there is not proven |
| `attack_bonus_class_type` | guessed | used by one test row only (value 2) |
| `defense_bonus_class_type` | guessed | used by one test row only (value 2) |
| `national_point_bonus` | guessed | NP is not spelled out in the schema or the SDK; national points is the KO meaning (HDKO), so the name is guessed |
| `trigger_extras_id` | guessed | values 1001..1041 resolve neither to DT_TriggerSkillPoolWithItem nor to MAGIC_TRIGGER |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_set_pkey` | `(item_set_id)` | primary key in the schema; 5995 distinct values |

## 4. Decisions

**The key has two forms:**

1. **Set bonus** (1674 rows): `item_set_id = set_number x 10000 + sum of the weights of the worn pieces`. All 1674 rows fit. 1258 of them have a `set_number` that items carry, 416 do not.
2. **Bonus of one item** (4254 rows): `item_set_id` is an `item_id`.

67 rows look like item rows, but the item does not exist in `content.item`.

| Piece | Weight |
|---|---|
| Helmet | 2 |
| Pauldron | 16 |
| Pads | 512 |
| Gloves | 2048 |
| Boots | 4096 |
| Earring (each) | 8192 |
| Ring (each) | 32768 |
| Necklace | 131072 |
| Belt | 262144 |

Example: two Storms earrings (`set_number` 100): 100 x 10000 + 2 x 8192 = 1016384.

Because of the first form there is no foreign key to `content.item`, and `item.set_number` is not a foreign key to this table.

**Repeated groups** (kept as columns): 4 x family attack, 4 x family defense, attack and defense per class, potion and regeneration values for HP and MP, damage effects for monster and player.

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `Rougue*`, `Prest*` → `rogue_*`, `priest_*` | misspelled class names | N-23 |
| 2 | `*Percent` → `*_pct` | source number unchanged | N-14 |
| 3 | Rates with the default 10000 keep their name, unit `unresolved` | 10000 looks like 100 %, but neither the SDK nor an enum says so, and other rates in the same table hold small numbers such as 5 or 10 | N-15 |
| 4 | The column order is that of the RAM struct; the schema has another order | the mapping goes by name | SDK `SET_ITEMS` |

`COMMENT` on every column: `Rise: <original>`, plus unit and enum (N-24).

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of all `*_rate` columns, of class and family bonuses and drains | stat calculation (Phase 3) | observation of the stat window |
| 2 | Use of `set_real_id` and of the client's second map (the recalc reads neither) | nothing known | client code |
| 3 | `trigger_extras_id` (41 rows, 34 values 1001..1041): no table with these ids is known | set effects (Phase 4) | pak DataTables (14g), client code |
| 4 | ~~Do several set rows apply at once, or only the row for the full combination?~~ **Only the row of the exact combination worn** (client `0x1457BF640`, Phase 4 Task 12; the official Priest: row 1300224), beside the row of each single worn item | – | closed |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `item_set_id = 1016384` (two Storms earrings)
- **Mapping vs migration:** the mapping's columns and types equal `information_schema.columns`.
- **Enum values:** This table binds no enum.
- **Done in the design step (throwaway validator, all rows and columns):** coverage, types, ranges, key uniqueness and enum values pass.
