-- Phase 4 Task 13: the mounts and pets a character registered (the client's CharacterAnimals list, the
-- "P" window). Table document: docs/data/tables/character_animal.md. Approved 2026-12-21 (K202).
-- Dynamic: a registration inserts the row in the same transaction that uses the item up (the item
-- transaction of spec 11.4); the character save deletes the rows whose end has passed (K191, K171).

CREATE TABLE game.character_animal (
    animal_serial  bigint NOT NULL,
    character_id   bigint NOT NULL,
    item_id        integer NOT NULL,
    expires_at     timestamptz,
    item_flag      smallint NOT NULL,
    registered_at  timestamptz NOT NULL,
    CONSTRAINT character_animal_pkey PRIMARY KEY (animal_serial),
    CONSTRAINT character_animal_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_animal_item_id_fkey FOREIGN KEY (item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    -- a serial of game.item_instance: 1 ..= 2^63 - 1 (K58)
    CONSTRAINT character_animal_animal_serial_check CHECK (animal_serial > 0),
    CONSTRAINT character_animal_item_flag_check CHECK (item_flag BETWEEN 0 AND 255),
    CONSTRAINT character_animal_expires_at_check CHECK (
        expires_at >= TIMESTAMPTZ '1970-01-01 00:00:00+00'
        AND expires_at < TIMESTAMPTZ '2038-01-19 03:14:08+00'
    )
);

-- The load of a character (foreign key column, N-28).
CREATE INDEX character_animal_character_id_idx ON game.character_animal (character_id);
-- Foreign key column (N-28).
CREATE INDEX character_animal_item_id_idx ON game.character_animal (item_id);

COMMENT ON TABLE game.character_animal IS 'Rise: SDK MMO_Native_Player.PlayerAnimals (CharacterAnimals); the registered mounts and pets of a character';
COMMENT ON COLUMN game.character_animal.animal_serial IS 'server: new; the serial of the item the entry was made from (K58)';
COMMENT ON COLUMN game.character_animal.character_id IS 'server: new; owner';
COMMENT ON COLUMN game.character_animal.item_id IS 'Rise: CharacterAnimals.ItemId';
COMMENT ON COLUMN game.character_animal.expires_at IS 'Rise: CharacterAnimals.UnixExprationTime; whole seconds, NULL = none';
COMMENT ON COLUMN game.character_animal.item_flag IS 'Rise: InventorySlotInfo.bFlag of the item carried over; enum: ItemFlag';
COMMENT ON COLUMN game.character_animal.registered_at IS 'server: new';
