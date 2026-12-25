# `game.clan_application` — requests to join

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0230_clan.sql` |
| Rows | one per open request |

## 1. Sources

| Source | What it gives |
|---|---|
| client events `join-clan {id}`, `get-requests` (P6-R2) | a request names a clan; the leader reads the list |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `clan_application_id` | — | bigint identity | — | no | guessed |
| `clan_id` | — | integer | — | no | guessed |
| `character_id` | — | bigint | who asks | no | guessed |
| `created_at` | — | timestamptz | — | no | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `clan_application_pkey` | PRIMARY KEY (clan_application_id) |
| `clan_application_clan_id_character_id_key` | UNIQUE (clan_id, character_id) |
| `clan_application_clan_id_fkey` | FOREIGN KEY (clan_id) REFERENCES game.clan (clan_id) ON DELETE RESTRICT |
| `clan_application_character_id_fkey` | FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `clan_application_character_id_idx` | index (character_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | One request per clan and character | a second one replaces nothing and is refused |
| 2 | Joining any clan deletes all requests of the character, in the same transaction | an old request can never bring a member of another clan in |

## 5. Open questions

None.

## 6. Verification

`crates/ro-db/tests/clan_repo.rs`: `clan_name_is_unique_without_case_and_a_character_has_one_clan`.
