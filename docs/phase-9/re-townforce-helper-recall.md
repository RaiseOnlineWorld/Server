# TownForce — native c2s RPC on the auto-helper system; reopen (don't refuse) (2026-12-27)

Peer follow-up to `[[re-k385-section-f-reopens]]` (K219 refusal on `CharacterHelperComponent_C.TownForce`
may break a real feature): what sends it and what reply does it expect? Investigated the
`CharacterHelperComponent` bp-dump. **It is a NATIVE RPC, not a BP node — so the BP graph does not
contain it, and the exact trigger/reply are not resolvable from these dumps.** No player data.

## What the dump shows
- `CharacterHelperComponent_C` is the **auto-combat helper** (auto-grind assist): BP functions
  `ChangeNormalAtack, SendAtackSkill, SendPartSkill, SendSelfSkill, SetTarget, GetCurremtTarget,
  StartHelperBP, OnStartHelper, OnClinetGetStatus, MoveBegin, GetIsAnim`. Nothing town/recall/teleport
  in its kismet (0 occurrences of Town/Force/Recall/Scroll/Teleport in the whole asset).
- Its `SuperStruct` is the native class **`CharacterHelperSystem`** (`/Script/RiseOnline`). **`TownForce`
  is a native function on `CharacterHelperSystem`**, which is why it is absent from the BP FuncMap/kismet.
- `TownForce` is **not** referenced in the `ChatArea_Base` / `ChatAreaMaradon` dumps either.

## What section F established (on the wire)
`rpc:CharacterHelperComponent_C.TownForce` — **c2s, 0 bytes (no params), seen once** in drop-all-MERGED
(21:37:04). A real client-emitted call.

## Reading (name + context + wire shape; NOT from a BP graph)
Strong circumstantial case that `TownForce` is a **force-return-to-town** request owned by the
auto-combat-helper system: it sits on `CharacterHelperSystem` (the auto-grind base), takes no params,
and is c2s — i.e. "recall me to town now" to the implicit bind/nation town (no target param needed). The
likely reply is **not** a dedicated TownForce-reply RPC but the **standard teleport/zone-change path**
(the server moves the pawn and the client gets the normal position/zone update), consistent with how
other recalls land. This is inference from the name, the owning system, and the 0-param c2s shape — the
precise triggering UI control/condition and the exact reply record are **not** confirmed here.

## Recommendation
**Reopen — do not refuse `TownForce` under K219.** Section F proves the client emits it, so refusing it
risks breaking the auto-helper's town-recall. To pin the trigger + reply, two queued options
(`[[re-live-reflection-worklist]]`): (a) when the client is up, `read_functions_by_class` on
`CharacterHelperSystem` → the `TownForce` UFunction + its callers; (b) bp-dump the helper-UI BP (a
"return to town when done" helper option is the probable caller). The row's send side is live either way.

## Live confirmation (build 3794, 2026-12-27)
Resolved live via ue5cedumper (`[[re-live-reflection-rpc-params-20261227]]`):
- `CharacterHelperSystem.TownForce` has **0 params** (`read_class` → empty field list, props_size 0) —
  confirms the section-F 0-byte observation; it's a pure no-arg "recall to town" trigger.
- `read_find_refs` on the `TownForce` UFunction (full scan, 273321 objects) found **no external UObject
  caller** — only its own `CharacterHelperSystem` class `Children` + `NetFields[5]` (i.e. its registration
  as a replicated function). So the **caller is native code**, not a BP node or a UObject ref the scan sees.
  Pinning which native site/condition invokes it needs Ghidra on `CharacterHelperSystem`; the reopen verdict
  (don't refuse under K219) stands.
