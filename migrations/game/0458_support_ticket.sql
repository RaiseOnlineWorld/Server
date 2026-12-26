-- K301 (3), K308 (6) (2026-12-24, user decisions): support tickets. A player opens a ticket in the game's web
-- window `WebTicketSystem` (a page like the web shop, docs/phase-9/re-p9-static-batch10.md P8-T1) and a GM
-- answers it in the GM area of the web panel. Both tables approved 2026-12-24 (K308 (6)). Table document:
-- docs/data/tables/support_ticket.md. The messages are append-only for the server role (scripts/db/grants.sql);
-- a ticket row is never deleted.

CREATE TABLE game.support_ticket (
    support_ticket_id    bigint GENERATED ALWAYS AS IDENTITY,
    account_id           bigint NOT NULL,
    character_id         bigint,
    category             smallint NOT NULL,
    status               smallint NOT NULL,
    created_at           timestamptz NOT NULL,
    updated_at           timestamptz NOT NULL,
    closed_at            timestamptz,
    closed_by_account_id bigint,
    player_unread        boolean NOT NULL DEFAULT false,
    gm_unread            boolean NOT NULL DEFAULT true,
    CONSTRAINT support_ticket_pkey PRIMARY KEY (support_ticket_id),
    CONSTRAINT support_ticket_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT support_ticket_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT support_ticket_closed_by_account_id_fkey FOREIGN KEY (closed_by_account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT support_ticket_category_check CHECK (category BETWEEN 1 AND 5),
    CONSTRAINT support_ticket_status_check CHECK (status BETWEEN 1 AND 3),
    -- Closed (3) exactly when it has its time and who closed it.
    CONSTRAINT support_ticket_closed_check
        CHECK ((status = 3) = (closed_at IS NOT NULL) AND (closed_at IS NULL) = (closed_by_account_id IS NULL)),
    CONSTRAINT support_ticket_updated_at_check CHECK (updated_at >= created_at)
);
-- The player's own list; the GM's list by state.
CREATE INDEX support_ticket_account_id_updated_at_idx ON game.support_ticket (account_id, updated_at);
CREATE INDEX support_ticket_status_updated_at_idx ON game.support_ticket (status, updated_at);
CREATE INDEX support_ticket_character_id_idx ON game.support_ticket (character_id);
CREATE INDEX support_ticket_closed_by_account_id_idx ON game.support_ticket (closed_by_account_id);

COMMENT ON TABLE game.support_ticket IS 'server: new (K301 (3), K308 (6)); a player''s support ticket, answered by a GM in the web panel';
COMMENT ON COLUMN game.support_ticket.support_ticket_id IS 'server: new; the number the player and the GM see';
COMMENT ON COLUMN game.support_ticket.account_id IS 'server: new; the account that opened it, the only one that sees it besides the GMs';
COMMENT ON COLUMN game.support_ticket.character_id IS 'server: new; the character in the game when it was opened; NULL = none known';
COMMENT ON COLUMN game.support_ticket.category IS 'server: new; 1 account, 2 items, 3 bug, 4 report a player, 5 other (our list, guessed)';
COMMENT ON COLUMN game.support_ticket.status IS 'server: new; 1 open (waits for a GM), 2 answered (waits for the player), 3 closed';
COMMENT ON COLUMN game.support_ticket.created_at IS 'server: new; the server''s clock';
COMMENT ON COLUMN game.support_ticket.updated_at IS 'server: new; the last message or change';
COMMENT ON COLUMN game.support_ticket.closed_at IS 'server: new; NULL = not closed';
COMMENT ON COLUMN game.support_ticket.closed_by_account_id IS 'server: new; the player or the GM who closed it';
COMMENT ON COLUMN game.support_ticket.player_unread IS 'server: new; a GM answered or closed it and the player has not looked since';
COMMENT ON COLUMN game.support_ticket.gm_unread IS 'server: new; the player wrote and no GM has looked since';

CREATE TABLE game.support_ticket_message (
    support_ticket_message_id bigint GENERATED ALWAYS AS IDENTITY,
    support_ticket_id         bigint NOT NULL,
    written_at                timestamptz NOT NULL,
    author_account_id         bigint NOT NULL,
    from_gm                   boolean NOT NULL,
    body                      text NOT NULL,
    CONSTRAINT support_ticket_message_pkey PRIMARY KEY (support_ticket_message_id),
    CONSTRAINT support_ticket_message_support_ticket_id_fkey FOREIGN KEY (support_ticket_id)
        REFERENCES game.support_ticket (support_ticket_id) ON DELETE RESTRICT,
    CONSTRAINT support_ticket_message_author_account_id_fkey FOREIGN KEY (author_account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT support_ticket_message_body_check CHECK (char_length(body) BETWEEN 1 AND 2000)
);
-- A ticket's messages in order; a player's messages of the last hour (the limit).
CREATE INDEX support_ticket_message_support_ticket_id_written_at_idx
    ON game.support_ticket_message (support_ticket_id, written_at);
CREATE INDEX support_ticket_message_author_account_id_written_at_idx
    ON game.support_ticket_message (author_account_id, written_at);

COMMENT ON TABLE game.support_ticket_message IS 'server: new (K308 (6)); the messages of a support ticket, append-only';
COMMENT ON COLUMN game.support_ticket_message.support_ticket_message_id IS 'server: new; a later message has a higher number';
COMMENT ON COLUMN game.support_ticket_message.support_ticket_id IS 'server: new';
COMMENT ON COLUMN game.support_ticket_message.written_at IS 'server: new; the server''s clock';
COMMENT ON COLUMN game.support_ticket_message.author_account_id IS 'server: new; the player''s account or the GM''s';
COMMENT ON COLUMN game.support_ticket_message.from_gm IS 'server: new; written by a GM in the web panel';
COMMENT ON COLUMN game.support_ticket_message.body IS 'server: new; the text, 1 to 2000 characters (guessed); personal data, never logged';
