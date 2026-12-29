# P6-C11 + P8-T1-3 — live-reflection results (2026-12-26)

Resolved as far as live reflection allows (live client, build 3794); the native writers/readers remain
for the `.text` disassembly.

## P6-C11 — PazarBackupDb (+0xC50) consumer found; writer is native
- `PazarBackupDb` is confirmed at **offset 3152 = 0xC50** on `PlayerControllerNative`, an `ArrayProperty` of
  `InventorySlotInfo` (matches the peer's +0xC50; 0x31 writes only `BagsListDb` +0xC40).
- `read_property_xrefs` over all 53,812 BP functions found exactly **one** reference:
  **`MMOPlayerController_C::LoadPlayerData`** — kind `instance`, **write_count 0** (it READS the array, does
  not write it). No Blueprint writes `PazarBackupDb`.
- So: the array is **consumed at player-data load** (`LoadPlayerData`), and since no BP writes it, the
  **writer is native** — i.e. an s2c handler (a 0x31 sibling) fills it, as the peer suspected. That it is
  read by `LoadPlayerData` (login-time player load) is consistent with it being the player's offline market
  stall / backup items restored at login. The exact native writer + whether the source is the offline stall
  vs the market box is a backward-xref → disassembly set.

## P8-T1-3 — RESOLVED (2026-12-27): the client does not consume either setting → server-authoritative
`read_search_properties` for `IsResetPosition` and `IsAlwaysSpawnTown` returns 0 results across all 3,731
classes / 268k objects — not UPROPERTYs, raw native/data-table fields (map-settings columns:
`IsResetPosition` false only in L_ClanDungeon/L_Dorion; `IsAlwaysSpawnTown` true only in L_RiseOfChampions).

With the analysis complete, the backward xrefs settle where they are read **in the client**:
- **`IsAlwaysSpawnTown` is also a console variable `zone.IsAlwaysSpawnTown`** (default false), registered by
  `FUN_14121c480` (backing byte `0x14C67CCC1`, FAutoConsoleObject `0x14C67B0E8`). Its xrefs are **only CVar
  machinery, no gameplay reader**: the backing byte `0x14C67CCC1` has a single [DATA] ref (the registration);
  the object `0x14C67B0E8` has the registration + a sink callback `FUN_148f7cd70` (deferred console-object
  registration — sets the vftable and calls `RegisterConsoleObject`, not a value read); the name string
  `0x14A0A3FF0` has only the registration (so no runtime `FindConsoleVariable("zone.IsAlwaysSpawnTown")`
  lookup elsewhere either).
- **`IsResetPosition`** — the name string `0x149F310A8` has **zero references** of any kind.

So **neither setting is read by client gameplay code**. The client registers the CVar but never branches on
it, and the `IsResetPosition` field is unreferenced. Therefore the respawn/entry **position decision is
server-authoritative** — the server evaluates these map-settings columns (and the `zone.*` CVar, which is a
zone/server knob) and sends the client the spawn position; the client simply applies it. There is no
client-side native entry/revive gate to read. Row CLOSED (client side fully accounted; the logic is
server-side, consistent with [[re-p9-029-executeskill-12-23-anchor]]'s server-authoritative pattern).
