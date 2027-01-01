# Sweep — P11-019 stats preset path, EGameLevelNameGroup room-name source, live tax values

**Build:** 2026-12-23 / client 3794 (local dev). **Method:** BP kismet + live dumper (before the
client was closed) + verified enum. Read-only.

## P11-019 — stats preset: socket path vs `AllStatPointPreset` RPC

The stat-point preset save/load/delete uses the **same `character-shortcuts` clan-socket path** as
the skill bar (RE-3.1), not a separate RPC for the I/O. Widget `SaveLoadProfil_C` /
`SaveLoadInfo_C`:

- `FuncShortcustDataEmit` → `Emit("character-shortcuts", {action, type:"save", self, **stats**:…})`
  — the `stats` key carries the preset's stat allocation.
- `FuncShorcutsLoadsEmit` → `Emit("character-shortcuts", {action, type:"load"/…, self, **loads**})`.
- `Delete` → `Emit("character-shortcuts", {action, type:"delete", self, slot})`.
- The apply/preview side reads `MMO_Native_Player:getStatRedistributionCost` ("Load Preset",
  `Slot_Number`) — i.e. the cost to redistribute when a preset is applied.

**Answer:** the preset **storage** (save/load/delete) rides `character-shortcuts` only — the client
does **not** use a second socket event for it. `AllStatPointPreset` (the UE RPC) is **not called by
this preset widget**; the actual point redistribution when applying a loaded preset is the normal
stat-commit path gated by `getStatRedistributionCost`. So: **one path for preset I/O**
(`character-shortcuts`); applying a loaded preset then goes through the ordinary stat-allocation
commit (where `AllStatPointPreset`/the stat RPC lives), not a duplicate socket emit. If the server
build already handles `character-shortcuts` with `type/stats/loads/slot`, that covers the preset I/O;
keep the stat-redistribution cost/commit on the existing stat path.

## EGameLevelNameGroup — the room-name-group source

Verified enum (`catalog/enums/rise/npc_world.toml`): **`EGameLevelNameGroup::LandOfDespair = 47`**
(e.g. value 65 for another room per the earlier sweep). This confirms **EGameLevelNameGroup is the
room-name-group source** the sweep asked about — the room/level name group is keyed by this enum
(LandOfDespair = 47), not by a free string.

## Live tax values (SocialGameState_C, read before client close)

- `GameShopTax` = **2.0** (float) — the NPC-shop tax figure the window/display path uses (the buy
  *check* IsBuyingSucces ignores it; see G-P3-55/fw2 commit).
- `GameAHTax` = **[3,3,3,3,3,0,3,3,3,3]** — the Auction-House tax (the "always 3" the sweep noted;
  one entry 0).
- `KingSystemInfo` = all-zero live (no king elected this session → kingdom `TaxValue` 0 now; forum
  range 0–3, king-set). `CDWOptions.MinTaxPercent` is a byte on MMOGameState (nested); not captured
  live (instance churned at close) — it is in the reflected layout for a later read.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
