# When the official client is patched: `ro-build-diff` and the steps to a new release

Decision K36: official patches are followed. This page is for the person who does it. One server runs one client build (spec §18.4): after an official patch, players with the new client cannot play until this list is done, and players with the old client cannot play afterwards.

`ro-build-diff` compares two client builds and writes in plain words what changed, the most dangerous first, with the places of our server each change touches. It reads the two builds and this repository. It opens no database and changes nothing; it writes one file, the report.

## The one command

```
cargo run --release -p ro-build-diff -- --from 2026-12-04 --to <new build> --from-types <old dump>.jsonl --to-types <new dump>.jsonl
```

| Argument | Meaning |
|---|---|
| `--from`, `--to` | the build the server runs now, and the new one |
| `--from-types`, `--to-types` | the type lists of UE5CEDumper (step 2). May be left out; the report then says so |
| `--from-catalog`, `--to-catalog` | other catalog directories than `catalog` (step 4) |
| `--builds-dir`, `--root` | other places than `data/builds` and the current directory |
| `--show <n>` | lines per list on the screen (10). The file always has all |
| `--out <file>` | the report file; default `tmp/build-diff/<from>_<to>.md` (not in git) |

Exit code 0: nothing changed. 1: something changed. 2: an error, also when there was nothing to compare.

## How to read the report

Read **NOT CHECKED** first. It names everything the tool could not compare. A short report with a long "not checked" part means "not looked at", not "harmless".

| Heading | Meaning | Examples |
|---|---|---|
| Breaks the game or the import | the new client cannot play, or the import of its data stops | a call got another number; a message field came or went; a column the import reads is gone; a new column the mapping does not name |
| The game runs, but plays wrong | nothing fails, the game differs from the official one | other item damage, new items, removed quests, a new value in an enum a message carries |
| New and unknown | nothing of ours knows it; a person has to find out what it is | a new call, a new client table, a new level |
| Harmless | texts, pictures, tables only the client uses | a corrected item text |

Under "In our server" stand the catalog record, the mapping and the table it fills, the migrations and the code that name it, as `file:line`. The code is found by name: a place that uses a value under another name is not listed.

Three sources are compared:

| Source | Shows | Cannot show |
|---|---|---|
| the client's own type list | new, removed and changed calls (RPCs), replicated fields, structs, enums, also ones we never had in the catalog | numbers (handles, indices), TCP, login web, chat, clan and auction messages |
| our catalog with the layer of each build | changed numbers, directions, fields, enum values, checksums; matrix rows that lose `verified` | what nobody has written into the catalog. **A TCP message always looks unchanged until someone checks it**, because both builds read the same file |
| the two snapshots | every table and column of the client's schema, every row and value, texts, quests, levels and map points | what only the official server knows: chances, monster values, prices, spawns |

Not compared on purpose: the position of an object inside its package, which changes whenever a level is saved again, and the exporter's note from which template a level value came.

## Step by step

Do the steps in this order. Do not start a step before the check of the one before is good.

### Before the first patch comes

- Keep a copy of the installed old client, its type list, its memory dumps and its usmap. After the official update they cannot be had again.
- Keep `data/builds/<old build>` (not in git) on a second disk.

### 1. Name the build and open a branch

- [ ] The build id is the date of the patch, like `2026-12-04`.
- [ ] Branch `patch/<new build>`. The running server stays on the old build until step 9.
- [ ] Read the official patch notes and write down what they announce. The report must show it; if it does not, a source is missing.

### 2. Type list of the new client

- [ ] Start the new client against **our own server** and take a dump with UE5CEDumper. Never inject anything into a client that is connected to the official server (spec §18.3).
- [ ] Take both lists **at the same place**. Classes are loaded only when they are needed: a list from the login screen has no zone classes, and compared with an in-game list everything would look "gone". If the new client does not get into a zone yet, compare login screen with login screen first, and repeat this step after step 6.

Check: the report does not say that both lists name the same program file, and not that the dumper counted errors.

### 3. Snapshot of the new client data

- [ ] Get the usmap of the new client and set `RO_USMAP_PATH`; check that `RO_PAK_AES_KEY` still opens the paks (`.env`, never in git, never printed).
- [ ] Read `tools/ro-uexport/enum-names.json` and `native-defaults.json` again from a memory dump of the new client ([ro-uexport.md](ro-uexport.md) section 9; G-K36-01, G-K36-02).
- [ ] `dotnet run --project tools/ro-uexport/src/RoUexport -c Release -- selftest --build <new>`, then `all`, then `heightmap` (ground heights in `data/zones/<new>`, committed; the server needs them at start).
- [ ] Two memory dumps of the new client **on our own server**, one at character select and one in a zone, then `ro-ramtables` by its [procedure for a new build](../data/ram-tables.md#procedure-for-a-new-client-build): `locate`, `extract` and `schema` into one directory per dump (`tmp/ram-tables/<dump name>/`).
- [ ] `cargo run --release -p ro-import -- snapshot --build <new> --from ramtables=tmp/ram-tables/<new> --from uexport=tmp/uexport/<new>`

Every file of a snapshot is made by these two tools. Nothing comes from the old prototype any more (G-K36-04, G-K36-05; [what was compared](../data/live-ram-tables.md#the-prototypes-files-g-k36-04-g-k36-05)).

Check: `ro-uexport` selftest ended with 0; `ro-ramtables compare` of the two dumps found no difference; `ro-ramtables schema` ended with 0 for both (exit code 1 names the tables whose definition changed and is not in the dump); `snapshot` ended with 0.

### 4. Catalog layer of the new client

The layer of 17.0.0 (`catalog/builds/2026-12-17/`) was made this way. The type list of step 2 is the only input for the call numbers; the prototype's scripts are not needed for them any more.

- [ ] **Class net caches.** `python tools/build-layer/make_cache.py <new dump>.jsonl tools/build-layer/cache-<new>.json` cuts the cache of each class of its list (`CLASSES`) from the type list by the engine's rule: base class first, in a class the replicated properties in declaration order, then the net functions by name. `--check` compares an existing cache with a dump; `cache-2026-12-04.json` checks the rule against the old build.
- [ ] **What a recording shows.** `tools/build-layer/<new>.toml` names the build, each class with the calls a recording of the new client shows (name, index, why), `cache` for a class that has the cache of another, and `no_cache` for records that belong to no replicated actor.
- [ ] **Call numbers.** `python tools/build-layer/derive_rpcs.py tools/build-layer/<new>.toml` writes `catalog/builds/<new>/udp/rpcs.toml`, which is never edited by hand. It stops when a recorded index differs from the cache, names the calls of the cache that have no record (new calls: they get their record in the base) and leaves the records the build lost without an index. `--check` compares the file with what the input gives.
- [ ] **Wire forms.** `python tools/build-layer/compare_layouts.py <old dump> <new dump>` prints the parameters of the net functions and the replicated properties, with their structs and enum widths, that differ. Each difference goes into the catalog by hand.
- [ ] **The rest by hand**, from the old layer: `udp/classes.toml` (checksums, handles, `net_field_count`), `udp/facts.toml`, `udp/packet.toml`, `tcp/frame_types.toml`, `http/facts.toml`. A value copied from the old layer is not `verified` for the new client (spec §18.4): mark it `guessed` until a recording or the client's files prove it. The test `the_new_layer_is_the_class_net_cache_of_the_dump` (`build_layers`) holds `net_field_count` and every call number to the cache. No tool derives checksums or handles: they come from recordings and from the computation in [build-17-report.md](../phase-4/build-17-report.md).

The legacy import (`ro-codegen import-legacy`) is no longer part of this step. Three scripts of the prototype that feed it still name the type list of 2026-12-04 in their first lines (`build_class_net_field_tables.py`, `resolve_rpc_param_types_live.py`, `build_rpc_value_matrix.js`; they live in `C:\riseonlinepoc`, outside this repository). Whoever runs it again changes them there and lets it write into a copy under `tmp/patch/<build>/catalog`, never into `catalog/`, which was corrected by hand since.

**What a layer can say.** The base holds what the builds share; a layer says how its build differs. The server's source compiles for every build (K248), so a field or call the code names stays in the base, and the layer of a build without it takes it away:

```toml
# catalog/builds/<old>/udp/rpcs.toml: the older client does not have the new parameter
[[rpc]]
class = "MMOPlayerController_C"
name = "ClientExample"
source = "type list of <old>"
status = "verified"
params = [{ name = "NewParameter", removed = true }]
```

| In a layer | Meaning |
|---|---|
| `removed = true` | the build does not have the record (a message, a class, an RPC) or the entry of a list (a field, a parameter, an enum value); nothing is generated for it |
| `absent = true` | a TCP field or replicated property stays in the generated struct, but the build neither sends nor reads it |
| `added = true` | the build has a record or an entry the base does not have; it is written complete, as in the base. An entry comes last in its list; without its own `status` it takes that of the layer record. Adding what the base has is a duplicate |
| `after = "<key>"`, `before = "<key>"` | an entry of a list stands directly behind or before the entry with that key in this build: an added one, or one of the base, which is moved. The places are taken in the order the layer lists its entries. Records have no order |

What a layer adds, the other builds' generated code lacks, so `both_builds_generate_the_same_names` (`build_layers`) fails when the code could name it. A layer still cannot remove a single value of a record.

Check: `cargo run -p ro-codegen -- validate --build <new>` shows 0 errors.

### 5. Compare

- [ ] Run the one command above, now with everything in place, and keep the report file.

Check: under NOT CHECKED only the messages remain that no list of the client contains. Everything the patch notes announce is in the report.

### 6. Work through the report, from the top

- [ ] **Messages.** Correct the catalog, then `cargo run -p ro-codegen -- generate --build <new>`. The compiler shows the code that used a changed field. For every message that lost `verified` or is listed as not checked: compare a capture of the new client, or ask for reverse engineering. A field whose meaning is not known is not coded (R-PROTO-1).
- [ ] **Columns and tables.** Every new column is mapped or named as ignored with a reason. A new column of ours needs its page in `docs/data/tables`, the user's approval and a migration.
- [ ] **New and unknown.** Each entry gets an owner: a catalog record, a mapping, or a line in the gap list. Nothing is left without one.
- [ ] **Values.** Look at the settings and rules of ours that were derived from old values. Rows that are gone: decide what players get who own them.

Check: `cargo run -p ro-import -- check-mappings --build <new>` ends with 0; a second run of `ro-build-diff` shows nothing you have not dealt with.

### 7. Switch the repository to the new build

- [ ] `client_build` in `config/development.toml` and `config/production.toml`.
- [ ] The build named in `scripts/build.bat`, `scripts/build.sh`, `scripts/ci.ps1` and `scripts/ci.sh`. Find the rest with `git grep -n 2026-12-04 -- scripts config tools crates`; a date in a comment that says where a value was found stays.
- [ ] New recorded fixtures go to `tests/golden/<new>`. The old ones prove only the old client. `http.jsonl` of 2026-12-04 cannot be made again (G-K36-11): record the login requests of the new client.

Check: the server refuses to start while the configuration, the built-in catalog and the imported content name different builds. That is wanted.

### 8. Import into a test database

- [ ] A **copy** of the live database, never the live one.
- [ ] `ro-import import --build <new>`. If it says that a removed row is still referred to, a player owns it: go back to step 6.
- [ ] `ro-import report --build <new>` ends with 0. Its last lines count the monsters and chests with and without drops.
- [ ] `ro-import copy-drops` gives new monsters and chests their rows with placeholder chances; `ro-import drop-coverage` shows where known ones differ. `ro-import level-spawner --build <new>` lists spawns that are new or whose place is gone.
- [ ] What only the server knows (chances, monster values, prices) is written by hand or observed (K33), and marked `guessed` until then.

Check: CI `-Scope all`, then `full`.

### 9. Play, then release

- [ ] With the new client against the test server: login, character list, enter a zone, walk, change zone, fight, loot, open a shop, chat, clan, auction, log out and in again. The server log shows no refused or unknown message.
- [ ] The report of step 5 and the open rows go to the user, who decides about the release.
- [ ] Announce it: with the release, the old client can no longer play.
- [ ] Back up the live database and keep the old program, configuration and `data/zones/<old>`. Stop the server, import, start the new program.
- [ ] Log in once with the new client before the doors open.

Way back: stop, restore the backup, start the old program. A database with the new content does not run with the old program. What players did after the release is lost by it, so decide early.

### 10. Afterwards

- [ ] Commit the manifest of the new snapshot, the layer, the mappings and `data/zones/<new>`.
- [ ] Update the counts in `docs/data/live-ram-tables.md` and `docs/data/pak-datatable-classification.md`.
- [ ] Go through the patch rows of the gap list below.

## Rows of the gap list that are due on a patch

| Row | What to do |
|---|---|
| G-K36-01, -02 | read the enum names, default values and the layout of enums again (step 3) |
| G-K36-04, -05 | answered: every snapshot file comes from our own tools |
| G-K36-06 | the exports lie only in `tmp/`: keep a copy |
| G-K36-07 | answered: `removed = true` in a layer, and this tool |
| G-P8-52 | answered: a layer adds and places entries (step 4), and `tools/build-layer` writes the call numbers of a layer from the type list. Still by hand: checksums and handles |
| G-K36-08 | three undecoded blocks of the old scanner are no longer in a snapshot; no tool reads them |
| G-K36-09 | if the patch brings Kurian data, open the race as decided in K45 |
| G-K36-10 | the first new dump shows whether the dumps of 2026-12-03 and the build 2026-12-04 hold the same data |
| G-K36-11 | record new login requests (step 7) |

## Patch-day checklist from the single tools (P9-527, Phase 8 Task 10)

On the day of a patch, before the full report of step 5, the two single tools (last section) show in minutes whether the patch touches the wire or the data. Each line of their output has one action; nothing is left without one. Tick the boxes in the issue or the note of the patch.

**`cargo run -p ro-codegen -- diff --from <old> --to <new>`** (the catalog with the layer of each build):

| Output line | Action | Step |
|---|---|---|
| `catalog <old> -> <new>: 0 of N records differ` | the catalog layer of `<new>` is not written yet, or the patch changed nothing on the wire: check that `catalog/builds/<new>/` exists before you believe it | 4 |
| `<kind> <key>: added` | a new record: its owner is a catalog row with `impl = "none"` and a phase, or a line in the gap list; a field without a meaning stays out (R-PROTO-1) | 6 |
| `<kind> <key>: removed` | the build lost it: `removed = true` in the layer of `<new>`; the code that names it compiles for both builds (K248) | 4, 6 |
| `<kind> <key>: changed` with `  <path>: <from> -> <to>` lines | a wire change: correct the record, `ro-codegen generate --build <new>`, and let the compiler show the code | 6 |
| `<kind> <key>: changed (our notes only)` | a source or note of ours: nothing on the wire; read it once | 6 |
| ``matrix rows that lose `verified`: n`` and its rows | each row is checked against a recording of the new client or asked of the RE peer; until then its status is `guessed` | 6, 9 |
| ``matrix rows `verified` for <old> and not yet checked against <new>: n`` | the same, at a lower priority: these rows did not change in the catalog, but nothing proves them for the new client | 9 |

**`cargo run -p ro-import -- diff --from <old> --to <new>`** (the two snapshots):

| Output line | Action | Step |
|---|---|---|
| ``WARNING: both snapshots took their `<origin>` files from `<root>` `` | stop: the new snapshot was made from the old files; make it again | 3 |
| `files gone`, `files new` with `(read by <mapping>)` | a file a mapping reads is gone or new: the mapping is changed or the file is named as ignored with a reason | 6 |
| `files new` with `(read by no mapping)` | a new client table: an owner (a mapping, a gap-list line) | 6 |
| `not read again (old prototype files, equal in both)` | must be empty since G-K36-04 and -05; a line here means an old file came back | 3 |
| `differs, but cannot be read by this tool: <file>` | compared by hand or with `ro-uexport`; the line goes into the patch note | 6 |
| `written differently, same values: <file>` | nothing to do | – |
| `client schema: <change>` | a column came, went or changed its type: `ro-import check-mappings --build <new>`, then the mapping; a new column of ours needs its table page, the user's approval and a migration | 6 |
| `<table> (new)` or `<table> (gone)` | a new table gets an owner; a gone table that a mapping reads stops the import until the mapping changes | 6 |
| `<table>: a added, r removed, c changed` with `+`, `-`, `~` rows | `+`: new rows (items, quests, NPCs) reach the game with the import; `-`: a row the game names is refused by the import while a player owns it (step 8); `~`: values the game counts with, compared with the patch notes | 6, 8 |

**The rows of the gap list due at a patch** (the table above, "Rows of the gap list that are due on a patch"): G-K36-01 and -02 at step 3; G-K36-06 at step 3 (keep a copy of the exports); G-K36-08, -09 and -10 when the first new dump is read; G-K36-11 at step 7; G-P8-52 at step 4 (checksums and handles by hand). G-K36-04, -05 and -07 are answered and need nothing.

## This patch: 2026-12-04 to 17.0.0

The patch reached the development machine on 22 December 2026. The build id is `2026-12-17`, the date of the patch and of the new files.

### What is there (looked up on 22 December 2026, evening; file lists only)

| What | Where | State |
|---|---|---|
| New client, paks | `C:\Program Files\RiseOnlineUE5\Game\RiseOnline\Content\Paks` | complete by the launcher: 214 files, 23 GB, 170 of them of 17 December; 44 "optional" files of 3 November are unchanged |
| New client, game database | `Content\Database\pakchunk0-game.pak` (8.9 MB, encrypted) and `pakchunk0-sub.pak` | there; its content can only be read from the memory of a running client |
| New program | `Binaries\Win64\RiseOnline-Win64-Shipping.exe`, 99,312,032 bytes, 17 December | there |
| Old program | `RiseOnline-Win64-Shipping-2026-12.exe`, 96,514,976 bytes, 24 November | there, also in the copy below |
| Copy of the old client | `C:\RiseOnlineUE5-build-2026-12-04`, 5.1 GB | **holds no useful paks**: only the 44 files the patch did not change. Its `Database` directory is empty |
| Old client data | `data/builds/2026-12-04` (429 MB) | complete. It is the only thing the old side of the comparison needs. **It cannot be made again without the old paks: copy it to another disk first** |
| Old memory dump | `C:\riseonlinepoc\dumps\RiseOnline_InZone_20261203_173509.dmp` (12 GB) | there. The second dump, at character select, is gone; its extraction is in `tmp/ram-tables` |
| Old type list and usmap | `C:\riseonlinepoc\docs\RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`, `RiseOnline-Win64-Shipping-2.usmap` | there |
| **Missing for the new client** | usmap, type list, two memory dumps, addresses for `ro-ramtables` | all four need the new client **running against our own local server** |

If the user has another copy of the old client with the paks (about 17 GB or more, `pakchunk0-WindowsClient.ucas` older than 17 December), keep it: old exports could then be repeated. This comparison does not need it.

The client is read as files, or while it runs against our own local server. **Never while it plays on the official server**: no dump, no UE5CEDumper, no injection then.

### Order, time and disk

The machine had 48 GB free. The memory dumps are the large part: move old ones away first, or put the new ones on another disk. Times marked "guess" were never measured.

| Step | Needs the client running | Time | Disk |
|---|---|---|---|
| A. Copy `data/builds/2026-12-04` and the old dump to another disk | no | minutes | none here |
| B. Renew the 2026-12-04 snapshot with our own files (below) | no | 5 minutes, guess | 0.6 GB for a while |
| C. Look at the paks with the **old** usmap: `ro-uexport all --build 2026-12-17-trial` | no | about 18 minutes | 0.3 GB |
| D. New client to character select, then into a zone, on our own server | **yes** | open: see "The risk" | none |
| E. usmap and type list with UE5CEDumper, once at character select, once in a zone | **yes** | minutes, guess | 0.1 GB |
| F. Two full memory dumps, at the same two places | **yes** | minutes each, guess | about 7 and 12 GB |
| G. `enum-names.json`, `native-defaults.json` from the dump; build file of `ro-ramtables` (`locate`), `extract`, `schema` | no | the addresses are hand work: hours | 0.1 GB |
| H. `ro-uexport selftest`, `all`, `heightmap` with the new usmap | no | selftest about 40 minutes (two exports), `all` 18, `heightmap` 6 | 0.8 GB, 24 MB of it committed |
| I. `ro-import snapshot --build 2026-12-17`, first report | no | 10 minutes, guess | 0.5 GB |
| J. Catalog layer (step 4 above), second report | no | hours of hand work | small |

**B in detail.** The mappings now read files that the snapshot on the disk does not have yet, so this comes before any import or `heavy` test with this branch:

```
move data\builds\2026-12-04 tmp\snapshot-old\2026-12-04-v6
git checkout -- data/builds/2026-12-04/manifest.toml
ro-ramtables schema --dump <old in-zone dump> --build tools/ro-ramtables/builds/2026-12-04.toml --known tmp/snapshot-old/2026-12-04-v6/signature_scan/sqlite_master_game_db.sql --out tmp/ram-tables/RiseOnline_InZone_20261203_173509/client_schema.sql
ro-import snapshot --build 2026-12-04 --from ramtables=tmp/ram-tables/RiseOnline_InZone_20261203_173509 --from uexport=tmp/snapshot-old/2026-12-04-v6
```

The old snapshot itself serves as the `uexport` directory, because its files have the same paths and the export `v6` is no longer in `tmp/`. The last command must say "they match the committed manifest, which was kept". Without `--overwrite` it refuses anything else.

**C is only a look.** The usmap describes the native structs. Where the patch changed one, the old usmap decodes wrong values without saying so. Use the trial to see which packages are new or gone, never as a snapshot. If no container opens, the AES key changed; that is the first thing to find out, because H needs it too.

**The risk is D.** The new program may refuse our server: another network version, changed handshake or login fields, moved call numbers. Then only character select, or not even that, can be reached. What helps, in this order: a type list from the login screen (it already shows the native calls and structs), the network version and checksums from it, corrections in the catalog layer, next try. The patched files and the exe alone do not give a usmap.

### What a person decides from the first report

1. **Is it the right data?** Clan symbol, Clan Premium with the clan bank, and changed quests must be in it (list below). If not, stop.
2. **Can the new client be served at all soon?** Count the findings under "Breaks". Few moved numbers: go on. Changed message fields: estimate with the RE session first.
3. **Follow now or later?** Until the switch our server serves 2026-12-04 only. The old client is needed for that, and the copy has no paks: as long as nobody finds them, this machine has no client that fits the running server. This is the argument for following soon.
4. **New systems** (clan bank, clan premium): into the phase they belong to, or refused at first.
5. **Removed or changed items, skills and quests:** what do players keep?
6. **New tables and columns:** each one is mapped or named as not needed; new columns of ours need the user's approval.

### What the report must show

The live client is 17.0.0 of 17 December 2026 ([open-rules.md](../research/web/2026-12-22-open-rules.md), [quests.md](../research/web/2026-12-22-quests.md)). According to the official notes the report must contain at least:

- the clan symbol (100,000,000 coins, clan level 5) and Clan Premium with the clan bank from level 3: expect new clan calls and messages, texts and perhaps tables;
- changed quests for levels 1 to 75 and a new weapon quest, for which the notes give no list: the report is the list;
- the quest log by map: only the client;
- the Bingo event is active again: perhaps no change of data at all.

If the clan and the quests are not in the report, the snapshot or the type list is not the new client's.

## This patch: 17.0.0 to 17.0.1

Decision K339 (2026-12-25): prepare the move to the official 17.0.1 client. Its build id is `2026-12-23`, the date of the new program (`RiseOnline-Win64-Shipping.exe`, 96,463,264 bytes) and of the new game database (`pakchunk0-game.pak`). The launcher rewrote every `*_0_P` patch container on that day (214 files, 1.4 GB). The base containers of 17 December and `pakchunk0-sub.pak` are unchanged. The work is on branch `build/2026-12-23`.

### State (2026-12-25, evening)

| Step | State |
|---|---|
| 1 Name | `2026-12-23` |
| 2 Type list | done: the object dump of 17.0.1 (UE5DumpUI, taken by the user in Dorion), kept outside the repository |
| 3 Snapshot | done: `ro-uexport selftest` with the usmap of 17.0.1 (11 files equal over two runs; `CraftingExchangeAsset` and `MMOFishingArea` read right again), `heightmap`, `ro-gamedb export`, `ro-import ram-from-gamedb` (K340, [ro-gamedb.md](ro-gamedb.md) section 6), `ro-import snapshot --build 2026-12-23` (91 files; the snapshot's cross-check: 80 tables, 57,056 rows equal). Not read again: `enum-names.json` and `native-defaults.json` (they need a memory dump; K340 takes none). The export used those of 2026-12-17: no enum with numbered members changed, and the only native class with new members is `MMOFishingArea`, whose new members are UI (`InfoTitle`, `InfoWidgetClass` have no default) |
| 4 Catalog layer | done from the object dump: call indexes (`cache-2026-12-23.json`, `derive_rpcs.py`), `net_field_count`, the posture width, the crafting start parameter, the FText of the fish message (below). Checksums and handles stay copied and `guessed`: the equal net caches say the replicated properties did not change, but no recording of 17.0.1 shows them yet |
| 5 Report | done: [../phase-9/build-17.0.1-comparison.md](../phase-9/build-17.0.1-comparison.md) (the 5 MB report stays in `tmp/build-diff/`) |
| 6 Work through | the Breaks list is dealt with (the comparison page). `ro-import check-mappings --build 2026-12-23`: 0 broken rules, 0 missing files. The content changes come in through the mappings at the import |
| 7 Switch | done: the repository serves 2026-12-23 ("The switch" below) |
| 8 to 10 | after the switch |

### The call indexes: the social component moved, the character did not

The object dump of the running 17.0.1 client (UE5DumpUI, 2026-12-25 15:47, kept outside the repository) was read with:

```
python tools/build-layer/make_cache.py <dump 17.0.1>.jsonl tools/build-layer/cache-2026-12-17.json --check
python tools/build-layer/make_cache.py <dump 17.0.1>.jsonl tools/build-layer/cache-2026-12-23.json
python tools/build-layer/derive_rpcs.py tools/build-layer/2026-12-23.toml
```

Of the 14 replicated classes, 13 have the same net cache as in 17.0.0. Their replicated properties are the same and in the same order, and so are their calls. **`SocialSystemComponent_C` has two net functions more: `Client_PossesRiverMessage` and `Server_PossesRiverSlot`** (owned by `SocialSystemNativeComponet`, with the non-net `OnPossesRiverMessage`; river fishing). The net cache numbers the net functions of a class by name. So 162 calls of the component move: those from index 47 (`Client_PremiumStateChange`) to the old 135 by one, and from the old 136 on by two. Among them:

| Call | 17.0.0 | 17.0.1 |
|---|---:|---:|
| `Server_PossesObject` (gathering a node) | 135 | 136 |
| `Server_PossesFishSlot` | 134 | 135 |
| `Client_WacthFish` | 71 | 72 |
| `Server_CraftingStart` | 87 | 88 |
| `Server_RunCraftingExchange` | 141 | 143 |
| `Client_CommandBan`, `Client_CommandUnBan` | 174, 177 | 176, 179 |

A 17.0.1 client against a server with the 17.0.0 layer sends `Server_PossesObject` as 136. The server reads that as `Server_RecastSavedMagic`, so gathering does nothing (user, 2026-12-25: tomato, wormwood, oak tree). The server's own calls of the component also reach the client as the wrong function. The two new calls have no record in `catalog/udp/rpcs`: what they carry is not known (R-PROTO-1). `derive_rpcs.py` lists them under NO RECORD.

The function `MMO_Native_Player` gained (751 → 752, RE peer) is `isCareerCrafting`, flags 0x14020401. It is not a net function, so the character's net cache (318) is unchanged; target select (Z) and Stunning Bolt work with 17.0.1. There is no change to "Z block": `ClientZblock` keeps its index. `MMOFishingArea` has three functions and three properties more (`InfoWidgetClass`, `InfoTitle`, `InfoLocalPlayer`). `CraftingExchangeAsset` has one property more, `AssetVersion` (int), and this is why the 17.0.0 usmap misreads them (next section).

The layer: `udp/rpcs.toml` is written by `derive_rpcs.py` from `cache-2026-12-23.json` (status `verified`, the class net cache from the object dump; no recording of 17.0.1 yet). `tools/build-layer/2026-12-23.toml` holds no recorded calls and declares `MerchantProxy_C` derived, as for 2026-12-17. `udp/classes.toml` takes `net_field_count` 212 for the component. Checksums and handles stay the copied, `guessed` values until a recording of 17.0.1 shows them: the equal net caches say the replicated properties did not change.

### The usmap of 17.0.0 does not fit 17.0.1 (resolved by the usmap of 17.0.1)

`ro-uexport selftest --build 2026-12-23` was run with the usmap of 17.0.0 (`RiseOnline-Win64-Shipping-Ingame_17.usmap`) and `native-defaults-2026-12-17.json`. The containers mount with the same AES key (212 mounted, 1 not), and pinning passes. The level step stops: **197 placed actors lost their root component**, all of them `FishArea_C` (native class `MMOFishingArea`). This is section 5a of [ro-uexport.md](ro-uexport.md): the patch added properties to that native class. This fits the new fishing window of 17.0.1 and the two new UI packages `WBP_FishAreaInfo` and `WBP_FishDistributionRow`.

A second native class is misread without an error: `CraftingExchangeAsset`. All 1,485 recipes and some other assets come out "changed" (1,554 data assets in all), with the values shifted by one slot. Example, `Exchanging/Alchemy/SmallHealthPotion`: `Description` moves into `FilterText`, `NeedWeight` 3 becomes 1023, and `NeedItemArray`, `RewardItemArray`, `cType`, `GainCraftingExp` and `SuccesTime` become null. The RE peer saw the same shift with cue4parse. The object dump of 17.0.1 shows why: `CraftingExchangeAsset` has one property more (`AssetVersion`, int), and `MMOFishingArea` has three more (`InfoWidgetClass`, `InfoTitle`, `InfoLocalPlayer`). With the usmap of 17.0.1 the export reads both right; the snapshot is taken with it.

What the export with the old usmap shows anyway. These are the files whose classes did not shift: DataTables, quests and the added and removed packages. They agree with the RE peer's reading (`docs/phase-9/re-datatable-17.0.1-vs-17.0.0.md` on `phase-4-item`). They will be confirmed by the export with the new usmap:

| File | Added | Changed | What |
|---|---:|---:|---|
| `pak_mmo_datatables.jsonl` | 0 | 4 | `DT_ArmorGroupData` +5 rows (1518301000 to 1518305000); `DT_QuestAssetDB` +2 rows (the two quests below); `DT_MountInfoDB` 19 rows, only `CharacterSocketData` (dropped by the mapping: rider pose); `DT_TeleportGateInfoDB` 20 rows, only `Name` (`ProteanKingdom` → `Protean Kingdom` and so on) |
| `pak_quest_assets.jsonl` | 2 | 12 | new `Haddar/Kesme/HolyWeaponsI` and `Haggard/Kesme/HolyWeaponsI` (Holy Weapons I, level 75, kill 70018). `IsAutoCompleteQuest` set on `85Quest/CollectingMaterialsI`, `DefeatingEliteMonstersI` and `II`. `Q57_1_DriveBackThePoisonousRocks` (Lunaskar and Protean) now kills 91033 to 91036 (Lizard Dragon, Land of Despair) instead of 40048 (Cyclops). The other 6 are UI widgets |
| `pak_data_assets.jsonl` | 35 | (see above) | 20 rods `Enhanced_BigRodLevel3_1..10` and `Enhanced_MiddleRodLevel2_1..10`; 10 level-2 gather objects (`domates2`, `havuc2`, `kabak2`, `limon2`, `BOS_ot2`, `sepet_2`, `kum33`, `copper2`, `tas52`, `tas62`); 3 spin board groups; the 2 fishing UI widgets |
| `monster-info.jsonl` | 0 | 3 | `ai` of 2 monsters, `isTargetSelectDisabled` of 1 |
| `worldmap-*` | | changed | not looked at further |

### The game database: 17.0.1 against 17.0.0

Both files were exported with `ro-gamedb`: the new `pakchunk0-game.pak`, and the deciphered 17.0.0 file the RE peer kept from 23 December 06:18 (`--plain`; same size, 8,936,448 bytes). There are 87 tables on both sides, with the same columns, and 80 tables are byte-equal. The 7 that differ:

| Table | Change |
|---|---|
| `ITEMEXT_18`, `_19`, `_20`, `_21` | 68 rows: the class gear scores (`GearScoreWarrior`, `GearScoreRogue`, `GearScoreMage`, `GearScorePriest`) set to 0 for one or more classes (items 3101100xx, 3201100xx, 3301500xx, 3401100xx) |
| `MAGIC` | skill 29961081: `TargetEffect` 603 → 801 |
| `QUEST_MANAGER` | +2: 1831 (Haddar, NPC 80108, zone 3000) and 1832 (Hagard, NPC 80107, zone 4000), both `HolyWeaponsI`, kind 1, on |
| `RATE_INFO_MONSTER` | −2: rows 4013 and 4014, monster 70037, items 608700000 and 609200000 |

`ITEMBASE` is unchanged: the new rods are new data assets, not new items.

The 81 `dump_ram_*` files of a snapshot come from a memory dump, and `ro-import snapshot` takes them only from a dump whose inventory names the snapshot's build. 80 of them are tables of this file (all except `MMOCraftInfoLevel_ExpLevel`). On 17.0.0 the two readings were equal for every shared table ([ro-gamedb.md](ro-gamedb.md) section 5).

### Wire changes beyond the call numbers (from the object dump)

| Change | In the catalog |
|---|---|
| `PlayerResHpType`: 13 values more (filling water 11 to 13, crafting 14 to 23), `_MAX` 24, so `m_bResHpType` takes 5 bits instead of 4 (docs/phase-4/enum-widths.md) | the base enum has them, `catalog/builds/2026-12-04/enums.toml` and `2026-12-17/enums.toml` remove them; `bits = 5` for `m_bResHpType` in the 2026-12-23 layer (a layer may set any value of an entry; no codegen change was needed) |
| `Server_CraftingStart` sends `CraftingExchangeInfo` (an object of class `CraftingExchangeAsset`) | a parameter of the base (meaning guessed); removed in the older layers (`derive_rpcs.py` `removed_params` for 2026-12-17) |
| `Client_PossesFishMessage.MessageFish` is an `FText` | `ftext_source` in the 2026-12-23 layer (`derive_rpcs.py` `param_types`): the official capture shows history Base, namespace `MMOFishingArea`, key `PossesPlayer_Log<NN>` (flags 8 and keys 09, 12, 13 proven; the other keys are guessed until the RE peer reads the `.locres`: the guessed-values register). `ro_protocol::ue::LocalizedText` builds the text for either build |
| two new calls `Client_PossesRiverMessage` (FText, typed `ftext_source` like the fish message) and `Server_PossesRiverSlot` (an `MMORiverArea`) | records of the base, impl none, phase 8 |

The development server kept 2026-12-17 while the user played 17.0.1. The branch `dev/p5-1701-social` carries the 17.0.1 forms in the 2026-12-17 catalog for a release of it: the social indexes, the posture width and the crafting parameter. It is a stopgap, never merged.

### The patch notes in the snapshot (docs/research/web/2026-12-23-patch-17.0.1-check.md, its (c) rows)

Counted in the snapshot of 2026-12-23 against that of 2026-12-17. The import takes all of these over:

| Note | In the snapshot |
|---|---|
| Protean: fishing with Worm | all 21 `FishArea_C` of `L_ProteanKingdomNew` ask for 650007010 (Worm) |
| Enhanced rods +1 to +10 | each of those areas lists 58 rods in `EquipItem` (38 before) |
| Lunaskar chickens | `L_LunaskarKingdomNew` has 14 `Chicken*` spawners (none before) |
| Remote turn-in | `IsAutoCompleteQuest` on `CollectingMaterialsI`, `DefeatingEliteMonstersI` and `II` |
| Gathering spots | the root of 1,273 `ObjetRandomPoint_C` moved in the four REMAKE kingdoms (Protean 346, Lunaskar 275, Haddar 336, Hagard 316); Lunaskar has 12 fewer (585 → 573) |
| Svaland, Abandoners Cave | `Slot17` +72.5 cm and `Slot19` +12.5 cm of `L_Svaland`; `Slot8_0..2` of `L_AbondenersCaveDungeon` moved and lowered to 20.3 cm; the ground grid of the cave changed too (`data/zones/2026-12-23`) |
| Narun Tower gates | the 20 `GateGUID`s of `L_NarunTower` are in a level export for the first time, and all 20 equal the hand seed of `migrations/content/0280_narun_tower.sql` (P9-366: the GUIDs are now proven; positions not compared) |
| Gate GUIDs of 6 levels | taken over by the import of `map_gate` |

Open beyond this package:
- Defeat Lizard Dragon (`Q57_1_DriveBackThePoisonousRocks`) needs zone 15000, Land of Despair, which has no level on our server (P9-334).
- The ground test of P9-368 should take the two dungeons Svaland and Abandoners Cave in once their spawns open.
- K341: done with the switch (below, item 7).

### The switch (step 7), done on 2026-12-25

1. `client_build = "2026-12-23"` and `quest_scripts_dir = "scripts/lua/quests-2026-12-23"` in `config/development.toml` and `config/production.toml`. The scripts are those of 2026-12-17 regenerated from the 2026-12-23 snapshot (`tools/quest-scripts/generate.py`): beyond comments, only the two `HolyWeaponsI` registrations differ.
2. Generated code and protocol pages for 2026-12-23. The test literals of `ServerCraftingStartParams` carry the 17.0.1 parameter.
3. The tests that follow the served build moved: `ro-server::config`, `boot` and `quest_scripts_real` (855 quests).
4. `ro-import copy-drops`: build 2026-12-23 reads the chance file of 2026-12-17. The display lists are equal, but for monster 70037, which lost two rows that no chance names. `scripts/switch-build.ps1` knows the build (chance file, list chances 9004, quest scripts).
5. No `build-2026-12-17` scope is needed: no golden decodes a 17.0.0 recording in a form that 17.0.1 changed. `ro-protocol::build17_golden` reads parameters of `ModularPlayerCharacter_C`, whose calls did not change; the posture width matters only for a property bunch, and no 17.0.0 bunch is a golden.
6. Kept on 2026-12-17 on purpose (K272 (2) style), because their numbers need one heavy run of 2026-12-23 to be read and checked:
   - `ro-content::load`, `creation_db`, `phase5_zones`;
   - `ro-game::professions_real` (17.0.1 adds 20 rods and 10 gather objects), `zone_setup_db`;
   - `ro-server::all_quests_17` (the 853 quests of 17.0.0);
   - the `ro-import` group tests.

   The snapshot of 2026-12-17 stays.
7. K341: the full tests that read the installed client moved to 17.0.1. They build on Phase 8's K337 commit 8edee2909, cherry-picked here.
   - `ro-gamedb` client database: build 2026-12-23. It checks our SHA-256 and the RE peer's copy `data/sqlite-extracted/pakchunk0-game-2026-12-23.decrypted.sqlite`, **which the peer still has to write**.
   - `ro-uexport` heightmap and navmesh re-export: build 2026-12-23, against `data/zones/2026-12-23` and `data/navmesh/2026-12-23`.
   - They read `RO_USMAP_PATH_2026_12_23`, else `RO_USMAP_PATH`: the local `.env` must name the usmap of 17.0.1.

## The single tools

`ro-codegen diff --from <old> --to <new>` and `ro-import diff --from <old> --to <new>` print the bare differences of the catalog and of the snapshots, without danger, places in the code or the type list. Exit code 1 when something differs. They are for scripts and for looking at one part.

Limits: rows with the same key are paired in their order. A table without a known key is compared as whole rows, so a changed row shows as one gone and one new. Two packages are paired by path; a renamed package shows as one gone and one new. The large level file is read package by package; a level changed throughout needs several hundred MB of memory for a moment.
