# B8 — GiftVerCpp, RemainingRentalTime, CharacterAnimals.Level (static, 2026-12-23)

## GiftVerCpp  [verified structure]
Reflected RPC `GiftVerCpp` → thunk code_addr **0x14558D110** → real impl **FUN_14566fce0**. The
thunk marshals a gift-version payload and calls the handler: `(version:int, giftEntries:
TArray<0x28-byte struct>, arrayA:TArray<int16>, arrayB:TArray<int16>, trailing:int)`. It is the
gift/event version sync — the client reports/receives its gift version + the gift entry list.
(The exact field names of the 0x28-byte entry are in the handler; not expanded — the shape is
the contract.)

## RemainingRentalTime  [verified field]
`RemainingRentalTime` is an **int32** present on the several item-info/slot struct variants
(SDK lines 87303 @0x10, 87502/88438/88617/88818 @0x0C, 88642 @0x10). It is a **countdown of the
item's remaining rental time** (server-sent). "After its end": the field just holds the
server's value; there is no client-side expiry logic beyond display — when it reaches 0 the
**server** removes/disables the rented item (authoritative; the client reflects it on the next
item update). Separate `RentalTime` / `ItemRentalTime` fields (92385/92453 @0x10) are the
original rental duration (not the live remainder). So for the port: the server counts down and
clears the item; `RemainingRentalTime` is a pure display mirror.

## CharacterAnimals.Level (pet)  [verified]
`struct CharacterAnimals` (size 0x18), one entry per owned pet in `PlayerAnimals`
(MMO_Native_Player +0x29F0) / `PlayerAnimalsDb`:
| field | off | type |
|---|---|---|
| ItemId | 0x00 | int32 (the pet item id) |
| SkillId | 0x04 | int32 (pet skill) |
| **Level** | **0x08** | **int32 — the pet's level** |
| Type | 0x0C | uint8 |
| UnixExprationTime | 0x10 | int32 (absolute unix expiry — a time-limited/rental pet) |
| Flag | 0x14 | uint8 |

So `CharacterAnimals.Level` is the pet's level (int32 at +0x08). Pets expire by an **absolute
UnixExprationTime** (not a countdown like item RemainingRentalTime). For the server: store per
pet {ItemId, SkillId, Level, Type, UnixExprationTime, Flag}; the client reads Level for display
and UnixExprationTime for expiry.

Evidence: SDK header (CharacterAnimals, RemainingRentalTime fields); GiftVerCpp code_addr from
the live harvest + Ghidra. RVAs/offsets are game data; no network addresses / player data / keys.
