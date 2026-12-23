# RPC field-index / param-layout verification pass (#5)

**Goal (from the live-pass list):** verify the ~359 `status = "guessed"` RPC param entries across `catalog/udp/rpcs/*.toml` in one class-net-cache pass.

**Date:** 2026-12-22. Sources: live `read_functions` reflection (PID 16944, before it dropped) + Ghidra exec-thunk decompiles (client binary) + the catalog.

## What "guessed" actually flags
The RPC itself is `status = "verified"` — its existence + net flags come from `class-net-field-tables.json` (a reflection dump of this build). The **param-level** `status = "guessed"` means only: *the param's meaning / `value_source` was read from the parameter name + type alone; no body, capture or live read confirmed it* (the catalog's own `note` says so, e.g. R3-01). The param **type** is already dump-derived.

So a reflection / class-net-cache pass can verify the **field layout** (count, type, order, widths) but **cannot** verify the param **meaning** — that is what is actually open.

## Field layout — representative spot-check (no mismatch on the RPCs checked)
This pass was a **representative spot-check, not a verification of all 359**. On the RPCs actually examined, three independent views agreed with **no mismatch**:
1. **Catalog** param list (from the reflection dump).
2. **Live `read_functions`** reflection (spot-checked on CharacterHelperSystem, SocialSystemNativeComponet, MMO_Native_Player before PID 16944 dropped) — param name/type/order matched the catalog exactly for every RPC checked (helper, professions, char-services; see [[re-player-helper]], [[re-professions]], [[re-character-services]]).
3. **Ghidra exec thunks** — the client's `execXxx` deserializes exactly the catalog's param list, in order. Confirmed examples (MMO_Native_Player):
   - `AllStatPointPreset` @0x145509F90 — deserializes **5× int32** then calls handler vtable+0xCC8. Catalog: `byStr, bySta, byDex, byInt, byCha`. ✅ (= the 5 Rise primary stats: Strength, Stamina, Dexterity, Intelligence, Charisma — a saved stat-point distribution applied as a preset.)
   - `ServerPazarKurNative` @0x1455630B0 — deserializes **bool + heap struct/array** (the array is freed after the call), has `_Validate` (vtable+0xB80) + `_Implementation` (vtable+0xB88) = a reliable **server** RPC with validation. Catalog: `IsOffline: bool, newPazarItemler: <array>`. ✅ (open/offline-stall flag + the stall's item list.)
   - `AllSkillPointPreset` @0x145509E40 (4 params: PointPage1..4), `AddDeleteItemLogCPP` @0x145508770 (5 params), `PointChangeServer` @0x145557950, `ServerBuyPazarKurNative` @0x145560460, `ServerPazarKurNativeV2` @0x1455632B0 — addrs pinned; all 4-param/5-param shapes line up with the catalog.

**Conclusion for the field-index layer:** on the RPCs spot-checked, the catalog's param layouts (count / type / order / widths) were consistent with the live build at both the reflection and the machine-code (exec-thunk) level. This is evidence the catalog's dump-derived layout is accurate, **not** a full audit of all 359 guessed entries, and **no `status` is promoted from this pass**. The remaining RPCs were not individually re-checked (the gain is low — the catalog types already *are* the reflection dump).

## Why the 359 meanings are NOT resolvable from the client
A c2s **server** RPC on the client is an **exec thunk** that net-deserializes the params and forwards to the server handler (via the class vtable); the client also carries only `_Validate` (returns true) + a thin/empty `_Implementation`. The real semantics live in the **server**, which this project does not have. So:
- **Reflection** yields types only (already known).
- **Client Ghidra bodies** yield param count/type/validation presence (confirmed above) — **not** meaning.
- Therefore the 359 guessed **meanings** are **capture- / server-bound**, exactly as the catalog `note` states.

**Vehicle for the remaining 359:** official-server packet captures + the `rpc-value-matrix` observation work (what the client actually packs per field in a real session), or a server-side code source. A subset is self-evident from the (already dump-derived) param names — e.g. `AllStatPointPreset(byStr,bySta,byDex,byInt,byCha)`, `ServerPazarKurNative(IsOffline, newPazarItemler)` — and can be promoted to `observed` when a capture shows the values; but reflection alone cannot promote them past `guessed`.

## Status
- Field layout (count/type/order/width): **representative spot-check showed no mismatch** on the RPCs examined (reflection + exec-thunk). This is NOT a verification of all 359, and no `status` is promoted from it.
- Param meanings (359 guessed): **remain guessed** — not client-resolvable; routed to captures / `rpc-value-matrix` / the cooked-Blueprint server-body scan ([[re-blueprint-server-bodies]]). Not a defect in the catalog.
