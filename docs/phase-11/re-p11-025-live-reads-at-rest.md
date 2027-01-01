# P11-025 — live dumper reads (no debugger), 2026-12-29: what resolved at rest and what each open item still needs

A read-only dumper session on the live in-world client (build 3794, local server, no debugger). Results per
the peer's P11-025 target list.

## RE8-24 (A4) — the three pawn fields, values AT REST
On the live local player pawn (`ModularPlayerCharacter_C`, verified valid: vtable `0x149FF42A0`), the three
fields read **all zero while standing idle**:
- `+0x14D4` = 0
- `+0x14D8` = 0
- `+0x14E4` = 0

These are the B6 cast-input holders (MagicSendType / the location sent / the ExecuteSkill target). They are
**0 at rest** and are written natively during a cast. **Needs a user cast to capture live values** — the RE
peer can't cast and neither can this read-only session. To finish: the user casts a ground skill, an arrow
skill and a self skill while the dumper reads these three offsets; that gives the at-cast values and (with the
writer instruction) their meaning. The writers are native (no BP), so static naming needs Ghidra.

## G-P4-90 — cape bonus reader: NOT reflected, dumper route blocked
The setter is BP `ChangeCapeSkinBonusType(NewUsedType)` (0/1/2 = item/skin/king) writing `SkinUsedBonusType`
on `MMO_Native_Player`. But `read_search_properties` finds **no reflected property** named `SkinUsedBonusType`
(nor any `*BonusType` on `MMO_Native_Player` — the only `BonusType` hit is an unrelated UI widget enum). So the
field is a native, non-reflected member: `read_property_xrefs` cannot reach it, and its native reader (the stat
recalc) must be found in Ghidra by the field offset. Left for the Ghidra/offset route.

## G-P3-55 — the two shop bytes: unnamed offsets, dumper route blocked
Player `+0xF41` (IsBuyingSucces wants 112) and owner-controller `+0x13B2` (IsSellinSucces wants 111) have **no
UPROPERTY names** (confirmed: nothing reflected at those offsets), so `read_property_xrefs` cannot find their
writers. Native-only → Ghidra by offset.

## B6 — needs a cast (user)
`MagicSendType` as the client holds it, the location sent, and `ExecuteSkill` with the caster as target: all
only observable during a cast (ground / arrow / self skill). Same capture as RE8-24 above.

## Capture-only (not dumper)
A typed emote and whisper in our wire log, and the sockets one client holds per side-listener (T4) — these need
a wire capture, not the dumper.

## Net
Only RE8-24's **at-rest = 0** is read live here. Everything else in P11-025 needs either a user cast (RE8-24
values, B6), a Ghidra-by-offset pass on native/unreflected fields (G-P4-90, G-P3-55), or a wire capture
(emote/whisper, listener sockets). None is a plain dumper read, so none could be finished in this read-only
session beyond the at-rest values.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
