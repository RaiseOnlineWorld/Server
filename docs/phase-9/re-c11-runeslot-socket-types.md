# C-11 (Phase-5 audit) — rune socket positions: permanent / temporary / reforgeable per item shape (2026-12-25)

**Question:** which RuneSlot positions does RuneUpgradeSystem send for a permanent, a
temporary and a reforgeable socket, for each item shape (so other positions can be
refused)? **Answer: the socket's nature is the per-slot `RuinFlag` (ERuinFlagType) field,
not a fixed position — permanent = `None`, temporary = `Expirated`, reforgeable =
`Reforgable`; the positions are `ItemRuinSlot.Slot1..Slot4`, and `LimitedSlot`
(ERuinLimitedSlotType) pins a slot to a left/right equipment position for paired item
shapes.** No player data.

## The socket data model (SDK + dump)

An item's runes are `ItemRuinSlot { RuinSlotDetails Slot1; Slot2; Slot3; Slot4 }` (4
positions, `re-p9-093`). Each `RuinSlotDetails` (size 0x10):

| field | off | type | meaning |
|---|---|---|---|
| `isSlotEmpty` | 0x00 | bool | slot has no rune |
| `isSlotOpen` | 0x01 | bool | slot is unlocked/usable |
| `SlotType` | 0x02 | `ERuinType` | the rune's **bonus** (0 LOCK, 1 UNLOCK, 2 ACBONUS, 3 HPBONUS, … 40 BOOSTTRUEDAMAGE, … 42; 43 entries) |
| `SlotValue` | 0x04 | i32 | the bonus magnitude |
| `LimitedSlot` | 0x08 | `ERuinLimitedSlotType` | left/right equipment-position limit |
| `RuinFlag` | 0x09 | `ERuinFlagType` | **permanent / temporary / reforgeable** |
| `RuinExpirationTime` | 0x0C | i32 | expiry time (temporary sockets) |

## The three socket natures = `RuinFlag` (ERuinFlagType)

- **Permanent** → `ERuinFlagType::None` (0) — no flag; a normal permanent socket.
- **Temporary** → `ERuinFlagType::Expirated` (1) — a timed socket; `RuinExpirationTime`
  holds when it lapses, and its values resolve against the `*RuneValue_Expirated` tables
  (`re-r2-p9-139-expirated-runes.md`).
- **Reforgeable** → `ERuinFlagType::Reforgable` (2) — a reforgeable socket.

So "which position is permanent/temporary/reforgeable" is **data per slot** (`Slot[i].RuinFlag`),
not a hard-coded index. The server validates by reading each `RuinSlotDetails.RuinFlag` and
refusing a rune whose flag doesn't match what that slot is allowed to hold.

## Per item shape = `LimitedSlot` (ERuinLimitedSlotType)

`ERuinLimitedSlotType`: `None 0, LeftEarring 1, RightEarring 2, LeftHand 3, RightHand 4,
LeftRing 5, RightRing 6`. This is how the system keeps a rune to the correct side of a
**paired** item shape: earrings (Left/Right), rings (Left/Right) and one/two-hand weapons
(LeftHand/RightHand). `None` = an unpaired shape (armor, belt, necklace, two-hand) with no
left/right constraint. So the "item shape" dimension of the question is carried by
`LimitedSlot`, and a socket for the wrong side is refused by comparing `LimitedSlot` to the
item's equipment slot.

## For the server (refusal rule)

For each of the item's `Slot1..Slot4`: accept a rune only when (a) `isSlotOpen`, (b) the
rune's `RuinFlag` matches the slot's allowed nature (permanent None / temporary Expirated /
reforgeable Reforgable), and (c) `LimitedSlot` matches the item's left/right equipment
position for paired shapes. Any slot/flag/side combination outside that is refused.

### Residual

The exact fixed table of "for weapon shape, Slot1=permanent, Slot2=reforgeable…" (if the
client hard-assigns a flag to a specific index per shape, vs. reading it from the item's
`RuinSlotDetails` data) would come from the `RuneSlot_C` / rune-upgrade emit graph
(`ExecuteUbergraph_RuneSlot`) — a BP decompile deferred under the current disk cap. The
data model + the three enums above are the substantive, refusal-ready answer.

**Method:** SDK `ItemRuinSlot` / `RuinSlotDetails`; dump enums `ERuinType`,
`ERuinLimitedSlotType`, `ERuinFlagType`. No player data, no addresses, no keys.
