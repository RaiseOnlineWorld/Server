-- Phase 4 Task 11a (K188; user, 2026-12-20): the paid upgrade bonus, the cross exchange groups and the item recovery.
-- Filled by the import; status verified (docs/data/tables/<table>.md).

CREATE TABLE content.upgrade_external_booster (
    row_name text NOT NULL,
    upgrade_external_booster_id integer NOT NULL,
    description text NOT NULL,
    item_group_type smallint NOT NULL,
    price_type smallint NOT NULL,
    maximum_price integer NOT NULL,
    maximum_bonus real NOT NULL,
    CONSTRAINT upgrade_external_booster_pkey PRIMARY KEY (upgrade_external_booster_id)
);
COMMENT ON TABLE content.upgrade_external_booster IS 'Rise: DT_ItemUpgradeExternalBoosterInfoDB (ItemUpgradeExternalBooster)';
COMMENT ON COLUMN content.upgrade_external_booster.row_name IS 'Rise: row key';
COMMENT ON COLUMN content.upgrade_external_booster.upgrade_external_booster_id IS 'Rise: TypeID';
COMMENT ON COLUMN content.upgrade_external_booster.description IS 'Rise: Description';
COMMENT ON COLUMN content.upgrade_external_booster.item_group_type IS 'Rise: BoosterData.ItemGroupType; enum: EItemUpgradeExternalBoosterItemClass';
COMMENT ON COLUMN content.upgrade_external_booster.price_type IS 'Rise: BoosterData.PriceType; enum: SpinBoardPriceType';
COMMENT ON COLUMN content.upgrade_external_booster.maximum_price IS 'Rise: BoosterData.MaxValue';
COMMENT ON COLUMN content.upgrade_external_booster.maximum_bonus IS 'Rise: BoosterData.MaxPercentage';

CREATE TABLE content.item_cross_exchange (
    item_cross_exchange_asset text NOT NULL,
    group_name text NOT NULL,
    main_item_slot integer NOT NULL,
    price_type smallint NOT NULL,
    price integer NOT NULL,
    CONSTRAINT item_cross_exchange_pkey PRIMARY KEY (item_cross_exchange_asset)
);
COMMENT ON TABLE content.item_cross_exchange IS 'Rise: data asset class ItemChangerModule';
COMMENT ON COLUMN content.item_cross_exchange.item_cross_exchange_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.item_cross_exchange.group_name IS 'Rise: GroupName';
COMMENT ON COLUMN content.item_cross_exchange.main_item_slot IS 'Rise: MainItemSlot';
COMMENT ON COLUMN content.item_cross_exchange.price_type IS 'Rise: ExchangePriceType; enum: SpinBoardPriceType';
COMMENT ON COLUMN content.item_cross_exchange.price IS 'Rise: ExchangePrice';

CREATE TABLE content.item_cross_exchange_item (
    item_cross_exchange_asset text NOT NULL,
    position smallint NOT NULL,
    item_id integer NOT NULL,
    CONSTRAINT item_cross_exchange_item_pkey PRIMARY KEY (item_cross_exchange_asset, position),
    CONSTRAINT item_cross_exchange_item_item_cross_exchange_asset_fkey FOREIGN KEY (item_cross_exchange_asset) REFERENCES content.item_cross_exchange (item_cross_exchange_asset) ON DELETE RESTRICT,
    CONSTRAINT item_cross_exchange_item_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX item_cross_exchange_item_item_id_idx ON content.item_cross_exchange_item (item_id);
COMMENT ON TABLE content.item_cross_exchange_item IS 'Rise: ItemChangerModule.ExchangeableItemArray';
COMMENT ON COLUMN content.item_cross_exchange_item.item_cross_exchange_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.item_cross_exchange_item.position IS 'Rise: array position';
COMMENT ON COLUMN content.item_cross_exchange_item.item_id IS 'Rise: array element';

CREATE TABLE content.item_recovery (
    item_recovery_asset text NOT NULL,
    item_id integer NOT NULL,
    item_flag smallint NOT NULL,
    recovered_item_id integer NOT NULL,
    recovered_item_flag smallint NOT NULL,
    gold_cost integer NOT NULL,
    CONSTRAINT item_recovery_pkey PRIMARY KEY (item_recovery_asset, item_id),
    CONSTRAINT item_recovery_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT item_recovery_recovered_item_id_fkey FOREIGN KEY (recovered_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX item_recovery_item_id_idx ON content.item_recovery (item_id);
CREATE INDEX item_recovery_recovered_item_id_idx ON content.item_recovery (recovered_item_id);
COMMENT ON TABLE content.item_recovery IS 'Rise: RecoverItemSystemModule.RecoverableItemArray (ItemRecoverSystemData)';
COMMENT ON COLUMN content.item_recovery.item_recovery_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.item_recovery.item_id IS 'Rise: MainItemID';
COMMENT ON COLUMN content.item_recovery.item_flag IS 'Rise: MainItemFlag; enum: ItemFlag';
COMMENT ON COLUMN content.item_recovery.recovered_item_id IS 'Rise: RecoveredItemID';
COMMENT ON COLUMN content.item_recovery.recovered_item_flag IS 'Rise: RecoveredItemFlag; enum: ItemFlag';
COMMENT ON COLUMN content.item_recovery.gold_cost IS 'Rise: RecovedCostPrice';
