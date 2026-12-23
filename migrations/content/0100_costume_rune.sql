-- The costume bonuses of the coupons (Phase 4 Task 35, K210 (4)). Design: docs/data/tables/costume_rune.md.
-- Imported by ro-import from the client's DT_SpesificItemBonusDB: one coupon, one fixed bonus.

CREATE TABLE content.costume_rune (
    coupon_item_id   integer NOT NULL,
    bonus_name       text NOT NULL,
    bonus_place      smallint NOT NULL,
    useable_item_kind integer NOT NULL,
    cost_price       integer NOT NULL,
    rune_type        smallint NOT NULL,
    rune_value       integer NOT NULL,
    rune_flag        smallint NOT NULL,
    limited_slot     smallint NOT NULL,
    CONSTRAINT costume_rune_pkey PRIMARY KEY (coupon_item_id),
    CONSTRAINT costume_rune_coupon_item_id_fkey FOREIGN KEY (coupon_item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT costume_rune_bonus_place_check CHECK (bonus_place BETWEEN 1 AND 4),
    CONSTRAINT costume_rune_cost_price_check CHECK (cost_price >= 0),
    CONSTRAINT costume_rune_rune_value_check CHECK (rune_value > 0)
);
COMMENT ON TABLE content.costume_rune IS 'Rise: DT_SpesificItemBonusDB (SpesificRuneBonus); the bonus a coupon gives a costume';
COMMENT ON COLUMN content.costume_rune.coupon_item_id IS 'Rise: CouponItemNum';
COMMENT ON COLUMN content.costume_rune.bonus_name IS 'Rise: BonusProcessTag';
COMMENT ON COLUMN content.costume_rune.bonus_place IS 'Rise: SlotType; enum: ESpesificRuneBonusType';
COMMENT ON COLUMN content.costume_rune.useable_item_kind IS 'Rise: UseableItemKind';
COMMENT ON COLUMN content.costume_rune.cost_price IS 'Rise: CostPrice';
COMMENT ON COLUMN content.costume_rune.rune_type IS 'Rise: RuneType; enum: ERuinType';
COMMENT ON COLUMN content.costume_rune.rune_value IS 'Rise: MinValue';
COMMENT ON COLUMN content.costume_rune.rune_flag IS 'Rise: RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.costume_rune.limited_slot IS 'Rise: RuinLimitedSlot; enum: ERuinLimitedSlotType';
