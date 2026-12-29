-- P9-423 (K363, 2026-12-26, user: "Sütun eklensin"): the whole time of the running construction of a clan
-- building, kept when it starts, so that the speed-up limit (a share of it, K242 (2)) does not follow a price
-- list chosen later (the setting ClanBuildingCostVersion, K351). docs/data/tables/clan_building.md section 7.
-- NULL without a construction, and for one started before this column (its limit is read from the price list).

ALTER TABLE game.clan_building
    ADD COLUMN upgrade_total_seconds integer,
    ADD CONSTRAINT clan_building_upgrade_total_seconds_check
        CHECK (upgrade_total_seconds IS NULL OR (upgrade_total_seconds >= 0 AND upgrade_ends_at IS NOT NULL));
COMMENT ON COLUMN game.clan_building.upgrade_total_seconds IS 'server: new; the whole time of the running construction in seconds, as it started; NULL without one';
