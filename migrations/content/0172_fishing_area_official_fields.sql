-- The fields of the official server's fishing tables (client build 2026-12-17, K264: the user chose to keep our
-- tables and add what the official layout FISH_AREA has beside them). Design: docs/data/tables/map_fishing_area.md
-- and map_fishing_area_fish.md. Nullable columns only, so the snapshot of 2026-12-04, which has none of these
-- fields, imports as before.
--
-- area_type: FISH_AREA.TypeIdentity, read from FishArea_C.AreaTypeIdentity of the level (1 in the nine areas of
--   Dorion, the native default -1 elsewhere); NULL for a build whose client has no such field.
-- area_status, server_id: FISH_AREA.Status and FISH_AREA.ServerId. The client holds no value of either: they stay NULL
--   until an operator or a recording gives one. Their comments say `server: new`: the client has no name for them.
-- The catch tiers 5 and 6 (FISH_AREA.LevelDrop5 and 6, FishArea_C.Level5Drop and Level6Drop) are rows of
--   content.map_fishing_area_fish with tier 5 and 6: no new column there.

ALTER TABLE content.map_fishing_area ADD COLUMN area_type integer;
ALTER TABLE content.map_fishing_area ADD COLUMN area_status integer;
ALTER TABLE content.map_fishing_area ADD COLUMN server_id text;

COMMENT ON COLUMN content.map_fishing_area.area_type IS 'Rise: AreaTypeIdentity';
COMMENT ON COLUMN content.map_fishing_area.area_status IS 'server: new';
COMMENT ON COLUMN content.map_fishing_area.server_id IS 'server: new';
