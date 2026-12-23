-- Phase 4 Task 14 (G-P4-23): the premiums an account owns. Table document:
-- docs/data/tables/account_premium.md. Approved 2026-12-20 (K189).
-- Dynamic: written by the server only (K171: with the character save, never per event).

CREATE TABLE game.account_premium (
    account_id     bigint NOT NULL,
    premium_type   smallint NOT NULL,
    active_server  smallint NOT NULL DEFAULT 0,
    expires_at     timestamptz NOT NULL,
    is_active      boolean NOT NULL DEFAULT false,
    CONSTRAINT account_premium_pkey PRIMARY KEY (account_id, premium_type, active_server),
    CONSTRAINT account_premium_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT account_premium_premium_type_fkey FOREIGN KEY (premium_type)
        REFERENCES content.premium_type (premium_type) ON DELETE RESTRICT,
    CONSTRAINT account_premium_premium_type_check CHECK (premium_type BETWEEN 1 AND 255),
    CONSTRAINT account_premium_active_server_check CHECK (active_server BETWEEN 0 AND 255),
    CONSTRAINT account_premium_expires_at_check CHECK (
        expires_at >= TIMESTAMPTZ '1970-01-01 00:00:00+00'
        AND expires_at < TIMESTAMPTZ '2038-01-19 03:14:08+00'
    )
);

-- At most one active premium per account.
CREATE UNIQUE INDEX account_premium_account_id_active_idx ON game.account_premium (account_id)
    WHERE is_active;
-- Foreign key column (N-28).
CREATE INDEX account_premium_premium_type_idx ON game.account_premium (premium_type);

COMMENT ON TABLE game.account_premium IS 'Rise: SDK PlayerControllerNative.PremiumInfoAllDB (PREMIUM_MAININFO); the premiums of an account';
COMMENT ON COLUMN game.account_premium.account_id IS 'server: new; owner';
COMMENT ON COLUMN game.account_premium.premium_type IS 'Rise: PREMIUM_MAININFO.Type; enum: EPremiumType, 200 and 201 the old premiums';
COMMENT ON COLUMN game.account_premium.active_server IS 'Rise: PREMIUM_MAININFO.ActiveServer; the only server the premium works on, 0 = every server';
COMMENT ON COLUMN game.account_premium.expires_at IS 'Rise: PREMIUM_MAININFO.ExpirationDate; whole seconds (the wire carries an int32 of Unix seconds)';
COMMENT ON COLUMN game.account_premium.is_active IS 'Rise: PlayerControllerNative.bPremiumType names the active one; true on that row';
