# `game.clan_member` — who is in which clan

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0230_clan.sql` |
| Rows | one per member |

## 1. Sources

| Source | What it gives |
|---|---|
| SDK struct `ClanMembersStructClinetInfo` | player, class, level, rank, clan, creation and last login as text, donated battle points, Rise Cash and gold |
| enum `ECLANYETKI` | 0 leader, 1 assistant, 2 member, 3 no clan (never stored) |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `character_id` | `ClanMembersStructClinetInfo.PlayerID` | bigint | — | no | verified |
| `clan_id` | `ClanMembersStructClinetInfo.nClanID` | integer | — | no | verified |
| `authority` | `ClanMembersStructClinetInfo.PlayerYetki` | smallint | enum: ECLANYETKI | no | verified |
| `joined_at` | `ClanMembersStructClinetInfo.CreatedAt` | timestamptz | — | no | verified |
| `donated_gold` | `ClanMembersStructClinetInfo.DonatedGold` | bigint | — | no | verified |
| `donated_battle_points` | `ClanMembersStructClinetInfo.DonatedBP` | bigint | — | no | verified |
| `donated_cash` | `ClanMembersStructClinetInfo.DonatedCashPoint` | bigint | — | no | verified |
| `donated_action_points` | — | bigint | — | no | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `clan_member_pkey` | PRIMARY KEY (character_id) |
| `clan_member_character_id_fkey` | FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `clan_member_clan_id_fkey` | FOREIGN KEY (clan_id) REFERENCES game.clan (clan_id) ON DELETE RESTRICT |
| `clan_member_donated_check` | CHECK (donated_gold >= 0 AND donated_battle_points >= 0 AND donated_cash >= 0 AND donated_action_points >= 0) |
| `clan_member_clan_id_idx` | index (clan_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The primary key is the character | one clan per character, held by the database |
| 2 | Name, class and level are read from `game.character` | a renamed member shows the new name; nothing is stored twice |
| 3 | The donated totals belong to the membership and go with it | a kick pays half of them back (K227 (1)); who leaves by choice gets nothing (F 17977) |
| 4 | A donation is conditional on the total before it | the same donation written twice is refused |

## 5. Open questions

- The format of the two texts `CreatedAt` and `LastLogin` of the RPC is not known; the socket sends `created_at` and `last_login` as ISO 8601 with milliseconds and `Z`.

## 6. Verification

`crates/ro-db/tests/clan_repo.rs`: the refund `money_moves_once_and_a_kick_pays_what_the_clan_has`, the last place `the_last_place_is_given_once`.
