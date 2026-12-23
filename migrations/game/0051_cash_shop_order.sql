-- Phase 4 Task 28 (K203, K204): our web shop. The account's Cash (Rise Cash) balance, the orders of
-- the shop with their delivery state, and the economy log rows of Cash and Action Points.
-- docs/data/tables/account.md, cash_shop_order.md, economy_log.md section 7.

ALTER TABLE game.account
    ADD COLUMN cash bigint NOT NULL DEFAULT 0,
    ADD CONSTRAINT account_cash_check CHECK (cash >= 0);
-- The account's Rise Cash, spent in the web shop; never negative (K203, K204).
COMMENT ON COLUMN game.account.cash IS 'server: new';

CREATE TABLE game.cash_shop_order (
    cash_shop_order_id bigint GENERATED ALWAYS AS IDENTITY,
    account_id bigint NOT NULL,
    character_id bigint NOT NULL,
    cash_shop_product_id integer NOT NULL,
    price bigint NOT NULL,
    currency smallint NOT NULL,
    ordered_at timestamptz NOT NULL,
    delivered_at timestamptz,
    delivered_character_id bigint,
    CONSTRAINT cash_shop_order_pkey PRIMARY KEY (cash_shop_order_id),
    CONSTRAINT cash_shop_order_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT cash_shop_order_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT cash_shop_order_cash_shop_product_id_fkey FOREIGN KEY (cash_shop_product_id)
        REFERENCES content.cash_shop_product (cash_shop_product_id) ON DELETE RESTRICT,
    CONSTRAINT cash_shop_order_delivered_character_id_fkey FOREIGN KEY (delivered_character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT cash_shop_order_price_check CHECK (price > 0),
    CONSTRAINT cash_shop_order_currency_check CHECK (currency IN (1, 2, 3)),
    CONSTRAINT cash_shop_order_delivered_check
        CHECK ((delivered_at IS NULL) = (delivered_character_id IS NULL))
);
CREATE INDEX cash_shop_order_account_id_ordered_at_idx
    ON game.cash_shop_order (account_id, ordered_at);
CREATE INDEX cash_shop_order_character_id_idx ON game.cash_shop_order (character_id);
CREATE INDEX cash_shop_order_cash_shop_product_id_idx ON game.cash_shop_order (cash_shop_product_id);
CREATE INDEX cash_shop_order_delivered_character_id_idx
    ON game.cash_shop_order (delivered_character_id);
COMMENT ON TABLE game.cash_shop_order IS 'server: new; the purchases of the web shop; an order waits in the orders box until it is sent into the game (K203, K204)';
COMMENT ON COLUMN game.cash_shop_order.currency IS 'server: new; enum: CashShopCurrency';
COMMENT ON COLUMN game.cash_shop_order.delivered_at IS 'server: new; NULL = waiting in the orders box';

ALTER TABLE game.economy_log
    ADD COLUMN currency_delta bigint,
    DROP CONSTRAINT economy_log_kind_check,
    ADD CONSTRAINT economy_log_kind_check CHECK (kind IN (1, 2, 3, 4)),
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
        )
    );
COMMENT ON COLUMN game.economy_log.currency_delta IS 'server: new; signed change of Cash (kind 3) or Action Points (kind 4)';
