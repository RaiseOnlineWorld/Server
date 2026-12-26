-- Phase 8 Tasks 12 and 19: what happened to an account, for its owner and for the operator. Table document:
-- docs/data/tables/account_event.md. Approved 2026-12-22 (K234 (2), P1 of the Phase 8 plan).
-- Append-only: the server never changes or deletes a row. No password, no address, no hardware id.

CREATE TABLE game.account_event (
    account_event_id bigint GENERATED ALWAYS AS IDENTITY,
    occurred_at timestamptz NOT NULL,
    account_id bigint NOT NULL,
    character_id bigint,
    kind smallint NOT NULL,
    source smallint NOT NULL,
    actor_account_id bigint,
    violation_kind smallint,
    count integer,
    detail text,
    CONSTRAINT account_event_pkey PRIMARY KEY (account_event_id),
    CONSTRAINT account_event_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT account_event_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT account_event_actor_account_id_fkey FOREIGN KEY (actor_account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT account_event_kind_check CHECK (kind > 0),
    CONSTRAINT account_event_source_check CHECK (source > 0),
    CONSTRAINT account_event_count_check CHECK (count > 0),
    CONSTRAINT account_event_detail_check CHECK (char_length(detail) BETWEEN 1 AND 200)
);
CREATE INDEX account_event_account_id_occurred_at_idx
    ON game.account_event (account_id, occurred_at);
CREATE INDEX account_event_character_id_idx ON game.account_event (character_id);
CREATE INDEX account_event_actor_account_id_idx ON game.account_event (actor_account_id);

COMMENT ON TABLE game.account_event IS 'server: new; what happened to an account; append-only';
COMMENT ON COLUMN game.account_event.account_event_id IS 'server: new; the order of the events of one account';
COMMENT ON COLUMN game.account_event.occurred_at IS 'server: new';
COMMENT ON COLUMN game.account_event.account_id IS 'server: new; the account it happened to';
COMMENT ON COLUMN game.account_event.character_id IS 'server: new; its character, if the event names one';
COMMENT ON COLUMN game.account_event.kind IS 'server: new; enum: ro_db::AccountEventKind';
COMMENT ON COLUMN game.account_event.source IS 'server: new; enum: ro_db::AccountEventSource';
COMMENT ON COLUMN game.account_event.actor_account_id IS 'server: new; the GM who did it; NULL = the owner or the server';
COMMENT ON COLUMN game.account_event.violation_kind IS 'server: new; enum: AccountViolationKind; the violation behind a kick';
COMMENT ON COLUMN game.account_event.count IS 'server: new; how often, for an event that stands for several';
COMMENT ON COLUMN game.account_event.detail IS 'server: new; at most 200 characters, never a secret';
