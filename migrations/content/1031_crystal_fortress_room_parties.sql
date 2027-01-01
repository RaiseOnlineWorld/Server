-- Phase 11 BATCH17-A item 5 (RE E3, 2026-12-30; WP-A 10): the server forms one party of each team of a Crystal
-- Fortress War room, for a database whose events were seeded before; a new database gets the same from the seed
-- (`ro-import level-spawner`: level_spawner/settings.rs CRYSTAL_FORTRESS_PARTIES). A value the operator has set
-- already is kept.
UPDATE content.event_definition SET
    configuration = '{"forms_room_parties": true}'::jsonb || configuration,
    row_basis = row_basis || '; the server forms one party of each team (8) on the entry, mixed nations allowed (the official guide F 12820; PN 2.0.9; PN 9.2.0); party membership is the server''s and the client shows a server-formed party as it is (RE E3, docs/phase-11/re-p11-e3-cfw-server-formed-party.md); the leader (the first in) and that the old party is not given back are guessed'
WHERE code = 'crystal_fortress_war' AND NOT configuration ? 'forms_room_parties';
