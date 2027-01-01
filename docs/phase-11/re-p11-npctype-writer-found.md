# P11 — +0xF14 (m_tNpcType) writer FOUND + corrected field mapping (Ghidra re-scan)

With more of the 12-23 binary analyzed, the actual writer is pinned.

## The writer: FUN_14583a9e0 = InitMonsterInfo (by SSid, from the client MonsterInfo record)
`FUN_14583a9e0` ends with the format string **"InitMonsterInfo not Found %d"**. It hashes the SSid (its int
arg) into the client monster table (`_DAT_14bfabb00`), gets the MonsterInfo record (`param_3`), and copies it
field-by-field into the NPC. The relevant stores:
```c
*(uint *)(npc + 0xF14) = (uint)*(byte *)(record + 0x32);   // m_tNpcType   <- record+0x32
*(uint *)(npc + 0xF24) = (uint)*(byte *)(record + 0x33);   // m_byFamilyType <- record+0x33
*(uint *)(npc + 0xF28) = (uint)*(byte *)(record + 0x34);
*(uint *)(npc + 0xF2C) = (uint)*(byte *)(record + 0x35);
```
Caller: FUN_1455927a0 (the InitMonsterInfo BlueprintCallable exec thunk; takes `int SSid`, out-struct). So
**+0xF14 is filled purely from the client MonsterInfo record byte +0x32, keyed by SSid** — no server field in
this path.

## Correction: +0xF14 (m_tNpcType) is NOT m_byFamilyType
The catalog (and my earlier note) said "+0xF14 <- m_byFamilyType @ NpcTable+0x33". The real layout in build
3794 is:
- **record+0x32 -> +0xF14 = `m_tNpcType`** (the isGuardTower discriminant; readers check 0xB/0xC/0xD (11/12/13)
  and **0x3E/0x3F (62/63)** — FUN_145845170 can-attack, FUN_1456c8830 target range).
- **record+0x33 -> +0xF24 = `m_byFamilyType`** (readers check **0xB4 (180)** — FUN_145845170 — and **0xFC (252)**,
  0xB9 (185) — FUN_145870bb0).
Proof they're distinct: monster-info `familyType` = {0, 9..33, 180, 252} — it contains 180 AND 252, which are
exactly the values the +0xF24 readers test. So **familyType = record+0x33 = +0xF24**, and the guard-tower byte
is the SEPARATE adjacent byte record+0x32 = +0xF14 = m_tNpcType. The peer's "SSid 100000 familyType = 23" is
the +0xF24 field, not the isGuardTower field.

## Why no SSid yields 62/63, and what the server must do
**No monster-info column holds 62 or 63** (checked every int column: familyType 0-33/180/252, npcRank 0/255,
npcTitle 0/3, etc.). So no SSid in our build-17 client table has m_tNpcType (record+0x32) = 62/63 — the
InitMonsterInfo path cannot make isGuardTower() true for any known SSid.
Therefore a guard tower's 62/63 must come from EITHER:
- (a) an official client MonsterInfo tower row (a tower SSid whose record+0x32 = 62/63) that our extract
  lacks — i.e. the official client table has tower entries we don't; or
- (b) a server override that writes +0xF14 directly after/instead of InitMonsterInfo — the `InitNpcClinet`
  network RPC (exec thunk FUN_145641600, params object/array/byte/int/int/int/byte -> impl vtable+0x1240).
  Its impl writing +0xF14 from a server byte param was NOT located statically (the 0xF14 store wasn't found
  by byte-search beyond InitMonsterInfo, and vtable+0x1240 needs the live class vtable to resolve — client
  closed). Deferred to a live session.

### Net for the server
The isGuardTower byte is **m_tNpcType = MonsterInfo record+0x32 (client field +0xF14)** — NOT familyType
(+0xF24). To make a tower read 62/63 either (a) spawn it with a SSid whose client MonsterInfo m_tNpcType =
62/63 (needs that row to exist in the client table — ours has none), or (b) override via the InitNpcClinet
RPC. Resolving which InitNpcClinet byte writes +0xF14 needs the live vtable+0x1240 (next client session).
Nation stays independent at +0x12a7; 62/63 = two tower kinds, not nation.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
