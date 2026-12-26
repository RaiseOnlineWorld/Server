# R9 / P9-263 — does the client refuse a cast while "BuffType 40" is active?

**Question (server research group):** does the client block skill use while a buff of
type 40 (the group labelled it "pin/root") is active?

**Answer: No. BuffType 40 does not gate casting on the client.** The client's cast gate
is a dedicated boolean, and only one effect-type toggles it — and that type is **152
(0x98)**, not 40. BuffType 40 is a movement-speed effect, not a skill lock.

## The client cast-gate flag

`MMO_Native_Player` carries a four-flag "disable" cluster (client object dump / SDK
`RiseOnline-Win64-Shipping_SDK-Ingame_17.h`), all booleans, contiguous:

| offset | SDK field | meaning |
|--------|-----------|---------|
| `+0x15C4` | `m_bCanTeleport`  | teleport allowed |
| `+0x15C5` | `m_bCanUseSkills` | **cast / skill use allowed** |
| `+0x15C6` | `m_bCanUsePotions`| potion use allowed |
| `+0x15C7` | `m_bBlockMagic`   | magic blocked (sense inverted vs the others) |

`m_bCanUseSkills` is the cast gate: `false` = the client refuses to start a cast.

## What toggles it — the unified effect switch

`FUN_14568b450` is the client's effect **remove/expire** handler: a big
`switch(effectType)` that undoes each effect's state change. Its cases for the flag
cluster map one-to-one onto the four SDK offsets above:

- case `0x96` (150) → `+0x15C4 = 1`  (re-enable teleport on expire)
- case `0x98` (152) → `+0x15C5 = 1`  (**re-enable skills on expire**)
- case `0x99` (153) → `+0x15C6 = 1`  (re-enable potions on expire)
- case `0x9E` (158) → `+0x15C7 = 0`  (stop blocking magic on expire)

Because expire sets `m_bCanUseSkills = 1`, the **apply** side (inverse of the same
switch) clears it to `0` for effect-type **152**. So the only effect-type that disables
casting on the client is **152 (0x98)** — the dedicated "skill lock" effect. The exact
one-to-one match between the SDK offsets `0x15C4..0x15C7` and switch cases
`0x96/0x98/0x99/0x9E` is itself the confirmation that these cases are the gate writers.

## Where BuffType 40 actually goes

In the client's category-4 effect enum (`catalog/enums/rise/combat_skill.toml`,
`Type4SpeedType`), **40 = `BUFF_TYPE_SPEED2`** — a movement-speed effect, alongside
`SPEED`=6, `FREEZE`=22, `STUN`=47, `PROTECTIONMODE`=210.

In the same expire switch these movement effects land on the speed field, not the skill
gate:

- case `0x28` (40, SPEED2) and case `0x2F` (47, STUN) → reset `+0x1553` (speed field) to 100
- case `0x16` (22, FREEZE) → `+0x1553 = 100` (+ clears `+0x2A4`)
- case `0x06` (6, SPEED) / case `0x1C` → `+0x1553 = 100`
- case `0xD2` (210, PROTECTIONMODE) → `+0x15A1 = 0` (`m_bProtectionMode`)

None of `{6, 22, 40, 47}` touch `+0x15C5`. A player under BuffType 40 (or stun/freeze at
this layer) has an altered speed field but an untouched `m_bCanUseSkills`.

## Conclusion

- The client **does not** refuse a cast because BuffType 40 is active. 40 is
  `BUFF_TYPE_SPEED2` (movement speed) in the client's own enum.
- The client's cast refusal is driven solely by `m_bCanUseSkills` (`+0x15C5`), and the
  only effect-type that clears it is **152 (0x98)**. A pin/root that should stop casting
  must carry effect-type 152 (or the server must reject the cast); the "40 = pin/root"
  label from the server group does not correspond to any skill-gate write in the client.
- Sibling gates in the same cluster: teleport (150), potions (153), block-magic (158).

**Method:** client static only — SDK header + `Type4SpeedType` catalog enum + Ghidra
decompile of `FUN_14568b450` (image base 0x140000000) on
`RiseOnline-Win64-Shipping-2026-12-17_unpacked_crcH4.exe`. Game not required (closed).
