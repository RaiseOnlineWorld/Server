-- Phase 7 Task 27 (K217, K250): how many gifts of a daily sign-in event an account has received, and on which
-- game day the last one. Table document: docs/data/tables/account_sign_in.md. Approved: K244 (4) (P5 of
-- the Phase 7 plan); per account instead of per character: K250.
-- Written only by the item transaction that gives the gift, with a condition on the count and the day;
-- the character save never touches it (K171). A row exists from the first gift on.

CREATE TABLE game.account_sign_in (
    account_id bigint NOT NULL,
    sign_in_event_id integer NOT NULL,
    claimed_count smallint NOT NULL,
    last_claimed_day integer NOT NULL,
    last_claimed_at timestamptz NOT NULL,
    CONSTRAINT account_sign_in_pkey PRIMARY KEY (account_id, sign_in_event_id),
    CONSTRAINT account_sign_in_account_id_fkey FOREIGN KEY (account_id) REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT account_sign_in_sign_in_event_id_fkey FOREIGN KEY (sign_in_event_id) REFERENCES content.sign_in_event (sign_in_event_id) ON DELETE RESTRICT,
    CONSTRAINT account_sign_in_claimed_count_check CHECK (claimed_count > 0)
);
CREATE INDEX account_sign_in_sign_in_event_id_idx ON game.account_sign_in (sign_in_event_id);
COMMENT ON TABLE game.account_sign_in IS 'Rise: SDK PlayerSequentialRewards; the place of an account in a daily sign-in list (K217, K250)';
COMMENT ON COLUMN game.account_sign_in.account_id IS 'server: new';
COMMENT ON COLUMN game.account_sign_in.sign_in_event_id IS 'server: new';
COMMENT ON COLUMN game.account_sign_in.claimed_count IS 'Rise: DailyRewardIndex';
COMMENT ON COLUMN game.account_sign_in.last_claimed_day IS 'server: new';
COMMENT ON COLUMN game.account_sign_in.last_claimed_at IS 'Rise: LastDailyRewardTime';
