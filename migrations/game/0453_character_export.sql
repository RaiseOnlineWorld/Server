-- Phase 8 (K245 (1)): a character on its way from one account to another. Approved 2026-12-22. Table document:
-- docs/data/tables/character_export.md. A row is never deleted: it is the record of the transfer.

CREATE TABLE game.character_export (
    character_export_id bigint GENERATED ALWAYS AS IDENTITY,
    character_id        bigint NOT NULL,
    from_account_id     bigint NOT NULL,
    to_account_id       bigint,
    code_hash           bytea NOT NULL,
    created_at          timestamptz NOT NULL,
    expires_at          timestamptz NOT NULL,
    imported_at         timestamptz,
    cancelled_at        timestamptz,
    CONSTRAINT character_export_pkey PRIMARY KEY (character_export_id),
    CONSTRAINT character_export_code_hash_key UNIQUE (code_hash),
    CONSTRAINT character_export_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_export_from_account_id_fkey FOREIGN KEY (from_account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT character_export_to_account_id_fkey FOREIGN KEY (to_account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT character_export_code_hash_check CHECK (octet_length(code_hash) = 32),
    CONSTRAINT character_export_expires_at_check CHECK (expires_at > created_at),
    CONSTRAINT character_export_imported_check
        CHECK ((imported_at IS NULL) = (to_account_id IS NULL) AND to_account_id <> from_account_id),
    CONSTRAINT character_export_ended_check CHECK (num_nonnulls(imported_at, cancelled_at) <= 1)
);
-- One transfer of a character at a time; the character lists and loads look here.
CREATE UNIQUE INDEX character_export_open_character_id_key ON game.character_export (character_id)
    WHERE imported_at IS NULL AND cancelled_at IS NULL;
CREATE INDEX character_export_character_id_idx ON game.character_export (character_id);
CREATE INDEX character_export_from_account_id_idx ON game.character_export (from_account_id);
CREATE INDEX character_export_to_account_id_idx ON game.character_export (to_account_id);

COMMENT ON TABLE game.character_export IS 'server: new (K245); transfers of a character to another account; while a row is open the character is in no list and cannot be entered';
COMMENT ON COLUMN game.character_export.character_export_id IS 'server: new';
COMMENT ON COLUMN game.character_export.character_id IS 'server: new';
COMMENT ON COLUMN game.character_export.from_account_id IS 'server: new; the account that gives it';
COMMENT ON COLUMN game.character_export.to_account_id IS 'server: new; the account that took it; NULL = not yet';
COMMENT ON COLUMN game.character_export.code_hash IS 'server: new; SHA-256 of the single-use code; the code itself is stored nowhere';
COMMENT ON COLUMN game.character_export.created_at IS 'server: new';
COMMENT ON COLUMN game.character_export.expires_at IS 'server: new; the code is worth nothing from then on';
COMMENT ON COLUMN game.character_export.imported_at IS 'server: new; when the character changed the account; NULL = it did not';
COMMENT ON COLUMN game.character_export.cancelled_at IS 'server: new; when its owner took it back; NULL = never';

-- K251: a character that was transferred waits before it can be again. The official length is not known.
INSERT INTO game.server_settings (key, value, description)
VALUES ('character_transfer_wait_days', '7', 'K251: days before a transferred character can be transferred again; 0 = no wait');
