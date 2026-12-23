# RAM tables: `ro-ramtables`

`tools/ro-ramtables` extracts the client's game database tables (and other table-shaped data) from minidumps of the RiseOnline client. It replaces the older live scanners whose output is `C:\riseonlinepoc\data\sqlite-extracted\live_ram_*.jsonl`; the comparison and the authority per table are in [live-ram-tables.md](live-ram-tables.md). Re-runnable on every client patch (K36).

## How the client holds its tables

At startup the client opens its encrypted SQLite database (`Database/pakchunk0-game.pak`, page size 1024), runs one loader per table and copies the rows into containers held in module globals; the database itself is not kept in memory as a file. Each loader either runs a fixed SQL text (`SELECT * FROM ITEMBASE `, UTF-16 in `.rdata`) or calls a generic loader with the ASCII table name, a `WHERE` text and an `ORDER BY` text. Columns are copied to the members of a reflected UE struct whose names match the column names ignoring case; a column without a member is dropped, a member without a column stays zero. Four container kinds occur:

| Kind (`container`) | Shape | Examples |
|---|---|---|
| `map` | `TMap<int32, Struct>` (TSet sparse array + allocation bits, 80-byte header) | LEVEL_UP, RATE_INFO_*, CHANGE_ITEM |
| `sharded_map` | 256 such maps (80 bytes each) followed by the loader's row counter | ITEMBASE, ITEMEXT_n, MAGIC*, SET_ITEM |
| `array` | `TArray<Struct>` | SELLINGITEM, DMCharacterData, ITEM_RUNEGEARSCORE (11 arrays) |
| `datatable` / `object_array` | a loaded `UDataTable`, or a `TArray<Struct>` property of UObjects | DT_Masks_Slice; career level arrays of the crafting DataAssets |

A map's key is usually the first column; for some generic-loader tables it is the row's position in the result (`map_key = "load_index"`). Element strides are not configured: the tool reads the struct's size and alignment from the dump's reflection data (`PropertiesSize`, `MinAlignment`) and derives the TSet element layout (`{int32 key; Struct value; int32 hash link; int32 hash index}`, aligned to the larger of 4 and the struct alignment).

## Commands

```
cargo build --release -p ro-ramtables
B=tools/ro-ramtables/builds/2026-12-04.toml
S=C:/riseonlinepoc/data/sqlite-extracted/signature_scan/sqlite_master_game_db.sql
ro-ramtables extract   --dump <file.dmp> --build $B --schema $S --out <dir>         # JSONL per table + inventory.json
ro-ramtables inventory --dump <file.dmp> --build $B --schema $S                     # inventory only (stdout)
ro-ramtables pages     --dump <file.dmp> --build $B --schema $S --ram <dir> --out <dir>/pages
ro-ramtables compare   <dirA> <dirB>                                                # two extractions; exit 0 = same
ro-ramtables compare   <dir>/T.jsonl <older file> [--key K ...]                     # one table against an older file
ro-ramtables schema    --dump <file.dmp> --build $B --known <older schema.sql> --out <dir>/client_schema.sql   # the client's own schema
ro-ramtables locate    --dump <file.dmp> --build $B                                 # new build: candidate containers
```

Output of `extract` (deterministic: rows sorted by key, compact JSON, `\n` line ends; the same table from two dumps of one build is byte-identical):

- `<TABLE>.jsonl`: one object per row; keys are the schema's column names in schema order (only columns the client keeps). Data tables add `_row_name`, object arrays `_object` and `_index`; CLASS_REDUCE adds `_load_index` (its `Id` column is lost, see below).
- `<TABLE>.check_failed.jsonl`: rows of a table whose checks failed (never under the normal name). A table whose read failed (`error`) leaves no file; stale files of earlier runs are removed.
- `inventory.json`: per table the status (`extracted`, `empty`, `check_failed`, `error`, `not_loaded`), containers with addresses and their own counts, the element struct with size, alignment, stride and value offset, key, loader query, columns with stored type, declared SQLite type, min, max and distinct count, schema columns the client does not keep, struct members without a column, and the checks: rows read equal the containers' counts, the loader counter of sharded maps equals the rows read (or exceeds them by exactly the build file's `loader_counter_excess`, with its reason; no tolerance), map keys agree with the key meaning, an empty table only where the build file says `expect_empty`, rows merged across containers, repeats within a container, duplicate keys (rows sharing a key with a different row), non-zero members without a column, and the loader anchor (below). Rows held by several containers of one table (the client stores QUEST_MANAGER and SPESIFIC_TITLE_BONUS rows twice) are written once; exact repeats inside one container are written as memory holds them (SELLINGITEM has two), so collapsing them is the importer's `collapse_identical`. Schema tables that are not configured must be listed under `[[unloaded]]` with the evidence; otherwise they are reported as errors.

Values: integers exactly as stored (an `int32` member stays `int32` even where the schema says INTEGER; byte members are `uint8`, so a database value above 255 would arrive truncated), floats as the shortest decimal that round-trips the stored `f32`, strings as UTF-16 decoded strictly (an unterminated or invalid string is an error with its address), booleans and enum bytes as stored. **NULL cannot be told apart** from 0, 0.0, false or an empty string in RAM (the inventory repeats this).

Everything read from a dump is untrusted: every header is checked before elements are read, counts are capped, address arithmetic on values from the dump is checked (`minidump::at`, `element`, `span`), and a pointer that leaves the captured memory or overflows is an error naming the address, not a panic (tests cover set data pointers, FText data pointers, object array chunks and property chains at the top of the address space). The dump is read with seeks through a small block cache and is never loaded whole or memory-mapped; `unsafe` is denied.

## What memory is read and what can reach the output

| Command | Memory read | What can be written |
|---|---|---|
| `extract`, `inventory` | the module image (PE headers, unwind table, `.text` for code references, the whole image for the anchor texts, which are matched byte for byte and never printed), the FNamePool and the object array (names, classes, outers of all objects), the reflection data of the configured structs and classes, and the configured containers with the memory their elements point to (strings, arrays, text data, referenced objects' names) | only rows of the configured tables: the decoded members of the configured structs |
| `object_array` tables | the configured objects (or all instances of the configured class) and the configured array property | rows of that property only |
| `pages` | every captured range, scanned 8 bytes at a time for the page-cache slot pattern; then the 1024-byte page of each slot | rows of pages that parse as table b-tree pages and are assigned to a schema game table; `sqlite_master` pages, unparsed and unassigned pages are only counted |
| `locate` | the module image and the headers at candidate addresses | addresses and shape hints only |

The tool never runs a general string search over the dump and never prints memory that is not a decoded table row. A process dump also holds session tokens, keys and account data: they cannot reach the output unless a configured container held them, which is why new table entries must be checked (step 6 of the procedure).

## Loader anchors (how an address is proven)

Every game-DB table in the build file has an `anchor`: the SQL text or table name its loader references. `extract` verifies each address: it finds the text in the module image, the code that references it (RIP-relative), the function around that code (from the PE exception directory, i.e. the compiler's unwind table), and accepts the address when that function, or a function it references (also through a `jmp` thunk), references the container global. The evidence (`loader 0x14560B740 -> 0x145601690 references 0x14BEE4820`) is written to `checks.anchor`; a failure makes the table `check_failed`. In build `2026-12-04` all 83 anchored tables pass. Limit: the check proves that the address belongs to the loader, not to which of its tables; one generic loader function loads RATE_INFO_*, CLASS_REDUCE and RANK_REWARDS, so two of those addresses swapped in the build file would still pass the anchor check. The struct and map-key checks catch such a swap only where the structs differ (the four RATE_INFO structs have the same layout, so their addresses must be taken from `locate` in loader order with care).

## Part 4: the SQLite page cache

The client's SQLite page cache keeps recently read pages in slots: the 1024-byte page, followed 1232 bytes after the slot start by a header whose first two words are the slot address and the slot address + 1024, with the page number 56 bytes into it (`[pages]` in the build file). `pages` finds every slot, parses table b-tree pages and assigns them to tables: by walking each table's b-tree from its schema root page (`root_page`, `btree`), else by record shape (`shape`: column count and storage classes fit exactly one table), else by majority match with the RAM rows (`ram_match`). It writes `pages/<TABLE>.jsonl` with the rows equal to a RAM row (`_rowid`, the schema columns the record holds, `_matches_ram: true`), `pages/<TABLE>.unmatched.jsonl` with the rows that have no equal RAM row (`_matches_ram: false`), and `pages/pages-inventory.json` (pages, rows, assignment, rows equal to RAM, rows not in RAM, columns the RAM extraction lacks, `complete` when the table's whole b-tree is cached). Values are as stored in the file (64-bit integers, doubles, UTF-8, NULL kept).

Cautions: freed slots are reused and partly overwritten, so a page can parse while some values are damaged. In both dumps every row without an equal RAM row had obviously damaged values (for example `Kind` -8784). **Use only `pages/<TABLE>.jsonl` (rows equal to a RAM row), never the `.unmatched` files as data**, and give page rows a lower status than RAM rows; a `complete` b-tree means the whole table was cached. Cells that continue on overflow pages (long strings, e.g. DMCharacterData) are not recovered. Pages are cached by chance: different dumps hold different pages.

Findings for build `2026-12-04` are in [live-ram-tables.md](live-ram-tables.md#columns-and-rows-the-client-drops-part-4).

### The client's own schema

`ro-ramtables schema` reads `sqlite_master` from the page cache. Its b-tree pages (page 1 and below) stay cached, the overflow pages of long `CREATE` texts mostly do not: in the in-zone dump of build 2026-12-04 all 49 b-tree pages were there, and of all 54 long texts not even the first overflow page. So the command also needs the schema of the older client (`--known`). A text that is cut off is taken from there only if its root page, its length and its beginning in the dump are the same. Any other cut-off text is reported with its name, length and beginning, nothing is written, and the exit code is 1: that table changed. A dump taken right after the start of the client may still hold the missing pages.

The page parser reads at most the pages of `sqlite_master`; nothing else of the page cache is printed.

## Procedure for a new client build

1. Dump the client with full memory (two dumps: one at character select, one in a zone). Never copy dump regions anywhere.
2. Get the module identity from the dump (`TimeDateStamp`, `SizeOfImage` of `RiseOnline-Win64-Shipping.exe`; `extract` prints them when they differ) and copy `builds/<old>.toml` to `builds/<new>.toml` with the new identity and `build` id.
3. Engine globals: take `names` (FNamePool) and `objects` (GUObjectArray) from UE5CEDumper's meta line (`gnames`, `gobjects`) for the new build. If the engine version changed, re-check the `[ue]` offsets with UE5CEDumper's class/struct dumps (UObject, UStruct, FField, FProperty offsets); a wrong offset makes every struct lookup fail loudly.
4. Struct names: check that each table's `struct` still exists (`extract` reports `not found: object /Script/RiseOnline.<name>`). Renamed structs: find the loader's struct by the column names in the SDK dump.
5. Addresses: run `ro-ramtables locate --dump <new.dmp> --build builds/<new>.toml`. For each table it prints the writable-data addresses referenced by the table's loader and the functions it calls, with a header shape hint (`set` = consistent TSet header, `array`). Put the right one into `addresses` (for maps the `set` address the loader passes to its game-thread lambda; for arrays the `array`). A changed SQL text or table name shows as `anchor text not found`: update `anchor` from the SQL strings in `.rdata`.
6. Run `extract` on both dumps. Every table must be `extracted` (or `empty` where `expect_empty` is set and justified) with `checks.anchor = ok`; a changed loader-counter difference must be investigated before `loader_counter_excess` is updated. Fix the build file until it is. Look at the rows of every new or changed table and make sure they hold game data only (no account, session or player data). Then `compare` the two extraction directories: every table must be identical.
7. Read the schema: `ro-ramtables schema` with the older `client_schema.sql` as `--known`, for both dumps. The files must be equal. Then run step 6 again with the new schema. Every new table must be configured or listed under `[[unloaded]]` with evidence (no code reference to its name in the module image).
8. Run `pages` on both dumps and record what the page cache adds (dropped columns, filtered rows).
9. Compare with the previous build's output (`compare`), update [live-ram-tables.md](live-ram-tables.md) and hand the directory to the import snapshot (`ro-import`, Task 13).

## Tests

All tests build small synthetic minidumps in the test (fake module, FNamePool, object array, reflected structs, containers, page-cache slots); nothing is cut from the real dumps. `cargo test -p ro-ramtables` / `cargo nextest run -p ro-ramtables`.

`tools/ro-ramtables/analysis/check_references.py <extraction dir>` (Python, analysis aid) prints the item and pool reference checks quoted in [live-ram-tables.md](live-ram-tables.md).
