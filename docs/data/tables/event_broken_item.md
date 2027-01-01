# `game.event_broken_item` — the New Year pool of broken items

What the feature is: K411 (23) and K412 (3) (`docs/brainstorm/2026-12-06-decision-log.md`); the event:
[`docs/data/new-year-event.md`](../new-year-event.md) section 3, "Pool of broken items".

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 11 forum work package group 1 (K412 (3)) |
| Table status | guessed (our own table) |
| Approval | approved 2026-12-29 (K412 (3); `_approvals.md`), migration game/1004 |
| Extractor | none |
| Rows | none at install; one per item a failed upgrade to +7 or higher breaks while the New Year event runs |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Patch notes 17.0.0 (17 December 2026), Christmas Present Box | `docs/research/web/2026-12-17-patch-17.0.0.md` "Christmas Present Box" | the box gives a Christmas Stocking with 90 %, an item from a server-wide pool with 10 %; Rare, Epic and Unique items that broke in an upgrade attempt to +7 or higher during the event go into the pool, as +1 | observed |
| Official forum F 31188 (the 2027 text) | `docs/research/guide/forum-2026-12-29.md`; K411 (23) | Common items too (the 2025 and 2026 texts named Rare, Epic and Unique) | observed (K411: applied) |
| Client data, build 2026-12-23 | `dump_ram_ITEMEXT_22.jsonl`, `dump_ram_RATE_INFO_EXCHANGE.jsonl` | Christmas present box 385163000 (kind 95, slot 15, like the Present 385155000) and Christmas stocking 650005260; the box has **no** row in `RATE_INFO_EXCHANGE` (the Present has 134): its content is the server's | verified |

The official server's pool is not visible to the client: the columns are ours.

### 1b. Inspiration (HDKO, K40)

none (HDKO has no such pool).

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_broken_item_id` | — | bigint | the number a draw marks | — | — | no | guessed | identity |
| `event_run_id` | — | bigint | the occurrence of the New Year event whose pool holds the item | — | — | no | guessed | FK `game.event_run` |
| `character_id` | — | bigint | the character whose upgrade broke the item | — | — | no | guessed | FK `game.character` |
| `broken_item_id` | — | integer | the item that broke in an attempt to +7 or higher (the item as it was before the attempt) | — | — | no | guessed | FK `content.item` |
| `pool_item_id` | — | integer | its +1 form: the item a draw gives | — | — | no | guessed | FK `content.item`; the same ladder at grade 1 (decision 4) |
| `broken_at` | — | timestamptz | the server time of the failed upgrade | — | — | no | guessed | the item transaction's time |
| `drawn_at` | — | timestamptz | the server time of the box that gave it | — | — | yes | guessed | NULL = in the pool; set once |
| `drawn_by_character_id` | — | bigint | the character whose box gave it | — | — | yes | guessed | FK `game.character`; set with `drawn_at` |

### 2a. Guessed columns

All, as a table of our own.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `event_broken_item_pkey` | identity | — |
| Foreign keys | `event_broken_item_event_run_id_fkey`, `event_broken_item_character_id_fkey`, `event_broken_item_drawn_by_character_id_fkey`, `event_broken_item_broken_item_id_fkey`, `event_broken_item_pool_item_id_fkey` | `ON DELETE RESTRICT` (R-DATA-2) | an occurrence and a character are never deleted while a pool row names them |
| Checks | `event_broken_item_pool_item_check` | `pool_item_id <> broken_item_id` | the +1 form is another item than the one that broke |
| | `event_broken_item_drawn_check` | `drawn_at` and `drawn_by_character_id` both NULL or both set | a draw names its time and its character together |
| | `event_broken_item_drawn_at_check` | `drawn_at >= broken_at` | no draw before the break |
| Indexes | `event_broken_item_event_run_id_undrawn_idx` | `(event_run_id, broken_at, event_broken_item_id) WHERE drawn_at IS NULL` | the box's read: the oldest undrawn item of the pool |
| | one per foreign key | — | the foreign keys |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Written in the database transaction of the failed upgrade (the anvil's Exchange that destroys the item, beside the Gift of Reclamation's `RecoveryWrite::Keep`); read only when a Christmas present box draws from the pool; no copy in memory | K171 (minimal database access); spec 11.4 | `ro_db::BrokenPoolWrite::Pool` |
| 2 | Pooled: an item of quality Common, Rare, Epic or Unique (armour and weapons, `EItemClassQuality` 1, 2, 3, 33) and their refined forms (5, 35: an Epic or Unique item that was refined is still Epic or Unique, guessed) that a failed anvil attempt to +7 or higher destroys while the New Year event (`christmas`) runs on the server. The accessory window never reaches +7 (its grades stop at +5); relics and Nyra never break | official (patch 17.0.0, F 31188, K411 (23)); the refined classes guessed | `ro_game::broken_pool` |
| 3 | The pool belongs to one occurrence of the event (`event_run_id`): a box draws only from the pool of the occurrence that runs; the next season starts with an empty pool and older rows stay as a record | the patch speaks of the pool of the event (guessed) | — |
| 4 | The +1 form is the item of the same ladder at grade 1 (`Sunshard (+7)` → `Sunshard (+1)`); a refined item goes down its refined steps, is restored to its plain form at its first refined step (`+7.1` → `+7`) and goes on down to +1. An item whose ladder does not reach a plain +1 is not pooled | the patch: "as +1"; the restoration: guessed | `ro_content::UpgradeTable::first_grade` |
| 5 | A drawn item leaves the pool (drawn once); it is given as a fresh item: one piece, no runes, the item's own duration, no flag | not published (guessed, K412 (3) suggestion) | `ro_game::broken_pool` |
| 6 | A box draws the **oldest** undrawn item of the pool (by the time it broke, then by its number) | not published (guessed): deterministic, and every item reaches a box in the order it broke | `ro_db::BrokenItemPool::oldest_undrawn` |
| 7 | The draw: one roll per box, 10 % the pool (official), else one Christmas Stocking; a 10 % roll that finds the pool empty, or a box opened while no New Year event runs, gives the Stocking too (guessed) | patch 17.0.0 (10 %, the Stocking); the empty pool: guessed | `ro_game::broken_pool` |
| 8 | A draw is one item transaction (an Exchange): the box is taken, the pooled item received, and the row marked with `UPDATE … WHERE drawn_at IS NULL` in the same database transaction; no row changed refuses the whole transaction (`POOL_ITEM_TAKEN`), the box is kept and the player may open it again | spec 11.4: the database decides that an item is drawn once, also for two boxes at once | `ro_db::BrokenPoolWrite::Draw` |

The guessed rows are registered in `docs/phase-8/guessed-values.md`, section "The New Year pool of broken items".

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Whether a drawn item leaves the official pool, whether its runes stay, what the box gives while the pool is empty, which pool item a box gives (oldest, random) | decisions 5, 6, 7 | an official recording of several boxes; the user |
| 2 | Whether the official Present Box draw is a Fortune Teller wheel answer (`Client_ExchangeItemRunResult`) with the pooled item; ours answers with the item as the won lot | the wheel's look | RE peer, an official recording |
| 3 | The purge of old rows (seasons that ended) | the table's growth | later follow-up |

## 6. Verification

`crates/ro-db/tests/item_repo.rs` (`a_broken_item_goes_into_the_pool_and_is_drawn_once`, Postgres, the constraints and
the restriction of an occurrence's deletion) and `crates/ro-db/tests/repo_memory.rs`
(`memory_a_broken_item_goes_into_the_pool_and_is_drawn_once`) through `crates/ro-db/tests/event_broken_item/mod.rs`
(the same steps: two broken items of two characters, the oldest read first, a draw once, a second draw refused, an
empty pool read as none, another occurrence's pool apart).

The game side: `crates/ro-game/src/broken_pool/tests.rs` (the rules: +7 or higher, the four qualities, the New Year's
status line, the 10 % of the roll), `crates/ro-game/src/broken_pool/desk.rs` (the desk's answer),
`crates/ro-content/src/upgrade/tests.rs` (the +1 form) and `crates/ro-game/tests/upgrade/broken_pool.rs` (through the
instance: a failed +7 during the event pools the +1, outside the event or after a success nothing; a box on the 10 %
reads the pool and gives the item with its mark, on the 90 % or an empty pool or outside the event the Stocking, a
refused draw keeps the box).
