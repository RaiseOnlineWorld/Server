# `zendecode`: legacy copies of the client's cooked packages

`tools/ro-uexport/zendecode.py` turns a part of the client paks into legacy UE4 packages (`.uasset` + `.uexp`, `.ubulk`) under `<repo>/zendecoded/`. It is the port of the prototype's `scripts/zendecode_mmo.py` and `mirror_zendecoded.py` (`riseonlinepoc/docs/END-TO-END-PIPELINE-HANDOFF.md` stage 5, `riseonlinepoc/docs/zen-to-legacy-decode.md`).

Why: the client's cooked packages are Zen packages, whose names and imports live in their container, so a loose file cannot be read on its own. In a legacy copy, string literals are plain bytes: `rg -a "EAC token problem" zendecoded/` finds the package (most literals are in the `.uexp`). Logic (calls, branches, the keys of a Socket.IO request) needs the bytecode instead: `ro-uexport kismet` (`docs/tools/ro-uexport.md` section 12).

**`zendecoded/` is never committed.** It is a regenerable artifact of one client build (about 700 MB for `Content/MMO/`), git-ignored, and goes stale with every patch: run the tool again after each client update. No path of a private dump is used or written.

## 1. Requirements and configuration

- Python 3, no packages.
- [retoc](https://github.com/trumank/retoc) (`to-legacy`, with `oo2core_9_win64.dll` beside it) and [repak](https://github.com/trumank/repak) (`unpack`), installed outside the repository.

Four variables, read from the process environment first, then from the first `.env` found from the working directory upwards (as `ro-uexport`):

| Variable | Meaning |
|---|---|
| `RO_PAK_AES_KEY` | the pak AES key, `0x` + 64 hex digits (the variable of `ro-uexport`). **Secret** |
| `RO_CLIENT_PAKS_DIR` | the client pak directory |
| `RO_RETOC_EXE` | the path of `retoc.exe` |
| `RO_REPAK_EXE` | the path of `repak.exe` |

The key is never taken from the command line of this tool, never printed and never written to the report; an error names the variable, never its value. retoc takes the key only as an argument (`-a`), so it is passed to that one child process; the tool never prints that command line and removes the key from every retoc and repak message before it shows one.

## 2. Use

```
python tools/ro-uexport/zendecode.py                                  # Content/MMO/ -> <repo>/zendecoded/
python tools/ro-uexport/zendecode.py --filter Content/MMO/Blueprints/ --out <dir>
ro-uexport list --build 2026-12-17 --match "^RiseOnline/Content/MMO/" --out tmp/match/2026-12-17
python tools/ro-uexport/zendecode.py --expected tmp/match/2026-12-17/filelist.txt
```

| Option | Meaning |
|---|---|
| `--filter` | retoc's substring filter on the container file path, default `Content/MMO/`. A `/Game/...` package path matches nothing; a filter that extracts 0 packages stops the run |
| `--out` | output directory, default `<repo>/zendecoded/`. It must be new, empty or an earlier output (it holds `_zendecode_report.json`): an earlier output is deleted first, any other directory is refused |
| `--expected` | a `filelist.txt` of `ro-uexport list`: the report lists the `.uasset` paths under the filter that the output lacks |
| `--workdir` | the work directory, default `<repo>/tmp/zendecode-work/` (git-ignored); deleted at the end unless `--keep-workdir` |
| `--skip-convert` | mirror the `extracted/` tree of an existing work directory again, without retoc and repak (and without the configuration) |

Steps: `retoc -a <key> to-legacy -f <filter> <paks> <work>/legacy_P.pak`; `repak unpack -o <work>/extracted <work>/legacy_P.pak`; then every `.uasset` below `extracted/RiseOnline/` is copied with its `.uexp` and `.ubulk` to the same path below `--out` (`zendecoded/Content/MMO/Blueprints/...`). The prototype mirrored only the packages of a local partial unpack into two trees (`Content/MMO` and `MMO`); this tool mirrors everything retoc gives, in one tree.

## 3. Report `_zendecode_report.json`

`tool`, `filter`, `uassets`, `uexp`, `ubulk`, `notLegacyMagic` (copied `.uasset` files that do not start with `C1 83 2A 9E`), `withoutUexp`, and with `--expected` the `missing` paths. Paths are relative; nothing in it names the machine or the key.

`missing` explains itself: retoc cannot parse the header of some patch containers ("Failed to parse ContainerHeader ... failed to fill whole buffer", 6 containers and 210 packages on 2026-12-06) and leaves their packages out; its warning lines are not shown. Read those packages with `ro-uexport export --match` or `ro-uexport kismet --match` instead. The prototype ran that fallback itself; here it is a separate command, because the exporter needs its .NET build.

The handoff notes that the key opens the 17.0.1 paks through CUE4Parse but not through retoc. If retoc fails, the run stops with retoc's message (the key removed) and `ro-uexport` stays the way to read those packages.

## 4. Tests

`python -m unittest discover -s tools/ro-uexport -p 'test_*.py'` (no client, no retoc, a made-up key): the `.env` reader and the precedence of the environment, a missing variable named, a malformed key refused without showing it, the key removed from messages in any case, retoc's totals, the command as an argument list, the mirror with its side files and magic check, an unrelated output directory never deleted, an earlier output replaced, the missing list, and a `--skip-convert` run end to end.
