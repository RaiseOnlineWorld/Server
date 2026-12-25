# Phase-9 static batch 2 (2026-12-24): emote items, world-map tiles, Sigil summon, drop-info, ROWA texts

Offline static (decrypted item/skill tables + build-17 SDK + peer catalog + Ghidra string scan). No game
needed; no player/character data.

## P9-179 — emote items `Kind 223` (G-P4-85) [A: solved]
`ITEMEXT_*` has **100 items of `Kind 223`**, the emote family (800550010, 800550020, …): each `strName`
is an emote (Cheer, Bow, Ass slap, Bolting, Shake the dust off, …), `Slot 0`, and **`Effect1` = the emote
skill id** (e.g. Cheer → 30040914, Bow → 30040913, …, descending). ⇒ confirmed: the 100 `Kind 223` emote
items each carry an `Effect1` emote-skill and open the same emote registration dialog (K241). Count and
family verified from our item table.

## P9-076 — world map tiles (G-P8-20) [solved]
`WorldMapTileLevel` (SDK): `int32 Level@0, int32 TilesX@4, int32 TilesY@8, TArray<Texture2D> Tiles@0x10`.
⇒ **`TilesX`/`TilesY` are the texture-tile grid counts** (how many map-image tiles across × down) for a
given zoom `Level`; `Tiles[]` holds `TilesX×TilesY` tile textures, one `WorldMapTileLevel` per zoom level.
**`NorthRotation` is an `int32` in degrees** (the rotation applied to the map image so map-north aligns
with world-north). Both are client-side map-render config, now pinned.

## P9-174 — `Sigil of Monster Summon` monster list [reclassify A→C]
The skill is MAGIC **`iNum 30076814` "Sigil of Monster Summon"**, but its `Type`/`Effect` columns are
**null** in the client MAGIC table — there is **no client-side monster list** for the summon. ⇒ the
summoned boss set is **server-decided** ("summons random boss monsters"); the client cannot name it. So
P9-174 is **not** client-answerable after all → it belongs in group **C** (needs the server config or an
official use), correcting its tentative "A" in the triage.

## P9-184 — ROW-Assistant refusal texts [reclassify A→C]
A Ghidra string scan of the client binary for "Auto Attack" (the channel refusal "Auto Attack Disabled"
and the time refusal "Auto Attack Wait Minutes") returns **0 matches** — these texts are **not client-side
strings**. ⇒ they are server-pushed (or guide-only, as G-P4-131 notes), so the exact wording needs an
official capture → group **C**, correcting the tentative "A" in the triage.

## P9-021 — `Server_SetItemDropInfoOnServer` list-param element types [pending live]
The peer catalog confirms the RPC (`SocialSystemNativeComponet.Server_SetItemDropInfoOnServer`, net
NetReliable|NetServer, the GM in-game drop-info editor) but **does not** carry the element types of its
three `TArray` params (`iItem`, `sPercent`, `RuinType`). The class net cache gives the function index, not
the array inner types. ⇒ the element types need the **native param reflection**
(`read_function_props` / the decompiled thunk) on the running client — the live client is currently closed,
so this is queued for the next in-world sitting (expected: `iItem` = int32[], `sPercent` = int32/float[],
`RuinType` = uint8/enum[]; to be confirmed by the reader widths).

---
Rows ticked: P9-179 (A, full), P9-076 (full); P9-174 and P9-184 reclassified **A→C** (not client-readable);
P9-021 pending the live param reflection. Evidence: `ITEMEXT_*`/`MAGIC.jsonl`, SDK header build-17, peer
catalog, Ghidra string scan. Game data only; no network addresses, no player/character data, no keys.
