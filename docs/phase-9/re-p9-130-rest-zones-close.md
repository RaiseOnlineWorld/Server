# P9-130 rest — event-zone / castle-war zone numbers (close) (2026-12-25)

Follow-up to the P9-130 partial (batch1 a8699d461). Checked the client DataTables for the remaining T3/T23a
wire numbers. No player data.

## RE'd from client DataTables (done)
- **Svaland (T11b) = zone 8500** (`DT_DungeonInfoDB`, map Svaland).
- **Dungeon keys (T10)**: Lava/Arachne's Den = **16500**, Abandoners Cave = **17500** (the two key dungeons),
  plus Darkness Cavern 17000, Land of Despair 15000, Dragon's Lair 15500.
- Clan Boss = 8000, Titan's Arena = 2500 (context).

## NOT in the client DataTables → stays a recording
- **Event zones (T3, the two event zones)** and the **castle-war zone (T23a)**: these wire numbers are **not**
  in `DT_DungeonInfoDB` / `DT_TeleportGateInfoDB` or any client zone table — only Clan Boss and Svaland carry a
  ZoneMainPort there. The FiveClans/castle-war and event-room zones are **server-assigned** (the event/
  FiveClans config lives server-side; the client only has the `FiveClanCrystal*` RPCs, not the zone numbers).
⇒ Svaland (T11b) + the dungeon keys (T10) are answered from the DataTables; the **event-zone (T3) and
castle-war (T23a) wire numbers remain a recording / server-config** — the client cannot decide them. This
corrects the P9-130 "RE-solvable" hope for those two: they are genuinely server-held.

---
Row: P9-130 — Svaland 8500 + dungeon-key zones (Lava 16500 / Abandoners 17500) RE'd from DataTables; event
zones (T3) + castle-war (T23a) are server-assigned, not in client data → recording. Evidence:
`DT_DungeonInfoDB` / `DT_TeleportGateInfoDB` (no event/war ZoneMainPort). Game data only; no player data, no
network addresses, no keys.
