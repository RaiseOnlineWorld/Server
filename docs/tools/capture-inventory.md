# tools/capture-inventory

Checks a recording of the official server for messages that the catalog and the implementation matrix do not know. Run it on every new recording before anything else is read from it.

```
python tools/capture-inventory/capture_tally.py <recording> <tally.json> [--build 2026-12-17]
python tools/capture-inventory/compare_catalog.py <tally.json> [--strict] [--reopen]
python -m unittest discover -s tools/capture-inventory
```

The first command makes the one pass over the recording; the second one compares and can be repeated after every change of the catalog. The readers are those of `tools/drop-tables` (`--readers` names another folder), the field indexes those of `catalog/builds/<build>/udp/rpcs.toml` (`--catalog`). On the work PC a pass goes through `capture-lock.sh`.

| Section | Content | What to do |
|---|---|---|
| A | Opcode, sub-opcode, control message, call index or enum number that the catalog does not have | Find the name; until then an `[[unnamed]]` entry in `catalog/implementation-matrix.toml`. `--strict` fails while a row is not entered |
| B | Known, `impl` is `none` or `stub`, now seen | The recording is evidence for the task that owns the row |
| C | The source text says "never captured" | Add `recorded on <date>` with count and size to `source` |
| D | The layout does not read every message, or the type is not resolved | Work for the build layer or the catalog |
| E | Actor classes without a record, blocks that were not read, other TCP connections | Look for new classes |
| F | Marked `never_sent` or listed as a `refusal`, yet in the recording in the record's own direction (a call seen only the other way stays a D row); each row names the mark with its decision, the count and the recording | A recording reopens the row (K370 (1), K398 (1)): `--reopen` does it in the catalog by itself: the mark goes, `impl` becomes `none`, a row of a closed phase moves to the phase after `closed_phase`, and `source` names the recording; then `ro-codegen generate` |

Limits: only the first message of a control bunch is counted; lists replicated as properties are not read; TLS connections (chat 8444, clan 2097) show their size only. A build layer entry without a handle (`absent = true`, as in the 2026-12-04 layer) is left out of the handle table and counted in `udp_layer_fields_without_handle`; a tape that sends it is listed in E as not read. The tally holds counts, sizes, times and small numbers, no text, id or address (R-SEC-1).

## What the scripts need

`ro-codegen` and the matrix need only `catalog/`. The Python scripts also need the parts below; without them they stop and name the missing part. Until the branches are merged, give the paths of a worktree that has them.

| Part | Comes with | Needed by | Other place |
|---|---|---|---|
| `tools/drop-tables` (recording readers) | `phase-8/t28a-evidence` | `capture_tally.py` | `--readers` |
| `catalog/builds/2026-12-17` (build layer) | `phase-4/build-17-login` | all three | `--catalog` (`mark_verified.py`: `--matrix` names the folder to write to) |
| `tools/build-layer` | `phase-4/build-17-login` | `mark_verified.py --exports` | `--layers` |

## The client version of a row (K254, K256)

Every row of the [matrix](../protocol/implementation-matrix.md) shows on which client version it was checked. The current version stands in one place, `[current]` of `catalog/implementation-matrix.toml`. The proofs are in `catalog/verified-on.toml`; `mark_verified.py` writes that file, nobody edits it by hand, and the marks of older versions stay.

| In the matrix | Meaning | Needs a trial |
|---|---|---|
| `verified (17.0.0)` | Tried on 17.0.0, or verified on the previous version and unchanged since | no |
| `layout checked (17.0.0)` | The layout holds on 17.0.0. The record was not verified before, or the catalog status behind it says that its meaning is `guessed` or only `observed` | yes |
| `to check again (17.0.0)` | Nothing shows yet that it holds on 17.0.0 | yes |
| `not in 17.0.0` | The client's packages no longer have the call | no |

A trial is a recording of the official server or a test in the game. The marks:

- `recording`: every message of the record in an official recording reads to its last bit, and at least one of them carried something. A call whose index the build layer only derived does not count.
  K398 (3) adds one more source for the six official sessions of 2026-12-22 to 2026-12-26 (`official-drop-all-MERGED`, `official-20261225-180854`, `official-drops-20261225-185119`, `official-drops-20261225-192028`, `official-session-20261226-021003`, `official-session-cont-20261226-024001`): a record any of their tallies names in its own direction counts as tried, whether its layout reads every message or not, and although the sessions of 2026-12-25 and 2026-12-26 ran client 17.0.1 (build 2026-12-23) while the matrix stays on 17.0.0 (K321). `mark_verified.py --seen <tally.json> ...` writes these `recording` marks; their evidence begins with `K398 (3)`. A later recording goes through `--tally`. Run on 2026-12-29 (P11-033): 233 `recording` marks, 62 rows out of `to check again` (882 to 820).
- `test`: data or a client of that version in a test. No script writes it yet.
- `unchanged`: verified on the previous version, and the new packages declare the call with the same direction and the same parameters, all of engine types. A call with a struct or an enum of the game is left out, because those can change without the call changing. This reaches Blueprint calls only. Not compared: the function bodies, because the packages of 2026-12-04 are not on this PC.
- `client_files`: the same comparison for a call that was not verified before.
- `removed`: gone from the packages.

A message that reads does not prove a guessed meaning. When a trial shows the meaning, set the catalog `status` of the record to `verified`; the row then follows by itself. HTTP and Socket.IO rows cannot be proven by a recording (TLS).

## At every new patch

1. Under `[current]`, move `version` and `build` to `previous_version` and `previous_build` and enter the new ones. All rows are then "to check again".
2. Make the build layer of the new build (`tools/build-layer`): `catalog/builds/<build>/` and `tools/build-layer/<build>.toml`.
3. Export the new packages and record a session on the official server.
4. Run, in this order:

   ```
   python tools/capture-inventory/capture_tally.py <recording> <tally.json> --build <build>
   python tools/capture-inventory/compare_catalog.py <tally.json> --strict --reopen
   python tools/capture-inventory/mark_verified.py --tally <tally.json> --exports <classes.jsonl>
   cargo run -p ro-codegen -- generate --build <served build>
   ```

   `compare_catalog.py` names what is new or no longer reads, `mark_verified.py` prints `DIFFERS` for every call whose declaration changed. Both are the work list of the patch.
5. `python tools/capture-inventory/mark_verified.py --open [--phase N]` lists the rows that need a trial. Each later recording is step 4 again without `--exports`; its marks are added.

A mark stays when a record is changed in the catalog afterwards. To check such a record again, delete `catalog/verified-on.toml` and run step 4 with the tallies of all recordings of the current version (`--tally a.json b.json`); marks of older versions come back from git.
