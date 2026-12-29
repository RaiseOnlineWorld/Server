-- P9-460: build 2026-12-23 stores two different random points of one name in two World Partition cells of
-- L_LunaskarKingdomNew (ObjetRandomPoint65_0, ObjetRandomPoint150_0, ObjetRandomPoint322_0), so the key of
-- content.map_gathering_point holds the package the point is stored in (docs/data/tables/map_gathering_point.md).
-- The import fills the column; the rows already there are of the level's own package.
ALTER TABLE content.map_gathering_point ADD COLUMN package_path text;
UPDATE content.map_gathering_point SET package_path = level_path;
ALTER TABLE content.map_gathering_point ALTER COLUMN package_path SET NOT NULL;
ALTER TABLE content.map_gathering_point DROP CONSTRAINT map_gathering_point_pkey;
ALTER TABLE content.map_gathering_point
    ADD CONSTRAINT map_gathering_point_pkey PRIMARY KEY (level_path, actor_name, package_path);
COMMENT ON COLUMN content.map_gathering_point.package_path IS 'Rise: Package';
