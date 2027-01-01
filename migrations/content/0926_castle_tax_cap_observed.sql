-- P11-055 (sweep A, 2026-12-29): the official castle window shows MaxTaxGoldBalanceValue 4,000,000,000 in every recorded
-- session (SocialGameState_C.CDWOptions of 2026-12-10, 12-12, 12-22, 12-25 and 12-26; builds 2026-12-04 to 2026-12-23;
-- docs/phase-11/sweep-a-recorded-flows.md). Our cap `castle_war.maximum_tax_balance` was unset, so the window showed 0.
-- The value is observed; that it caps the balance is read from its name (RE 7-18) and stays guessed. The seed adds the
-- same text for a new database (level_spawner/settings.rs CASTLE_TAX_CAP); a cap the operator has set already is kept.

UPDATE content.event_definition SET
    configuration = '{"maximum_tax_balance": 4000000000}'::jsonb || configuration,
    row_basis = row_basis || '; content 0926: a tax balance of at most 4,000,000,000 gold, the MaxTaxGoldBalanceValue of the official castle window in every recorded session of 2026-12-10 to 2026-12-26 (observed); that it caps the balance is guessed from its name'
WHERE code = 'castle_defence_war' AND NOT configuration ? 'maximum_tax_balance';
