-- Phase 8 Task 22c (K52, K234 (2), table P3): values a GM changed against the imported ones. No import
-- writes this table. Which tables and columns it may name is a list in the server
-- (ro_content::overrides). No foreign key to game.account: content never points at game.
-- Design: docs/data/tables/imported_value_override.md.

CREATE TABLE content.imported_value_override (
    override_id           bigint GENERATED ALWAYS AS IDENTITY,
    table_name            text NOT NULL,
    row_key               jsonb NOT NULL,
    column_name           text NOT NULL,
    value                 jsonb NOT NULL,
    is_enabled            boolean NOT NULL,
    changed_by_account_id bigint NOT NULL,
    updated_at            timestamptz NOT NULL,
    CONSTRAINT imported_value_override_pkey PRIMARY KEY (override_id),
    CONSTRAINT imported_value_override_cell_key UNIQUE (table_name, row_key, column_name),
    CONSTRAINT imported_value_override_row_key_check CHECK (jsonb_typeof(row_key) = 'object'),
    CONSTRAINT imported_value_override_value_check CHECK (jsonb_typeof(value) = 'number')
);

COMMENT ON TABLE content.imported_value_override IS 'server: values a GM changed; they lie over the imported ones; never written by the import';
COMMENT ON COLUMN content.imported_value_override.override_id IS 'server: new';
COMMENT ON COLUMN content.imported_value_override.table_name IS 'server: new; a table of the content schema';
COMMENT ON COLUMN content.imported_value_override.row_key IS 'server: new; its key columns and their values';
COMMENT ON COLUMN content.imported_value_override.column_name IS 'server: new';
COMMENT ON COLUMN content.imported_value_override.value IS 'server: new; the value in force, in the unit of the column';
COMMENT ON COLUMN content.imported_value_override.is_enabled IS 'server: new; false = taken back, the imported value applies';
COMMENT ON COLUMN content.imported_value_override.changed_by_account_id IS 'server: new; the GM of the last change (game.account, no foreign key)';
COMMENT ON COLUMN content.imported_value_override.updated_at IS 'server: new; the last change';
