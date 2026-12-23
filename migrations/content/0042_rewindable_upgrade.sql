-- Phase 4 Task 11a (K188; user, 2026-12-20): relic and Nyra recipes of the data assets RelicUpgrade and NyraUpgrade.
-- is_active is the flag the client data stores; the server accepts an inactive recipe too (K188).
-- Filled by the import; status verified (docs/data/tables/<table>.md).

CREATE TABLE content.rewindable_upgrade (
    rewindable_upgrade_asset text NOT NULL,
    item_id integer NOT NULL,
    is_active boolean NOT NULL,
    grade smallint NOT NULL,
    next_grade smallint NOT NULL,
    booster_item_id integer NOT NULL,
    success_item_id integer NOT NULL,
    success_item_amount integer NOT NULL,
    success_item_duration integer NOT NULL,
    success_item_drop_rate integer NOT NULL,
    fail_item_id integer NOT NULL,
    fail_item_amount integer NOT NULL,
    fail_item_duration integer NOT NULL,
    fail_item_drop_rate integer NOT NULL,
    CONSTRAINT rewindable_upgrade_pkey PRIMARY KEY (rewindable_upgrade_asset, item_id),
    CONSTRAINT rewindable_upgrade_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT rewindable_upgrade_booster_item_id_fkey FOREIGN KEY (booster_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT rewindable_upgrade_success_item_id_fkey FOREIGN KEY (success_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT rewindable_upgrade_fail_item_id_fkey FOREIGN KEY (fail_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX rewindable_upgrade_item_id_idx ON content.rewindable_upgrade (item_id);
CREATE INDEX rewindable_upgrade_booster_item_id_idx ON content.rewindable_upgrade (booster_item_id);
CREATE INDEX rewindable_upgrade_success_item_id_idx ON content.rewindable_upgrade (success_item_id);
CREATE INDEX rewindable_upgrade_fail_item_id_idx ON content.rewindable_upgrade (fail_item_id);
COMMENT ON TABLE content.rewindable_upgrade IS 'Rise: RewindableItemUpgradeExchangeAsset.ItemDataArray (RewindableUpgradeData)';
COMMENT ON COLUMN content.rewindable_upgrade.rewindable_upgrade_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.rewindable_upgrade.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.rewindable_upgrade.is_active IS 'Rise: IsActive';
COMMENT ON COLUMN content.rewindable_upgrade.grade IS 'Rise: nGrade';
COMMENT ON COLUMN content.rewindable_upgrade.next_grade IS 'Rise: nNextGrade';
COMMENT ON COLUMN content.rewindable_upgrade.booster_item_id IS 'Rise: BoosterItemNum';
COMMENT ON COLUMN content.rewindable_upgrade.success_item_id IS 'Rise: SuccessItemInfo.ItemNum';
COMMENT ON COLUMN content.rewindable_upgrade.success_item_amount IS 'Rise: SuccessItemInfo.Amount';
COMMENT ON COLUMN content.rewindable_upgrade.success_item_duration IS 'Rise: SuccessItemInfo.Duration; unit: unresolved';
COMMENT ON COLUMN content.rewindable_upgrade.success_item_drop_rate IS 'Rise: SuccessItemInfo.Droprate; unit: unresolved';
COMMENT ON COLUMN content.rewindable_upgrade.fail_item_id IS 'Rise: FailItemInfo.ItemNum';
COMMENT ON COLUMN content.rewindable_upgrade.fail_item_amount IS 'Rise: FailItemInfo.Amount';
COMMENT ON COLUMN content.rewindable_upgrade.fail_item_duration IS 'Rise: FailItemInfo.Duration; unit: unresolved';
COMMENT ON COLUMN content.rewindable_upgrade.fail_item_drop_rate IS 'Rise: FailItemInfo.Droprate; unit: unresolved';

CREATE TABLE content.rewindable_upgrade_material (
    rewindable_upgrade_asset text NOT NULL,
    item_id integer NOT NULL,
    scroll_item_id integer NOT NULL,
    success_rate_basis_points integer NOT NULL,
    booster_rate_basis_points integer NOT NULL,
    gold_cost integer NOT NULL,
    CONSTRAINT rewindable_upgrade_material_pkey PRIMARY KEY (rewindable_upgrade_asset, item_id, scroll_item_id),
    CONSTRAINT rewindable_upgrade_material_recipe_fkey FOREIGN KEY (rewindable_upgrade_asset, item_id) REFERENCES content.rewindable_upgrade (rewindable_upgrade_asset, item_id) ON DELETE RESTRICT,
    CONSTRAINT rewindable_upgrade_material_scroll_item_id_fkey FOREIGN KEY (scroll_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT rewindable_upgrade_material_success_rate_basis_points_check CHECK (success_rate_basis_points BETWEEN 0 AND 10000),
    CONSTRAINT rewindable_upgrade_material_booster_rate_basis_points_check CHECK (booster_rate_basis_points BETWEEN 0 AND 10000),
    CONSTRAINT rewindable_upgrade_material_gold_cost_check CHECK (gold_cost >= 0)
);
CREATE INDEX rewindable_upgrade_material_scroll_item_id_idx ON content.rewindable_upgrade_material (scroll_item_id);
COMMENT ON TABLE content.rewindable_upgrade_material IS 'Rise: RewindableUpgradeData.MaterialData (RewindableUpgradeMaterialData)';
COMMENT ON COLUMN content.rewindable_upgrade_material.rewindable_upgrade_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.rewindable_upgrade_material.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.rewindable_upgrade_material.scroll_item_id IS 'Rise: ScrollItemNum';
COMMENT ON COLUMN content.rewindable_upgrade_material.success_rate_basis_points IS 'Rise: SuccessRate; unit: basis points';
COMMENT ON COLUMN content.rewindable_upgrade_material.booster_rate_basis_points IS 'Rise: BoosterRate; unit: basis points';
COMMENT ON COLUMN content.rewindable_upgrade_material.gold_cost IS 'Rise: TaxPrice';
