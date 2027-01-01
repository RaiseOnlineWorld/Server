-- K410 (8) (user 2026-12-29): only Inferno Temple closes the market to its registrants, from the Join until the move
-- into the room (the official guide F 18698, edited 26 May 2026); the other events leave it open (trade stays refused to
-- every registrant, G-P4-79). For a database whose events were seeded before; a new database gets the same from the
-- seed (`ro-import level-spawner`, level_spawner/settings.rs INFERNO_TEMPLE_MARKET_LOCK; a test compares the two).
UPDATE content.event_definition SET
    configuration = '{"locks_market": true}'::jsonb || configuration,
    row_basis = row_basis || '; market closed to registrants from the Join until the room: the official guide F 18698 (edited 26 May 2026); only Inferno Temple, user decision K410 (8) (2026-12-29)'
WHERE code = 'inferno_temple' AND NOT configuration ? 'locks_market';
