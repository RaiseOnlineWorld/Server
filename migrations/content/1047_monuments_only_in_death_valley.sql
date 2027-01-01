-- K423 (4) (user, 2027-01-01), review r2-decisions-1: the monuments (monomentSpawner_C) and portals
-- (PortalTimeSpawner_C) stand persistently (K415 (10)) only in the levels of the Death Valley zone 6000; Arden Valley's
-- monument (Nation Crystal 65001 at the Death Valley row's level 93) and the portals of Haddar and Hagard are off. The
-- seed (`ro-import level-spawner`, seed.rs `monument_stands`) writes them off on a new database, where this finds no
-- row; here the points of a database seeded before are switched off with the same reason.
UPDATE content.spawn_point AS p
SET is_enabled = false,
    row_basis = row_basis || '; off: K423 (4), a monument or portal stands persistently (K415 (10)) only in the levels of the Death Valley zone 6000'
WHERE p.spawner_class IN ('monomentSpawner_C', 'PortalTimeSpawner_C')
  AND p.is_enabled
  AND NOT EXISTS (
      SELECT 1 FROM content.zone_map AS m
      WHERE m.level_path = p.level_path AND m.zone_id = 6000
  );
