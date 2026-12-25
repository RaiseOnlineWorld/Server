-- Phase 6 Task 12b: how much the running construction of a building was shortened. Approved 2026-12-22 (K242 (2));
-- docs/data/tables/clan_building.md section 7. The client shows it as a percent beside its limit.
-- One new column, 0 for every stored row: nothing was shortened before.

ALTER TABLE game.clan_building
    ADD COLUMN sped_up_seconds integer NOT NULL DEFAULT 0,
    ADD CONSTRAINT clan_building_sped_up_seconds_check
        CHECK (sped_up_seconds >= 0 AND (sped_up_seconds = 0 OR upgrade_ends_at IS NOT NULL));
COMMENT ON COLUMN game.clan_building.sped_up_seconds IS 'server: new; seconds the speed-ups took off the running construction; 0 without one';
