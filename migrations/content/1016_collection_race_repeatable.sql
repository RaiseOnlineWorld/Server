-- Phase 11 forum work package 4.8: The Hunt (Collection Race Plus) may be finished by the same character more than
-- once; only the total participation limit ends it (official announcement F 31119, 2026-11-06, staff). The guessed
-- first scenario of K391 (1) (content 0910) allowed one completion per character: it now allows as many as the
-- run's total (500), so the total alone ends it. A value an operator changed already is kept.
-- docs/data/tables/collection_race_scenario_rules.md section 4.

UPDATE content.collection_race_scenario
SET per_user_limit = maximum_completions,
    updated_at = TIMESTAMPTZ '2026-12-29 00:00:00+00'
WHERE scenario_id = 1 AND per_user_limit = 1;
