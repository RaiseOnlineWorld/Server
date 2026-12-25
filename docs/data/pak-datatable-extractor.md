# Extractor `pak_datatable` (group 14g)

One generic `ro-import` extractor (`docs/data/mapping/_format.md` §4) reads every pak DataTable; a mapping block selects a table and shapes its rows with parameters. No table has its own extractor. A throwaway prototype of exactly this contract produced the rows that all 14g mappings were validated against (`task-14g-report.md` §3).

## 1. Input

- File: `data/database/pak_mmo_datatables.jsonl` (block `file`). One JSON object per line: `{"path": "RiseOnline/Content/<p>.uasset", "exports": [...]}`. Any other record shape (for example `{"path", "error"}`, written by the exporter on a failed package) is an error when the record is parsed (see below).
- The object path of a record is `/Game/<p>` (prefix `RiseOnline/Content/` replaced by `/Game/`, suffix `.uasset` removed). Paths are case-sensitive: `/Game/MMO/DataTables/GamePlay/DT_PlayerAwakening` and `.../Gameplay/...` are two tables.
- **One record per path:** the file comes from the `uexport` origin (task 14S-2, rulings P66 and P68), which writes each package once; a path that occurs twice is an error (the prototype export repeated base and patch records, which the comparison of 14S-2 resolved as "last record per path"). Records of DataTables that a block does not name are dropped unread.
- **Which lines are parsed:** a block parses only the lines whose first 4096 bytes contain one of its quoted pak paths (`"RiseOnline/Content/<p>.uasset"`), or that do not contain the key `"path"` there at all (the exporter writes `path` first). Every other line is skipped whole, without parsing (dropped-list entry `$`, section 5). The checks of the record shape, of a path that occurs twice and of the JSON itself apply to the parsed lines only; a broken line of an unnamed DataTable is not noticed by the block. A selected DataTable that is skipped by mistake cannot pass silently: a named path without a record is an error.
- The selected record must have exactly one export, of `"Type": "DataTable"`; its `Name` is the last path segment and its `Package` the object path, compared without regard to ASCII letter case (two packages differ from their pak path in case only: `Gameplay/DT_PlayerAwakening` holds `GamePlay/...`, `PET/DT_PetInfoDB` holds `Pet/...`). Its `Properties.RowStruct.ObjectName` has the form `<Kind>'<Name>'`; `<Name>` must equal param `row_struct`. Its `Rows` is a JSON object: row key (FName) -> row.

## 2. Parameters (all strings; lists are separated by `|`; 13 parameters)

| Param | Required | Meaning |
|---|---|---|
| `path` | yes | One or more object paths (`/Game/MMO/DataTables/...`). With more than one, every output row gets `_table` = last path segment |
| `row_struct` | yes | Expected row struct name (`GateTeleportInfoDT`); a client patch that changes it stops the import |
| `array` | no | Array mode: output one row per element of each listed array (row path, e.g. `CharacterAwakeData.RequiredItemList`). `A+B` = parallel arrays of equal length, one output row per position with one field per array |
| `parent` | no (array mode only) | Row paths of scalars copied into every element row as field `^<path>` (the parent key of a child table) |
| `child` | no | Arrays another block of the same mapping explodes; they are not output and appear on the dropped list ("exploded by another block") |
| `drop` | no | Groups `paths=reason` separated by `;` (paths separated by `|`, the reason must not contain `;` or `=`). Dropped paths are not decoded and not output; path and reason go to the dropped list |
| `assert_default` | no | Paths whose value must be the default in every row (empty string, 0, false, null, empty array, or a struct of defaults); otherwise error. Not output; on the dropped list |
| `key_field` | no | Path (may be nested, `TriggerPool.TriggerID`) whose decoded value, written as text, must equal the row key; error otherwise. The field is then not output (`_row` carries it) |
| `row_enum` | no | Catalog enum name; output field `_row_enum` = integer value of member `<enum>::<row key>`; unknown member = error |
| `enum_fields` | no | Paths of enum-typed fields (from the SDK row struct: EnumProperty or a ByteProperty with an enum) that are output or used as `key_field`/`parent`; element paths with `[].`, the elements of an exploded scalar array as `[]` |
| `identical` | no | Object paths of DataTables that must give the same output rows as `identical_to`, in the same order. They are compared on every import and not output; their `Rows` are on the dropped list. A difference stops the import |
| `identical_to` | with `identical` | The DataTable they repeat; one of `path` |
| `skip_rows` | no | Groups `row keys=reason`, written like `drop`: rows that are no data of the table (an empty placeholder). They give no output row and go to the dropped list with the reason; nothing in them is decoded. A named row that no longer exists stops the import |

The SDK row struct named by `row_struct` is the authority for which fields are enums; the author copies them into `enum_fields`. In `drop`, `assert_default` and `child`, a path covers itself and everything below it (`Scale` covers `Scale.X`). Element paths are written with the prefix `[].` (`[].Hex` = member `Hex` of every element of the exploded array). Every path given in `drop`, `assert_default`, `child`, `parent` or `enum_fields` must match at least once in the selected tables; otherwise error (a renamed field never disappears silently).

## 3. Output

**Row mode** (no `array`): one output row per DataTable row, in the order of `Rows`.

**Array mode:** for each DataTable row, each array in `array` order, each element in order: one output row. Every row path must be exploded, `parent`, `child`, dropped or asserted default; anything else is an error ("row paths neither parent, exploded, dropped, asserted nor child").

| Field | When | Value |
|---|---|---|
| `_row` | always | row key (FName text) |
| `_table` | more than one `path` | last path segment, e.g. `DT_MorphSliderGroupDB_00` |
| `_row_enum` | `row_enum` given | integer value of the row key as enum member |
| `_array` | array mode | the `array` entry the row comes from (verbatim, e.g. `CharacterAwakeData.BonusData`) |
| `_index` | array mode | 0-based position in the array |
| `^<path>` | `parent` | scalar copied from the DataTable row |
| `_value` | array mode, the exploded array holds scalars (int, string, object reference, ...) | the decoded element; never used for struct elements, whose members are output by name |
| `<path>` | otherwise | decoded scalar at that path; struct members are joined with `.` (`CharacterAwakeData.NeedMaxXP`); in array mode paths are relative to the element (`ItemNum`) |

`file` = the input file; `location` = `<object path>#<row key>` or `<object path>#<row key>.<array>[<index>]`.

## 4. Decoding of values

| JSON shape (CUE4Parse export) | UE type | Output |
|---|---|---|
| number, bool, string | int, float, double, bool, FString, FName | unchanged (JSON number as written; the mapping `ty` decides; floats are f32 values printed shortest-round-trip) |
| string at a path listed in `enum_fields` | enum (EnumProperty, enum ByteProperty) | must be exactly one member `E::M` (`^\w+::\w+$`) of a catalog enum: integer value of that member. Unknown enum or member, a bit-flag string such as `E::A \| E::B`, or a non-string = error |
| any other string containing `::` | (enum not declared) | error: the enum must be declared in `enum_fields`; enums are never detected from the shape of a string alone (all 23,456 such strings in today's file are enum members) |
| `{"Namespace","Key","SourceString","LocalizedString"}` | FText | `SourceString`; `LocalizedString` must equal it (true for all 7,508 texts today), else error. `Namespace` and `Key` (string-table id) are dropped |
| `{"CultureInvariantString": s}` | FText without source | `s`, or `""` when `s` is null (2,275 cases, all null) |
| `{"ObjectName": "<Class>'<Name>'", "ObjectPath": "<pkg>.<n>"}` | object reference (UObject*, TSubclassOf, data asset, texture) | `<pkg>.<Name>`: the package path without the export index `.n`, then `.` and the object name, e.g. `/Game/MMO/Quests/DorionQuest/Kesme/EarthWorm.EarthWorm`; the `<Class>` part is dropped. JSON null -> null |
| `{"AssetPathName": p, "SubPathString": s}` | soft object / soft class path | `p` (`""` when unset); `s` must be empty (true for all 37,647 today), else error |
| `{"TagName": t}` | gameplay tag | `t` (none in the file today; a gameplay tag container is an array of these) |
| any other object | struct | flattened member by member |
| array | TArray | only via `array` (exploded), `child`, `drop` or `assert_default`; anything else is an error |
| any other object with one of the keys `ObjectName`, `ObjectPath`, `AssetPathName`, `SubPathString`, `Namespace`, `Key`, `SourceString`, `LocalizedString`, `CultureInvariantString`, `TableId`, `HistoryType`, `TagName`, `GameplayTags` | another FText history (string-table reference, formatted text), another reference form | error |
| struct member whose name starts with `_` or `^` | | error (reserved for output fields; none exists today) |

JSON objects are read with their key order preserved (Rust: `serde_json` with the `preserve_order` feature, or an equivalent ordered parser); `Rows` order and struct member order define the output order. Values under dropped paths are not decoded, so a change in a client-only field never blocks an import. Member names are used verbatim (no renaming, no case change).

## 5. Dropped list (printed by `ro-import report`)

Per block: every `drop` path with its reason; every `assert_default` path ("default in every row; checked"); every `child` path ("exploded by another block of this mapping"); the fixed decoding drops (FText `Namespace`/`Key`/`LocalizedString`, empty `SubPathString`; the class name of an object reference is part of a string and not listed); the skipped lines of the other DataTables as one entry `$` ("another DataTable of the file; whole record, not parsed"), the exports of a parsed record of another DataTable ("another DataTable of the file; read only by the mapping blocks that name its path"), and the loader fields `Flags`, `Class` and `RowStruct.ObjectPath`. Each entry is a path of the record with `*` for the row key and `[*]` for array positions (`exports[*].Rows.*.Skin_Color[*].Hex`) and the number of values it covers.

## 6. Errors

All errors name the file and the location. Errors of a record (shape, a path that occurs twice, JSON syntax) are raised for the parsed lines only (section 1): record shape; a path that occurs twice; undeclared `::` string; enum field not a single member; reserved member name; path not found; not exactly one DataTable export; row struct mismatch; unknown param; `parent` without `array`; `drop` group without reason; param path matching nothing; unknown enum or member; FText with differing localized string; non-empty `SubPathString`; unknown reference shape; array not handled; parallel arrays of different length or with struct elements; nested array inside an exploded element that is not dropped or asserted; `key_field` missing or different from the row key; `assert_default` violated.

## 7. Determinism and patches (K36)

Same file and params give the same rows in the same order (JSON object order of `Rows`, array order). A client patch changes rows through the re-export (`scripts/export_pak_databases.py` in the prototype repository); every structural change the server would not understand stops the import with one of the errors above instead of losing data.
