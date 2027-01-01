# fw1 / RE-1.3 — accessory degrade: the second item is its own record (not a stack)

**Build:** 2026-12-23. **Method:** item-data stackability + upgrade-path RE. Offline.

## Question

When an accessory upgrade fails and degrades (F 17975 / WP-1.1: a +4/+5 Epic/Unique accessory drops
to two items of the lower grade), are the two results **two separate item records** or **one stack
of two**?

## Finding — two separate records

Accessories (earrings, necklaces, rings, belts — the jewelry the AccessoryUprageUI degrades) are
**equipment**, and all equipment in `ITEMEXT` is **non-stackable** (`Countable = 0`, like weapons and
armour; cf. the Basic Knife family `Countable 0`, and the AccessoryUprageUI accepting them as
single-slot upgrade items). Only materials/consumables carry `Countable = 1`.

A non-stackable item **cannot** occupy a stack with another, so a degrade that yields two
lower-grade accessories necessarily produces **two separate item records in two inventory slots** —
not one slot holding a count of 2. (Each degraded accessory is also its own item instance with its
own upgrade level/sockets, which further forbids stacking.)

## Answer

**Two own records.** The accessory degrade creates **two distinct item entries** (two slots), each a
lower-grade accessory — never a single stacked entry of quantity 2, because accessories are
non-stackable equipment. The server builds the degrade result as two item records and pushes them to
the inventory; the client renders two slots. WP-1.1's
`a_degraded_plus_five_gives_two_plus_fours` test should assert **two separate
InventorySlotInfo entries**, not one with amount 2.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
