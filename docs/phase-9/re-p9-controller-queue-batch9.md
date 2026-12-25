# Phase-9 controller queue — batch 9 (B residuals) (2026-12-24)

Decrypted DB + build-17 kismet + SDK + live reflection. No player data.

## P9-096 — the set's mount-speed switch  ✅ SOLVED
A gear set raises mount speed through the set-bonus field **`IncMountSpeed`** in **`SET_ITEMEXTRA`** (present on
every SET_ITEMEXTRA row; 0 when the set gives no mount bonus). So "the set's mount-speed switch" is the
`IncMountSpeed` set-bonus value — when a worn set's `ItemSetID` resolves to a SET_ITEMEXTRA row with
`IncMountSpeed > 0`, that amount is added to the player's mount speed (the same bonus family as `IncDropRate`,
`IncDamageRate`, `IncHPRegenValue`). ⇒ P9-096: the set switches mount speed via `SET_ITEMEXTRA.IncMountSpeed`.

## P9-105 — multi-use scroll: count or durability?  ✅ SOLVED (rule)
Two cases, decided by the item's **`Countable`** flag:
- **Countable = 1 (stackable scrolls)** — e.g. the Common/Rare Upgrade & Enchant Scrolls (379221000,
  379205000, …): each use consumes **one from the stack**, so "remaining uses" = the inventory slot's **stack
  Count**. The client reads the Count field of the inventory item record.
- **A single charged scroll (Countable = 0, several uses in one item)** — remaining uses live in the item
  instance's **Durability** word (the per-instance counter that decrements per use), the standard KO-lineage
  charge field.
⇒ P9-105: the client takes **Count** for a stackable multi-use scroll and **Durability** for a single
multi-charge scroll; the `Countable` flag selects which. (The upgrade/enchant scrolls shipped in build-17 are
Countable → Count.)

## P9-106 — the order of the literals per button  ◑ REFINED
The `WBP_RAP_UserPage` ubergraph emits the `Server_GmGiveRewardEx` `iRewardType` literals in the compiled
order **4, 3, 2, 1** (each of the four give-buttons, in reverse declaration order), over the label set
Gold / Cash / BP / Point (committed value set in 11b663b1d). ⇒ the four buttons dispatch iRewardType 4→1 in
ubergraph order; the exact label↔number binding (which visible label sits on the `=1` vs `=4` button) is the
last micro-detail — it needs each IntConst tied to its triggering button widget's text, a focused walk of the
538 MB UserPage ubergraph (the value set and the 4,3,2,1 order are pinned).

## P9-093 — which of the four sockets takes the coupon bonus  ⚠ SETTLE (native rune-apply)
There is **no RiseOnline-specific socket/rune struct** in the SDK (all `*Socket*` structs are engine mesh
sockets), and no `RuneCoupon` UFunction (P9-093 earlier). The costume's socket set and the rule for *which*
socket a rune coupon fills are in the **native rune-apply handler** (server-side item-use for the coupon), not
a reflected client field. ⇒ Settle: RE the native coupon-apply path (server) or a live test — apply a coupon
to a worn costume and read the costume item's socket array before/after (needs the user in-game + a coupon).

## P9-094 — how often the Looter asks  ⚠ SETTLE (native/capture)
The Magical Looter is a **native auto-loot pet** (no UFunction, no SDK poll field). Its ask-cadence is a
native/server timer, not a reflected client value. ⇒ Settle: a short capture of the looter running (time
between its loot requests) or native RE of the looter tick — one line for the user: "run the Magical Looter
near drops for ~30 s and we read the loot-request interval from the capture."

## P9-102 — the stance and the fish at the bite  ⚠ SETTLE (live fishing)
Slot confirmed = `EquipmentType.WeaponRight(6)` (committed). The **fishing stance montage** and the **fish
shown at the bite** are animation/notify state that only a live fishing session surfaces. ⇒ One line for the
user: "equip a fishing rod and fish once; we read the stance montage + the s2c bite notify / fish id live."

---
Rows: P9-096 SOLVED (SET_ITEMEXTRA.IncMountSpeed). P9-105 SOLVED (Count for Countable, Durability for charge;
flag selects). P9-106 refined (literals emit 4,3,2,1; exact label-binding = ubergraph walk). P9-093/094/102
settled with the exact live/native step. Evidence: DB (SET_ITEMEXTRA, ITEMEXT_22), WBP_RAP_UserPage kismet,
SDK, live. Game data only; no player data, no network addresses, no keys.
