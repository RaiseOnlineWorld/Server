-- Phase 4 Task 39 (K220 (4)): the seed of the events named rewards for 8v8, Clan Boss, Kaleb's Dungeon and
-- Svaland that rested on the player guide alone (K83), and paid a whole drop list to everybody who won.
-- The seed no longer has them; this takes them out of a database that was seeded before. A row the operator
-- changed in any column stays: only the exact form the seed wrote goes, and the item must still be the one
-- its row_basis names. Which rewards these rooms give is open (G-P7-10). On a new database nothing matches.
-- Events are found by their code: the operator may have replaced a provisional number.

DELETE FROM content.event_completion_reward r USING content.event_definition e
WHERE e.event_id = r.event_id
  AND e.code IN ('party_arena_8v8', 'clan_boss', 'kaleb_dungeon', 'svaland_dungeon')
  AND r.row_basis LIKE 'K83 research: the room gives item ' || r.item_id || ' (as a win row, amount 1: %'
  AND r.row_status = 'guessed' AND r.result = 'win' AND r.amount = 1 AND r.is_enabled
  AND r.duration = 0 AND r.remaining_rental_time = 0 AND r.expiration_time = 0 AND r.flag = 0
  AND r.drop_rate IS NULL AND r.rune_details IS NULL AND r.gift_group IS NULL AND r.difficulty IS NULL
  AND r.minimum_gear_score IS NULL AND r.maximum_gear_score IS NULL;

-- The texts copied from the guide in the evidence of the event rows. The values stay: each of them stands on
-- a client table or an official text, which the evidence now names, or (two events) there is none.
UPDATE content.event_definition e
SET row_basis = regexp_replace(e.row_basis, '; researched \(guessed\): riserehberi.*?(?=; settings:|$)',
                               '; researched (guessed): ' || v.source)
FROM (VALUES
    ('kaleb_dungeon', 'the lowest level of its difficulties in the client (DT_DungeonInfoDB, zone 9000)'),
    ('solo_dungeon', 'official patch notes 2.0.0: Land of Despair opens at level 55 (that L_SoloDungeon hosts it is not proven)'),
    ('svaland_dungeon', 'the lowest level of its difficulties in the client (DT_DungeonInfoDB, zone 8500)'),
    ('castle_defence_war', 'official patch notes 12.0.1 (https://www.riseonlineworld.com/en/patch-notes/12-0-1-patch-notes): 60 minutes, first war of the new form on 2026-01-03, the defender holds the Monument for 30 minutes (no column holds it); the hour 21:30 from the official event calendar, 10 minutes of preparation from the official event thread F 20959')
) AS v (code, source)
WHERE e.code = v.code;

UPDATE content.event_definition
SET row_basis = regexp_replace(
        regexp_replace(row_basis, '; researched \(guessed\): riserehberi.*?(?=; settings:|$)', ''),
        '^K83: ', 'K77/K82: ')
WHERE code IN ('party_arena_8v8', 'clan_boss');

UPDATE content.event_schedule s
SET row_basis = regexp_replace(s.row_basis, '; seeded disabled; riserehberi.*$',
                               '; seeded disabled; official patch notes 12.0.1 (https://www.riseonlineworld.com/en/patch-notes/12-0-1-patch-notes): 60 minutes, first war of the new form on 2026-01-03, the defender holds the Monument for 30 minutes (no column holds it); the hour 21:30 from the official event calendar, 10 minutes of preparation from the official event thread F 20959')
FROM content.event_definition e
WHERE e.event_id = s.event_id AND e.code = 'castle_defence_war';
