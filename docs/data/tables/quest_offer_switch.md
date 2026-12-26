# `content.quest_offer_switch` — switching a quest on or off at an NPC or on the wheel

Mapping: [`../mapping/quest_offer_switch.toml`](../mapping/quest_offer_switch.toml).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 5, Task 2 |
| Table status | guessed (our own table; nothing in it comes from Rise) |
| Approval | approved 2026-12-22 (K230 (3); `_approvals.md`); migration content 0200 |
| Extractor | none |
| Rows | 52, written by `ro-import import` after the import (section 2d); the operator adds others |

## 1. Sources

### 1a. Base sources (Rise)

none. The official server switches quests with `Status` of `QUEST_MANAGER` ([`quest_registration.md`](quest_registration.md)).

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | — | integer | the quest | — | — | no | guessed | server: new |
| `quest_type` | — | smallint | what is switched, as `quest_registration.quest_type`: 1 start, 2 end, 10 wheel for one player, 11 wheel for a party | — | — | no | guessed | server: new |
| `npc_id` | — | integer | the NPC that starts or ends it; 0 = the wheel | — | — | no | guessed | server: new |
| `zone_base_id` | — | integer | the zone the NPC stands in, as `zone / 1000 * 1000`; 0 = every zone | — | — | no | guessed | server: new; compared like `quest_registration.zone_base_id` |
| `is_offered` | — | boolean | true: the registration counts; false: it does not | — | — | no | guessed | server: new; default false |
| `updated_at` | — | timestamptz | when the row was last changed | — | — | no | guessed | server: new; default `now()` |

### 2a. Guessed columns

All, as a table of our own. No column holds a guessed game value.

### 2b. Source columns not imported

none

### 2c. What a row does

A row stands for one registration: quest, type, NPC and zone. It wins over the registration, whether that is active, disabled or missing.

| `quest_type` | `is_offered` true | `is_offered` false |
|---|---|---|
| 1 start | the NPC starts the quest; an ordinary quest ends there too | the NPC neither starts nor ends it |
| 2 end | the NPC ends the delivery | it does not |
| 10, 11 wheel | the wheel can give the quest | it cannot |

- **A delivery that is switched on needs one row:** its **disabled** type 2 registration counts with the start row, because the official data disables both together (14 quests). An own end row is needed only where there is no type 2 registration: `VisitThroktheMiner`, whose NPC is 7204 "Throk the Miner" (confirmed: the forum's quest table names him as the giver of "Crystal Quarry", and our data has `CrystalQuarry` as an active registration of NPC 7204; `docs/research/web/2026-12-22-quests.md` §3 row 1). An end row that is off wins over all of this.
- A row that switches something on without effect is named in the boot log: a quest with an impossible task (`Buy_a_weapon`, gap G-P5-07), or an end row of a quest that is no delivery.
- The rows are read when the content is loaded: a boot or a content reload.
- The client builds an NPC's quest list from its own registrations. A quest that is off there may stay invisible to the player although the server offers it, and one that is on there may stay visible although the server refuses it; the live test decides (Phase 5 Task 9a).

### 2d. Rows

| Quests | Rows, all off | Reason |
|---|---:|---|
| the 18 sponsor quests that only the event NPC 8100 offers | 18 starts at 8100 | K236 (2): no letter has a source, and they would come with the NPC |
| the 15 sponsor quests of NPC 7114 | 24 starts: 15 at 7114, 9 at the event NPC 8100, which is registered for nine of them too | K230 (2): no letter has a source |
| the 10 New Year quests of "Ayaz Ata" 62019 (`DorionQuest/Chat/Xmass/`) | 10 starts at 62019 | they wait for the event (Phase 7 Task 6). Off in build 2026-12-04 anyway; on the official server the event runs since 2026-12-17, so the next build may have them active. **To start the event, set the ten rows to true** |

- The wheel has no row. Its 8 quests that ask for Frost Fist and Fire Fist (20112, 20113) count the two placed in Narun Tower as well (30009, 30014; `ro_content::quest::same_monster`), and the wheel gives them only while that zone is served (`Content::wheel_quests`).
- `tools/ro-import/src/quest_decisions.rs` holds them by quest key and adds the ones that are missing after every import. A migration cannot: our quest numbers exist only after an import.
- A row that exists is never changed. To undo a decision, set `is_offered` to true; **a deleted row comes back** with the next import.
- The 211 quests that the official data does not offer (K219 (3)) have no row and stay off. The three quests of 8325 have none either: they wait with their NPC (K219 (4)).

Example, `VisitThroktheMiner` (quest 316) at a start NPC of the operator's choice, here 7114:

```sql
INSERT INTO content.quest_offer_switch (quest_id, quest_type, npc_id, zone_base_id, is_offered)
VALUES (316, 1, 7114, 7000, true), (316, 2, 7204, 7000, true);
```

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_offer_switch_pkey` | `(quest_id, quest_type, npc_id, zone_base_id)` | one answer per registration |
| Foreign key | `quest_offer_switch_quest_id_fkey` | `quest_id → content.quest_map(quest_id)` `ON DELETE RESTRICT` | the registry never deletes a row, so an import is never blocked by the key itself; a patch that removes a switched quest must be declared (`quest_map.md` rule 5) |
| Foreign key | none on `npc_id` | — | `content.npc_template` is imported: a key would let an operator's row block an import |
| Check | `quest_offer_switch_npc_id_check` | `npc_id >= 0 AND (npc_id = 0) = (quest_type >= 10)` | exactly the wheel has no NPC |
| Check | `quest_offer_switch_quest_type_check` | `quest_type IN (1, 2, 10, 11)` | 12, Collection Race, belongs to Phase 7 |
| Check | `quest_offer_switch_zone_base_id_check` | `zone_base_id >= 0 AND zone_base_id % 1000 = 0` | a zone number such as 7001 would never match |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | An own table instead of changing `quest_registration.status` | that table is imported; the next import would undo the change | K219 (3), K52 |
| 2 | Not named `quest_registration_override` | the key is not the parent's key: 98 quests have no registration to override | — |
| 3 | `updated_at` is filled by the database when a row is added; whoever changes a row sets it | no trigger exists in the schema | — |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Does the client show a quest that its own registrations have off? | nothing in the server | in-game test of Task 9a |

## 6. Verification

- **Rules and constraints:** `crates/ro-content/tests/quests.rs`, `phase5_quests.rs`; the decided rows on the real data: `phase5_quests_real.rs`.
- **Mapping vs migration:** the schema test of group 14d.
