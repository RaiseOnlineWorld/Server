# `content.rune_stone_type` — bonuses a rune stone can roll

Mapping: [`../mapping/rune_stone_type.toml`](../mapping/rune_stone_type.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0044 |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md), array = RuneTypes |
| Rows | 2,695 (after the alias rule of `rune_stone`) |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | array `RuneTypes` of the tables of [`rune_stone`](rune_stone.md) | rows | verified |
| SDK struct | `RuinStoneTypeInfo` | types | verified |

HDKO (K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Values |
|---|---|---|---|---|---|---|---|---|
| `rune_table`, `rune_stone_id` | parent | text, integer | the stone | — | — | no | verified | |
| `position` | array position | smallint | 0-based position | — | — | no | verified | |
| `rune_type` | `RuneType` | smallint | bonus | — | ERuinType | no | verified | |
| `minimum_value`, `maximum_value` | `MinValue`, `MaxValue` | integer | range of the bonus | — | — | no | verified | |
| `drop_rate` | `Droprate` | integer | weight of the bonus within the stone | unresolved | — | no | verified | 0..10000 |
| `rune_flag` | `RuinFlag` | smallint | kind of rune | — | ERuinFlagType | no | verified | none, expiring, reforgable |
| `limited_slot` | `RuinLimitedSlot` | smallint | slot the rune is limited to | — | ERuinLimitedSlotType | no | verified | |
| `expiration_time` | `RuinExpirationTime` | integer | lifetime; 43200, 86400, 129600 are 30, 60, 90 days if minutes (E-8) | unresolved | — | no | verified | |

### 2a. Guessed columns

None. Two gaps in the data need a server rule: the weights of the four stones in `DT_DefaultRuneValue` are all 0, and the weights of the permanent armor and weapon stones add up to 6300..8200 instead of 10000 (E-13). The second is decided: the weights are relative (K324).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `rune_stone_type_pkey` | `(rune_table, rune_stone_id, position)` | |
| Foreign key | `rune_stone_type_rune_stone_fkey` | `(rune_table, rune_stone_id)` → `content.rune_stone` | |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Weights are imported as stored | the missing share to 10000 is an open question, not a value to fill in |
| 2 | The weights are relative: a bonus comes with its weight over the sum of the weights of the bonuses the item may get (those of `rune_excluded_bonus` left out), so a rune that takes always gets one (`ro_game::item::rune::pick_bonus`) | K324 |
| 3 | Rows of every place's `_Expirated` table are read (`ro_content::rune::RuneBonusTable`: the weapons, the shield and the five armour pieces). An ended timed rune is refreshed to the record of its place's table: kept as `Reforgable` where a record holds its bonus and value, else an empty temporary socket (`ro_game::item::rune::ended_rune`). In the build only the three weapon tables hold rows | P9-139, `docs/phase-9/re-r2-p9-139-expirated-runes.md`; decided by K329 |
| 4 | `rune_flag` and `limited_slot` are checked before a rune is written: every bonus the stone can write must have the socket's flag and a `limited_slot` of a hand the item is worn in, else the request is refused (`ro_game::item::rune`, `Asked::accepts`, guessed rows in `docs/phase-8/guessed-values.md` "Runes"). In the build every pool has one flag and one `limited_slot`: the permanent tables `None`/`None`, the shoulder's `Reforgable`/`None`, `DT_WeaponOneHandRuneValue_Expirated` and `DT_WeaponShieldRuneValue_Expirated` `Expirated`/`LeftHand`, `DT_WeaponTwoHandRuneValue_Expirated` `Expirated`/`RightHand` (the rows of weight 0 are never written). So a one-hand weapon's Arcstone counts only in the left hand (K329) | C-11, `docs/phase-9/re-c11-runeslot-socket-types.md`; K329 |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | ~~What happens with the missing 1800..3700 of 10000: nothing rolled, or are the weights relative?~~ **Relative**, decided by K324 (first K214 (7), `guessed`; `ro_content::rune`) | – | closed |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
