# `content.clan_cape` — the capes of the clans

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | imported (Task 13) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/content/0210_clan_cape.sql` |
| Rows | 87 → 84 (Task 13) |

## 1. Sources

| Source | What it gives |
|---|---|
| `DT_CloakSkinBonusTable` (87 rows, build 2026-12-04) | number, grade, colour, price, pay type, bonus |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `cape_id` | `ID` | smallint | — | no | verified |
| `required_grade` | `Grade` | smallint | — | no | verified |
| `grade_index` | `GradeIndex` | smallint | — | no | verified |
| `grade_color_index` | `GradeColorIndex` | smallint | — | no | verified |
| `name` | `SkinInfo.SkinName` | text | — | no | verified |
| `price` | `SkinInfo.Price` | bigint | — | no | verified |
| `pay_type` | `SkinInfo.PayType` | smallint | enum: SpinBoardPriceType | no | verified |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `clan_cape_pkey` | PRIMARY KEY (cape_id) |
| `clan_cape_cape_id_check` | CHECK (cape_id BETWEEN 1 AND 255) |
| `clan_cape_price_check` | CHECK (price >= 0) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | **The bonus is not stored: every value of every bonus in all 87 rows is 0** | read by script over the 8 structs (nation × class) of each row. The plan expected bonus columns; columns that hold nothing are not made. If a later build fills them, a table of its own follows |
| 2 | The three rows with the number 0 are not imported | 0 on the wire is "no cape"; the other 84 numbers (up to 191) are unique and fit one byte |
| 3 | Price and pay type are the client's own | the client shows them; the server checks them |

## 5. Open questions

- Only 9 of the 87 rows have a price (100 gold, 200 battle points, 300 to 979 Rise Cash); 69 have the pay type `PriceNone`. Whether those can be bought at all, or are given another way, is open for Task 13.

## 6. Verification

Task 13: a sample row, and `cape_id` unique.
