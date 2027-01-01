# `game.clan` — a clan and its balances

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0230_clan.sql`, `migrations/game/0511_clan_bank_gold.sql`, `migrations/game/0920_clan_waits.sql` |
| Rows | none at install |

## 1. Sources

| Source | What it gives |
|---|---|
| SDK struct `ClansDataStruct` | number, flag, nation, name, notice, leader, point fund, cape, alliance, creation time |
| client event `create-clan` (P6-R3, `docs/phase-6/re-clan.md`) | symbol, description, application type, lowest level and points |
| F 31205, PN 12.0.0, PN 12.0.1 (`docs/research/web/tables/02-clan.md`) | Clan Premium, one ally, the week without one |
| client window `ClanDonate` | a clan holds gold, battle points and Rise Cash |
| recorded clan socket, `handshake_login`, object `clan` | `grade`, `max_member`, `parent_id`, `cape_skin_id`, `is_premium`, `premium_end_at`, `premium_type`: the client build knows Clan Premium |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `clan_id` | `ClansDataStruct.ID` | integer identity | — | no | verified |
| `name` | `ClansDataStruct.Name` | text | — | no | verified |
| `nation` | `ClansDataStruct.Nation` | integer | enum: Nation | no | verified |
| `type_flag` | `ClansDataStruct.Flag` | smallint | enum: EClanTypeFlag | no | verified |
| `grade` | `NativePlayerState.PlayerClanGrade` | smallint | from the level of the Main Hall | no | verified |
| `notice` | `ClansDataStruct.MOTD` | text | — | no | verified |
| `description` | `create-clan description` | text | — | no | verified |
| `symbol` | `create-clan symbol` | integer | — | no | verified |
| `application_type` | `create-clan application_type` | smallint | — | no | verified |
| `minimum_level` | `create-clan min_level` | integer | — | no | verified |
| `minimum_points` | `create-clan min_point` | bigint | — | no | verified |
| `leader_character_id` | `ClansDataStruct.Leader` | bigint | — | no | verified |
| `cape_id` | `ClansDataStruct.CapeSkinID` | smallint | NULL = none | yes | verified |
| `alliance_parent_clan_id` | `ClansDataStruct.AllianceID` | integer | the clan that leads the alliance; NULL = this clan leads one or has none | yes | verified |
| `alliance_left_at` | — | timestamptz | the last alliance ended; a new one after 7 days (PN 12.0.1) | yes | guessed |
| `gold` | — | bigint | gold of the clan | no | guessed |
| `battle_points` | `ClansDataStruct.ClanPointFund` | bigint | donated battle points (loyalty, national points) | no | verified |
| `cash` | — | bigint | donated Rise Cash | no | guessed |
| `action_points` | — | bigint | donated action points | no | guessed |
| `bank_gold` | `OnClientClanBankaList.NewClanBankaGold` | bigint | coins in the Clan Bank (section 7) | no | verified |
| `premium_ends_at` | — | timestamptz | end of the Clan Premium (K227 (2)); NULL = never bought | yes | guessed |
| `is_premium_nation_change_used` | — | boolean | the one free faction change of the running Clan Premium was used | no | guessed |
| `created_at` | `ClansDataStruct.CreateTime` | timestamptz | — | no | verified |
| `name_changed_at` | — | timestamptz | — | yes | guessed |
| `disbanded_at` | — | timestamptz | NULL = the clan lives | yes | guessed |
| `pending_name` | — | text | a bought name that does not show yet (section 8) | yes | guessed |
| `pending_name_at` | — | timestamptz | when `pending_name` becomes the name (section 8) | yes | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `clan_pkey` | PRIMARY KEY (clan_id) |
| `clan_leader_character_id_fkey` | FOREIGN KEY (leader_character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `clan_cape_id_fkey` | FOREIGN KEY (cape_id) REFERENCES content.clan_cape (cape_id) ON DELETE RESTRICT |
| `clan_alliance_parent_clan_id_fkey` | FOREIGN KEY (alliance_parent_clan_id) REFERENCES game.clan (clan_id) ON DELETE RESTRICT |
| `clan_name_check` | CHECK (char_length(name) BETWEEN 3 AND 21) |
| `clan_grade_check` | CHECK (grade BETWEEN 0 AND 6) |
| `clan_minimum_check` | CHECK (minimum_level >= 0 AND minimum_points >= 0) |
| `clan_balance_check` | CHECK (gold >= 0 AND battle_points >= 0 AND cash >= 0 AND action_points >= 0 AND bank_gold >= 0) |
| `clan_alliance_check` | CHECK (alliance_parent_clan_id <> clan_id) |
| `clan_disbanded_check` | CHECK (disbanded_at IS NULL OR (gold = 0 AND battle_points = 0 AND cash = 0 AND action_points = 0 AND bank_gold = 0 AND alliance_parent_clan_id IS NULL)) |
| `clan_name_key` | unique index (lower(name COLLATE "C")) WHERE disbanded_at IS NULL |
| `clan_pending_name_check` | CHECK ((pending_name IS NULL) = (pending_name_at IS NULL) AND (pending_name IS NULL OR char_length(pending_name) BETWEEN 3 AND 21)) |
| `clan_pending_name_key` | unique index (lower(pending_name COLLATE "C")) WHERE disbanded_at IS NULL AND pending_name IS NOT NULL |
| `clan_leader_character_id_key` | unique index (leader_character_id) WHERE disbanded_at IS NULL |
| `clan_alliance_parent_clan_id_key` | unique index (alliance_parent_clan_id) |
| `clan_leader_character_id_idx` | index (leader_character_id) |
| `clan_cape_id_idx` | index (cape_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The four balances are columns here and are written only by `ro-db::repo::clan`, relative to the stored value | one owner; two purchases at once never overdraw (`clan_balance_check`) |
| 2 | Every change of a balance writes a `clan_log` row in the same transaction | the sum of the rows of a currency is the balance; a test holds it |
| 3 | A disbanded clan stays as a row with balances of 0 | its diary keeps a parent; the name and the leader are free at once (partial unique indexes) |
| 4 | `battle_points` is what the code calls `loyalty` and the client national points | the official word |
| 5 | The unique index on `alliance_parent_clan_id` allows one child | one ally (PN 12.0.0); that neither side has another is checked with both rows locked |
| 6 | `grade` is stored although the Main Hall decides it | it is sent with every member and written in the transaction that finishes the hall |

## 5. Open questions

- What happens to the balances of a disbanded clan was question U10 of the plan; K273 (4) answered it: a clan whose treasury holds gold (or whose Clan Bank holds coins or items) cannot be disbanded, so no gold is lost. Its other balances (battle points, cash, action points) the repository still loses, with a diary row each.
- The values of `application_type` are the selected index of the client's combo box: 0 Join (an applicant who meets the level and battle points joins at once), 1 Request (the leader accepts; the default), 2 Decline (no applications) (RE-2.2, phase-4/re e04f8ab25, 2026-12-29; catalog facts `socketio.clan.application_type`; built by WP-2.4). This answers the `application_type` half of question R2. A clan founded in game before Phase 11 stored 0 from the old default, which then meant nothing; game migration 1046 turns those clans into Request (K424 (1)).
- Answered: the wire's `Flag` is an `EClanTypeFlag`, a plain byte of 8 bits with no enum attached (`docs/phase-4/re-live-batch2-20261223.md` P6-R6b; P9-298, G-P6-03 closed); the recorded clan has 1.
- The grade of a clan without a Main Hall is in no source; the caller gives it.

## 6. Verification

`crates/ro-db/tests/clan_repo.rs`: `clan_name_is_unique_without_case_and_a_character_has_one_clan`, `money_moves_once_and_a_kick_pays_what_the_clan_has`, `concurrent_spending_never_overdraws`, `a_clan_has_one_ally_and_waits_after_it`.

## 7. The coins of the Clan Bank (approved 2026-12-22, K240 (1); migration game/0511)

Client build of 17.0.0 (`docs/data/official-schema-check.md` 3.1, PN 17.0.0): the Clan Bank has a balance of coins beside its 160 slots. Every member puts coins in; only the leader and the assistants take them out. No official table is known.

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `bank_gold` | `OnClientClanBankaList.NewClanBankaGold` | bigint, default 0 | coins in the Clan Bank | no | verified as a balance of its own |

- **Not `gold`:** that is the treasury. It pays for buildings, capes and the symbol, nothing takes it out, and half of what a member gave comes back when it is removed. One column for both would let an assistant empty the treasury.
- `clan_balance_check` and `clan_disbanded_check` hold it too: a clan with coins in its bank cannot be disbanded, as with items (guessed).
- The diary: `ClanCurrency` 5 `BankGold`, `ClanLogEvent` 24 `CoinsDeposited` and 25 `CoinsWithdrawn`; the sum of its rows is the balance.
- At most 2,100,000,000, as the personal bank (guessed, a setting).
- **Who uses the bank at the moment is no column:** one member at a time, in the memory of the clans' owner, for 2 minutes (guessed, `BankRules::session`). A restart frees every bank.

## 8. The wait of a bought name (approved 2026-12-27, K392; migration game/0920)

The official forum guide (read for K391 (3)): a clan's new name costs 2,750 Rise Cash from the clan's donations, needs no
scroll, and shows 15 to 20 minutes after the purchase. The two columns keep the wait over a restart.

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `pending_name` | — | text | the bought name; the same rule as `name` | yes | guessed |
| `pending_name_at` | — | timestamptz | when it becomes `name` | yes | guessed |

- The purchase writes both columns and pays in one transaction (`ClanChange::Rename`, diary `Renamed` with the Rise Cash
  row); the clans' sweep makes the name `name` once `pending_name_at` has passed (`ClanChange::ShowName`, diary
  `NameShown`, `name_changed_at` set), and both columns become NULL again.
- A waiting name is taken: no founder and no other clan gets it. `clan_pending_name_key` keeps two waiting names apart;
  that a waiting name is no other clan's shown name, and the reverse, is checked under a transaction-level advisory lock
  on the folded name, which a founding takes too.
- One name waits at a time (guessed). The delay is the setting `social.clan_rename_delay_s`, 900 s (guessed inside the
  official 15 to 20 minutes). A name bought with the Clan Name Change Scroll waits the same (guessed).
- The clan nation change (K391 (2)) changes `nation` in the transaction that moves every member account
  (`game.account.login_paused_until`, [`account.md`](account.md)); diary `NationChanged` with its Rise Cash row. While
  Clan Premium runs, the first change is free (PN 17.0.0, observed; G10N-Q1) and sets `is_premium_nation_change_used`;
  the diary row then has no amount.

## Column `nation_changed_at` (K412 (5), game 1005, 2026-12-30)

The last nation change of the clan (timestamptz, NULL = none known), written by the clan's nation change; a clan that moved names no candidate for king for 72 hours (official F 19669 note 3).
