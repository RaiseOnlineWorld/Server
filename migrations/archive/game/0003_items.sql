-- Group 14b (items), game tables: docs/data/tables/{item_instance,inventory_slot}.md. Approved 2026-12-07
-- (K57, K58, K59). Dynamic: written by the server only, no rows here.
-- Serials (K58) are drawn by the server from a CSPRNG in 1 .. 2^63 - 1; uniqueness comes from the primary
-- key (no sequence, no identity, no default). The rules the database cannot hold are in item_instance.md
-- section 4.
-- Planned foreign keys inventory_slot.character_id -> game.character and inventory_slot.account_id ->
-- game.account (inventory_slot.md section 3) are not created here: those tables (group 14a) do not exist yet.
-- They are added by the final cross-group migration (ruling P64), which also updates the constraint list
-- asserted by group_14b.rs game_constraints_and_indexes_are_as_designed.

CREATE TABLE game.item_instance (
    item_serial bigint NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL DEFAULT 0,
    remaining_rental_time integer NOT NULL DEFAULT 0,
    expires_at timestamptz,
    item_flag smallint NOT NULL DEFAULT 0,
    is_test_shop_item boolean NOT NULL DEFAULT false,
    is_rune1_slot_empty boolean NOT NULL DEFAULT false,
    is_rune1_slot_open boolean NOT NULL DEFAULT false,
    rune1_type smallint NOT NULL DEFAULT 0,
    rune1_value integer NOT NULL DEFAULT 0,
    rune1_limited_slot smallint NOT NULL DEFAULT 0,
    rune1_flag smallint NOT NULL DEFAULT 0,
    rune1_expires_at timestamptz,
    is_rune2_slot_empty boolean NOT NULL DEFAULT false,
    is_rune2_slot_open boolean NOT NULL DEFAULT false,
    rune2_type smallint NOT NULL DEFAULT 0,
    rune2_value integer NOT NULL DEFAULT 0,
    rune2_limited_slot smallint NOT NULL DEFAULT 0,
    rune2_flag smallint NOT NULL DEFAULT 0,
    rune2_expires_at timestamptz,
    is_rune3_slot_empty boolean NOT NULL DEFAULT false,
    is_rune3_slot_open boolean NOT NULL DEFAULT false,
    rune3_type smallint NOT NULL DEFAULT 0,
    rune3_value integer NOT NULL DEFAULT 0,
    rune3_limited_slot smallint NOT NULL DEFAULT 0,
    rune3_flag smallint NOT NULL DEFAULT 0,
    rune3_expires_at timestamptz,
    is_rune4_slot_empty boolean NOT NULL DEFAULT false,
    is_rune4_slot_open boolean NOT NULL DEFAULT false,
    rune4_type smallint NOT NULL DEFAULT 0,
    rune4_value integer NOT NULL DEFAULT 0,
    rune4_limited_slot smallint NOT NULL DEFAULT 0,
    rune4_flag smallint NOT NULL DEFAULT 0,
    rune4_expires_at timestamptz,
    CONSTRAINT item_instance_pkey PRIMARY KEY (item_serial),
    CONSTRAINT item_instance_item_serial_check CHECK (item_serial > 0),
    CONSTRAINT item_instance_amount_check CHECK (amount > 0),
    CONSTRAINT item_instance_duration_check CHECK (duration >= 0),
    CONSTRAINT item_instance_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

COMMENT ON TABLE game.item_instance IS 'Rise: SDK InventorySlotInfo';
COMMENT ON COLUMN game.item_instance.item_serial IS 'Rise: SerialNum';
COMMENT ON COLUMN game.item_instance.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN game.item_instance.amount IS 'Rise: Amount';
COMMENT ON COLUMN game.item_instance.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN game.item_instance.remaining_rental_time IS 'Rise: RemainingRentalTime; unit: unresolved';
COMMENT ON COLUMN game.item_instance.expires_at IS 'Rise: ExpirationTime';
COMMENT ON COLUMN game.item_instance.item_flag IS 'Rise: bFlag; enum: ItemFlag';
COMMENT ON COLUMN game.item_instance.is_test_shop_item IS 'server: new';
COMMENT ON COLUMN game.item_instance.is_rune1_slot_empty IS 'Rise: Ruin.Slot1.isSlotEmpty';
COMMENT ON COLUMN game.item_instance.is_rune1_slot_open IS 'Rise: Ruin.Slot1.isSlotOpen';
COMMENT ON COLUMN game.item_instance.rune1_type IS 'Rise: Ruin.Slot1.SlotType; enum: ERuinType';
COMMENT ON COLUMN game.item_instance.rune1_value IS 'Rise: Ruin.Slot1.SlotValue';
COMMENT ON COLUMN game.item_instance.rune1_limited_slot IS 'Rise: Ruin.Slot1.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN game.item_instance.rune1_flag IS 'Rise: Ruin.Slot1.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN game.item_instance.rune1_expires_at IS 'Rise: Ruin.Slot1.RuinExpirationTime';
COMMENT ON COLUMN game.item_instance.is_rune2_slot_empty IS 'Rise: Ruin.Slot2.isSlotEmpty';
COMMENT ON COLUMN game.item_instance.is_rune2_slot_open IS 'Rise: Ruin.Slot2.isSlotOpen';
COMMENT ON COLUMN game.item_instance.rune2_type IS 'Rise: Ruin.Slot2.SlotType; enum: ERuinType';
COMMENT ON COLUMN game.item_instance.rune2_value IS 'Rise: Ruin.Slot2.SlotValue';
COMMENT ON COLUMN game.item_instance.rune2_limited_slot IS 'Rise: Ruin.Slot2.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN game.item_instance.rune2_flag IS 'Rise: Ruin.Slot2.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN game.item_instance.rune2_expires_at IS 'Rise: Ruin.Slot2.RuinExpirationTime';
COMMENT ON COLUMN game.item_instance.is_rune3_slot_empty IS 'Rise: Ruin.Slot3.isSlotEmpty';
COMMENT ON COLUMN game.item_instance.is_rune3_slot_open IS 'Rise: Ruin.Slot3.isSlotOpen';
COMMENT ON COLUMN game.item_instance.rune3_type IS 'Rise: Ruin.Slot3.SlotType; enum: ERuinType';
COMMENT ON COLUMN game.item_instance.rune3_value IS 'Rise: Ruin.Slot3.SlotValue';
COMMENT ON COLUMN game.item_instance.rune3_limited_slot IS 'Rise: Ruin.Slot3.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN game.item_instance.rune3_flag IS 'Rise: Ruin.Slot3.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN game.item_instance.rune3_expires_at IS 'Rise: Ruin.Slot3.RuinExpirationTime';
COMMENT ON COLUMN game.item_instance.is_rune4_slot_empty IS 'Rise: Ruin.Slot4.isSlotEmpty';
COMMENT ON COLUMN game.item_instance.is_rune4_slot_open IS 'Rise: Ruin.Slot4.isSlotOpen';
COMMENT ON COLUMN game.item_instance.rune4_type IS 'Rise: Ruin.Slot4.SlotType; enum: ERuinType';
COMMENT ON COLUMN game.item_instance.rune4_value IS 'Rise: Ruin.Slot4.SlotValue';
COMMENT ON COLUMN game.item_instance.rune4_limited_slot IS 'Rise: Ruin.Slot4.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN game.item_instance.rune4_flag IS 'Rise: Ruin.Slot4.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN game.item_instance.rune4_expires_at IS 'Rise: Ruin.Slot4.RuinExpirationTime';

CREATE TABLE game.inventory_slot (
    item_serial bigint NOT NULL,
    container smallint NOT NULL,
    character_id bigint,
    account_id bigint,
    slot_number integer NOT NULL,
    CONSTRAINT inventory_slot_pkey PRIMARY KEY (item_serial),
    CONSTRAINT inventory_slot_item_serial_fkey FOREIGN KEY (item_serial) REFERENCES game.item_instance (item_serial) ON DELETE RESTRICT,
    CONSTRAINT inventory_slot_character_id_container_slot_number_key UNIQUE (character_id, container, slot_number) DEFERRABLE INITIALLY IMMEDIATE,
    CONSTRAINT inventory_slot_account_id_container_slot_number_key UNIQUE (account_id, container, slot_number) DEFERRABLE INITIALLY IMMEDIATE,
    CONSTRAINT inventory_slot_owner_check CHECK ((container = 5 AND account_id IS NOT NULL AND character_id IS NULL) OR (container <> 5 AND character_id IS NOT NULL AND account_id IS NULL)),
    CONSTRAINT inventory_slot_slot_number_check CHECK (slot_number >= 0 AND ((container = 2 AND slot_number < 32) OR (container = 3 AND slot_number < 40) OR (container = 4 AND slot_number < 100) OR (container = 5 AND slot_number < 160)))
);

COMMENT ON TABLE game.inventory_slot IS 'Rise: SDK MMO_Native_Player InventoryArray, EquipmentArray, BagsArray, BankaArray';
COMMENT ON COLUMN game.inventory_slot.item_serial IS 'Rise: SerialNum';
COMMENT ON COLUMN game.inventory_slot.container IS 'Rise: ELogTimingProcessSourceType; enum: ELogTimingProcessSourceType';
COMMENT ON COLUMN game.inventory_slot.character_id IS 'server: new';
COMMENT ON COLUMN game.inventory_slot.account_id IS 'HDKO: warehouses.account_id';
COMMENT ON COLUMN game.inventory_slot.slot_number IS 'Rise: SlotNumber';

-- At commit every item has a place. Added after both tables exist (cyclic reference).
ALTER TABLE game.item_instance
    ADD CONSTRAINT item_instance_item_serial_fkey FOREIGN KEY (item_serial)
    REFERENCES game.inventory_slot (item_serial) DEFERRABLE INITIALLY DEFERRED;

-- Foreign key column (N-28).
CREATE INDEX item_instance_item_id_idx ON game.item_instance (item_id);
-- The expiry sweep for offline owners.
CREATE INDEX item_instance_expires_at_idx ON game.item_instance (expires_at) WHERE expires_at IS NOT NULL;
