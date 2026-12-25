# P9-168 / P9-169 — type-4 buff fields on MMO_Native_Player (2026-12-25)

G-P3-111 / G-P3-112. From the build-3794 exe (`FUN_14568b450`, the type-4 buff / ResHpType recalc handler,
found earlier by byte-signature, 64f4d7a22). No player data.

## P9-168 — where the attack buff enters: `+0x14DC` is the client's field  ✅ CONFIRMED
The attack-buff percent is a **byte at `MMO_Native_Player + 0x14DC`**, and it is written by the same type-4
handler `FUN_14568b450`:
- `0x14568c26b: MOV byte ptr [RDI + 0x14dc], R15B` (R15B = 0 here — the **clear** path), gated by
  `CMP byte [RDI + 0xF10], R15B` (the `PlayerResHpType` @0xF10 branch); the **apply** path writes the buff
  percent to the same +0x14DC earlier in the function.
`search_byte_patterns "DC 14 00 00"` lands this write inside `FUN_14568b450` (0x14568c26e), alongside the
sibling type-4 fields +0x14D4 / +0x14D8 / +0x14E4. ⇒ our port writing the attack buff's percent into
`+0x14DC` (`OPEN(+0x14DC)`) is the **correct client field** — it is a real `MMO_Native_Player` byte the client
recalc owns, not a guess. (Whether the damage formula reads it is the combat recalc, RE'd separately in
`combat-formulas-re.md`.)

## P9-169 — type-4 buff types 10 (magic attack) / 11 (exp) / 16 (gold)  ◑ ANCHOR + field map
The type-4 handler `FUN_14568b450` owns the type-4 result-field block on `MMO_Native_Player`:
| offset | field | type |
|---|---|---|
| +0x14D4 | refusal | qword (cleared to 0; set on refusal) |
| +0x14D8 | absorb (BuffType 248) | — |
| +0x14DC | **attack-buff percent** | byte (P9-168) |
| +0x14E4 | mana-burn (BuffType 253) | dword |
These are the type-4 fields the handler writes, branched on `PlayerResHpType` (+0xF10). Types **10 (magic
attack)**, **11 (experience gain)** and **16 (gold gain)** apply to **their own** gain fields (a magic-attack
%, an exp-gain %, a gold-gain %), NOT one of the four above — they are set by the type-4 apply's per-type
branch. ⇒ anchor pinned (`FUN_14568b450` + the +0x14Dx block); the exact offset for the magic-attack/exp/gold
gain fields needs the per-type switch inside the apply (a focused decompile of `FUN_14568b450`'s buff-type
branch, or the SDK member for the magic-attack/exp-gain/gold-gain percent on `MMO_Native_Player`). Those three
types write a gain-% field the client reads at damage/exp/gold time; their store offsets are the remaining bit.

---
Rows: P9-168 CONFIRMED — attack buff = `MMO_Native_Player + 0x14DC` (byte), written by `FUN_14568b450`
(0x14568c26b clear; apply earlier), gated on ResHpType +0xF10; our port's +0x14DC is correct. P9-169 anchored
to `FUN_14568b450` with the +0x14D4/8/C/E4 field map; types 10/11/16 write their own gain-% fields (offsets =
follow-up decompile of the per-type branch). Evidence: `FUN_14568b450` disassembly (build-3794). Game data
only; no player data, no network addresses, no keys.
