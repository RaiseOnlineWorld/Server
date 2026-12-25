-- Phase 5 Task 5b (K219 (2), 2026-12-23): the zones whose entry is closed. Design: docs/data/tables/zone_entry_closed.md,
-- the list: docs/phase-5/maps.md section 6.
--
-- K219 (2) opens every map. A dungeon, an event arena and the jail are prepared here (zone row, default level, ground,
-- landing, spawns) but only a GM goes in until the task that owns their rules: who may enter, when, how often, with
-- whom, the room, its score, its reward and the way back (plan Task 5b, "the line to Phase 7"). A zone is closed while
-- it has a row here; the task that opens it deletes the row. A gate into a closed zone refuses everybody but a full GM
-- (s2c 0x38 Err-11); a GM's order moves anyone in. The negative zones are closed as well: they cannot be served at all
-- until their real number is known (K62 D5, K220 (2)), and the row says why.

CREATE TABLE content.zone_entry_closed (
    zone_id integer NOT NULL,
    opened_by text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT zone_entry_closed_pkey PRIMARY KEY (zone_id),
    CONSTRAINT zone_entry_closed_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.zone_entry_closed IS 'server: new; the zones only a GM enters until the task that owns their rules opens them (Phase 5 Task 5b)';
COMMENT ON COLUMN content.zone_entry_closed.zone_id IS 'server: new; the closed zone (content.zone_definition)';
COMMENT ON COLUMN content.zone_entry_closed.opened_by IS 'server: new; the task that opens the zone (a note for the operator, read by no rule)';
COMMENT ON COLUMN content.zone_entry_closed.row_basis IS 'server: new';

INSERT INTO content.zone_entry_closed (zone_id, opened_by, row_basis) VALUES
    -- package 3: the dungeons with a proven number (the client's dungeon table DT_DungeonInfoDB), and the Solo Dungeon
    (2500, 'Phase 7 Task 11c', 'Titan''s Arena (L_ClanBoss_5v5): dungeon table, 5-player clan room; officially closed'),
    (8000, 'Phase 7 Task 11c', 'Clan Boss (L_ClanBoss): dungeon table, clan room'),
    (8500, 'Phase 7 Task 11b', 'Svaland (L_Svaland): dungeon table, solo room'),
    (9000, 'Phase 7 Task 11b', 'Kaleb''s Dungeon (L_KalebDungeon): dungeon table, group of 8, waves'),
    (16000, 'Phase 7 Task 11a', 'Solo Dungeon (L_SoloDungeon): number from the level only (guessed); in no client table'),
    (16500, 'Phase 7 Task 11a', 'Arachne''s Den (L_LavaDungeon): dungeon table, solo room with a key'),
    (17000, 'Phase 7 Task 11a', 'Darkness Cavern (L_SwampDungeon): dungeon table, solo room; the gate table gives 17000 to Dark Valley War'),
    (17500, 'Phase 7 Task 11a', 'Abandoners Cave (L_AbondenersCaveDungeon): dungeon table, solo room with a key'),
    -- package 4: the event arenas; their number is the level's own Zone Info (guessed)
    (10000, 'Phase 7 Task 15', 'Crystal Fortress (L_CrystalFortress): event registration'),
    (11000, 'Phase 7 Task 18', 'Mount Race (L_MountRace): event registration'),
    (12000, 'Phase 7 Task 15', 'Inferno Temple (L_InfernoTemple): event registration'),
    (13000, 'Phase 7 Task 15', '8v8 Arena (L_8v8Arena): an event that is not in the calendar'),
    (18000, 'Phase 7 Task 17', 'Death Match (L_DeathMatch, its default level) and Snowball (L_SnowBall): event registration'),
    -- package 2 (branch phase-5/maps-stage2a): the two of its zones the plan lists as closed
    (7500, 'Phase 7 Task 22', 'Sevenfold (L_SevenFold): a world event, the winner''s clan and then the nations'),
    (5500, 'Phase 8 Q15', 'Exile Island (L_JailIsland): the GMs'' jail; no gate, no event'),
    -- package 6: provisional numbers, never served (the boot refuses them); the real ones come from the recording
    (-1, 'the zone number of the recording (K220 (2))', 'Blood Valley (L_BloodValley): the level says 8000 = Clan Boss; Phase 7 Task 15'),
    (-2, 'the zone number of the recording (K220 (2))', 'Mage Tournament (L_MageTournement): the level says 8500 = Svaland; Phase 7 Task 15'),
    (-3, 'the zone number of the recording (K220 (2))', 'Dark Valley War: no level in the build; the gate table says 17000 = Darkness Cavern'),
    (-4, 'the zone number of the recording (K220 (2))', 'Castle Defence War (L_CastleDefenceWar): a copy of Narungard 5000; Phase 7 Task 23a'),
    (-5, 'Phase 7 Task 4a: renumbered to 15500, the client''s dungeon table', 'Dragon''s Lair (L_ClanDungeon): the dungeon table says 15500, the level 9000 = Kaleb; Phase 7 Task 11c');
