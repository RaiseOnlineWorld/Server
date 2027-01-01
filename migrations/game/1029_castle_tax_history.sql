-- K418 (1) (2026-12-31, user approval): the history of a castle's tax balance, which the castle tax window
-- CDW_MainTaxMenu shows on its history page (P11-116, RE 67fa7689b on phase-4-item:
-- docs/phase-11/re-p11-116-cdw-tax-history.md). An entry is a treasury movement: a withdrawal of the owner clan's
-- leader, or the weekly collection that moves the owner's share of the market tax into the balance (K409 (7)). Each
-- row is written in the transaction of its money move. docs/data/tables/castle_tax_history.md.
CREATE TABLE game.castle_tax_history (
    castle_tax_history_id bigint NOT NULL GENERATED ALWAYS AS IDENTITY,
    event_id integer NOT NULL,
    zone_id integer,
    channel_number smallint NOT NULL,
    clan_id integer NOT NULL,
    character_id bigint,
    kind smallint NOT NULL,
    amount bigint NOT NULL,
    created_at timestamptz NOT NULL,
    CONSTRAINT castle_tax_history_pkey PRIMARY KEY (castle_tax_history_id),
    CONSTRAINT castle_tax_history_event_id_fkey FOREIGN KEY (event_id)
        REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT castle_tax_history_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    -- 1 a withdrawal, 2 a collection (ro_db::CastleTaxEntryKind)
    CONSTRAINT castle_tax_history_kind_check CHECK (kind IN (1, 2)),
    CONSTRAINT castle_tax_history_amount_check CHECK (amount > 0),
    -- a withdrawal names the leader who took the gold; a collection is nobody's
    CONSTRAINT castle_tax_history_character_check CHECK ((kind = 1) = (character_id IS NOT NULL))
);
-- The window's page (newest first) and the event's foreign key.
CREATE INDEX castle_tax_history_castle_idx
    ON game.castle_tax_history (event_id, zone_id, channel_number, created_at DESC, castle_tax_history_id DESC);
CREATE INDEX castle_tax_history_character_id_idx ON game.castle_tax_history (character_id);
COMMENT ON TABLE game.castle_tax_history IS 'server: new; the movements of a castle''s tax balance the castle tax window shows (CDW_MainTaxMenu history, K418 (1), RE 67fa7689b)';
COMMENT ON COLUMN game.castle_tax_history.castle_tax_history_id IS 'server: new';
COMMENT ON COLUMN game.castle_tax_history.event_id IS 'server: new; the castle war whose castle it is (game.event_state key)';
COMMENT ON COLUMN game.castle_tax_history.zone_id IS 'server: new; the zone of the castle''s state row (game.event_state key); NULL = the whole server';
COMMENT ON COLUMN game.castle_tax_history.channel_number IS 'server: new; the channel of the castle''s state row (game.event_state key); 0 = the whole zone';
COMMENT ON COLUMN game.castle_tax_history.clan_id IS 'server: new; the clan that owned the castle at the movement (game.event_state.owner_clan_id, no foreign key as there); the window''s clan_name';
COMMENT ON COLUMN game.castle_tax_history.character_id IS 'server: new; the leader who withdrew; NULL for a collection; the window''s character_name';
COMMENT ON COLUMN game.castle_tax_history.kind IS 'server: new; 1 a withdrawal, 2 a collection; the window''s type (guessed)';
COMMENT ON COLUMN game.castle_tax_history.amount IS 'server: new; the gold moved, above 0; the window''s value';
COMMENT ON COLUMN game.castle_tax_history.created_at IS 'server: new; when it moved, server clock; the window''s created_at';
