# `game.event_state` — persistent state of an event between runs: owner clan or nation, next state change, treasury

Mapping: [`../mapping/event_state.toml`](../mapping/event_state.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14h |
| Table status | guessed (typed columns from CDWOptions and SevenFoldOptions (verified); the data keys are this design (guessed)) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | written by the server; one row per event and scope (Castle Defense War, Sevenfold; bonus events since Phase 7 Task 24: `state` 0, `data` = `{"percent": n}`, the rate of the last start there) |
| Depends on | content.event_definition; 14f content.zone_definition |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | CDWOptions {MinTaxPercent, MaxTaxPercent, MaxTaxGoldBalanceValue, OwnerClanId, OwnerClanAllianceID, TaxGoldBalance, LunaskarTaxPercent, ProteanTaxPercent}, SevenFoldOptions {OwnerNation, OwnerClanId, EventState, dtNextStateChange, dtCancel} in RiseOnline-Win64-Shipping_SDK-Ingame.h | fields | verified |
| Enums | ECastleDefenseWarStatement, ESevenFoldState | state per module | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| castle_sieges (master_knights, war_day …), king_systems | castle owner and taxes per row | one wide table per event with hard-coded columns | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_id` | — | integer | Event | — | — | no | guessed | server: new |
| `zone_id` | — | integer | Zone the state belongs to; NULL = the whole server (K289, game migration 0542: the former 0 had no zone row): the bonus rate of an event everywhere and the run memory of an attached event of no zone (P9-281) | — | — | yes | guessed | server: new |
| `channel_number` | — | smallint | Channel; 0 = the whole zone (Server_RegisterCDWTaxPrice takes a ChannelId) | — | — | no | guessed | server: new |
| `state` | `EventState` | smallint | Module state (ECastleDefenseWarStatement or ESevenFoldState); the enum is chosen by the event module | — | — | no | verified | SevenFoldOptions.EventState; CDW status update enum unresolved: ECastleDefenseWarStatement or ESevenFoldState, chosen by the module |
| `next_state_change_at` | `dtNextStateChange` | timestamptz | When the state changes next (also CDW NextDate) | — | — | yes | verified | DateTime |
| `cancel_at` | `dtCancel` | timestamptz | Cancellation time | — | — | yes | verified |  |
| `owner_clan_id` | `OwnerClanId` | integer | Owning clan (clan table: Phase 6) | — | — | yes | verified | int32 |
| `owner_alliance_id` | `OwnerClanAllianceID` | integer | Owning alliance | — | — | yes | verified | int32 |
| `owner_nation` | `OwnerNation` | smallint | Owning nation | — | Nation | yes | verified | uint8 enum |
| `gold_balance` | `TaxGoldBalance` | bigint | Collected tax gold of the owner (money: bigint, checked arithmetic) | — | — | yes | verified | int64 |
| `data` | — | jsonb | Remaining module fields, e.g. Castle Defense War {minimum_tax_percent, maximum_tax_percent, maximum_tax_gold_balance, lunaskar_tax_percent, protean_tax_percent}; validated by the module schema on load and write. The castle tax (K409 (7), PN 10.0.6): `tax_pending` (bigint gold: the owner's share collected and not yet assigned to `gold_balance`) and `tax_assigned_week` (Unix seconds of the Monday 00:00 of the last week assigned; a week is assigned once) | — | — | no | guessed | keys from CDWOptions; names and grouping are this design |
| `updated_at` | — | timestamptz | Last write | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_id` | server: new |
| `zone_id` | server: new |
| `channel_number` | server: new |
| `data` | keys from CDWOptions; names and grouping are this design |
| `updated_at` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Unique | event_state_event_id_zone_id_channel_number_key | UNIQUE NULLS NOT DISTINCT (event_id, zone_id, channel_number) | one row per event, zone and channel, the whole server (NULL) counted once; it replaced the primary key event_state_pkey when zone_id became nullable (K289, game 0542) |
| Foreign key | event_state_event_id_fkey | → content.event_definition ON DELETE RESTRICT |  |
| Foreign key | event_state_zone_id_fkey | zone_id → content.zone_definition ON DELETE RESTRICT | 14f (negative provisional ids allowed there); created by the cross-group migration game 0010 (ruling P64); holds only for a set zone (K289) |
| Check | event_state_gold_balance_check | gold_balance IS NULL OR gold_balance >= 0 |  |
| Check | event_state_data_check | jsonb_typeof(data) = 'object' |  |
| Index | event_state_zone_id_idx | (zone_id) | N-28; game 0010 (P64) |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One generic table with the shared owner columns typed | castle and Sevenfold both have owner, next change and state; money is typed bigint (R-RUST-3), small settings in data | SDK |
| 2 | `gold_balance` of the castle is written only relatively: the director adds the share of the tax (at most once a minute, up to the cap), the leader's withdrawal subtracts inside the item transaction that gives the gold. Both name `owner_clan_id` in their condition | an absolute write would bring back gold that was withdrawn meanwhile (Phase 7 Task 23b) | design |
| 3 | A change of the owner leaves `gold_balance` as it is: the gold belongs to the castle | guessed; asked with Phase 7 Task 23b | design |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | MaxTaxGoldBalanceValue: a cap of the balance? (meaning from the name; RE 7-18 reads it so too). **Value observed** (P11-055, 2026-12-29): 4,000,000,000 in every recorded official session of 2026-12-10 to 2026-12-26; our setting `castle_war.maximum_tax_balance` holds it since content 0926. Whether the official balance stops there stays guessed | nothing (the shown value is right) | an official castle whose balance reaches 4,000,000,000 |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
- A negative balance is refused.
