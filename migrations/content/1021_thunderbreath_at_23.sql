-- Phase 11 forum work package, K411 (21): Thunderbreath spawns only in the hour of 23:00, at any minute of it (official
-- guide F 16931, 2023-02-21; docs/research/guide/forum-2026-12-29.md). The level's other hours (09:00 and 17:00 of
-- L_IsleOfConquest_Revize) keep their rows, switched off. The seed writes the same (tools/ro-import
-- level_spawner/events.rs); this changes a database seeded before. A row an operator changed keeps its own times.

UPDATE content.event_schedule AS s SET
    is_enabled = false,
    row_basis = s.row_basis || '; switched off by K411 (21): Thunderbreath spawns only at 23:00 (official guide F 16931)'
FROM content.event_definition AS d
WHERE d.event_id = s.event_id
  AND d.code LIKE 'thunderbreath\_time\_boss\_%'
  AND s.kind = 'daily'
  AND s.start_minute_of_day <> 1380
  AND s.is_enabled;

UPDATE content.event_schedule AS s SET
    random_delay_maximum_minutes = 60,
    row_status = 'verified',
    row_basis = s.row_basis || '; K411 (21): official guide F 16931 (2023-02-21), Thunderbreath spawns at a random minute between 23:00 and 00:00'
FROM content.event_definition AS d
WHERE d.event_id = s.event_id
  AND d.code LIKE 'thunderbreath\_time\_boss\_%'
  AND s.kind = 'daily'
  AND s.start_minute_of_day = 1380
  AND s.row_status = 'guessed';
