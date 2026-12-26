# `ro-gamedb`: the client's game database file

`tools/ro-gamedb` reads the client's game database, `Content/Database/pakchunk0-game.pak`, and writes every table as JSONL with an `inventory.json`. The file is an SQLite database whose pages are enciphered. Its output is the third origin of a build snapshot, `gamedb` (K265), beside `ramtables` (`tools/ro-ramtables`, the tables the client holds in RAM) and `uexport` (`tools/ro-uexport`, pak and level exports).

Why a third origin: the file also holds tables that the client never loads into RAM (`GATHERING_TOOLBONUS`, `ZONE_BONUS`), and the tables it shares with the RAM dump are a second, independent reading of the same rows. When a snapshot is taken, the two readings are compared (section 5). This comparison takes the place of a second memory dump.

## 1. Use

```
cargo build --release -p ro-gamedb
ro-gamedb export --build 2026-12-17 --out tmp/gamedb/2026-12-17                 # the pak of RO_CLIENT_PAKS_DIR
ro-gamedb export --build 2026-12-17 --out <dir> --pak <pakchunk0-game.pak>        # another copy of the file
ro-gamedb export --build 2026-12-17 --out <dir> --plain <deciphered.sqlite>       # a file that is deciphered already
ro-import snapshot --from gamedb=tmp/gamedb/2026-12-17 --from ramtables=<dump dir> --from uexport=tmp/uexport/2026-12-17 --build 2026-12-17
```

| Variable | Meaning |
|---|---|
| `RO_GAMEDB_KEY` | the 16-byte master key of the file, as 32 hexadecimal digits. Environment or the local `.env` only (R-SEC-1): it is never written to a file of the repository, a log, a fixture or a message, and the tool never prints it. A person enters it into `.env`. Not needed with `--plain` |
| `RO_CLIENT_PAKS_DIR` | the client's pak directory (as for `ro-uexport`); without `--pak` the file is `$RO_CLIENT_PAKS_DIR/../Database/pakchunk0-game.pak` |

The output directory must be new or empty. The deciphered database is kept in memory and never written. Exit code 0 on success, 1 on any failure (a wrong key, a damaged file), 2 for wrong arguments.

## 2. The page cipher

The scheme was found by the RE peer (round 41, 2026-12-23); it is the public KuGou KGMusicV3 / wxSQLite3 class. Every page of 1024 bytes is AES-128-CBC on its own (pages counted from 1):

- key of page `n`: `MD5(master key ‖ n as u32 LE ‖ 0x546C4173 as u32 LE)`;
- IV of page `n`: from `x = n + 1`, four steps of `x = x·0x9EF4 − ⌊x / 0xCE26⌋·0x7FFFFF07` modulo 2³² (plus 0x7FFFFF07 when the result is negative as an i32), then `MD5` of the four values as u32 LE;
- page 1 keeps bytes 16..24 of the SQLite header in plain text. Its cipher text is bytes 8..16 followed by bytes 24..1024. After deciphering, bytes 16..24 must equal the plain ones: this proves the key, and a wrong key is refused before anything is written. Bytes 0..16 become the SQLite magic.

The tests encipher a synthetic database (`tests/fixtures/tiny.sqlite`, written by `make_tiny.py`, no client data) with a made-up key. `tests/fixtures/reference_cipher.py` is a separate implementation of these formulas, and the tests compare the cipher with its output. The RE peer's own tool deciphers that output to the same bytes.

## 3. The reader

The tool reads the tables with its own read-only SQLite reader (`src/sqlite.rs`). It reads the table b-trees with their overflow chains and the record format. It takes the column names and defaults from the stored `CREATE TABLE` text: a row written before `ALTER TABLE … ADD COLUMN` gets the default. It also handles rowid aliases (`INTEGER PRIMARY KEY`) and REAL affinity: SQLite stores a real without a fraction as an integer, and the reader gives it back as a real, as SQLite does. Indexes are not read. Everything in the file is untrusted: offsets are checked, trees and chains are bounded, and nothing panics.

The reader refuses what it does not support: text encodings other than UTF-8, BLOB values, `WITHOUT ROWID` tables, and defaults that are not literals when a row needs one. Build 2026-12-17 has none of them.

## 4. Output

- `<TABLE>.jsonl` for every table except SQLite's own (`sqlite_sequence`): one JSON object per row, in rowid order. The columns are in table order, NULL stays `null`, integers are JSON integers, reals are JSON numbers with a fraction or an exponent, and texts are JSON strings. A table name must be usable as a file name, and two names may not differ only in case.
- `inventory.json`, written last, so a directory without one is no export. It holds `tool` (`ro-gamedb`), `format` (1), `build`, `pak` (file name, bytes and sha256 of the enciphered file; `null` with `--plain`), `database` (bytes, sha256, page size and page count of the deciphered file), and per table its name, file, rows, columns and the sha256 of the written file.

Build 2026-12-17: 87 tables. The deciphered file is byte-identical to the RE peer's (`C:/riseonlinepoc/data/sqlite-extracted/pakchunk0-game.decrypted.sqlite`); the full test `the_client_database_deciphers_as_the_peers_tool_does` checks this with the key from `.env`, on a client of build 2026-12-17 (section 6).

## 5. The snapshot origin `gamedb`

`ro-import snapshot --from gamedb=<export directory>` (`tools/ro-import/src/snapshot/gamedb.rs`):

- The root's `inventory.json` must come from `ro-gamedb` and name the snapshot's build.
- The listed files are stored as `game_db_<TABLE>.jsonl`. The list holds only tables the RAM dump lacks: today `GATHERING_TOOLBONUS` (K265 (1)). `ZONE_BONUS` stays off (K265 (2): its rows are of an older version, zone and channel digits; not imported).
- **Cross-check.** When `ramtables` is given too, every table that both the export and the taken RAM dump hold is compared before anything is copied. At least one table must be compared, and any difference stops the snapshot. The rules of the comparison:
  - only the columns both sides have are compared (the RAM extraction lacks a few columns of some tables);
  - rows are compared as multisets, because the RAM tables come in hash-map order;
  - two values are equal when they are the same integer, the same text, or the same 32-bit float (the client holds reals as `float`);
  - NULL and the empty text count as 0, as the client's loader reads them;
  - a table of `LATER_ROW_WINS` keeps, of the file's rows with the same key, only the last one, as the loader overwrites the earlier one in its map. Today this is `ITEMBASE` by `Num`: build 2026-12-17 holds 179127000, 508160000 and 810723000 twice.

  Build 2026-12-17: the export and the in-zone dump share 83 tables with 57,057 rows, and all of them are equal under these rules (checked with the same rules in Python before the tool was built).

## 6. A build without a memory dump: the RAM tables from the database file (K340)

Decision K340 (2026-12-25): build 2026-12-23 (17.0.1) takes its config tables from the database file, not from a memory dump. `ro-import ram-from-gamedb` writes them in the form `tools/ro-ramtables` gives them, into a directory that `snapshot --from ramtables=<dir>` takes like a dump:

```
ro-gamedb export --build 2026-12-23 --out tmp/gamedb/2026-12-23
ro-uexport all --build 2026-12-23                                  # tmp/uexport/2026-12-23
ro-import ram-from-gamedb --build 2026-12-23 --gamedb tmp/gamedb/2026-12-23 --like tmp/ram-tables/dump2-inzone-17.0.0 --out tmp/ram-tables/gamedb-2026-12-23
ro-import snapshot --build 2026-12-23 --from gamedb=tmp/gamedb/2026-12-23 --from ramtables=tmp/ram-tables/gamedb-2026-12-23 --from uexport=tmp/uexport/2026-12-23
```

`--like` is the dump of an earlier build (`tools/ro-ramtables` output). It gives what the database file does not say: for every listed table the columns the client loads, their stored types, the key, and the column order of the client's struct (the first row of its file). The rules (`tools/ro-import/src/snapshot/from_gamedb.rs`):

- integer columns take the integer. A REAL without a fraction becomes the integer; NULL and the empty text become 0. A value outside the stored width, or with a fraction, is refused;
- `float32` columns take the value as a 32-bit float, written as its shortest round-trip decimal;
- `bool` columns take 0 or 1; text columns take the text, and NULL becomes the empty text;
- `_load_index` is the row's position in the file; `ITEMBASE` keeps the later row of a repeated `Num`; rows are sorted by the key;
- a table whose columns in the file differ from the earlier dump's (loaded and not loaded) is refused: its RAM form is not known, and a memory dump is needed;
- `MMOCraftInfoLevel_ExpLevel` is no table of the file. It is the `ExpLevel` array of the `MMOCraftInfoLevel` assets the earlier dump read, taken from the pak export (`--uexport`, default `tmp/uexport/<build>`). Assets the earlier dump did not read are left out and named: `CareerDatabase/Others`, which the client does not load;
- `client_schema.sql` is copied from the earlier dump. This is right only because every table passed the column check.

The output's `inventory.json` names the build, `"dump": null` and the earlier dump, so the snapshot's manifest names the directory (`ramtables = "gamedb-2026-12-23"`) as its source.

**Proof on build 2026-12-17.** The same command, run on the 17.0.0 database file (`--plain` export of the file kept by the RE peer) with the 17.0.0 dump as `--like` and the 17.0.0 snapshot as `--uexport`, writes all 81 files of the list and `client_schema.sql` **byte-identical** to the in-zone memory dump of 17.0.0 (57,956 rows). Afterwards the snapshot's own cross-check compares the 80 database tables again: for 2026-12-23 they are 57,056 rows, all equal.

## 7. Which client the full test reads (K337, K341)

The installed client follows the official patches; on 2026-12-23 it moved to 17.0.1 (build `2026-12-23`), and its game database changed with it (`docs/tools/build-diff.md`). The full test reads a client of the build it checks (`ro_gamedb::client`, `src/client.rs`). K341 (2026-12-25) moved it to 17.0.1: it deciphers the database of build 2026-12-23 and compares with the RE peer's deciphered copy of that build, `data/sqlite-extracted/pakchunk0-game-2026-12-23.decrypted.sqlite` below `RO_LEGACY_ROOT`. Our own export of it has the SHA-256 `28791a9e381870419942ab51648ebba2db980e16cad03799e28dc4fc22536f5a`, which the test checks too:

1. `RO_CLIENT_PAKS_DIR_2026_12_23` (environment or `.env`), when set: the pak directory of a kept copy of client 17.0.1. The per-build name is the general one with `_` and the build name upper-cased, every character other than a letter or digit as `_`. The file read is `../Database/pakchunk0-game.pak` from it, as for `RO_CLIENT_PAKS_DIR`.
2. Else `RO_CLIENT_PAKS_DIR`, but only when its client is verified to be build 2026-12-23: the program `../../Binaries/Win64/RiseOnline-Win64-Shipping.exe` from the pak directory must have the size of that build's official program.
3. Else the test fails and names the variable to set. It never skips (R-TEST-2).

| Build | Client | Size of `RiseOnline-Win64-Shipping.exe` (bytes) |
|---|---|---:|
| `2026-12-04` | before 17.0.0 | 96,514,976 |
| `2026-12-17` | 17.0.0 | 99,312,032 |
| `2026-12-23` | 17.0.1 | 96,463,264 |

The sizes are those of the official files the launcher installed (`docs/tools/build-diff.md`); the three differ, so the size names the build. A changed or unpacked program has another size and is refused. A kept copy that holds only `Content` (no `Binaries`) is fine under the per-build name, which is taken without the check. The messages name variables and sizes only, never a path. The command line (`ro-gamedb export` without `--pak`) still reads `RO_CLIENT_PAKS_DIR` as it is. The key `RO_GAMEDB_KEY` is the same for both builds: the 17.0.1 database of K339 was exported with it.

The choice is a pure function, `choose_paks_dir`, with unit tests for every case (scope `quick`).
