-- K409 (7) (user, 2026-12-29), PN 10.0.6 (17 May 2025): the Dorion tax is 5 % and the castle's share of 3 % is assigned
-- to the winning clan weekly; it supersedes K229 (3)'s 3 % of each sale. The window's tax percents (CDWOptions
-- MinTaxPercent, MaxTaxPercent, LunaskarTaxPercent, ProteanTaxPercent) were 5 in every recorded official session
-- (sweep A, 2026-12-29). `tax_share_percent` stays 3; the weekly move of the share into the balance is the server's
-- (game.event_state.data tax_pending / tax_assigned_week, no schema change). A database whose events were seeded before
-- gets the setting here; a new database gets the same from the seed (`ro-import level-spawner`:
-- level_spawner/settings.rs CASTLE_WAR_TAX, the same text). A value the operator has set already is kept.

UPDATE content.event_definition SET
    configuration = '{"tax_percent": 5}'::jsonb || configuration,
    row_basis = row_basis || '; castle tax per PN 10.0.6 (17 May 2025, https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes) and K409 (7) (user, 2026-12-29), superseding K229 (3): the Dorion tax is 5 percent (the castle window''s MinTaxPercent, MaxTaxPercent, LunaskarTaxPercent and ProteanTaxPercent were 5 in every recorded official session, observed) and the castle''s share of 3 percent is assigned weekly (the week from Monday 00:00 Turkish time is guessed)'
WHERE code = 'castle_defence_war' AND NOT configuration ? 'tax_percent';
