# `game.character_auto_loot` — the auto-loot filter of a character (Phase 4 Task 35)

| Field | Value |
|---|---|
| Kind | server table (game schema), new |
| Status | **approved 2026-12-22 (K210 (1))**, built by Task 35 |
| Migration | `migrations/game/0090_character_auto_loot.sql` |
| Rise source | `AutoLootSettings` (SDK), sent by `Server_SetAutoLootingOptions` and `Client_SetAutoLootingOptionsResult` |

## 1. Why it is stored

The client's filter is what the server answers: `Client_SetAutoLootingOptionsResult` (0x1456788F0) copies the record into the controller, and `CheckLootOptions` (0x145677830) reads it there for every item of a box. The client keeps no copy of its own, so an unsaved filter is lost at every login.

## 2. Columns

| Column | Type | Null | Meaning | Rise | Status |
|---|---|---|---|---|---|
| `character_id` | bigint | no | the owner (→ `game.character`), primary key | — | — |
| `item_groups` | smallint[] | no | the item groups auto-loot takes (`AutoLootItemGroup`, 1 to 13); empty takes every group | `ItemKindList` | verified |
| `item_classes` | smallint[] | no | the item classes it takes (`EItemClassQuality`); an item without a class passes | `ItemClassList` | verified |
| `takes_countable` | boolean | no | whether it takes countable items | `IsCounteableLoot` | verified |
| `minimum_sell_price` | integer | no | the lowest price an NPC pays; 0 = no limit | `MinSellPrice` | verified |

**No row** means the character never set a filter: it has every group, the ten classes the options window offers (1, 2, 3, 33, 34, 36, 37, 39, 40, 42), countable items and no price limit. That is the filter of the captured official join (`zone-20261204-141121-multi`, frame 1484).

## 3. How it is written

- By the character save only (K171), once the player set a filter in this entry, and then by every later save of it.
- The server takes only what the options window can send: known groups and classes, each once, and a price that is not negative. Anything else is a violation and changes nothing. A stored row that breaks this is not used (logged); the character then has the default.
