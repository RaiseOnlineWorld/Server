-- K390 (3): the check points of the mount race (the 12 GiftBox_C of L_MountRace, level export v11; observed), for a
-- database whose events were seeded before; a new database gets the same values from the seed (`ro-import
-- level-spawner`, level_spawner/settings.rs MOUNT_RACE_GIFT_BOXES). A value the operator has set already is kept.
-- Each box: the centre of its Sphere component and the Sphere's radius 247.09 cm at scale 1, in whole centimetres.

UPDATE content.event_definition SET
    configuration = '{"gift_boxes": [{"center_cm": [-19758, -16918, 221], "radius_cm": 247}, {"center_cm": [-19981, -7707, 221], "radius_cm": 247}, {"center_cm": [-19132, 5012, 221], "radius_cm": 247}, {"center_cm": [-11004, 19727, 263], "radius_cm": 247}, {"center_cm": [2731, 16791, 263], "radius_cm": 247}, {"center_cm": [13307, 20893, 263], "radius_cm": 247}, {"center_cm": [19771, 14538, 240], "radius_cm": 247}, {"center_cm": [15958, -4052, 241], "radius_cm": 247}, {"center_cm": [7353, -4052, 241], "radius_cm": 247}, {"center_cm": [43389, -700, 228], "radius_cm": 247}, {"center_cm": [28661, 17451, -1923], "radius_cm": 247}, {"center_cm": [38388, 23272, -1941], "radius_cm": 247}]}'::jsonb || configuration,
    row_basis = row_basis || '; check points: the 12 GiftBox_C of L_MountRace, their Sphere centres and radius 247.09 cm at scale 1 (observed, level export v11; whole centimetres; K390 (3))'
WHERE code = 'mount_race' AND NOT configuration ? 'gift_boxes';
