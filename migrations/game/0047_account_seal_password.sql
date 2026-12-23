-- Phase 4 Task 11c: the password that locks and unlocks the items of an account. Table document:
-- docs/data/tables/account.md. Approved 2026-12-20 (K193 (2), K194).
-- Written once, by the transaction that protects the account's first item; only its Argon2id hash is
-- stored (R-SEC-1). NULL: the account never protected an item.

ALTER TABLE game.account
    ADD COLUMN seal_password_hash text,
    ADD CONSTRAINT account_seal_password_hash_check
        CHECK (seal_password_hash LIKE '$argon2id$%');

COMMENT ON COLUMN game.account.seal_password_hash IS 'server: new';
