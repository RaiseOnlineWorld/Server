# P11-056 — costume rune coupon: which of the 4 sockets takes the bonus (static settle, 2026-12-31)

**Question (B4 / G-P4-170):** the coupon is an ordinary `ServerUseItem` aimed at the worn costume's slot (prior
RE `re-p9-093-099-user-actions.md`, commit 7e81d77a2); the server writes the item back; **which of the 4 rune
sockets takes the bonus was not read** (the coupon was not spent). Does any BP/struct reveal the socket-selection
rule? Source: SDK `ItemRuinSlot`/`RuinSlotDetails` + dump enums + a fresh kismet read of the rune widgets
(`RuneSlot`, `RuneDialog_C`, `ItemToolTipRuneSlot_C`). No PII.

## The socket data model (settled)
A costume carries **4 rune sockets** = `ItemRuinSlot { RuinSlotDetails Slot1; Slot2; Slot3; Slot4 }`. Each
`RuinSlotDetails` (0x10):

| field | off | type | meaning |
|---|---|---|---|
| `isSlotEmpty` | 0x00 | bool | the slot holds no rune |
| `isSlotOpen` | 0x01 | bool | the slot is unlocked/usable |
| `SlotType` | 0x02 | `ERuinType` | the rune bonus (0 LOCK, 1 UNLOCK, 2 ACBONUS, 3 HPBONUS, … 42; 43 rows in `DT_RuneInfoDb`) |
| `SlotValue` | 0x04 | i32 | the bonus magnitude |
| `LimitedSlot` | 0x08 | `ERuinLimitedSlotType` | left/right pin for paired shapes (None/LeftEarring/RightEarring/LeftHand/RightHand/LeftRing/RightRing) |
| `RuinFlag` | 0x09 | `ERuinFlagType` | permanent (None 0) / temporary (Expirated 1) / reforgeable (Reforgable 2) |
| `RuinExpirationTime` | 0x0C | i32 | expiry (temporary sockets) |

Socket state is pushed to the client by s2c `OnPawnRecvSocketInfo` (native, no reflected params) and rendered
against `DT_RuneInfoDb` (row 0 "Locked Rune Slot", row 1 "Empty Rune Slot", rows 2+ = bonuses).

## Which socket the coupon fills — NOT a client decision (confirmed statically)
- The coupon application carries **no rune-socket index**: it is a use-item aimed at the costume's inventory
  slot (the use-item path rides TCP 0x19; there is no UDP `ServerUseItem` RPC and no `ServerRune*` apply RPC in
  the dump). The server writes the upgraded item back.
- **Kismet confirms no client socket-pick:** across the rune widgets (`RuneDialog_C`, `RuneSlot`,
  `ItemToolTipRuneSlot_C`) there is **no client function that sends a chosen rune-socket index to the server**
  for a coupon — `RuneDialog_C` is a display/tooltip god-widget (anvil/auction/bags aggregated); the only
  socket references are reads of `RuinSlot`/`Slot1`/`Slot2` for rendering. So the client neither chooses nor
  transmits the target socket.
- Therefore the socket selection is the **native/server rune-apply rule**. From the slot states
  (`isSlotOpen`/`isSlotEmpty`), the natural rule is **fill the first open+empty socket (lowest index of Slot1..
  Slot4 that is unlocked and holds no rune)** — but the exact index rule (first-open vs first-empty vs a fixed
  per-shape index) is decided server-side and is **not readable from any client BP or struct**.

## Verdict — **partly**
The socket **system** is fully settled statically (4 sockets, `RuinSlotDetails` fields, the three enums), and it
is settled that **the client does not pick the socket** — the coupon is a plain use-item with no socket index,
so the choice is native/server-side. Which specific socket the bonus lands in needs **either** a Ghidra read of
the native rune-apply **or** a recording: apply one coupon to a worn costume and compare the costume's socket
array (`OnPawnRecvSocketInfo` / the item's `ItemRuinSlot`) before and after — the socket whose state changes is
the answer. (Officially also wants a recording of two enhancements.)

### Native follow-up for the main session (Ghidra on build-17, base 0x140000000)
Find the rune/coupon apply native (the handler that writes a new rune into one of `ItemRuinSlot.Slot1..Slot4`
on a costume after a kind-coupon use-item) and read its socket-choice branch (first `isSlotOpen && isSlotEmpty`
vs fixed index). Entry point to anchor from: the use-item kind dispatch for the costume-rune coupon on the
zone-TCP 0x19 handler.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
