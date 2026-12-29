# G5-2 — OnKingTitleChange nTitleID: it's the EExternalTitleTag value (2026-12-27)

Follow-up to `[[re-g5-castlewar-king-zone-rpcs]]` (which found `OnKingTitleChange.nTitleID` =
`ByteProperty`/u8) and the peer's question: is `nTitleID` a 0- or 1-based index, and what happens
out of range? **Answer: `nTitleID` is the `EExternalTitleTag` enum value directly — not a separate
table index.** Resolved offline from the build-17 SDK header (authoritative struct/enum layout) +
the live enum in `[[re-c6-p9-132-king-title-bonuses]]`. No player data, no addresses.

## The mapping
`nTitleID` (uint8) = `EExternalTitleTag`:

`0 None, 1 KingTitle_King, 2 Queen, 3 Prince, 4 General, 5 Warlord, 6 Archmage, 7 Healer,
8 Guard_Captain, 9 Bounty_Hunter, 10 Gatherer, 11 Crafter, 12 Gambler, 13 Trader, 14 Greedy,
15 Scholar, 16 Foolish`.

- **0 = None = "no title / title cleared".** The real titles are **1..16**, so it reads as
  **1-based** with `0` the clear sentinel. There is no 0-based title-table lookup.
- King/Queen/Prince are the top court; the rest are the appointed roles (same set the king assigns).

## Why this is the mapping (SDK-header evidence)
- `PlayerKingTitleID` — `uint8_t … ByteProperty` on the player/character classes (matches G5's
  `nTitleID` = ByteProperty/u8). `OnKingTitleChange` sets this.
- `KingTitleIdDB` — `uint8_t … ByteProperty`, co-located with `PlayerKingTitleBonusDB`
  (`ExternalTitleBonuses`), and **`ExternalTitleBonuses.TitleTag` is an `EExternalTitleTag`
  EnumProperty** — so the id that selects a king-title bonus block is an `EExternalTitleTag`.
- `TitleSystemInfo` (inside `KingSystemTitleInfo`, per-nation Protean/Lunaskar) lists its fields in
  the **exact enum order**: `TitleKing, TitleQueen, TitlePrince, TitleGeneral, TitleWarlord,
  TitleArchmage, TitleHealer, TitleGuardCaptain, TitleBountyHunter, TitleGatherer, TitleCrafter,
  TitleGambler, TitleTrader, TitleGreedy, TitleScholar, TitleFoolish` (each int32 = the char id
  currently holding that title). That one-title-per-slot registry is keyed by the same enum.

## Out-of-range behavior
`nTitleID` ≥ 17 (and ≤ 255) has **no `EExternalTitleTag` entry**, so the client's title lookups —
the `KingTitleIconAssetDBInfo` DataTable (`{IconTag, IconBrush}`) and the
`NamePlateKingTitleBrushesLunaskar/Protean` (`TArray<SlateBrush>`) selection — find nothing and
render **no title/brush**, i.e. it degrades to the `None` (no-title) presentation. It is not an
index into a flat 0-based array that could read past the end; it's an enum switch with an implicit
default of "no title".

## Notes / correction
- Corrects/extends `[[re-c6-p9-132-king-title-bonuses]]`: that doc listed the enum up to
  `Scholar=15`; `TitleSystemInfo` shows a 16th title **`Foolish` (=16)**.
- Confidence: the enum↔id identity is strong and consistent across three independent header
  signals (type, bonus-keying, slot ordering). The literal handler cast
  `(EExternalTitleTag)nTitleID` is best confirmed live when the client is up (BP read of the
  `OnKingTitleChange` consumer) — queued on `[[re-live-reflection-worklist]]` — but the structural
  evidence already pins the mapping.
