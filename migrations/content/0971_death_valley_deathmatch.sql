-- K410 (16): Death Valley's Deathmatch mode (official guide F 20151; docs/research/guide/events-2026-12-29.md section 8),
-- an attached death match of Death Valley (zone 6000) that an operator starts: it has no schedule. A new database gets
-- the same row from the seed (`ro-import level-spawner`: room_events.rs EVENTS, settings.rs DEATH_VALLEY_DEATHMATCH);
-- this writes it into a database whose events were seeded before (there the death match, -10, stands already), and
-- nothing elsewhere: the row's level must be a level of its zone, which only the import brings.
INSERT INTO content.event_definition
    (event_id, code, name, module, zone_id, run_mode, priority, rule_override, configuration, configuration_version,
     is_enabled, row_status, row_basis)
SELECT -110, 'death_valley_deathmatch', 'Death Valley Deathmatch', 'deathmatch', 6000, 'attach', 0, '{}',
       '{"level_path": "/Game/Maps/DeathValley/L_IsleOfConquest_Revize", "character_level": 85, "open_zone": true}', 1, true, 'guessed',
       'K83: provisional event number (decision 7); name from the official guide F 20151 (the Death Valley mode of the Deathmatch); zone from content.zone_map of /Game/Maps/DeathValley/L_IsleOfConquest_Revize; module and run mode are design choices; researched (guessed): the official guide F 20151 (forum.riseonlineworld.com, Deathmatch, 2026 layout): no fixed hour, announced when it opens; entry by the teleport gate; the first spawn lies dead and a class is chosen in the Deathmatch menu; prepared builds; no monsters or gathering; quest turn-in, bank, trade, the AH inbox, deleting, shop purchases, resets and dismantling closed; premium effects off; settings: the death match as the mode of Death Valley (official guide F 20151, K410 (16)): whoever enters plays a prepared character of its choice, no monsters, nothing written but the battle and action points; the level 85 set (character_level 85) is guessed, the guide names no level; no fixed hour, an operator starts it'
WHERE EXISTS (SELECT 1 FROM content.event_definition WHERE event_id = -10)
ON CONFLICT DO NOTHING;
