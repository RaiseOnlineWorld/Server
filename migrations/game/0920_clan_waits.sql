-- K392 (2026-12-27, user decision): the two waits of the official forum guide survive a restart.
-- 1. The whole-clan nation change (K391 (2)) blocks the logins of every member account for 10 minutes
--    (official): game.account.login_paused_until. docs/data/tables/account.md.
-- 2. A clan's new name shows 15 to 20 minutes after it is bought (official; the exact delay is a setting,
--    guessed): the name waits in game.clan.pending_name until game.clan.pending_name_at. docs/data/tables/clan.md.

ALTER TABLE game.account
    ADD COLUMN login_paused_until timestamptz;
COMMENT ON COLUMN game.account.login_paused_until IS 'server: new; no login of the account before this time (the 10 minutes of a clan nation change, K391 (2), K392); NULL or a past time: no pause';

ALTER TABLE game.clan
    ADD COLUMN pending_name text,
    ADD COLUMN pending_name_at timestamptz,
    -- the same rule as the name; both or neither
    ADD CONSTRAINT clan_pending_name_check CHECK (
        (pending_name IS NULL) = (pending_name_at IS NULL)
        AND (pending_name IS NULL OR char_length(pending_name) BETWEEN 3 AND 21));
COMMENT ON COLUMN game.clan.pending_name IS 'server: new; the bought name that is not shown yet (K392); NULL without one';
COMMENT ON COLUMN game.clan.pending_name_at IS 'server: new; when pending_name becomes the clan''s name (K392); NULL without one';

-- A waiting name is taken as a shown one is, letters in any case. That it is no other clan's shown name is
-- checked by the repository under an advisory lock on the folded name (ro-db repo::clan::commit).
CREATE UNIQUE INDEX clan_pending_name_key ON game.clan (lower(pending_name COLLATE "C"))
    WHERE disbanded_at IS NULL AND pending_name IS NOT NULL;
