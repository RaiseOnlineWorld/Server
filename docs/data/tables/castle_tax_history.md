# `game.castle_tax_history` — the movements of a castle's tax balance

Mapping: [`../mapping/castle_tax_history.toml`](../mapping/castle_tax_history.toml). Balance: [`event_state`](event_state.md).

| Field | Value |
|---|---|
| Kind | dynamic (server-written with each money move, K171) |
| Task group | Phase 11 BATCH21-K (P11-116) |
| Table status | guessed (our layout; the window's keys are verified by RE) |
| Approval | approved by the user on 2026-12-31 (K418 (1)); migration `migrations/game/1029_castle_tax_history.sql` |
| Extractor | none |
| Rows | none at install; one per withdrawal and one per week whose collection moved gold |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client Blueprint | `CDW_MainTaxMenu` (build 2026-12-23; RE 67fa7689b, `docs/phase-11/re-p11-116-cdw-tax-history.md`, and RE ed81c7d1b, `docs/phase-11/re-p11-tranche-091-093-104-105-111.md` P11-104, both on phase-4-item) | `SendHistory` emits `cdw {action: history}`; the answer's `results[]` rows carry `value` (the gold), `created_at`, `clan_name`, `character_name` and `type`; an entry is a treasury movement (the owner leader's `q: withdraw` takes and, where the server logs them, tax collections). RE 8d7a520c7: every field is read with GetStringField and shown as it is; the window never branches on `type` | verified (keys), guessed (the `type` values) |
| Patch notes | PN 10.0.6 (K409 (7)) | the castle's 3 % tax share is assigned to the winning clan weekly | official |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `castle_tax_history_id` | — | bigint | identity; orders two movements of one moment | — | — | no | guessed | server: new |
| `event_id` | — | integer | the castle war; with the next two the key of the castle's `game.event_state` row | — | — | no | guessed | FK `content.event_definition` |
| `zone_id` | — | integer | the castle's state row's zone; NULL = the whole server | — | — | yes | guessed | as `game.event_state.zone_id` |
| `channel_number` | — | smallint | the castle's state row's channel; 0 = the whole zone | — | — | no | guessed | as `game.event_state.channel_number` |
| `clan_id` | `clan_name` (its name) | integer | the clan that owned the castle at the movement | — | — | no | guessed | copied from `game.event_state.owner_clan_id`, which has no foreign key either; the window's `clan_name` is the clan's name now (empty without a clan row) |
| `character_id` | `character_name` (its name) | bigint | the leader who withdrew; NULL for a collection | — | — | yes | guessed | FK `game.character` |
| `kind` | `type` | smallint | 1 a withdrawal, 2 a collection | — | — | no | guessed | `ro_db::CastleTaxEntryKind`; check 1, 2; the window's `type` is the text "1" or "2" (server-defined) |
| `amount` | `value` | bigint | the gold moved | gold | — | no | verified | check > 0; the window's `value` is its decimal text |
| `created_at` | `created_at` | timestamptz | when the gold moved, server clock | — | — | no | guessed | the window gets the event zone's local minute as text (`2026-12-31 11:40`), shown verbatim |

Checks: `kind` 1 or 2; `amount` above 0; a withdrawal names its leader and a collection names nobody
(`(kind = 1) = (character_id IS NOT NULL)`). Indexes: (`event_id`, `zone_id`, `channel_number`, `created_at` DESC,
`castle_tax_history_id` DESC) for the window's page and the event's foreign key; (`character_id`) for its foreign key.

## 3. Who writes and reads it

| Writer / reader | When | Transaction |
|---|---|---|
| `ro_db::EventStateRepo::withdraw_tax_to_box` | a withdrawal of the owner clan's leader (the window's `manage` `withdraw`) | the same as the balance's decrease and the My Orders claim: all three or none |
| `ro_db::EventStateRepo::assign_tax` | the weekly assignment of the owner's share into the balance (K409 (7)), when gold moved and the castle has an owner | the same as the balance's increase (the balance is read under the row's lock first; the entry is the difference) |
| `ro_db::EventStateRepo::tax_history` | the window's `history` page | a read of the newest `ro_game` `HISTORY_PAGE` (50, guessed) rows, joined to `game.clan` and `game.character` for the names |

The per-minute collection into the share not yet assigned (`data.tax_pending`) writes no entry: that gold is not in the
balance until the week assigns it, and an entry a minute would be thousands of rows a week for nothing the window can
take.

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | One row per movement, names joined at the read | K418 (1) approves castle, clan, character, kind, amount and time; a rename shows the new name |
| 2 | No foreign key on `clan_id` | the castle's own `owner_clan_id` has none; clans are disbanded by a mark, not deleted |
| 3 | `ON DELETE RESTRICT` to `game.character` and `content.event_definition` | as the other game tables; characters are not deleted |
| 4 | A collection is the weekly assignment, not the minute's write | the balance the window shows grows only weekly (K409 (7)) |
| 5 | Not append-only in `scripts/db/grants.sql` | as `game.clan_log`; nothing updates or deletes it today |
