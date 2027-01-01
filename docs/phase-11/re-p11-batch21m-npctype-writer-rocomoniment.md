# P11 / BATCH21-M follow-ups — (1) m_tNpcType/+0xF14 source, (2) RocoMoniment_Base_C net cache

## (1) What fills +0xF14 (m_byFamilyType / the isGuardTower discriminant), and how a tower gets 62/63
Chain (catalog login.toml line 394 + verified here):
- `+0xF14` (offset 3860) = **`m_byFamilyType`**; the normal fill is **`NpcTable+0x33` keyed by the spawn
  SSid** (catalog cites writers 0x145797F29 / 0x1457BEF9A — those addresses are from build dev17; in the
  12-23 binary 0x145797F29 lands in the fishing widget, so the addresses are stale, but the semantics hold).
- `isGuardTower()` = (`+0xF14 == 62 || == 63`); the family-180 hostility check (FUN_1457A2000) compares
  `+0xF14 == 0xB4 (180)` — same field.
- **The client NpcTable cannot produce 62 or 63.** monster-info has a `familyType` column; its full distinct
  value set is **{0, 9..33, 180, 252}** — **no 62, no 63**. SSid 100000 (the level tower placeholder
  AICharacter_ChildKule_C) has familyType 23. So no SSid, looked up in the client table, yields 62/63.

**Conclusion:** a guard tower's `+0xF14 = 62/63` is **not table-derivable** — the server must put it into the
spawn record directly. The npc-init RPC is **`InitNpcClinet`**; I decompiled its exec thunk (Func 0x145641600):
it unpacks params in order **(object/struct, array, byte, int, int, int, byte)** and calls the impl at
vtable+0x1240. `m_byFamilyType` is a BYTE, so it is one of the two byte params (the 3rd or the 7th arg) — the
server sends the family/type byte there, and for towers it must be **62 or 63**. (Pinning which of the two
byte params writes +0xF14 needs the impl at vtable+0x1240 — a further native hop; offered.)

**Actionable for the server:** do NOT expect 62/63 from a NpcTable familyType (the client table tops out at
33, plus 180/252). Send the family/type byte = 62 or 63 in the tower's npc spawn record (the InitNpcClinet
byte param / your TCP npc-entry record's family field). That is what makes the client's isGuardTower() true.

## (2) RocoMoniment_Base_C (Nation Crystal 65001) replicated layout / net cache
Exported the class (cue4parse). **Super = BP_NPC_Base_C.** **NumReplicatedProperties = 0** — it adds NO own
replicated properties. Its own ChildProperties are all non-Net config (verified PropertyFlags):
| name | C++ type | flags | replicated? |
|---|---|---|---|
| Sphere | ObjectProperty | BlueprintVisible \| InstancedReference | no |
| MonimentType | EnumProperty | Edit \| BlueprintVisible \| ExposeOnSpawn | no |
| ItemID | IntProperty | Edit \| BlueprintVisible \| ExposeOnSpawn | no |
| GiveRadius | DoubleProperty | Edit \| BlueprintVisible \| ExposeOnSpawn | no |
| Maxgive | ByteProperty | Edit \| BlueprintVisible \| ExposeOnSpawn | no |
| maxRegTime_0 | DoubleProperty | Edit \| BlueprintVisible \| ExposeOnSpawn | no |
| BossPointLocationArray | ArrayProperty | Edit \| BlueprintVisible \| ExposeOnSpawn | no |
(plus UberGraphFrame, Transient.) None carry CPF_Net — they are editor/spawn-config, not replicated.

**So RocoMoniment_Base_C's net cache = exactly BP_NPC_Base_C's** (no own handles added, unlike BP_PortalGate_C
which adds MeteorLocation at handle 72). Its RepLayout checksum = BP_NPC_Base_C's checksum unchanged. When our
65001 opens as RocoMoniment_Base_C it replicates the inherited BP_NPC_Base_C set only (handles 0..71); nothing
extra to send. (The MonimentType/ItemID/GiveRadius/Maxgive/maxRegTime_0/BossPointLocationArray are set on the
server at spawn via ExposeOnSpawn, not replicated per-tick.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
