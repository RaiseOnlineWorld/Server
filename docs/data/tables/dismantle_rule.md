# `content.dismantle_rule` — dismantling rules per equipment kind and quality

Mapping: [`../mapping/dismantle_rule.toml`](../mapping/dismantle_rule.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | DismantleExchangeAsset (9 data assets, DT_DismantleGroups) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = DismantleExchangeAsset); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 9 -> 9 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | 9 `DismantleExchangeAsset` under `/Game/MMO/Dismantle/SingleDismantle/` (the gap analysis assumed them missing; they are in the pak index) | all members | verified |
| Asset list | DT_DismantleGroups (9 rows, all IsActiveAsset true) | active set | verified |
| SDK struct | `DismantleExchangeAsset` | types | verified |
| Enum | `EDismantleEquipType`, `EItemClassQuality` | values | verified |
| Memory dump | `RiseOnline_InZone_20261203_173509.dmp`: native class default object `Default__<class>` read with `tools/ro-ramtables` (throwaway reader, profession-sources.md section 3a) | values of members the assets do not store | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `dismantle_asset` | `asset object path` | text | object path; the client sends it in Server_RunDismantle | — | — | no | verified | 9 distinct, 0 NULL |
| `is_active` | `bIsActive` | boolean | rule usable; absent in all 9 = native default true (memory dump) | — | — | no | verified | true 9, false 0 |
| `is_give_all_reward` | `GiveAllReward` | boolean | give every reward instead of one (absent in all 9) | — | — | no | verified | true 0, false 9 |
| `equip_type` | `EquipType` | smallint | Weapon, Armor or Accessory (3 each) | — | EDismantleEquipType | no | verified | 1 .. 3, 3 distinct, 0 NULL |
| `required_weight` | `NeedWeight` | integer | free carrying weight needed (3..5) | — | — | no | verified | 3 .. 5, 3 distinct, 0 NULL |
| `success_time` | `SuccesTime` | real | dismantling time; absent in all 9 = native default 1.0 (memory dump) | unresolved | — | no | verified | 1.0 .. 1.0, 1 distinct, 0 NULL |
| `owner_item_class` | `OwnerItemClass` | smallint | quality of the dismantled item: 2 Rare, 3 Epic, 33 Unique armor/weapon, 34 Unique jewellery; matches the asset names in all 9 | — | EItemClassQuality | no | verified | 2 .. 34, 4 distinct, 0 NULL |
| `lose_gold` | `LoseGold` | bigint | gold taken (1,200 .. 180,000) | — | — | no | verified | 1200 .. 180000, 9 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `Description` | client UI text |
| `RewardItemArray` | exploded into dismantle_rule_reward |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `dismantle_rule_pkey` | (dismantle_asset) | 9 rows, 9 distinct keys (validated) |
| Unique | `dismantle_rule_equip_type_owner_item_class_key` | (equip_type, owner_item_class) | 9 distinct |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Imported, not an operator table | the assets are client data (K60 assumed server-only; the export found them) | export |
| 2 | DT_DismantleGroups not a table | it only lists these 9 assets, all active | data |
| 3 | Defaults from the memory dump | Default__DismantleExchangeAsset: bIsActive true, SuccesTime 1.0; all 9 assets rely on them | memory dump |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `/Game/MMO/Dismantle/SingleDismantle/Weapon/RareWeapon.RareWeapon`: equip_type 1, owner_item_class 2, required_weight 5, lose_gold 3600.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
