# `game.character_friend` — friend lists

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0232_character_friend.sql` |
| Rows | two per friendship |

## 1. Sources

| Source | What it gives |
|---|---|
| SDK struct `FriendInfo` | number, name, level, online, zone, party, class |
| `GameManeger.friendInsert`, `friendDelete`, `friendGetData` (`docs/phase-6/re-friends.md`) | the official list is stored too |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `character_id` | — | bigint | whose list | no | guessed |
| `friend_character_id` | `FriendInfo.iFriendID` | bigint | — | no | verified |
| `created_at` | — | timestamptz | — | no | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `character_friend_pkey` | PRIMARY KEY (character_id, friend_character_id) |
| `character_friend_character_id_fkey` | FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `character_friend_friend_character_id_fkey` | FOREIGN KEY (friend_character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `character_friend_other_check` | CHECK (character_id <> friend_character_id) |
| `character_friend_mirror_fkey` | FOREIGN KEY (friend_character_id, character_id) REFERENCES game.character_friend (character_id, friend_character_id) DEFERRABLE INITIALLY DEFERRED |
| `character_friend_friend_character_id_idx` | index (friend_character_id, character_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Two rows per friendship | a list is one indexed read; both rows come and go in one statement |
| 2 | `character_friend_mirror_fkey`: a row needs the other side's row. Checked at the commit, so without `RESTRICT`, which cannot be deferred | half a friendship cannot be stored, whatever the code does |
| 3 | Name, level, class and zone are read from `game.character` | a renamed friend shows the new name |

## 5. Open questions

- The length of the list (100) is guessed; it is the caller's number.

## 6. Verification

`crates/ro-db/tests/friend_repo.rs`: `friend_pair_is_written_or_not_at_all`, `two_additions_never_overfill_a_list`.
