# P9 static loop — batch 6 (2026-12-24): the `.umap` level-actor read works (unblocks b3)

**The cooked-`.umap` level-actor read is a static capability after all.** `cue4parse-export export`
on a level `.umap` returns its placed actors (the maps here are NOT one-file-per-actor — the actors
live in the main `.umap`). Verified on `L_MountRace.umap`: 12,590 exports incl. StaticMeshActor,
DecalActor, volumes, and the gameplay actors. So the P9 `.umap` rows (P9-012–016, P9-052, P9-053,
P9-060) are **static-tractable**, not blocked — re-tagging them from the "level-read sub-pass" to
workable (one careful export per level; each is ~35 MB so paced for memory).

## P9-053 — mount race: top speed + finish box  [RESOLVED]
- **Top speed** = `DT_MountInfoDB.Speed` (900–1100) — `re-t18-mount-speeds.md`.
- **Finish actor** = **`MountRace_EndPoint_C`** (exactly 1 instance in `L_MountRace`; paired with 1
  `MountRace_StartPoint_C`). Its **RootComponent is a `BoxComponent` named "Volume"** — the finish
  trigger.
- **Finish box size:** neither the level instance nor the BP CDO overrides `BoxExtent`, and the BP
  bytecode has **no `SetBoxExtent`** — so the Volume is the **engine-default box (half-extent
  32×32×32 cm)** at the end-point location, unscaled. It is a small overlap trigger at a fixed point,
  not a wide gate.

**So a finisher is told from a cheater not by the box but by the run:** the player must overlap the
single `MountRace_EndPoint_C.Volume` (a fixed location), and the server validates the **time** to get
there against the known top speed (`DT_MountInfoDB.Speed`, max ~1100) over the track length. A
speed-cheater is caught by an impossibly short finish time, not by missing the box. (`PlayerRaceFinished(PlayerId, GiftIndex)` — 7-13 — is the finish record; the EndPoint overlap on the
server fires it. Lap count / checkpoints, if any, are other placed actors in the same `.umap` — a
follow-up export reads them.)

## Re-tag for the ledger
P9-012–016 (sevenfold/castle/kaleb/2ndBoss/dragon placed actors), P9-052 (team-room
doors/crystals/monuments/turrets), P9-060 (solo-cave/swamp objects) → **O (open, tractable via the
`.umap` exporter)**, no longer B. Each is a per-level export (L_SevenFold / L_CastleDefenceWar /
L_KalebDungeon / … all exist) read for its named gameplay actors + their collision/health class
defaults, paced for memory. This is the next static batch cluster.

Evidence: `cue4parse-export export` of `L_MountRace.umap` + `MountRace_EndPoint/StartPoint` BP
(build-17 PAK). Positions/sizes are game data; no network addresses / player data / keys.
