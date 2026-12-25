# Phase-9 live batch 7 (char services) + blocked-row settle conditions (2026-12-24)

Still in-world (our dev server, client 17.0.0, DLL build 3794, pid 2216). Passive reads. No player data.

## P9-100 (B11) — character-service request RPCs (fields each window sends)
All on `SocialSystemNativeComponet`; each request carries only the target value (the window's limits are
widget + server validation, not in the request):
- **`Server_CharacterNameChangeRequest`** (code 0x145648410): **FString** (the new name) → `vtable+0x718`.
- **`Server_CharacterNationChangeRequest`** (0x1456484F0, batch 4): **u8** (target `Nation`) → `vtable+0x708`.
- **`Server_CharacterRaceChangeRequest`** (code 0x145648570): **u8** (target `ClassRace`) → `vtable+0x6e8`.
- **`Server_CharacterJobChangeRequest`** (code 0x145648390): **u8** (target `EPlayerClass`) → `vtable+0x6f8`.
⇒ B11 answered: the name window sends an FString; nation/race/class windows each send a single target byte.
The **limits** (name length, which race/class/nation a transfer allows) are **client-widget validation +
server re-check** — not fields of the request RPC (so a window "field" = its one target value; the "limit"
is the widget's input constraint). The appearance keep/reset on nation/race is server-side (P9-071).

## Blocked rows — exact settle condition each (per peer request)
- **P9-089 (K278 GM trial)** — **needs a GM trial on our server** (not write_invoke: several of the nine are
  pawn-movement/rotation and are not approved to trigger). The nine never-sent calls to exercise with GM
  authority and observe: `PlayerMultiSetRotation`, `multiCastSetMovementMode`, `DebugDrawCinet`,
  `RootMotionDebugClientPrintOnScreen`, `SkillRangeDebugClient`, `ahmedtest`, `bpf__MultiCast__pf`,
  `bpf__runOnOwnerClinet__pf`, `OnServerStartedVisualLogger`. Static P9-067 already proved them all
  UNRELIABLE / engine-stock; the trial only confirms each is a no-op/visual in shipping. **Settle: a GM
  session that triggers each and notes the client reaction.**
- **P9-109 (T10 — the five 17.0.0 requests)** — **settle: a capture of one login/handshake on our server**
  (the five client requests are the login-flow HTTP/socket calls; a single recorded login lists them). The
  smaller static target is the login HTTP client (the five request URLs), but the capture is the direct
  settle.
- **P9-114 (G-P2-18 remote-pawn mana replication)** — the capture evidence already shows **no remote-pawn
  open carries `mana`** (49/49 + 2/2), i.e. mana is owner-only. **Settle (smaller static target than the
  whole-program xref): decompile `MMO_Native_Player::GetLifetimeReplicatedProps`** (the
  `DOREPLIFETIME_CONDITION` list) to read each prop's `ELifetimeCondition` — expected `COND_OwnerOnly` for
  mana — found via the class vtable's GetLifetimeReplicatedProps slot, not a program-wide search.
- **P9-048 (MonsterDefBonusPercent in the damage body)** — **settle: a focused decompile of the two damage
  impls `GetMagicDamage` (FUN_14581c7b0) / `GetACDamage` (FUN_145816dd0)** and read the target-is-monster
  branch (`param_3[0x1e2] != 0`) for the def-bonus term. (The whole-program instruction xref for the offset
  times out — the right target is the known damage-function body, read within the function, not program-wide.)
- **P9-083 (buff-held damage inputs +0x14D4/+0x14D8/+0x14E4 writers)** — **settle: decompile the type-4
  buff-apply path** (the `Client_UpdateSkillType4` / buff-apply body that sets these player-pawn offsets on
  buff application), i.e. a write-xref **restricted to the buff-apply function**, not the whole program
  (which times out); or a capture of a buff apply that sets them. The damage body only *reads* +0x14D4/8/E4;
  the writers are in the buff apply.

## Game lifecycle note
The user's most recent direct instruction was **"kapatma oyunu" (do not close the game)**; this supersedes
the earlier "close when the list is done" relayed via the peer. So the client is **left running** for the
user to close — I am not closing it.

---
Rows ticked: P9-100 (B11, full). P9-089/109/114/048/083 marked blocked with the exact settle condition each.
Evidence: live `read_function_code` on pid 2216 (build 3794) + Ghidra decompile. Game data only; no player
or character name/id, no network addresses, no keys.
