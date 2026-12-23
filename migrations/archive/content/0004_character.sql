-- Group 14a (character, level, account), content tables: docs/data/tables/{level_exp,class_coefficient,
-- class_start}.md, mappings in docs/data/mapping. Approved 2026-12-07 (K68; K45 four classes, Kurian waits).
-- Written only by ro-import, re-imported by upsert: game.character references level_exp and class_start
-- (spec 11.1.1). Column order = mapping order.
-- class_start.zone_id -> content.zone_definition (group 14f) is not a foreign key: an imported table must
-- not depend on a server-owned one; the content loader checks it at start (class_start.md section 3).

CREATE TABLE content.level_exp (
    level integer NOT NULL,
    maximum_experience bigint NOT NULL,
    CONSTRAINT level_exp_pkey PRIMARY KEY (level),
    -- a level that needs no experience would make the level-up loop endless; smallest value is 30
    CONSTRAINT level_exp_maximum_experience_check CHECK (maximum_experience > 0)
);

COMMENT ON TABLE content.level_exp IS 'Rise: LEVEL_UP; experience that completes each level';
COMMENT ON COLUMN content.level_exp.level IS 'Rise: Level';
COMMENT ON COLUMN content.level_exp.maximum_experience IS 'Rise: MaxExp';

CREATE TABLE content.class_coefficient (
    class integer NOT NULL,
    short_sword real NOT NULL,
    sword real NOT NULL,
    axe real NOT NULL,
    club real NOT NULL,
    spear real NOT NULL,
    pole real NOT NULL,
    staff real NOT NULL,
    bow real NOT NULL,
    jamadar real NOT NULL,
    health_factor real NOT NULL,
    intelligence_mana_factor real NOT NULL,
    stamina_mana_factor real NOT NULL,
    defense_factor real NOT NULL,
    hit_rate real NOT NULL,
    evasion_rate real NOT NULL,
    CONSTRAINT class_coefficient_pkey PRIMARY KEY (class)
);

COMMENT ON TABLE content.class_coefficient IS 'Rise: COEFFICIENT; factors of the stat formulas per class';
COMMENT ON COLUMN content.class_coefficient.class IS 'Rise: sClassNum';
COMMENT ON COLUMN content.class_coefficient.short_sword IS 'Rise: ShortSword';
COMMENT ON COLUMN content.class_coefficient.sword IS 'Rise: Sword';
COMMENT ON COLUMN content.class_coefficient.axe IS 'Rise: Axe';
COMMENT ON COLUMN content.class_coefficient.club IS 'Rise: club';
COMMENT ON COLUMN content.class_coefficient.spear IS 'Rise: spear';
COMMENT ON COLUMN content.class_coefficient.pole IS 'Rise: Pole';
COMMENT ON COLUMN content.class_coefficient.staff IS 'Rise: Staff';
COMMENT ON COLUMN content.class_coefficient.bow IS 'Rise: bow';
COMMENT ON COLUMN content.class_coefficient.jamadar IS 'Rise: jamadar';
COMMENT ON COLUMN content.class_coefficient.health_factor IS 'Rise: hp';
COMMENT ON COLUMN content.class_coefficient.intelligence_mana_factor IS 'Rise: mp';
COMMENT ON COLUMN content.class_coefficient.stamina_mana_factor IS 'Rise: SP';
COMMENT ON COLUMN content.class_coefficient.defense_factor IS 'Rise: Ac';
COMMENT ON COLUMN content.class_coefficient.hit_rate IS 'Rise: Hitrate; unit: unresolved';
COMMENT ON COLUMN content.class_coefficient.evasion_rate IS 'Rise: Evasionrate; unit: unresolved';

-- One row per race the creation screen offers (16; no Kurian, K45). Built by the extractor class_start
-- (class_start.md 1d); stats, HP, MP and the start point are guessed except where stat_status and
-- vital_status say observed (R-PROTO-10).
CREATE TABLE content.class_start (
    race integer NOT NULL,
    nation integer NOT NULL,
    character_class integer NOT NULL,
    class integer NOT NULL,
    strength integer NOT NULL,
    stamina integer NOT NULL,
    dexterity integer NOT NULL,
    intelligence integer NOT NULL,
    charisma integer NOT NULL,
    stat_points integer NOT NULL,
    stat_status text NOT NULL,
    maximum_health integer NOT NULL,
    maximum_mana integer NOT NULL,
    vital_status text NOT NULL,
    zone_id integer NOT NULL,
    position_x double precision NOT NULL,
    position_y double precision NOT NULL,
    position_z double precision NOT NULL,
    rotation_yaw real NOT NULL,
    random_radius real NOT NULL,
    CONSTRAINT class_start_pkey PRIMARY KEY (race),
    -- target of game.character_race_nation_class_fkey; unique because race alone is
    CONSTRAINT class_start_race_nation_class_key UNIQUE (race, nation, class),
    CONSTRAINT class_start_class_fkey FOREIGN KEY (class) REFERENCES content.class_coefficient (class) ON DELETE RESTRICT
);

COMMENT ON TABLE content.class_start IS 'Rise: DT_CharacterGenderDefineGroupDB; start values of a new character';
COMMENT ON COLUMN content.class_start.race IS 'Rise: legalCombos[].race; enum: ClassRace';
COMMENT ON COLUMN content.class_start.nation IS 'Rise: legalCombos[].nation; enum: Nation';
COMMENT ON COLUMN content.class_start.character_class IS 'Rise: legalCombos[].classid; enum: CharacterClass';
COMMENT ON COLUMN content.class_start.class IS 'Rise: legalCombos[].class; enum: EPlayerClass';
COMMENT ON COLUMN content.class_start.strength IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.stamina IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.dexterity IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.intelligence IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.charisma IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.stat_points IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.stat_status IS 'server: new';
COMMENT ON COLUMN content.class_start.maximum_health IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.maximum_mana IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.vital_status IS 'server: new';
COMMENT ON COLUMN content.class_start.zone_id IS 'Rise: startLocation[].zone';
COMMENT ON COLUMN content.class_start.position_x IS 'Rise: startLocation[].x';
COMMENT ON COLUMN content.class_start.position_y IS 'Rise: startLocation[].y';
COMMENT ON COLUMN content.class_start.position_z IS 'Rise: startLocation[].z';
COMMENT ON COLUMN content.class_start.rotation_yaw IS 'Rise: startLocation[].yaw';
COMMENT ON COLUMN content.class_start.random_radius IS 'Rise: startLocation[].randomRadius';

-- Foreign key column (N-28).
CREATE INDEX class_start_class_idx ON content.class_start (class);
