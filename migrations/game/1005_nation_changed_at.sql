-- K412 (5) (2026-12-30, user approval of the WP-2.3 / WP-2.6 proposal): the time of the last nation change of an
-- account and of a clan. docs/data/tables/account.md, clan.md.
-- Read by the election of the kings (no vote or stand 72 hours after a nation change; a clan that moved names no
-- candidate for 72 hours; official F 19669 note 3, from 2025-10-14) and by the end of a season (no prize after a
-- nation change in its last 5 days; official F 30766). Written by every nation change of the account (character
-- service, GM, the clan's change for each member account) and by the clan's own change. NULL: never, or before this
-- column existed.

ALTER TABLE game.account
    ADD COLUMN nation_changed_at timestamptz;
COMMENT ON COLUMN game.account.nation_changed_at IS 'server: new; the last nation change of the account (K412 (5)); NULL: none known';

ALTER TABLE game.clan
    ADD COLUMN nation_changed_at timestamptz;
COMMENT ON COLUMN game.clan.nation_changed_at IS 'server: new; the last nation change of the clan (K412 (5)); NULL: none known';
