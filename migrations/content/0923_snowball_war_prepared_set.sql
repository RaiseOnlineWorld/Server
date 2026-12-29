-- The Snowball War (`snowball_war`, zone 18501 since content 0553) is the death match in snowball mode (PN 17.0.0):
-- its room characters are the snowball set of deathmatch_character_data, the client's DMCharacterData preset 3
-- (RE P9-129, docs/phase-9/re-p9-129-snowball-mode.md), and its zone announces the snow war mode (s2c 0x35
-- `is_snow_war_mode_active`, `death_match_preset_event_id` 3). Until now the room offered no character, so every
-- pick was refused (C8 sweep). The official 0x35 of zone 18501 in the recording of 2026-12-25 has exactly that: the snow
-- war flag, the death match flag off and set 3 (RE P9-143, docs/phase-9/re-p9-143-snowwar-deathmatch-0x35.md).
-- For a database whose events were seeded before; a new database gets the same values from the seed (`ro-import
-- level-spawner`, level_spawner/settings.rs SNOWBALL_WAR_MODE). A value the operator has set already is kept.

UPDATE content.event_definition SET
    configuration = '{"snow_war": true}'::jsonb || configuration,
    row_basis = row_basis || '; snow war: the snowball set (DMCharacterData preset 3, RE P9-129) and the snow war mode of the zone (observed: the official 0x35 of zone 18501, recording of 2026-12-25, RE P9-143)'
WHERE code = 'snowball_war' AND NOT configuration ? 'snow_war';
