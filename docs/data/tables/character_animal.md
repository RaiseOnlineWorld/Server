# `game.character_animal` — the mounts and pets a character registered (Phase 4 Task 13)

| Field | Value |
|---|---|
| Kind | server table (game schema), new |
| Status | **approved 2026-12-21 (K202)**, built by Task 13 |
| Migration | `migrations/game/0049_character_animal.sql` (0048 was taken by Task 10) |
| Rise source | the client's `CharacterAnimals` list (`MMO_Native_Player.PlayerAnimals`, `TArray<CharacterAnimals>`; sent by `ClientReciveAnimalsInfo(NewPlayerAnimals)`) |
| Replaces | the refused proposal "animals container 1 in `game.inventory_slot`" (2026-12-21) |

## 1. What the evidence shows (the user's recollection checked)

| Point | Evidence | Verdict |
|---|---|---|
| A mount or pet never stays in the inventory: it is registered and then lives in the "P" list | Shop texts of every mount and pet product: "Right click to register it. Click "P" button to see your pets and mounts. … Lasts 30 days." (`data/cash-shop/products.json`, 22 products). Client bytecode: a right-click on an inventory item of `Kind` 221 (pet), 222 (mount) or 223 opens `Mount_Apply_Info` (`Inventoryv2_C.IsMountPets`); its confirm button sends `PlayerControllerNative.ServerPlayerAnimalExchange((u8) slot index, ItemNum)` and refreshes the inventory 0.2 s later (`Mount_Apply_Info` ubergraph, `PlayerInventoryYenile`) | **confirmed**: registering uses the item up (the inventory is refreshed because the slot empties) and makes an entry of the list |
| The "P" window lists the owned mounts and pets | `Mount_Pets` widget: `Mounts_Load` / `Pets_Load` over `DT_MountInfoDB` / `DT_PetInfoDB`, `ActiveTrue` / `CountActive` against `PlayerAnimals`; it sends nothing (`docs/phase-4/RE.md` P4-RE-16) | **confirmed** |
| From the list the entry goes to the skill bar as a hotkey; the skill brings the mount | `TypeSkillSlot::isMount` (8) of the bar; the entry's `SkillId` is the item's `Effect1`, a `MAGIC_TYPE18` skill of action 2 (mount) or 3 (pet), cast as c2s 0x19 (`re-mount-pet.md` §1; `mount.md` decision 2: 48 of 48) | **confirmed** |
| One character owns several mounts and pets | `PlayerAnimals` is an unbounded `TArray`; the build has 44 mount and 39 pet summon skills | **confirmed** |
| "Activated in the P list" | no network call of the window exists (it only lists and drags to the bar); the activation is the cast of the entry's skill | the list holds what is owned; riding is the skill |

Two side notes from the same texts: every mount and pet product "Lasts 30 days" (the items' `Duration` 720, hours), and the pets "help you to loot items within 25m" (the `Pet_C` Blueprint scans 6000 uu; `DT_PetInfoDB.Radius` is 4500): see the open points of the task report.

## 2. Columns

| Column | Type | Null | Meaning | Rise | Status |
|---|---|---|---|---|---|
| `animal_serial` | bigint | no | identity of the entry: the serial of the item it was made from (K58: drawn once, never reused), so the entry is traceable to the item and can never be registered twice | — (server: new) | — |
| `character_id` | bigint | no | the owner (→ `game.character`) | — | — |
| `item_id` | integer | no | the mount or pet item number (`CharacterAnimals.ItemId`; the key of `DT_MountInfoDB` / `DT_PetInfoDB`; → `content.item`, checked reference) | `ItemId` | guessed (meaning from the live read and the window's join) |
| `expires_at` | timestamptz | yes | the end (`CharacterAnimals.UnixExprationTime`; NULL: none). Set at the registration: the item's own end if it has one, else `Duration` hours later (30 days) | `UnixExprationTime` | guessed |
| `item_flag` | smallint | no | the item's `bFlag` carried over (bound, protected …), so a registered item keeps what it was | — | — |
| `registered_at` | timestamptz | no | when the entry was made (audit) | — (server: new) | — |

Primary key `(animal_serial)`; index `(character_id)` for the load. No foreign key from `animal_serial` (the item row is gone).

**Not stored, by design:**

| What | Why |
|---|---|
| `SkillId` | derived: the item's `Effect1` in the content (`content.item.effect1`); storing it would let content and row disagree |
| `Type` of `CharacterAnimals` | derived: the item's `Kind` (221 pet, 222 mount; official recording of 2026-12-22) |
| `Level` of `CharacterAnimals` | its meaning is not resolved (K85, R-PROTO-1): sent 0, as in every recorded entry; a column comes with its meaning, by a later migration |
| the active entry (ridden mount, pet out) | memory only (K171): a zone or channel change, a logout and a relog start on foot (`re-mount-pet.md` §7: the mount is re-established only if the server re-sends it; guessed) |

## 3. How it is written

- **Registration = one item transaction** (spec §11.4, R-ARCH-7). `ServerPlayerAnimalExchange(slot, ItemNum)` plans an Exchange that gives the item of the slot away (economy row `EItemDeleteOperationType::DeleteOperationShopAnimal`, guessed) and carries a new op "insert entry" with the same serial, end and flag. The repository runs both in **one database transaction**: delete the slot and instance rows, insert the `character_animal` row, write the economy row. The slot stays locked until the commit; memory takes the entry only after the commit (an Exchange). So the item is never in both places and never lost between two writes; a crash before the commit keeps the item, after it the entry.
- **The checks** (nothing the client sends is trusted): the slot lies in the inventory and holds that item number; the item is a mount or pet (`Kind` 222/221) whose `Effect1` is a type-18 action 2/3 skill; a mount has a row of the client's mount table (`content.mount`: the client finds no mesh and runs at speed 0 without one, `0x1456B5620`); no living entry of the same skill exists (a cast names the skill only); the item's end has not passed. A protected item may be registered (K193 (1): a use).
- **Expiry (K191).** The sweep that ends timed items also reads the entries in memory: an ended entry leaves memory at once (the list is sent again, a ridden mount or a pet out of it ends). Its row is deleted by the next entry's load (`DELETE … WHERE character_id = $1 AND expires_at <= now()`, in the load's transaction) and never read: no write per event (K171). An ended entry has no value, so this order cannot duplicate anything.
- **The summon skill on the bar** finds its entry by the skill: the living entry whose item's `Effect1` is the cast's magic id.

## 4. What the client gets

- `ClientReciveAnimalsInfo(NewPlayerAnimals)` on the pawn: the whole list, as the answer to `GetServerQuest` (the official login order) and when an entry ended (guessed). `PlayerAnimals` is no replicated property (not in the class net field tables), and s2c 0x31 carries no animal.
- Per entry: `ItemId` = `item_id`, `SkillId` = the item's `Effect1`, `UnixExprationTime` = `expires_at` in Unix seconds (0: none), `Type` = the item's `Kind`, `Flag` = `item_flag`, `Level` = 0 (recorded on 2026-12-22: an item of flag 10 made an entry of flag 10).
- `ClientUpdateAnimal(isfind false, Info)` on the controller: the one new entry after a registration (recorded; no list beside it) and after a mount or pet of the web shop (guessed: the same).

## 5. Later

A product of the web shop (`content.cash_shop_product_item`, K196) could insert an entry directly, without an item; the row then gets a fresh serial from the item serial source.
