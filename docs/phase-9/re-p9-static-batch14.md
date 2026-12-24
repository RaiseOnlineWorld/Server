# P9 static loop — batch 14 (2026-12-24): SevenFold no-ground town points (K306)

Peer row: 5 of 190 town points have no ground under them — two `TarronCamp` points in
`L_IsleOfConquest_Revize` and three copied into `L_SevenFold` (leaving SevenFold with one Karus point
of three). Are they used, or leftovers? Our server already skips no-ground points (phase-4/ground-z,
K306).

## Finding — they are copy-paste leftovers; K306 is correct to skip them
`L_SevenFold` has **6 `PlayerTown_C`** spawn/town points, tagged only by nation (no enable/disable or
hidden flag — defaults):
```
CzHumanGate_1 / CzHumanGate2_3  -> Nation ELMORAD
CzKarusTown_0  / CzKarusTown2_2 -> Nation KARUS
PlayerTown5_0                   -> Nation ELMORAD
PlayerTown6_1                   -> Nation KARUS
```
The four **`Cz*`-named** points (`CzHumanGate*`, `CzKarusTown*`) carry the **Conquest-Zone prefix**
("Cz" = the Isle-of-Conquest map `L_IsleOfConquest_Revize`), i.e. they were **copy-pasted from the
Conquest-Zone map into SevenFold** — exactly the leftovers the peer's ground check flagged. They have
nation tags but **no `bEnabled`/`bHidden`/tag override** distinguishing them from the real points.

**Used or leftover?** `PlayerTown_C` points are consumed **generically by the spawn system, selected
by `TownNation`** — there is **no per-point BP reference** (no Blueprint singles out `CzHumanGate2_3`
etc.; they sit in the nation town-point pool). So a copied point with **no ground under it is
unusable** — the spawn floor-snap can't place a player there. The client/server pick a nation town
point from the pool and floor-snap it; a floating leftover is silently unusable.

**Conclusion:** the three no-ground SevenFold points (and the two `TarronCamp` points in
`L_IsleOfConquest_Revize`) are **copy-paste leftovers**, not used by any BP or by design — they are in
the generic nation pool but cannot spawn a player without ground. **The server is correct to skip
them (K306).** SevenFold's real spawns are the ground-valid nation points (its one valid Karus point +
the Elmorad points); dropping the no-ground copies changes nothing the official uses. No BP or tag
marks them live, so no special handling beyond the ground filter is needed.

Evidence: `L_SevenFold.umap` export — `PlayerTown_C` actors + their `Nation`/`TownNation`
(build-17 PAK). Game data; no network addresses / player data / keys.
