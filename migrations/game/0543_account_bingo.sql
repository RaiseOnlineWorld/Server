-- Phase 7 Task 29 (K309 (1)): the bingo card of an account, one per bingo season (RE B5). Table documents:
-- docs/data/tables/account_bingo_ticket.md, account_bingo_number.md, account_bingo_row.md. Approved: K309 (1).
-- Written only by the item transaction that carries the step (the card drawn, a number marked with its chip, a row's
-- reward, a draw ticket bought), each with a condition on what the server read; the character save never touches
-- them (K171).

CREATE TABLE game.account_bingo_ticket (
    bingo_ticket_id bigint GENERATED ALWAYS AS IDENTITY,
    account_id bigint NOT NULL,
    bingo_event_id integer NOT NULL,
    status smallint NOT NULL,
    draw_tickets integer NOT NULL,
    created_at timestamptz NOT NULL,
    CONSTRAINT account_bingo_ticket_pkey PRIMARY KEY (bingo_ticket_id),
    CONSTRAINT account_bingo_ticket_account_id_bingo_event_id_key UNIQUE (account_id, bingo_event_id),
    CONSTRAINT account_bingo_ticket_account_id_fkey FOREIGN KEY (account_id) REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT account_bingo_ticket_bingo_event_id_fkey FOREIGN KEY (bingo_event_id) REFERENCES content.bingo_event (bingo_event_id) ON DELETE RESTRICT,
    CONSTRAINT account_bingo_ticket_status_check CHECK (status = 1),
    CONSTRAINT account_bingo_ticket_draw_tickets_check CHECK (draw_tickets >= 0)
);
CREATE INDEX account_bingo_ticket_bingo_event_id_idx ON game.account_bingo_ticket (bingo_event_id);
COMMENT ON TABLE game.account_bingo_ticket IS 'Rise: BingoEventTicketGenerateResultInfo; the bingo card of an account in one season (K309 (1))';
COMMENT ON COLUMN game.account_bingo_ticket.bingo_ticket_id IS 'server: new';
COMMENT ON COLUMN game.account_bingo_ticket.account_id IS 'server: new';
COMMENT ON COLUMN game.account_bingo_ticket.bingo_event_id IS 'server: new';
COMMENT ON COLUMN game.account_bingo_ticket.status IS 'Rise: Status';
COMMENT ON COLUMN game.account_bingo_ticket.draw_tickets IS 'Rise: DrawTicket';
COMMENT ON COLUMN game.account_bingo_ticket.created_at IS 'server: new';

CREATE TABLE game.account_bingo_number (
    bingo_ticket_id bigint NOT NULL,
    row_number smallint NOT NULL,
    column_number smallint NOT NULL,
    number smallint NOT NULL,
    registered_at timestamptz,
    CONSTRAINT account_bingo_number_pkey PRIMARY KEY (bingo_ticket_id, row_number, column_number),
    CONSTRAINT account_bingo_number_bingo_ticket_id_number_key UNIQUE (bingo_ticket_id, number),
    CONSTRAINT account_bingo_number_bingo_ticket_id_fkey FOREIGN KEY (bingo_ticket_id) REFERENCES game.account_bingo_ticket (bingo_ticket_id) ON DELETE CASCADE,
    CONSTRAINT account_bingo_number_place_check CHECK (row_number BETWEEN 1 AND 3 AND column_number BETWEEN 1 AND 9),
    CONSTRAINT account_bingo_number_number_check CHECK (number BETWEEN 1 AND 90)
);
COMMENT ON TABLE game.account_bingo_number IS 'Rise: BingoEventRowNumberInfo; a number of a bingo card (K309 (1))';
COMMENT ON COLUMN game.account_bingo_number.bingo_ticket_id IS 'server: new';
COMMENT ON COLUMN game.account_bingo_number.row_number IS 'server: new';
COMMENT ON COLUMN game.account_bingo_number.column_number IS 'server: new';
COMMENT ON COLUMN game.account_bingo_number.number IS 'Rise: Number';
COMMENT ON COLUMN game.account_bingo_number.registered_at IS 'Rise: RegisterTime';

CREATE TABLE game.account_bingo_row (
    bingo_ticket_id bigint NOT NULL,
    row_number smallint NOT NULL,
    rewarded_at timestamptz,
    CONSTRAINT account_bingo_row_pkey PRIMARY KEY (bingo_ticket_id, row_number),
    CONSTRAINT account_bingo_row_bingo_ticket_id_fkey FOREIGN KEY (bingo_ticket_id) REFERENCES game.account_bingo_ticket (bingo_ticket_id) ON DELETE CASCADE,
    CONSTRAINT account_bingo_row_row_number_check CHECK (row_number BETWEEN 1 AND 3)
);
COMMENT ON TABLE game.account_bingo_row IS 'Rise: BingoEventRowData; a row of a bingo card and its reward (K309 (1))';
COMMENT ON COLUMN game.account_bingo_row.bingo_ticket_id IS 'server: new';
COMMENT ON COLUMN game.account_bingo_row.row_number IS 'server: new';
COMMENT ON COLUMN game.account_bingo_row.rewarded_at IS 'Rise: RewardTime';
