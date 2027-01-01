# P11-045 — saved-magic push consumer + recast calls; the entry/array shape (2026-12-31)

(was P9-167; G-P3-110, R-PROTO-1.) Static, client offline. Build 17.0.x / exe 3794. Sources: SDK header,
catalog `udp/rpcs/social_system_component_c.toml`, re-combat-records RE8-22, `re-reloadmagic-loadskillmain.md`.
Image-relative addresses + struct offsets only; no player data, no keys.

## The question
The client keeps its "saved magic" set as entries `{magicId @0, endTime @8 (i64)}`. Find the BP/native consumer
of the saved-magic push and of the recast calls, and settle the entry/array shape.

## Two shapes — login-persistence vs runtime map (both consistent)

### A. Login-persistence half — **client-readable, settled from the SDK**
`MMOPlayerState_C` (`: NativePlayerState`) holds the `DbLoad*` staging block the client loads from its own local
SQLite DB at login (same family as `DbLoadInventory`, `DbLoadEquip`, `DbLoadSkillShortCut`, `DbLoadPazar`):

```
TMap<int32_t, struct DateTime> DbLoadSavedMagic;   // offset 0x0558 (0x0050) MapProperty
```

So the saved set, as the client expects it from persistence, is a **map `magicId:i32 → DateTime`**, where UE
`FDateTime` is an **int64 ticks** value (`struct DateTime` = 0x0008, 100-ns ticks since year 1). ⇒ key = magic id
(i32), value = absolute expiry time (i64 ticks). This is the "DbLoad" pattern: it is populated from the **client's
own local DB**, not pushed by the server (cf. `ReloadMagicClinet` → `LoadSkillMain()` re-reads the local SQLite,
`re-reloadmagic-loadskillmain.md`).

### B. Runtime half — the native per-player saved map (matches the task's `{magicId@0, endTime@8}`)
Native `RecastSavedMagic → FUN_1457A9DE0` iterates the saved map at **`MMO_Native_Player + 0x1910`**, with
**0x18-byte (24-byte) entries**:

| entry offset | field | type |
|---|---|---|
| +0x00 | `magicId` | u32 |
| +0x08 | `expiry` (endTime) | i64 (DateTime ticks) |
| (+0x10..+0x17) | map-bucket padding/hash tail (TMap internal) | — |

The 24-byte stride is the UE `TMap<int32,DateTime>` element pair (key i32 + 4 pad + value i64 = 16) plus the map's
per-element hash/next slot — i.e. the **runtime image of the same `magicId→DateTime` map** as A. The task's
"`{magicId @0, endTime @8 (i64)}`" is exactly the key/value within each entry.

## Consumer of the saved-magic push
There is **no server→client RPC that pushes a saved-magic list** (no `SetSavedMagic`/`SaveMagicClinet` UFunction in
the SDK or catalog). The client obtains its saved set the two ways above: (A) loaded from its **own local SQLite**
into `DbLoadSavedMagic` at login, and (B) kept at runtime in the native map at `+0x1910` (written by the native
`SetSavedMagic` helper when a MAGIC_TYPE4 buff is applied/saved). The server's role at login is to **re-apply** the
buffs (K158 replays each saved item buff with its time-left in **s2c 0x23 magic_type4_damage**), not to ship a list.

## The recast calls — consumer + shape
- **`SocialSystemComponent_C.Server_RecastSavedMagic(strPlayerName:fstring, BuffType:i32)`** (c2s, native thunk
  `0x1455EC390`, flags `0x4220CC0` NetReliable|NetServer). `strPlayerName` = own char name (logged length-only,
  K125); `BuffType` = the MAGIC_TYPE4 `BuffType` to re-apply. **`BuffType==0` = recast ALL saved magic + recompute
  derived stats**; `BuffType ∈ {1, 0xD6}` also re-runs `ComputeMaxHP/MP`. The call carries **NO time** — each entry's
  end-time rides the saved-magic entry (entry+8 i64).
- **Native re-apply:** `RecastSavedMagic → FUN_1457A9DE0` walks the `+0x1910` map, **skips `magicId==0` and expired
  entries**, filters by the `g_MAGIC_TYPE4_TMap` + grade `'d'` + the requested `BuffType`, and re-applies each via
  `ScheduleSkillApplyTask` (the MAGIC_TYPE4 apply path — stubbed server-side, so on the client the re-applied buff is
  icon + remaining-duration only).

## Verdict
**Settled (client-readable half).** The entry/array shape is fixed from the SDK + native: a map **`magicId:i32 →
DateTime(i64 ticks)`** (`DbLoadSavedMagic` @ `MMOPlayerState_C+0x558`; runtime `MMO_Native_Player+0x1910`,
0x18-byte entries `magicId@0 u32`, `expiry@8 i64`). The recast consumer is **`Server_RecastSavedMagic(name,
BuffType)`** with `BuffType==0 = all`, re-apply native `FUN_1457A9DE0`. There is **no server push of a saved list**;
the client loads from its own DB and the server re-applies buffs via 0x23.

**Needs recording (server-choice only):** whether the OFFICIAL server sends/answers `Server_RecastSavedMagic` at
login, and with which `BuffType` values (never captured; a player-name param reads like an operator/GM command, not
the normal login path — G-P3-110). That is the server's behaviour, not a client shape.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
