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

The numbers of calls and fields are written by the import of the prototype's analysis, which reads the type list.

- [ ] Run the prototype's scripts on the new type list (`build_class_net_field_tables.py`, `build_replayout_cmd_tables.py`, `resolve_rpc_param_types_live.py`, `build_c2s_rpc_registry.js`, `build_rpc_value_matrix.js`, `build_handle_value_matrix.py`). Several name the old dump file in their first lines; change it there.
- [ ] Never let the import write into `catalog/`: it would overwrite what was corrected by hand since. Write into a copy, once from the old and once from the new analysis, so that like is compared with like:

```
cargo run -p ro-codegen -- import-legacy enums --dump <dump> --out tmp/patch/<build>/catalog/enums
cargo run -p ro-codegen -- import-legacy udp ... --enums tmp/patch/<build>/catalog/enums --out tmp/patch/<build>/catalog/udp --build-out tmp/patch/<build>/catalog/builds/<build>/udp
cargo run -p ro-codegen -- import-legacy rpc ... (the same three directories)
cargo run --release -p ro-build-diff -- --from <old> --to <new> --from-catalog tmp/patch/<old>/catalog --to-catalog tmp/patch/<new>/catalog
```

- [ ] Take the differences over by hand: numbers and checksums into `catalog/builds/<new>/`, new fields into the base. A build layer takes away what its build does not have:

```toml
# catalog/builds/<old>/udp/rpcs.toml: the older client does not have the new parameter
[[rpc]]
class = "MMOPlayerController_C"
name = "ClientExample"
source = "type list of <old>"
status = "verified"
params = [{ name = "NewParameter", removed = true }]
```

  So the base holds everything any build has. `removed = true` works for whole records (a message, a class, an RPC) and for entries of their lists (a field, a parameter, an enum value). A layer still cannot add an entry or change the order of entries.
- [ ] A value copied from the old layer is not `verified` for the new client (spec §18.4). Mark it `guessed` until it is proven.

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
| G-K36-08 | three undecoded blocks of the old scanner are no longer in a snapshot; no tool reads them |
| G-K36-09 | if the patch brings Kurian data, open the race as decided in K45 |
| G-K36-10 | the first new dump shows whether the dumps of 2026-12-03 and the build 2026-12-04 hold the same data |
| G-K36-11 | record new login requests (step 7) |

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

## The single tools

`ro-codegen diff --from <old> --to <new>` and `ro-import diff --from <old> --to <new>` print the bare differences of the catalog and of the snapshots, without danger, places in the code or the type list. Exit code 1 when something differs. They are for scripts and for looking at one part.

Limits: rows with the same key are paired in their order. A table without a known key is compared as whole rows, so a changed row shows as one gone and one new. Two packages are paired by path; a renamed package shows as one gone and one new. The large level file is read package by package; a level changed throughout needs several hundred MB of memory for a moment.
