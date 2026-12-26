# P9-192 — does the client block a cast while mounted? (2026-12-25)

**Question:** does the client refuse a cast while mounted (an `IsMount` / `+0xCB8` read in
the cast path, or a `MAGIC.UseStanding` check), and which message shows when an area skill
is refused on a mount? **Answer: the client's skill-use gate does NOT test `IsMount`; it
gates on death/res state, weapons-disabled and class. Mounted play uses the separate
MountSlot ability set, not a per-cast mount refusal in these paths.** No player data.

## The client skill-use gate — IsSkillSlotEnabled (`FUN_14582d420`)

`MMO_Native_Player.IsSkillSlotEnabled` (native body `FUN_14582d420`, image base
0x140000000; its BP exec thunk is `FUN_145596030`) is the function the skill bar queries to
allow/grey a slot. Its gate reads (self = param_1, slot descriptor = param_2):

- **`m_bResHpType`** (`+0xF00`, PlayerResHpType) — if the state is in a dead/resurrecting
  band (values 3–10) the slot is disabled.
- **`m_bWeaponsDisabled`** (`+0x150C`) — weapons/attack disabled → disabled.
- **`PlayerClass`** (`+0x12A6`) + the class-skill rule table (`&UNK_149fe004f` indexed by
  class) + per-skill type ids on the descriptor (`param_2+0x6c`, e.g. `0x160ddbd8`,
  `0x174e56d0`) — class/skill-type gating.
- a few other combat flags (`+0x2A11/+0x2A12`, `+0x3189`, `+0x1062` vs a level req).

**`IsMount` (`+0xCB8`) is not read anywhere in this gate.** So the skill bar does not grey
or refuse a slot because the player is mounted.

## MAGIC.UseStanding is not the gate either

`MAGIC_TABLE.UseStanding` (the per-skill "must be standing" int) is **0 for all 1894 rows**
in the decrypted `MAGIC.jsonl` — it is effectively unused, so it is not what blocks a
mounted cast.

## Mount handling = a separate skill set, not a cast refusal

The player carries a dedicated **`MountSlot`** (SkillSlot_C) and `RobMountRunSkillItems`;
mounted abilities are their own set. The coherent reading is that mounting swaps the usable
ability set (MountSlot) rather than tagging each normal skill as "refused on mount" — which
is exactly why the per-slot enable gate (`IsSkillSlotEnabled`) has no `IsMount` branch.

## What is not resolved here

The specific "area skill refused on a mount" **message** is not produced by the client
skill-enable gate above. Locating a native `IsMount`-driven refusal in the cast-execution
path would need a whole-program xref/instruction search, which times out on this
417k-function image, and a background scan is off-limits (it jams the Ghidra bridge).
Given the evidence, any such refusal is most likely **server-authoritative** (the server
rejects a normal cast sent while mounted and returns the message) or a side effect of the
MountSlot swap — not a client-side `IsMount` cast gate. If Phase 8 has a capture of the
refusal, that would pin whether it is a server message vs a client string.

**Method:** targeted Ghidra decompile of `IsSkillSlotEnabled` body (`FUN_14582d420`) +
its exec thunk; SDK offsets for `m_bResHpType`/`m_bWeaponsDisabled`/`PlayerClass`/`IsMount`;
decrypted `MAGIC.jsonl` for `UseStanding`; live object scan for `MountSlot`. No player data,
no addresses (image-relative + struct offsets only), no keys.
