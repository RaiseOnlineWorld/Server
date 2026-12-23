# `content.item_base` — base items: the entry point of the client item lookup

Mapping: `docs/data/mapping/item_base.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14b |
| Table status | guessed (columns `race`, `slot`) |
| Approval | approved 2026-12-07 (K57, K58, K59; `docs/data/tables/_approvals.md`) |
| Extractor | none: plain JSONL, written into the snapshot by the permanent RAM table extraction tool (Task 13b), which reads a full client process dump on every client patch |
| Rows | 2832 → 2832 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `ITEMBASE` | column names and declared types | verified |
| RAM rows | `dump_ram_ITEMBASE.jsonl` (2832 rows, 10 keys), `ram-table-extraction` (memory dump of the client) | all rows | verified |
| Live RAM rows | `live_ram_ITEMBASE.jsonl` (2825 rows) | cross-check only: 7 rows short, the rest identical | verified |
| SDK struct | `ITEMTABLEBASE : TableRowBase` | member names; `Ext`, `Kind`, `Race`, `Slot`, `Class` are bytes in RAM | verified |
| Client code | lookup function at 0x1455DB440 | how an item id leads to a base (section 4) | verified |

The complete RAM rows win over `live_ram_ITEMBASE.jsonl`. The 7 rows it lacks: 511300300, 511300500, 511300700, 511400300, 511400700, 511500100, 800500100.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Figures, basis |
|---|---|---|---|---|---|---|---|---|
| `item_base_id` | `Num` | integer | base item id; bases the client can look up are multiples of 1000 | — | — | no | verified | 110010000..1913121000, 2832 distinct |
| `extension_number` | `Ext` | integer | number of the ITEMEXT_n table that holds the concrete items of this base | — | — | no | verified | 0..41, 42 distinct, 29 zero |
| `name` | `strName` | text | base name; never empty | — | — | no | verified | 0 empty, longest 49 |
| `description` | `strDesc` | text | base description; empty in 334 rows | — | — | no | verified | 334 empty, longest 252 |
| `icon_id` | `IconID` | integer | client icon number | — | — | no | verified | 11001000..509110000, 1171 distinct |
| `texture_id` | `TextureID` | integer | client texture number; equals icon_id in most rows | — | — | no | verified | 11001000..509110000, 1179 distinct |
| `kind` | `Kind` | integer | item kind (weapon class, armor class, jewelry, potion, scroll); mostly EItemClass values, 13 values are not in that enum, so no enum is bound | — | — | no | verified | 0..255, 49 distinct, 103 zero |
| `race` | `Race` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | 0..112, 19 distinct, 755 zero. base rows use 19 values up to 112, other values than item.race; the concrete row decides |
| `slot` | `Slot` | integer | equip position code, see item.slot; the base value differs from the concrete row in 58 % of the items | — | — | no | guessed | 0..107, 15 distinct, 1753 zero. which of the two values the client uses where is not proven; the concrete row is used |
| `class` | `Class` | integer | class that may use the item; 0 = any; other values are ClassType (0 is not a ClassType member, so no enum is bound); 2 rows hold 21, which is no class | — | — | no | verified | 0..21, 10 distinct, 1815 zero |

### 2a. Guessed and observed columns

| Column | Status | Why |
|---|---|---|
| `race` | guessed | base rows use 19 values up to 112, other values than item.race; the concrete row decides |
| `slot` | guessed | which of the two values the client uses where is not proven; the concrete row is used |

### 2b. Source columns not imported

| Source column | In RAM file | In schema | Reason |
|---|---|---|---|
| `strNameYeni`, `strDescYeni`, `strFilesYeni` | no | yes | the client does not load them; no source has their values |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_base_pkey` | `(item_base_id)` | 2832 rows, 2832 distinct values; the schema declares no key |
| Foreign key | none |  | `extension_number` is not a key of any table |

## 4. Decisions

See `item.md` section 4 for the rule that turns a full item number into its base: `item_base_id = item_id / 1000 * 1000`, then `extension_number` of the base names the ext table.


| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One row per base; no merge with `content.item` | both tables have their own names, icons and slot values; only 37 % of the items agree with their base in kind, slot, class and race | K33 |
| 2 | All `INTEGER` columns become `integer` | the declared type decides; the byte in RAM is a client detail | N-18 |
| 3 | Three rows of the client database are missing and stay missing | the client counted 2835 rows while loading and holds 2832. The likely reason is a repeated `Num`, where the later row replaces the earlier (the schema has no key). The lost rows are not recoverable; the import holds what the client uses | counter at container + 0x5000 |

`COMMENT` on every column: `Rise: <original>`, plus unit and enum (N-24).

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Where does the client use the base value of `slot`, `race`, `kind` instead of the concrete one? | nothing; the server uses `content.item` | client code, when a case appears |
| 2 | 71 bases that are multiples of 1000 give no item: 68 have no ext row at all, 3 (136160000, 136170000, 136180000) have their items in another ext table. 55 bases are not multiples of 1000 and can never be found by the lookup; 10 of them are also full item numbers in an ext table and are reached through their x000 base | nothing; gap list | leftovers are expected; official server if one appears |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `item_base_id = 110010000` ("Basic Knife", `extension_number` 0)
- **Mapping vs migration:** the mapping's columns and types equal `information_schema.columns`.
- **Enum values:** This table binds no enum.
- **Done in the design step (throwaway validator, all rows and columns):** coverage, types, ranges, key uniqueness and enum values pass.
- **Gap report:** the bases whose ext number has no rows are counted by the group 14b import test (`tools/ro-import/tests/group_14b.rs`), which asserts the count; the import itself does not print it (ro-import has no table-specific reporting). With the complete data this count is **0** (with the old even-numbered files it would be 2174).
