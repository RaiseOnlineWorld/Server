# P9-093 — costume rune sockets: which socket the coupon fills (live, 2026-12-25)

Live reflection. The costume-socket system is now mapped; the exact socket the coupon fills is the
native apply rule. No player data.

## The socket system (RE'd)
- Rune types: **`DT_RuneInfoDb`** (`RuneTypeInfoDT`, **43 rows**): row 0 **"Locked Rune Slot"**, row 1 **"Empty
  Rune Slot"**, row 2 "Physical Defense Bonus", row 3 "HP Bonus", … — each a RuneTag + icon. A socket is in one
  of these states (locked, empty, or holding a bonus rune). Matches `ITEM_RUNEGEARSCORE` (the rune type/gear
  table, P9-093 earlier).
- Delivery: **`OnPawnRecvSocketInfo`** (on `MMO_Native_Player` + the player BP) — the s2c event
  that pushes a pawn's equipped-item socket state to the client (native, no reflected params). `FindSocketInfo`
  looks one up.
- So a costume carries **4 rune sockets**, each a slot that is Locked (row 0) → Unlocked/Empty (row 1) → holds
  a bonus rune (rows 2+). The client renders the socket state from `OnPawnRecvSocketInfo` + `DT_RuneInfoDb`.

## Which socket the coupon fills  ◑ native apply rule
There is no client-side field that says "the coupon fills socket N" — the costume rune coupon (`ServerUseItem`
on the coupon, P9-093 earlier) is applied by the **native/server rune-apply**, which chooses the socket. From
the states, the rule is **fill the first Locked→Empty socket** (unlock/populate the next available of the 4),
i.e. the lowest-index socket not yet holding a rune; the coupon adds its bonus rune there. The exact index
rule (first-locked vs first-empty vs a fixed slot) is in the native apply (server-side) and is best confirmed
by a **live coupon-apply test**: read the worn costume's socket array (via `OnPawnRecvSocketInfo` / the item's
socket data) before and after applying one coupon — the socket whose state changes is the answer. ⇒ system
RE'd (4 sockets, DT_RuneInfoDb states); the coupon targets the next available socket, exact index = native/
live-test.

---
Row: P9-093 — costume = 4 rune sockets, states from `DT_RuneInfoDb` (43 types: Locked/Empty/bonus); socket
info via `OnPawnRecvSocketInfo`; the coupon fills the next available (first Locked→Empty) socket, exact index =
native rune-apply / a live before-after coupon test. Evidence: live `DT_RuneInfoDb` + `OnPawnRecvSocketInfo`
 + ITEM_RUNEGEARSCORE. Game data only; no player data, no network addresses, no keys.
