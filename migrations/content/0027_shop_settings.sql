-- Phase 3 Task 23: the NPC interaction range of content.mechanic_setting (D-7) with the value Task
-- 37a approved (K146, docs/data/tables/mechanic_setting.md section 2, "Approved seed values"): how
-- far from an NPC a player may stand when it asks the NPC for a service (the shop's purchase and
-- sale; the repair and a chest request that names an NPC join the same gate). HDKO's kMaxNpcRange of
-- 11 m (hdko/game/common/constants/Trade.h:365), guessed (HDKO) until session B's step #b8 measures
-- the official distance (it bounds it from above at 15 m).

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('NpcInteractionRangeCm', 1100, 'cm', 'guessed',
     'HDKO NPC interaction range',
     'kMaxNpcRange 11 m (hdko/game/common/constants/Trade.h:365); a player farther from the NPC is answered NpcMesafeError');
