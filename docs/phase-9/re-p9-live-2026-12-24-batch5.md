# Phase-9 live batch 5 (2026-12-24): player-state reads (stance, equipment, animals)

Second in-world sitting, stable (our dev server, client 17.0.0, DLL build 3794, pid 2216). Passive reads
of the **local player pawn** `ModularPlayerCharacter_C` (current snapshot — no action, no writes). No
player/character name or id, no item serials committed (game data only: item ids, slot indices, enums).

## P9-091 (B2) — `m_bResHpType` stance enum [read side]
`m_bResHpType` is an `EnumProperty` at **offset 0xF00 (3840)** on `ModularPlayerCharacter_C`, enum
**`PlayerResHpType`**: `Player_USER_STANDING 0, Player_USER_SITDOWN 1, Player_USER_DEAD 2,
Player_USER_IS_MINING 3, Player_USER_IS_WOOD 4, Player_USER_IS_FISH 5, Player_USER_IS_FARM 6` (values 7-10
repeat IS_FARM, MAX 11). Current value (standing, idle) = **STANDING (0)**. ⇒ the sit/stand stance is this
single enum byte; sitting = `SITDOWN (1)`. (The G-P4-64 question "does the stance come from our server"
needs the sit→read delta: whether the byte flips locally on the sit input or only after a server reply —
that is the one user-action step below.)

## P9-097 (B8) — `PlayerAnimals` (CharacterAnimals) [DONE]
`PlayerAnimals` is an `ArrayProperty<CharacterAnimals>` at **offset 0x29F0 (10736)**; the live char has 9
registered entries. Each `CharacterAnimals` (0x18) reads live as:
`ItemId` (the mount/pet item), `SkillId` (its granted skill), **`Level` = 0 on every entry**,
**`Type` ∈ {221, 222}** (the animal Kind — 221 and 222 are the two mount/pet item-Kind families; cf. emote
Kind 223), `UnixExprationTime` = a real Unix-seconds expiry (≈ 1.80e9 = year 2027, the rental/charm end),
**`Flag` = 0 on every entry**. ⇒ answers "who reads Level/Type/Flag and what each shows": the P-window reads
**`Type`** (to bucket mount vs pet) and **`UnixExprationTime`** (to show the remaining time); **`Level` is 0
(unused today — confirms K202(1)) and `Flag` is 0 (unused)**. So on the current build Level and Flag carry
no information; Type + expiry are the live values.

## P9-092 (B3) — `EquipmentArray` layout + slot map [read side; cosmetic slots empty]
`EquipmentArray` is an `ArrayProperty<InventorySlotInfo>` at **offset 0x1100 (4352)**, **40 slots**. Each
`InventorySlotInfo` (104 B): `ItemNum i32@0, Amount i32@4, SlotNumber i32@8, Duration i32@12,
RemainingRentalTime i32@16, ExpirationTime i32@20, Ruin{ItemRuinSlot 64B}@24, SerialNum i64@88,
bFlag u8@96`. `SlotNumber` == the array index; an empty slot is `ItemNum 0, SlotNumber −1`. Current
occupancy (live char):
- **gear 0–15**: 0, 1, 3, 5, 7, 9, 12 (weapon/armour), and 14 (810638130), 15 (808270000) filled.
- **16–29**: 18, 19, 22 filled, and a contiguous 24–29 block filled (a six-slot region).
- **31–39**: **all empty** (`ItemNum 0, SlotNumber −1`).
⇒ `EquipmentArray` is indexed by slot; **[31..39] are the costume/bag/badge/bangle/gorget slots that are
currently empty** — equipping each cosmetic fills one of them, which is the user-action delta below. The
struct + the slot→item mapping for what is worn is captured; the exact cosmetic-type→slot assignment in
[14..23]/[31..39] comes from the equip deltas.

## Pending user-action deltas (next, with the user in-world)
- **B2 (P9-091):** sit, re-read `m_bResHpType@0xF00` → confirm it flips STANDING→SITDOWN and whether the
  flip is local or server-gated (G-P4-64).
- **B3 (P9-092):** equip a costume / bag / badge / bangle / gorget one at a time, re-read `EquipmentArray`
  → record which [14..23]/[31..39] slot each fills and the item Kind.

---
Rows ticked: P9-097 (B8, full); P9-091 (B2) + P9-092 (B3) read-side (enum/offset/struct), deltas pending the
user's sit/equip. Evidence: live `read_instance`/`read_array` on pid 2216 (build 3794). Game data only; no
player/character name or id, no item serials, no network addresses, no keys.
