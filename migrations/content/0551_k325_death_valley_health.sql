-- K325 (2026-12-25, user: "Evet, test için"): the Death Valley group opens with the official timings and guessed
-- statistics. The timings are already the client's (level L_IsleOfConquest_Revize, seed level_spawner): the eleven named
-- bosses every 1 to 4 hours (RegTime 3600 s, MaxRegTime 14400 s; PN 6.1.0), the four skill book bosses every 4 minutes
-- on channels 1 and 2 (content 0547, K302 (4)), Thunderbreath in its hour windows (time-boss events) and Santa Claus
-- 62001 every hour (RegTime 3600 s). What this migration adds is the official "+20 % health of all Death Valley
-- creatures" (PN 10.0.0, item 28; docs/phase-9/research-server-C.md P9-171) on the 38 Death Valley types of content
-- 0037, whose health is the fill rule's (npc_stat.md section 7, K161): health x 6 / 5, cut to a whole number. The
-- values stay guessed. Arden Valley, Death Valley Classic and the 65 level map place some of these types too; the
-- official server keeps one row per monster, so its +20 % holds there as well (guessed).
-- Gloomgong "in the centre every 150 s" (PN 7.0.0) has no slot in the level of client 17.0.0: not placed (a question
-- to the user). Named lists, so tools/capture-content reads the new values (base.py `corrections`).

UPDATE content.npc_stat AS s SET maximum_health = v.maximum_health
FROM (VALUES
    (20007, 322978),
    (20008, 200174),
    (20101, 200174),
    (20102, 200174),
    (20103, 200174),
    (20104, 200174),
    (20105, 200174),
    (20106, 200174),
    (20109, 200174),
    (20208, 200174),
    (20209, 200174),
    (60004, 20143),
    (60005, 20143),
    (60006, 22165),
    (60007, 22165),
    (60008, 20143),
    (60009, 32500),
    (60010, 32500),
    (60011, 20143),
    (60012, 22165),
    (60013, 22165),
    (60014, 32500),
    (60015, 32500),
    (60016, 39355),
    (60017, 43306),
    (60018, 32500),
    (60020, 20143),
    (60023, 200174),
    (60025, 20143),
    (61001, 200174),
    (62001, 20143),
    (62007, 20143),
    (62010, 322978),
    (62011, 322978),
    (62012, 322978),
    (62013, 322978),
    (62015, 20143),
    (70033, 84610)
) AS v (npc_id, maximum_health) WHERE s.npc_id = v.npc_id;

UPDATE content.npc_stat_value_status AS s SET
    value_basis = s.value_basis || '; K325: +20 % health of all Death Valley creatures (PN 10.0.0, item 28): x 6 / 5, cut (content 0551)'
WHERE s.column_name = 'maximum_health'
  AND s.npc_id IN (20007, 20008, 20101, 20102, 20103, 20104, 20105, 20106, 20109, 20208, 20209, 60004, 60005, 60006, 60007, 60008, 60009, 60010, 60011, 60012, 60013, 60014, 60015, 60016, 60017, 60018, 60020, 60023, 60025, 61001, 62001, 62007, 62010, 62011, 62012, 62013, 62015, 70033);
