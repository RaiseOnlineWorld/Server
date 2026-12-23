-- Decision K123 (2026-12-10): the session token and the character ticket carry the official claim
-- sets (catalog/http/endpoints.toml SessionTokenClaims, CharacterTicketClaims). Three of their values
-- are stored here:
-- - game.account.email: the `email` claim (reverses the earlier no-e-mail choice of
--   docs/data/tables/account.md, approved with K123); NULL = none, sent as an empty string;
-- - game.account.sub: the `sub` claim, a random UUID per account, drawn by the column default when
--   the account is created (auto-register included); existing rows get one each (the default is
--   volatile, so every row gets its own value);
-- - game.character.world_route (+ world_route_zone_id): the `world_route` claim, 32 random bytes as
--   lower-case hexadecimal, drawn by the login API for the character's instance (its stored zone)
--   and kept while the stored zone at list time stays the same (guessed).
-- No foreign key is added (K109 unchanged). None of these values is a secret (R-SEC-1); e-mail and
-- sub are personal data and never logged.

ALTER TABLE game.account
    ADD COLUMN email text,
    ADD COLUMN sub uuid NOT NULL DEFAULT gen_random_uuid(),
    -- one address of printable ASCII without blanks (so a token carrying it stays bounded after JSON
    -- escaping); 254 = the longest address SMTP can carry (RFC 5321)
    ADD CONSTRAINT account_email_check
        CHECK (email IS NULL OR (length(email) <= 254 AND email ~ '^[!-?A-~]+@[!-?A-~]+$')),
    ADD CONSTRAINT account_sub_key UNIQUE (sub);

COMMENT ON COLUMN game.account.email IS 'Rise: email';
COMMENT ON COLUMN game.account.sub IS 'Rise: sub';

ALTER TABLE game.character
    ADD COLUMN world_route text,
    ADD COLUMN world_route_zone_id integer,
    ADD CONSTRAINT character_world_route_check CHECK (world_route ~ '^[0-9a-f]{64}$'),
    -- a route always names the instance (zone) it was drawn for
    ADD CONSTRAINT character_world_route_zone_id_check
        CHECK ((world_route IS NULL) = (world_route_zone_id IS NULL));

COMMENT ON COLUMN game.character.world_route IS 'Rise: world_route';
COMMENT ON COLUMN game.character.world_route_zone_id IS 'server: new';
