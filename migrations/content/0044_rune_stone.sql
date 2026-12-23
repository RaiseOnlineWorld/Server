-- Phase 4 Task 11a (K188; user, 2026-12-20): rune stones and the bonuses they roll (33 DataTables of row struct
-- RuinStoneInfo; 10 identical copies are compared and not stored, 28-B, K65). Read by Task 12.
-- Filled by the import; status verified (docs/data/tables/<table>.md).

CREATE TABLE content.rune_stone (
    rune_table text NOT NULL,
    rune_stone_id integer NOT NULL,
    rune_stone_name text NOT NULL,
    success_rate_basis_points integer NOT NULL,
    CONSTRAINT rune_stone_pkey PRIMARY KEY (rune_table, rune_stone_id),
    CONSTRAINT rune_stone_success_rate_basis_points_check CHECK (success_rate_basis_points BETWEEN 0 AND 10000)
);
COMMENT ON TABLE content.rune_stone IS 'Rise: RuinStoneInfo (33 DataTables under RuneSystem)';
COMMENT ON COLUMN content.rune_stone.rune_table IS 'Rise: DataTable name';
COMMENT ON COLUMN content.rune_stone.rune_stone_id IS 'Rise: RuneStoneID';
COMMENT ON COLUMN content.rune_stone.rune_stone_name IS 'Rise: RuneStoneName';
COMMENT ON COLUMN content.rune_stone.success_rate_basis_points IS 'Rise: SuccessRate; unit: basis points';

CREATE TABLE content.rune_stone_type (
    rune_table text NOT NULL,
    rune_stone_id integer NOT NULL,
    position smallint NOT NULL,
    rune_type smallint NOT NULL,
    minimum_value integer NOT NULL,
    maximum_value integer NOT NULL,
    drop_rate integer NOT NULL,
    rune_flag smallint NOT NULL,
    limited_slot smallint NOT NULL,
    expiration_time integer NOT NULL,
    CONSTRAINT rune_stone_type_pkey PRIMARY KEY (rune_table, rune_stone_id, position),
    CONSTRAINT rune_stone_type_rune_stone_fkey FOREIGN KEY (rune_table, rune_stone_id) REFERENCES content.rune_stone (rune_table, rune_stone_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.rune_stone_type IS 'Rise: RuinStoneInfo.RuneTypes (RuinStoneTypeInfo)';
COMMENT ON COLUMN content.rune_stone_type.rune_table IS 'Rise: DataTable name';
COMMENT ON COLUMN content.rune_stone_type.rune_stone_id IS 'Rise: RuneStoneID';
COMMENT ON COLUMN content.rune_stone_type.position IS 'Rise: array position';
COMMENT ON COLUMN content.rune_stone_type.rune_type IS 'Rise: RuneType; enum: ERuinType';
COMMENT ON COLUMN content.rune_stone_type.minimum_value IS 'Rise: MinValue';
COMMENT ON COLUMN content.rune_stone_type.maximum_value IS 'Rise: MaxValue';
COMMENT ON COLUMN content.rune_stone_type.drop_rate IS 'Rise: Droprate; unit: unresolved';
COMMENT ON COLUMN content.rune_stone_type.rune_flag IS 'Rise: RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.rune_stone_type.limited_slot IS 'Rise: RuinLimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.rune_stone_type.expiration_time IS 'Rise: RuinExpirationTime; unit: unresolved';
