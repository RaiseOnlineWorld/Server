-- Phase 4 Task 36 (K212): a web shop order may be a gift. The buyer pays; the order waits in the
-- orders box of the recipient's account. docs/data/tables/cash_shop_order.md.

ALTER TABLE game.cash_shop_order
    ADD COLUMN recipient_account_id bigint,
    ADD COLUMN recipient_character_id bigint,
    ADD COLUMN gift_message text,
    ADD CONSTRAINT cash_shop_order_recipient_account_id_fkey FOREIGN KEY (recipient_account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    ADD CONSTRAINT cash_shop_order_recipient_character_id_fkey FOREIGN KEY (recipient_character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    ADD CONSTRAINT cash_shop_order_recipient_check
        CHECK ((recipient_account_id IS NULL) = (recipient_character_id IS NULL)
            AND (recipient_account_id IS NULL OR recipient_account_id <> account_id)),
    ADD CONSTRAINT cash_shop_order_gift_message_check
        CHECK (gift_message IS NULL
            OR (recipient_account_id IS NOT NULL AND char_length(gift_message) BETWEEN 1 AND 200));
CREATE INDEX cash_shop_order_recipient_account_id_idx
    ON game.cash_shop_order (recipient_account_id, ordered_at);
CREATE INDEX cash_shop_order_recipient_character_id_idx
    ON game.cash_shop_order (recipient_character_id);
COMMENT ON COLUMN game.cash_shop_order.recipient_account_id IS 'server: new; a gift: the account whose orders box holds the order; NULL = the buyer''s own';
COMMENT ON COLUMN game.cash_shop_order.recipient_character_id IS 'server: new; a gift: the character the buyer named';
COMMENT ON COLUMN game.cash_shop_order.gift_message IS 'server: new; a gift: the message of the buyer, at most 200 characters';
