-- Phase 6 Task 12c: the coins of the Clan Bank. Approved 2026-12-22 (K240 (1)); docs/data/tables/clan.md section 7.
-- A balance of its own beside the treasury (game.clan.gold), which nobody can take anything out of.
-- One new column, 0 for every stored row, and two checks replaced by wider ones: everything they accepted before
-- they accept now.

ALTER TABLE game.clan
    ADD COLUMN bank_gold bigint NOT NULL DEFAULT 0,
    DROP CONSTRAINT clan_balance_check,
    ADD CONSTRAINT clan_balance_check
        CHECK (gold >= 0 AND battle_points >= 0 AND cash >= 0 AND action_points >= 0 AND bank_gold >= 0),
    -- a disbanded clan holds nothing and is nobody's ally
    DROP CONSTRAINT clan_disbanded_check,
    ADD CONSTRAINT clan_disbanded_check CHECK (disbanded_at IS NULL
        OR (gold = 0 AND battle_points = 0 AND cash = 0 AND action_points = 0 AND bank_gold = 0
            AND alliance_parent_clan_id IS NULL));
COMMENT ON COLUMN game.clan.bank_gold IS 'server: new; the coins in the Clan Bank (build 17.0.0, OnClientClanBankaList.NewClanBankaGold), apart from the treasury';
