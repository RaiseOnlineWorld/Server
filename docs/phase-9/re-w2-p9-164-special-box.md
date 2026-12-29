# RE: W2-RE3 / P9-164 — special loot box (IsSpecial / SpecialBox_C) offline structure

Offline: build-17 SDK header + cue4parse kismet of the DropBox/SpecialBox BPs + the existing
phase-3 evidence. No live client. Image-relative; no PII.

## What is a "special" box

A special loot box is a distinct actor class **`SpecialBox_C`**
(`/Game/MMO/Blueprints/DropBox/SpecialBox/SpecialBox_C` : NativeSafeGarbageActor) — a sibling of
the ordinary **`DropBox_C`** (also NativeSafeGarbageActor). The player holds the currently-open
one in **`MMOPlayerCharacter_C.SpecialOpenLootBox : SpecialBox_C*`** (offset 0x35E8), parallel to
the normal open DropBox. So "special" is **class-level** (SpecialBox_C vs DropBox_C), not a
datatable flag — no game table carries an IsSpecial/special-box column.

## Who sets IsSpecial, and which boxes are special

`IsSpecial` is a field of the s2c **`OpenLootContainer`** record (the server tells the client the
opened box is special). It is therefore **server-decided**: the server spawns a SpecialBox_C and
sends `IsSpecial = true` for the drops it designates special. The client does not choose it.
Which drops are special is server/drop-data driven and **not determinable offline** — and it was
**never exercised in any official capture: IsSpecial was false in all 38 captured OpenLootContainer**
(G-P3-122), so no special box has ever been observed on the wire. The only client-side use of the
flag found offline is **`DropBoxWidget.NpcInvUpdateKutuItem`** (the drop-box inventory UI reads
IsSpecial to drive the special presentation of the slots).

## The special-loot calls (client behavior)

These are **c2s stubs** the client sends when looting a special box / magic loot — decoded,
logged, never served (G-P3-122); params from prior live reflection (phase-3 blockers):

| call | class | params |
|---|---|---|
| `TryToLootBoxSpecialbox` | ModularPlayerCharacter_C (pawn) | `TargetBox` (the box actor) |
| `LootItemSpecial` | ModularPlayerCharacter_C (pawn) | `slot` |
| `ItemBoxRec` | MMOPlayerController_C (controller) | `TriggerPlayer`, `TriggerActor` |

(Compare the normal path: `ServerLootItemGet(SlotIndex i32, OpenBox DropBox_C*)` → reply
`LotStatus: ELootErrorCodes`.) Their native bodies (what each does server/client-side) are not
in the DropBox/SpecialBox BP kismet — they are native on the pawn/controller, so the exact
handler behavior is a **client-group item** (needs the dumper to resolve the addresses, then
Ghidra). The *structure* (special = SpecialBox_C, server-set IsSpecial, the three c2s stubs + the
SpecialOpenLootBox pointer) is settled offline here.

## Server implication

Model special boxes as a distinct SpecialBox_C spawn with `IsSpecial=true` in OpenLootContainer;
the client will then send `TryToLootBoxSpecialbox(TargetBox)` / `LootItemSpecial(slot)` and the
controller `ItemBoxRec(TriggerPlayer, TriggerActor)`. Until a special box is served/captured, the
exact special-loot semantics stay as the known stubs.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
