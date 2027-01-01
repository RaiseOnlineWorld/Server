-- Phase 11 forum work package WP-5.7: Sevenfold, when living players of both nations stand in one of the seven monster
-- slots for more than a minute, the monster takes no damage (it still hits) until one nation has left the slot
-- (official staff post F 22130, 2025-12-04; docs/research/guide/forum-2026-12-29.md). The key is EventSettingKey
-- EventSevenfoldContestMs (crates/ro-content/src/mechanic/event.rs).

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('EventSevenfoldContestMs', 60000, 'ms', 'verified', 'official staff post F 22130 (2025-12-04): both nations in a Sevenfold monster slot for more than 1 minute', 'Sevenfold: a monster stops taking damage when living players of both nations stand in its slot for longer than this');
