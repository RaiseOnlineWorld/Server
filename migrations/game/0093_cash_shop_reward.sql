-- Phase 4 (K256 (3), (4)): the shop's bag as on the official shop. Each free piece of a premium is an
-- order of its own at price 0 that names the premium's order; an order given away keeps the date and
-- writes a log row; the favourites of an account.
-- docs/data/tables/cash_shop_order.md, economy_log.md section 9, account_cash_shop_favourite.md.

ALTER TABLE game.cash_shop_order
    ADD COLUMN premium_order_id bigint,
    ADD COLUMN reward_item_id integer,
    ADD COLUMN gifted_at timestamptz,
    DROP CONSTRAINT cash_shop_order_price_check,
    ADD CONSTRAINT cash_shop_order_price_check
        CHECK (price > 0 OR (price = 0 AND premium_order_id IS NOT NULL)),
    ADD CONSTRAINT cash_shop_order_reward_check
        CHECK ((premium_order_id IS NULL) = (reward_item_id IS NULL)
            AND (premium_order_id IS NULL OR price = 0)),
    ADD CONSTRAINT cash_shop_order_gifted_at_check
        CHECK (gifted_at IS NULL OR recipient_account_id IS NOT NULL),
    ADD CONSTRAINT cash_shop_order_premium_order_id_fkey FOREIGN KEY (premium_order_id)
        REFERENCES game.cash_shop_order (cash_shop_order_id) ON DELETE RESTRICT,
    ADD CONSTRAINT cash_shop_order_reward_item_id_fkey FOREIGN KEY (reward_item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT;
CREATE UNIQUE INDEX cash_shop_order_premium_order_id_reward_item_id_key
    ON game.cash_shop_order (premium_order_id, reward_item_id);
CREATE INDEX cash_shop_order_reward_item_id_idx ON game.cash_shop_order (reward_item_id);
COMMENT ON COLUMN game.cash_shop_order.premium_order_id IS 'server: new; a free piece of a premium: the order of the premium it came with; NULL = a bought product';
COMMENT ON COLUMN game.cash_shop_order.reward_item_id IS 'server: new; a free piece of a premium: the item, a row of the product; NULL = a bought product';
COMMENT ON COLUMN game.cash_shop_order.gifted_at IS 'server: new; a gift: when it was given away; NULL = no gift';

UPDATE game.cash_shop_order SET gifted_at = ordered_at WHERE recipient_account_id IS NOT NULL;

ALTER TABLE game.economy_log
    DROP CONSTRAINT economy_log_kind_check,
    ADD CONSTRAINT economy_log_kind_check CHECK (kind IN (1, 2, 3, 4, 5)),
    DROP CONSTRAINT economy_log_payload_check,
    ADD CONSTRAINT economy_log_payload_check CHECK (
        reason >= 0
        AND (counterpart_id IS NULL OR counterpart_kind IS NOT NULL)
        AND (
            (kind = 1 AND item_id IS NOT NULL AND amount IS NOT NULL AND amount <> 0
                AND gold_delta IS NULL AND currency_delta IS NULL)
            OR (kind = 2 AND gold_delta IS NOT NULL AND currency_delta IS NULL
                AND item_id IS NULL AND amount IS NULL AND item_serial IS NULL)
            OR (kind IN (3, 4) AND currency_delta IS NOT NULL AND currency_delta <> 0
                AND gold_delta IS NULL AND item_id IS NULL AND amount IS NULL
                AND item_serial IS NULL)
            OR (kind = 5 AND counterpart_id IS NOT NULL AND currency_delta IS NULL
                AND gold_delta IS NULL AND item_id IS NULL AND amount IS NULL
                AND item_serial IS NULL)
        )
    );

CREATE TABLE game.account_cash_shop_favourite (
    account_id bigint NOT NULL,
    cash_shop_product_id integer NOT NULL,
    added_at timestamptz NOT NULL,
    CONSTRAINT account_cash_shop_favourite_pkey PRIMARY KEY (account_id, cash_shop_product_id),
    CONSTRAINT account_cash_shop_favourite_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT account_cash_shop_favourite_cash_shop_product_id_fkey FOREIGN KEY (cash_shop_product_id)
        REFERENCES content.cash_shop_product (cash_shop_product_id) ON DELETE RESTRICT
);
CREATE INDEX account_cash_shop_favourite_cash_shop_product_id_idx
    ON game.account_cash_shop_favourite (cash_shop_product_id);
COMMENT ON TABLE game.account_cash_shop_favourite IS 'server: new; the web shop products an account marked with a heart (K256 (4))';
COMMENT ON COLUMN game.account_cash_shop_favourite.account_id IS 'server: new';
COMMENT ON COLUMN game.account_cash_shop_favourite.cash_shop_product_id IS 'server: new';
COMMENT ON COLUMN game.account_cash_shop_favourite.added_at IS 'server: new; server time';
