-- Phase 4 play-test fix (K294, 2026-12-23): a chest opening gives exactly one reward, so a chest lot is one
-- equal-weight outcome (each RATE_INFO_EXCHANGE row of the client's wheel, docs/phase-4/re-fortune-teller-exchange.md),
-- no longer an independent 50 % chance (the K172 placeholder). Data only.
--
-- A row counts only while it holds the old placeholder exactly (no weight, 5,000 basis points, never measured);
-- an operator's own value stays. The copy writes the same for a new row (ro-import drops::seed).

UPDATE content.exchange_reward
SET weight = 1, chance_basis_points = NULL
WHERE weight IS NULL AND chance_basis_points = 5000 AND verified_on IS NULL;
