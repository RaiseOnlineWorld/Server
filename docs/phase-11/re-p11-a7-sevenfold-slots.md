# A7 — Sevenfold monster slots: BP_SpawnerSlot_C with a SlotRadius sphere (area); 7 capture slots are a server subset

**Build:** 2026-12-23. **Method:** offline level-actors + cue4parse umap export of `L_SevenFold`. No client.

## Finding

`L_SevenFold` has **47 `BP_SpawnerSlot_C`**, each carrying a **`SlotRadius` SphereComponent** (the
slot's capture/trigger area) plus a `MonsterName` widget and a `SlotTest` text label. So a Sevenfold
"monster slot" is a `BP_SpawnerSlot_C` whose **area is its `SlotRadius` sphere**.

There is **no per-instance `Monument`/`Capture`/`IsSeven` flag** on the slots (capture-flag scan = 0),
and the umap export carries no per-instance world transforms — so the **seven** specific capturable
"monument" slots (RE-5.7) are **not statically distinguishable** from the 47 spawn slots in the client
data; which 7 are the capture slots is a server/content designation. The `SlotRadius` radius values
present include 200 / 104 / 525.55 / 568 / 966.5 / 1152.96 / 691.58 (uu) — but these can't be pinned
to specific slots without the per-instance transforms.

## Answer

Each Sevenfold monster slot's area = its `BP_SpawnerSlot_C.SlotRadius` sphere. The client holds 47
such slots; it does **not** flag which 7 are the capturable monument slots (no capture/monument
property), so that subset — and each one's exact centre+radius — is server-config / needs a live read
while in L_SevenFold (dumper, when loaded) or the navmesh/transform data. RE-5.7's rule ("both nations
holding a slot >1 min → the monster stops taking damage") is enforced server-side per slot; the
client side is just the `SlotRadius` sphere + the MonsterName/SlotTest display.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
