-- K412 (2) (2026-12-29, user decision): two-factor authentication (TOTP, RFC 6238) for the item lock. Official
-- source: forum F 17945 (2025-04-01): locking uses the 6-digit 2FA code of the login (K411 (5)). Table document:
-- docs/data/tables/account.md; panel: docs/phase-8/web-panel.md.
--
-- The owner sets it up in the account web panel: a new secret is stored (pending) and shown once; when a code
-- of it is typed back, the enable time is written. From then on Server_ProtectItem asks the current 6-digit
-- code instead of the seal password (K193 (2)). The login itself asks no code (not part of K412 (2)).
--
-- The secret is never stored readable: the column holds it encrypted with a key of the server's
-- configuration (RO_TOTP_KEY, never in a file; ro_db::totp documents the construction). NULL: no 2FA.
-- A secret without an enable time is a setup that waits for its first code and protects nothing.

ALTER TABLE game.account
    ADD COLUMN totp_secret_encrypted bytea,
    ADD COLUMN totp_enabled_at timestamptz,
    -- enabled needs a secret; a secret alone is a pending setup
    ADD CONSTRAINT account_totp_check
        CHECK (totp_enabled_at IS NULL OR totp_secret_encrypted IS NOT NULL);

COMMENT ON COLUMN game.account.totp_secret_encrypted IS 'server: new; the TOTP secret of the account''s two-factor authentication, encrypted with the server''s key (K412 (2)); NULL: none';
COMMENT ON COLUMN game.account.totp_enabled_at IS 'server: new; when the two-factor authentication was switched on (K412 (2)); NULL: off, or a setup that waits for its first code';
