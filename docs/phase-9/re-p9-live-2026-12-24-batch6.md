# Phase-9 live batch 6 (2026-12-24): B2/B3/B12 answered from reads + enums (no triggering needed)

Still in-world (our dev server, client 17.0.0, DLL build 3794, pid 2216). The held-state user-action rows
resolved **without equipping/sitting** — the architecture + enums give the answers directly (the user asked
me to proceed without waiting). Passive reads only. No player/character name or id committed.

## P9-091 (B2) — the sit/stand stance is SERVER-driven (closes G-P4-64)
`m_bResHpType` (EnumProperty @0xF00, `PlayerResHpType` {STANDING 0, SITDOWN 1, DEAD 2, MINING 3, WOOD 4,
FISH 5, FARM 6…}) has **no client-side setter**. The only function that writes it is **`OnResHpType`** — a
server→client **notify event** (the "On…" BP event, present on both `MMO_Native_Player` and
`ModularPlayerCharacter_C`); the only reader is `isSitDown` (a query). There is no `Server_SetResHpType`
request and no local input that flips the byte. ⇒ **the stance comes from the server**: the sit input is
sent to the server, which replies with `OnResHpType(newType)` that sets `m_bResHpType`. G-P4-64 is closed —
the client mirrors the server's stance, it does not set it locally.

## P9-092 (B3) — the EquipmentArray slot of every cosmetic = its `EquipmentType` value
`EquipmentArray[slot]` is indexed by the **`EquipmentType`** enum (the `SlotNumber` field == the index). The
full map (so no equipping is needed to learn the slot codes):
- gear 0–13: Rightear0, Head1, Leftear2, Neck3, Torso4, Shoulder5, WeaponRight6, Waist7, WeaponLeft8,
  Rightring9, Legs10, Leftring11, Hands12, Feet13.
- **[14..23] costume/cosmetic:** 14 COSP_WINGS, 15 COSP_HELMET, 16 COSP_GLOVE, 17 COSP_GLOVE2,
  18 COSP_BREAST, 19 COSP_BAG1, 20 COSP_BAG2, 21 COSP_FAIRY, 22 COSP_TATTOO, 23 COSP_BAG3.
- 24–30 craft tools: CRAFTITEM_TYPE1..5 (24–28), CRAFTITEM_MINING 29, CRAFTITEM_WOOD 30.
- **[31..39] cosmetic/accessory:** 31 COSPITEM_TATTO1, 32 COSPITEM_BADGE1, 33 COSPITEM_BADGE2,
  34 FOOT_BANGLE, 35 HAND_BANGLE, 36 COSP_BAG4, 37 GORGET, 38 MEDAL, 39 PIERCING.
- 100+ special: Weapon100, WeaponSecondary101, WeaponLeftTwo102, WeaponRightTwo103, Face104, None105,
  SlotRing106, SlotEarring107, ArrowSlot108.
⇒ the row's items map to: **costume** → 14/15/18/21/22 (+gloves 16/17), **bag** → 19/20/23/36 (COSP_BAG1-4),
**badge** → 32/33, **bangle** → 34 (foot)/35 (hand), **gorget** → 37. (Live confirmation: the test char had
slots 0–15 gear + 24–29 craft-tools filled; [31..39] empty, matching the cosmetic-slot definition.) B3
answered from the enum — the "item kind and slot code" of [14..23]/[31..39] is this table.
- Cross-link: `EPlayerEquipmentInfoReason::NeedEquipmentViewCoupon (4)` is the refusal when inspecting another
  player's equipment without the **Watcher** coupon (item 508220001, P9-037) — the equipment-view gate.

## P9-101 (B12) — the cape fields (bonus source)
The cape state bytes on the player (all u8): **`PlayerCapeSkinID`** — replicated (on `MMORelplicationComponet`
@293, `NativePlayerState` @907, `MMO_Native_Player` @4125) = the applied cape **skin** id; and
**`CapeTypeId`** (`MMO_Native_Player` @4773) = the cape **type** id. The bonus source (item vs skin vs king)
is discriminated by **`CapeTypeId`** (the type byte), with `PlayerCapeSkinID` carrying the cosmetic skin; the
readers are the cape widgets (`Cape_Wd_C`, `CapeImage_Wd_C`, `CapeColor_Wd_C`) and the stat recalc (per
RE8-26(c)). ⇒ B12's "byte and its readers" = `CapeTypeId@4773` (source/type) + `PlayerCapeSkinID` (skin),
read by the Cape_Wd widgets + recalc. (Which exact `CapeTypeId` value = item/skin/king is the one delta a
source-change would show; the field identity + readers are pinned.)

## Transient rows → capture (not a single-read)
B5 (Magical Looter box requests), B6 (per-cast MagicSendType/location), B9 (web-shop bridge/session over a
zone change), B10 (craft cooldown vs sent UTC) are **transient** — a single live read cannot catch them;
they need a recording (already so-bucketed in re-recordings-triage.md). Not triggered (would be a timing
capture, not a field read).

---
Rows ticked: P9-091 (B2, server-driven — G-P4-64 closed), P9-092 (B3, full slot map), P9-101 (B12, cape
fields). Evidence: live `read_instance`/`read_list_enums`/`read_search_properties` on pid 2216 (build 3794) +
the OnResHpType/isSitDown function set. Game data only (enum/offset/field names, item ids); no player or
character name/id, no network addresses, no keys.
