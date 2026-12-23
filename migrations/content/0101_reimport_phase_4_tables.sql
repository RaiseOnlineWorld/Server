-- Phase 4 Task 20 (final review, I-1): a server that was imported before Phase 4's tables came holds
-- them empty, or a new column at its default, and nothing told so. This takes the import mark of the
-- tables that content/0042, 0043, 0044, 0056 and 0100 created and of the one content/0080 gave a
-- column. ro_db::stale_imports then names them: the production boot refuses and the development boot
-- warns, until `ro-import import` ran once more. The rows themselves are not touched.
-- From now on a migration does this for its own tables (docs/data/mapping/_format.md section 1).

DELETE FROM content.import_meta WHERE table_name IN (
    'content.rewindable_upgrade',
    'content.rewindable_upgrade_material',
    'content.upgrade_external_booster',
    'content.item_cross_exchange',
    'content.item_cross_exchange_item',
    'content.item_recovery',
    'content.rune_stone',
    'content.rune_stone_type',
    'content.map_anvil',
    'content.crafting_recipe_reward',
    'content.costume_rune'
);
