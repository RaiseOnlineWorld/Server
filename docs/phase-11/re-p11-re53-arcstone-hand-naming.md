# RE-5.3 — Arcstone hands: is the client's naming mirrored (one-hand in left hand)?

**Build:** 2026-12-23 (live client 3794). **Method:** offline verified enums
(`catalog/enums/rise/item.toml`) + SDK header. No client.

## Question

The official text says Arcstones are right-hand only (Dagger left, Bluewing Bow either); K329 (our
side) counts one-hand Arcstones in the **left** hand. Is the client's naming mirrored?

## Finding

### Arcstones are grouped by weapon CATEGORY, not by hand side

`ERuneStoneGroupType` (verified) groups Arcstones/RuneStones by equipment **kind**, with weapon
entries:

- `Weapon_OneHand` = 10
- `Weapon_TwoHand` = 11
- `Weapon_Shield` = 12

(plus Armor_*/Jewelry_*/Tools_Gathering/Reforgable*). **There is no left-hand vs right-hand
Arcstone group** — a "one-hand Arcstone" is `Weapon_OneHand` regardless of which physical hand the
weapon ends up in; an off-hand item (shield / off-hand dagger) uses `Weapon_Shield`.

### Hand placement comes from the WEAPON's equip slot, not the Arcstone

`EEquipmentSlotDef` (verified) distinguishes the two weapon slots:

- `WeaponRight` = 6
- `WeaponLeft` = 8

So which hand a weapon (and therefore its socketed Arcstone) occupies is decided by the **weapon
item's equip slot** (`WeaponRight` / `WeaponLeft`), e.g. a main one-hand weapon in `WeaponRight`,
a dagger/shield off-hand in `WeaponLeft`. The client visual side matches: `weaponRight*` /
`weaponLeft*` mesh/fx/transform fields on the look struct, and `EquippedSlotItemWeaponRight` on the
player. The Arcstone itself carries only its `ERuneStoneGroupType` category.

## Answer

**No — the client's Arcstone naming is not hand-mirrored.** The client keys Arcstones by weapon
**category** (`Weapon_OneHand` / `Weapon_TwoHand` / `Weapon_Shield`), and the left/right placement
is a property of the **weapon's equip slot** (`EEquipmentSlotDef::WeaponRight` 6 / `WeaponLeft` 8),
not of the Arcstone. So the official "right-hand only / Dagger left / Bluewing Bow either" rule is
expressed through which weapon slot accepts the weapon, while the Arcstone is just OneHand/TwoHand/
Shield. K329's "one-hand Arcstones counted in the left hand" is our own slot bookkeeping; the client
does not carry a mirrored left/right Arcstone naming to match or contradict — it is slot-driven.

**Open (server/rule):** the exact weapon→slot acceptance (which specific weapons go WeaponRight vs
WeaponLeft, Bluewing Bow "either") is governed by each weapon item's slot in the item data /
equip-validation, not by the Arcstone group — a per-item slot check, separate from this Arcstone
grouping.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
