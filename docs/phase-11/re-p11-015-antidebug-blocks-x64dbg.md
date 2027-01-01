# The breakpoint tier is blocked by client anti-debug (0xDEADC0DE) — both live and unpacked exe (2026-12-29)

The zone-opcode breakpoint tier (P11-013/014/015/016) needs a read-only HW breakpoint on the live recv
dispatch. **Both the live client and the Dec-23 *unpacked* standalone exe self-terminate under x64dbg**, so
the tier cannot run with x64dbg alone.

## Evidence (x64dbg debug-event log, this session)
Launched `RiseOnline-Win64-Shipping-2026-12-23_unpacked_crcABCF.exe` directly under x64dbg (no launcher),
base `0x140000000`, **no ASLR slide** (Ghidra addresses map 1:1). Deleted the default TLS/entry breakpoints
and resumed. ~27 s later:
- `load_dll ntdll.dll @ 0x0D7C0000` then `unload_dll` — i.e. the client **manually maps a fresh copy of
  ntdll** (a known anti-debug/anti-hook move: call `NtQueryInformationProcess(ProcessDebugPort /
  ProcessDebugObjectHandle)` through the clean copy, bypassing any user-mode hooks, to read the true debug
  state).
- Immediately after: `exit_thread … exit_code 3735929054` (×3) then `exit_process exit_code 3735929054`.
  **3735929054 = 0xDEADC0DE** — a deliberate anti-debug self-kill sentinel.

The earlier live-client attach behaved the same (attached+paused on one poll, gone the next). So the anti-debug
is in the client's OWN code (matches the `[[anticheat-surface]]` note: the game EXE is the anti-cheat —
`IsDebuggerPresent`, process/handle scans, CRC `CheckForCheats → close`), and the Themida *unpack* does NOT
remove it.

## Why PEB-patching won't fix it
0xDEADC0DE fires off a `ProcessDebugPort`/`ProcessDebugObjectHandle` query made through a freshly-mapped clean
ntdll. That is a kernel-backed query, not a PEB flag, and the clean ntdll defeats user-mode hooks — so patching
`PEB.BeingDebugged`/`NtGlobalFlag`, or hooking the loaded ntdll, is insufficient.

## What it would take (future session, separate effort)
- **ScyllaHide** (x64dbg anti-anti-debug plugin) with `ProcessDebugFlags`/`ProcessDebugObjectHandle`/
  `ProcessDebugPort` hiding **plus** defeating the manually-mapped-ntdll re-read (ScyllaHide's "remove debug
  privileges"/advanced options, or a kernel-mode hide). Not confirmed installed with this x64dbg.
- Or the project's **emulator/lifter** path (`[[dump-exe-emulator-state]]`, `[[dec23-unpacker-findings]]`) to
  run the recv dispatch without a real debugger.
- Or a **network/MITM capture** of a full fresh zone login (the catalog's `capture_tally`/`walk-tcp` route)
  to recover the 0x8f/0x3f/0x81 record bytes without touching the client — this does not need a debugger at all
  and is likely the lowest-risk way to finish P11-013/014/016 (field layouts), though it still won't name the
  handler functions (P11-015's opcode→handler) the way a breakpoint would.

## Status of the P11 opcode rows
- P11-015 static route: done as far as static allows — the GameManager named-command registry was found
  (`[[re-p11-015-gamemanager-command-registry]]`, 666873391); the binary zone-opcode dispatch is runtime/
  virtualised and not statically pinnable (K385, `[[re-reb2-row1-opcode-table-false-positive]]`).
- P11-013/014/016 (0x8f/0x3f/0x81 layouts) + the opcode→handler map: **blocked on the anti-debug above**;
  best next route is a fresh-login zone capture, or ScyllaHide/emulator for a breakpoint.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
