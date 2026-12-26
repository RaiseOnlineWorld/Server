-- Phase 8 Task 22c (K234 (2), table P5): the history of the values a GM edits, for an undo. Append-only.
-- Design: docs/data/tables/content_edit.md.

CREATE TABLE game.content_edit (
    content_edit_id bigint GENERATED ALWAYS AS IDENTITY,
    occurred_at     timestamptz NOT NULL,
    account_id      bigint NOT NULL,
    table_name      text NOT NULL,
    row_key         jsonb NOT NULL,
    column_name     text NOT NULL,
    old_value       jsonb,
    new_value       jsonb,
    reverts_edit_id bigint,
    CONSTRAINT content_edit_pkey PRIMARY KEY (content_edit_id),
    CONSTRAINT content_edit_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT content_edit_reverts_edit_id_fkey FOREIGN KEY (reverts_edit_id)
        REFERENCES game.content_edit (content_edit_id) ON DELETE RESTRICT,
    CONSTRAINT content_edit_row_key_check CHECK (jsonb_typeof(row_key) = 'object'),
    CONSTRAINT content_edit_value_check CHECK (old_value IS DISTINCT FROM new_value)
);
CREATE INDEX content_edit_table_name_occurred_at_idx ON game.content_edit (table_name, occurred_at);
CREATE INDEX content_edit_account_id_idx ON game.content_edit (account_id);
CREATE INDEX content_edit_reverts_edit_id_idx ON game.content_edit (reverts_edit_id);

COMMENT ON TABLE game.content_edit IS 'server: one row per value a GM changed or took back, append-only';
COMMENT ON COLUMN game.content_edit.content_edit_id IS 'server: new; a later edit has a higher number';
COMMENT ON COLUMN game.content_edit.occurred_at IS 'server: new; the server''s clock';
COMMENT ON COLUMN game.content_edit.account_id IS 'server: new; the GM';
COMMENT ON COLUMN game.content_edit.table_name IS 'server: new; a table of the content schema';
COMMENT ON COLUMN game.content_edit.row_key IS 'server: new; its key columns and their values';
COMMENT ON COLUMN game.content_edit.column_name IS 'server: new';
COMMENT ON COLUMN game.content_edit.old_value IS 'server: new; SQL NULL = no override, the imported value applied; JSON null = the column was empty';
COMMENT ON COLUMN game.content_edit.new_value IS 'server: new; as old_value';
COMMENT ON COLUMN game.content_edit.reverts_edit_id IS 'server: new; the edit this one takes back';
