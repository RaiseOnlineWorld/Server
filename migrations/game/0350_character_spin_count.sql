-- Phase 7 Task 28: the daily limit of the spin board. Table document:
-- docs/data/tables/character_spin_count.md. Approved: K244 (4) (P24 of the Phase 7 plan).

CREATE TABLE game.character_spin_count (
    character_id bigint NOT NULL,
    group_type smallint NOT NULL,
    counted_day integer NOT NULL,
    spin_count smallint NOT NULL,
    CONSTRAINT character_spin_count_pkey PRIMARY KEY (character_id, group_type),
    CONSTRAINT character_spin_count_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_spin_count_spin_count_check CHECK (spin_count > 0)
);
COMMENT ON TABLE game.character_spin_count IS 'server: new; the spins of a character on a wheel, for the daily limit';
COMMENT ON COLUMN game.character_spin_count.character_id IS 'server: new';
COMMENT ON COLUMN game.character_spin_count.group_type IS 'server: new';
COMMENT ON COLUMN game.character_spin_count.counted_day IS 'server: new';
COMMENT ON COLUMN game.character_spin_count.spin_count IS 'server: new';
