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

Build 2026-12-17: 87 tables. The deciphered file is byte-identical to the RE peer's (`C:/riseonlinepoc/data/sqlite-extracted/pakchunk0-game.decrypted.sqlite`); the full test `the_client_database_deciphers_as_the_peers_tool_does` checks this with the key from `.env`.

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
