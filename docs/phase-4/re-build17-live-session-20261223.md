# Build 17.0.0 live session — shim verify, DB scan, full-memory dump method (2026-12-23)

Live session on the 17.0.0 client (the 2026-12-17 Shipping exe, `RiseOnline-Win64-Shipping.exe`, image_base 0x140000000, UE 5.8, pe_hash 30C4855313F42000) with UE5Dumper injected. No IPs/credentials in this doc (RE record only).

## 1. Shim 17.0.0 port — LIVE-VERIFIED (not just static)
The client-side local-server redirect (eos-shim v2.58, `offsets_build17.h`) was confirmed against the running 2026-12-17 client by walking the live pointer chain:
- `read_status`: GEngine `0x14C3A96A8`, GNames `0x14C269880`, GObjects `0x14C31BBD0`, GWorld `0x14C3A65B8` — identical to the values derived from the 2026-11-24 SDK dump. **The 2026-11-24 and 2026-12-17 builds share the same global layout**, so the shim offsets are valid across both.
- GEngine slot `0x14C3A96A8` → deref → UEngine `0x7FF2…` → `+0x13D8` (5080) → GameInstance (live MMOInstance_C) — the deref matched the object address `read_search_objects` returned for the live MMOInstance_C, confirming **UEngine→GameInstance = +5080** on 17.
- GameInstance `+0x5928` → HostName FString {Data, Num=23, Max=40} → decoded to the redirect target URL (22 chars). **HostName offset 0x5928 (22824) confirmed**, and the deterministic source-patch (not just the blind-scan backup) is what's active. Login reaching the zone proves the redirect worked end-to-end.

Net: `offsets_build17.h` is validated against the actual running client. Only GEngine slot RVA and HostName moved 16→17; Engine.GameInstance +5080 and the 4 socket URLs are unchanged.

## 2. Anti-cheat full-memory dump: handle-rights finding (REUSABLE)
Taking a full-memory dump of this client is blocked by the obvious tools but works with the right handle rights:
- **FAILS (0-byte file):** `rundll32 comsvcs.dll,MiniDump <pid> <file> full` and Task Manager → "Create dump file". These open the target with `PROCESS_ALL_ACCESS`; the client's own anti-cheat (the game EXE is the AC — see anti-cheat surface notes) **strips the handle rights** via a kernel callback, so `MiniDumpWriteDump` gets a reduced handle and writes nothing.
- **WORKS:** open the process with the MINIMAL rights the AC leaves intact — `PROCESS_VM_READ | PROCESS_QUERY_INFORMATION` — then call `MiniDumpWriteDump(MiniDumpWithFullMemory|…)`. This is the same right-set our read-only RPM SQLite scan uses successfully, and it produces a standard `MiniDumpWithFullMemory` .dmp that `ro-ramtables` can read.
- Tool: **`scripts/minidump_full.py <pid> <outfile>`** (ctypes; 64-bit-safe HANDLE restypes — the default `c_int` truncates handles and silently yields an invalid handle). Read-only w.r.t. the target (no writes, no injection). Non-elevated works (same-user process), elevation not required.
- Observed write rate ≈ 1 GB/s; the ~8–12 GB in-zone dump completes in seconds.

This supersedes the "use Task Manager / comsvcs" step in level-data-17.0.0.md §4 for this client — those produce 0 bytes here.

## 3. Database PAK — all rows are in it, but the cipher is uncracked
- `Content/Database/pakchunk0-game.pak` = **8.52 MB**. The reconstructed decrypted DB is 8.51 MB → the PAK is essentially the whole client SQLite database with negligible PAK overhead.
- So **every table's every row** (ITEM*, MAGIC*, QUEST_MANAGER, plus the server-side-logic tables ZONE_BONUS / RATE_INFO_* / GATHERING_* / RANK_REWARDS) is present in this 8.52 MB file — encrypted. A cracked cipher would yield all ~110 tables in one clean 8.5 MB file.
- The cipher is NOT cracked (non-UE custom cipher; SQLite3UE4Plugin decrypts pages on demand into cache). A whole-file offline decrypt has no working path; RAM-based recovery exists precisely because of this. The RAM-stitched `pakunpack-db/pakchunk0-game.merged2.sqlite` opens as "database disk image is malformed" (torn pages + guard pages).
- The server does NOT read this PAK and nothing decrypts it on our side (the PAK key is never written to disk) — so there is no decrypted DB file to hand over. The server's content comes from client memory dumps via `ro-ramtables`.

## 4. Live SQLite page-cache scan (client pid, read-only RPM)
`scripts/scan_sqlite_signatures_live.py <pid>` over the live client recovered the full game-DB schema — **110 sqlite_master entries** (authoritative `sqlite_master_game_db.sql`), 226 game-DB pages cached — and rows for the tables the client had queried this session (e.g. SET_ITEM/SET_ITEMEXTRA ≈ 433 KB of rows, several ITEMEXT_*). Outputs under `data/sqlite-extracted/` (+ `signature_scan/`).
- **Server-side-logic tables are schema-only in the page cache** (rows:0, leaf pages never decrypted because the client never queries them): ZONE_BONUS, RATE_INFO_* (5), GATHERING_* (3), RANK_REWARDS. A page-cache scan showing rows:0 does **not** mean the rows are absent from the process — 7 of these tables are held in the client's OWN containers (not the SQLite cache) and are read by `ro-ramtables` from a full process dump (the 2026-12-04 dumps held them this way). The other 3 (ZONE_BONUS, GATHERING_TOOLBONUS, RATE_INFO_UPGRADE) have no client loader → server-owned rows.
- Browsing in-game panels (bag/skills/quests/market) loads more client-queried tables into the cache; re-scan + `merge_sqlite_snapshots_v2.py` gives a fuller client-side DB.

## 5. The C1 snapshot dump (what this session captures)
Per level-data-17.0.0.md §4, the 17.0.0 content snapshot needs a full in-zone process dump (dump 2) → `ro-ramtables` reads every table the 2026-12-04 dumps held (ITEMBASE, ITEMEXT_*, SET_ITEM(EXTRA), MAGIC*, shop/level tables, QUEST_MANAGER, drop pools, premium, RATE_INFO_*, GATHERING_*, RANK_REWARDS, new FISH_*) in one pass, giving the 17.0.0 values. The dump is taken with `scripts/minidump_full.py` (§2). **Write dumps to `C:\rizeonline-private\dumps\` (or `C:\riseonlinepoc\dumps\`), NEVER below `C:\rizeonline`** — `data/builds` is a git-tracked folder linked into every worktree, so a dump written there risks being committed and it holds the session's login data. (The 2026-12-23 dump was first written to `data/builds` and had to be moved out to `C:\rizeonline-private\dumps\dump2-inzone-official-17.0.0-pid18488.dmp`.) The ro-ramtables import afterward is server-side work.
