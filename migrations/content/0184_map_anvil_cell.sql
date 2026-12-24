-- The World Partition cell of an upgrade anvil (K297, 2026-12-24). Design: docs/data/tables/map_anvil.md.
-- Client 17.0.0 cooks L_Dorion as a World Partition level and stores DorionAnvil_2 in one of its cells,
-- <level_path>/_Generated_/<cell>; the server names the anvil by that path. NULL: the anvil is in the
-- level's own package (every anvil of build 2026-12-04). Imported from the package of level export v7.

ALTER TABLE content.map_anvil ADD COLUMN cell text;
COMMENT ON COLUMN content.map_anvil.cell IS 'Rise: Cell';
