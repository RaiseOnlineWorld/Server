# RE: W5-RE1 / P9-170 — IsHPRegeneration decides HP regen by family {180,181,251,252}

Static Ghidra on the 2026-12-23 binary (exec addr supplied by the castle agent:
MMO_Native_Player.IsHPRegeneration, exec 0x145595520). Offline, image-relative. No PII.

## Body

`IsHPRegeneration` exec thunk at 0x145595520:

```c
bool IsHPRegeneration(UObject* self /*param_1*/, FFrame& stack /*param_2*/, bool* result /*param_3*/) {
    int family = *(int*)(self + 0xf24);          // actor family / npc-type int
    if (family != 0xB4 && family != 0xB5 && family != 0xFB && family != 0xFC) {
        *result = false; return;
    }
    *result = true;
}
```

It reads no parameters (a pure predicate on `self`). It returns **true iff the actor's family
field at `self+0xF24` (int32) is one of**:

| hex | dec |
|---|---|
| 0xB4 | **180** |
| 0xB5 | **181** |
| 0xFB | **251** |
| 0xFC | **252** |

Every other value → **false**.

## Resolution

`IsHPRegeneration()` is a native predicate on MMO_Native_Player keyed solely on the actor
**family** (the int at +0xF24). It returns true only for families **180, 181, 251, 252** — the
castle-war structure families (castle doors, Hearth of the Castle, Nation Crystal and their
siblings). So the decisive answer for the row:

- **Structures of family ∈ {180,181,251,252} regenerate HP; every other actor/family does not.**
- A BP graph that calls `IsHPRegeneration` and branches on it: **true** → run the HP-regen path
  (tick/heal the structure); **false** → no regen. Since the predicate is purely `family ∈ set`,
  the true/false behaviour is uniform across every caller (NPC_C, the castle door, Hearth, Nation
  Crystal, the target frame): it is a gate, not per-caller logic.

**Caller half (offline note):** the literal `IsHPRegeneration` is not referenced by name in the
cue4parse kismet of NPC, BP_CastleDefenseWarCrystal, BP_CastleDefenseWarInteractableDoor or the
target-frame widgets dumped here, so the BP calls are dispatched through the native parent
(MMO_Native_Player) rather than a named BP node, or the calling graphs are structure BPs not in
this dump set. The predicate body above is self-contained and settles what the row needs
(whether a structure regenerates): server side, gate structure HP regen on family ∈
{180,181,251,252}. Confirming the exact BP call sites, if still wanted, is a live/breakpoint item
(breakpoint on 0x145595520 while a family-180/252 structure is wounded).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
