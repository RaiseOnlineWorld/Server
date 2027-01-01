-- Phase 11 forum work package WP-5.8, approved by the user (K413 (3)): a GM's event ban counted in events (official
-- punishment ladder F 19955, rules L and P: barred from the next 3 or 5 events). One row per character; every event
-- occurrence that ends, except a cancelled one, counts it down whether the character joined or not, and the row goes
-- with the last event (`ro_db::EventRunRepo::close`). While it stands, every event registration refuses the character.
CREATE TABLE game.character_event_ban_by_count (
    character_id bigint NOT NULL,
    events_left smallint NOT NULL,
    given_by_account_id bigint NOT NULL,
    given_at timestamptz NOT NULL,
    reason text NOT NULL,
    CONSTRAINT character_event_ban_by_count_pkey PRIMARY KEY (character_id),
    CONSTRAINT character_event_ban_by_count_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_ban_by_count_given_by_account_id_fkey FOREIGN KEY (given_by_account_id) REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_ban_by_count_events_left_check CHECK (events_left > 0),
    CONSTRAINT character_event_ban_by_count_reason_check CHECK (reason <> '')
);
CREATE INDEX character_event_ban_by_count_given_by_account_id_idx ON game.character_event_ban_by_count (given_by_account_id);
COMMENT ON TABLE game.character_event_ban_by_count IS 'server: new; a GM''s ban from the next events (K413 (3), F 19955)';
COMMENT ON COLUMN game.character_event_ban_by_count.character_id IS 'server: new';
COMMENT ON COLUMN game.character_event_ban_by_count.events_left IS 'server: new; unit: event occurrences';
COMMENT ON COLUMN game.character_event_ban_by_count.given_by_account_id IS 'server: new; the full GM who gave it';
COMMENT ON COLUMN game.character_event_ban_by_count.given_at IS 'server: new';
COMMENT ON COLUMN game.character_event_ban_by_count.reason IS 'server: new; the GM''s text';
