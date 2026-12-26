# `content.spin_board_group` — one wheel of the spin board: price, conditions, daily limit

Mapping: [`../mapping/spin_board_group.toml`](../mapping/spin_board_group.toml). Rules and tests: the pure parts of Phase 7 Task 28.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7 Task 28 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P6); migration content/0335_spin_board.sql |
| Extractor | none |
| Rows | 3 wheels of the client, switched off; wheel 5 (5,000,000 gold), on (K247 (2)), migration content/0543 |

## 1. Sources

### 1a. Base sources (Rise)

SDK SpinBoardEvent (client asset SpinGroupInfo).

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `group_type` | `GroupType` | smallint | key; number of the wheel | — | — | no | guessed | 1, 2, 3 in the order of the assets |
| `group_name` | `SpinGroupName` | text | name the window shows | — | — | no | verified | SDK SpinBoardEvent, asset SpinGroupInfo |
| `price_type` | `SpinPriceType` | smallint | how a spin is paid; 0 (no price) is refused | — | SpinBoardPriceType | no | verified | SDK SpinBoardEvent, asset SpinGroupInfo |
| `price` | `SpinPrice` | bigint | price of one spin | — | — | no | verified | SDK SpinBoardEvent, asset SpinGroupInfo |
| `required_empty_weight` | `NeedEmptyWeight` | integer | carrying capacity that must be free before a spin | — | — | no | verified | SDK SpinBoardEvent, asset SpinGroupInfo |
| `requires_premium` | `NeedPremiumForSpin` | boolean | only with a premium | — | — | no | verified | SDK SpinBoardEvent, asset SpinGroupInfo |
| `required_level` | — | smallint | lowest level; NULL = none | — | — | yes | guessed | 80, official forum F20152 |
| `daily_spin_limit` | — | smallint | spins of a character a game day; NULL = none | — | — | yes | guessed | 50, official PN 11.0.4; per character and day is guessed |
| `is_enabled` | — | boolean | offered to players | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `group_type` | 1, 2, 3 in the order of the assets |
| `required_level` | 80, official forum F20152 |
| `daily_spin_limit` | 50, official PN 11.0.4; per character and day is guessed |
| `is_enabled` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `spin_board_group_pkey` | `(group_type)` | |
| Check | `spin_board_group_group_name_check` | `btrim(group_name) <> ''` | |
| Check | `spin_board_group_price_type_check` | `price_type BETWEEN 1 AND 4` | |
| Check | `spin_board_group_price_check` | `price > 0` | |
| Check | `spin_board_group_required_empty_weight_check` | `required_empty_weight >= 0` | |
| Check | `spin_board_group_required_level_check` | `required_level > 0` | |
| Check | `spin_board_group_daily_spin_limit_check` | `daily_spin_limit > 0` | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 0 | **The number of a wheel has a meaning in the client's window:** 1 free, 2 bronze, 3 silver, 4 gold key, 5 the player's gold. So the wheel that costs gold is number 5 | the window chooses the picture and the balance beside the price by it (`docs/phase-7/re-events.md`, "The windows' own code") | client Blueprint |
| 0a | A wheel that is on must cost gold and hold items for the bag, each in one slot; the server does not start with any other | the server pays nothing else, and a refusal after the draw would be a free second try | server: new |
| 1 | Seeded switched off (1 to 3) | the three lists are equal weights over plain armour and two of them are identical: they look like samples, not like the official wheel (`docs/phase-7/client-event-assets.md`) | client asset |
| 2 | No price is refused | a wheel for nothing would create items without end | design |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Do the official wheels of the clan socket use these groups? | nothing; the window works with any number of fields | capture of one spin |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
