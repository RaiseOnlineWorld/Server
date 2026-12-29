# RE-BATCH-2026-12-26b — status of every genuinely-open row (2026-12-26)

Worked from `.superpowers/sdd/plans/RE-BATCH-2026-12-26b.md` (102 rows). ~80 rows in that file already
carry an answer tag ("answered by RE 2026-12-24 (done/cited/peer commit …)") and are tracked in
`re-p9-answered-map.md`; they need no new RE, only the open-list mark. Below is the status of the rows that
were still genuinely open, plus the peer's four new items. Environment this session: the live client is
CLOSED (ue5cedumper down) and the 12-23 Ghidra code-xref table is incomplete (full re-analysis held — only
2.15 GB free, below the 5 GB floor the peer set).

## Closed offline this batch
- **G-P8-56-a** (Phase 8) — `e989d5926`: `Client_CommandBan`/`Client_CommandUnBan(CharacterName)` → chat
  window `ChatWindowDisableBan`/`ChatWindowUnDisableBan`; UI-only, server just broadcasts the name.
- **P9-078 + P9-087** — `df9abb9cb`: fishing area and special-skill area are spline-swept unit meshes
  (`FishAreaSplineBox` = 100³ cube; `BP_SpecialSkillArea_C` on a `SplineComponent`); size/shape is
  per-placement spline data, not an asset constant. Exact per-map bounds = per-map `.umap` export.

## Blocked on the full 12-23 re-analysis (native xrefs; needs RAM ≥ 5 GB)
The dump is symbol-stripped (all `FUN_`) and the SDK header carries field offsets only (no function
addresses), so these need the completed code-xref analysis (or the live client, for exec addresses):
- **K368 xref set**: the `0x14C67E03A` gate setter, the native DisconetPanel show-call + its trigger result
  code, the server `OnKickSuccess` ack, the `66009CD1` old-session record.
- **P6-C11** (Phase 8, peer): which s2c writes PlayerControllerNative `+0xC50` `PazarBackupDb` and from what.
- **ReloadMagicClinet** (peer): the native `...Clinet` RPC body — what the client re-reads/clears on reload.
- P9-026 (B2/C3 native record readers 1-4), P9-028 (`AuctionHouse_Remove_Items_Client` body), P9-029 (B5
  slow/stun/pin + `AddDamage`/`ComboDamage` + BuffType 177/178/20), P9-031 (B7 locked/stun-during-cast/
  `MeleAtackSpeed`), P9-032 (B8 `RemainingRentalTime`), P9-035 (C4 FISH_* slot read/write funcs), P9-062
  (T3), P9-063 (T4), P9-064 (T34, + a live measurement), P9-065 (T9 AI code half), P9-108 (C7 gathering/
  fishing buff readers), P9-008 native half (dialog 31 / `SkillTransfer` / `GetOppositeQuestedSkillBySkillNum`).

## Blocked on the live client being reopened (ue5cedumper exec addr → the live=12-23 bridge)
Same items that have a live-reflection path: ReloadMagicClinet, P6-C11's property side (`read_property_xrefs`
on `PazarBackupDb`), P9-029/P9-108 live-sweep alternative. Any of these also clears once analysis completes.

## Per-map level (.umap) asset export
- **P9-015** (2ndBoss/2ndBoss2 slots): not in `EventRoom_Dungeon`/`EventRoom_Bp` (confirmed by dump) — the
  slots are placed actors in the specific dungeon map; needs that `.umap`'s placed actors + level BP.
- P9-008 spline half (`QuestAreaRegion`), P9-078/P9-087 exact per-map bounds, P9-060/P9-052 level actors
  (already noted as placement shells).

## Recording-only → added to NEXT-RECORDING.md (2026-12-26 ~18:40)
P9-011 (Crystal Fortress/Inferno reward bracket per team vs player), P9-102 (fishing stance + fish at bite),
P9-093 (which costume-rune socket takes the bonus — coupon must be spent), P9-059 (king/castle window
values), P9-104 residual (2nd client sees only the UDP `IsPlayerHelper`).

## Next unblock
Reopen the client → I clear the live rows immediately; or ping when RAM ≥ 5 GB → I run the full analysis and
clear the native-xref set in one pass. No row is lost — each has a definite blocker above.
