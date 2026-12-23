-- Phase 3 Task 9 (K133, D-8): append-only audit of item and gold exchanges, written in the
-- Exchange's own transaction. `reason` is decoded per row (pre-flight ruling M7): >= 1000 is a
-- ServerEconomyReason; a gold row is an EGoldLossType; an item row with amount > 0 is an
-- EGiveItemType, with amount < 0 an EItemDeleteOperationType. counterpart_kind is the catalog
-- server enum EconomyCounterpartKind (created by plan Task 15), so no CHECK on its values here.
-- item_serial has no foreign key: the item may no longer exist (K58).

CREATE TABLE game.economy_log (
    log_id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    occurred_at       timestamptz NOT NULL,
    character_id      bigint NOT NULL,
    kind              smallint NOT NULL,
    reason            smallint NOT NULL,
    item_serial       bigint,
    item_id           integer,
    amount            integer,
    gold_delta        bigint,
    counterpart_kind  smallint,
    counterpart_id    bigint,
    CONSTRAINT economy_log_kind_check CHECK (kind IN (1, 2)),
    CONSTRAINT economy_log_payload_check CHECK (
        (kind = 1 AND item_id IS NOT NULL AND amount IS NOT NULL AND amount <> 0)
        OR (kind = 2 AND gold_delta IS NOT NULL)
    ),
    CONSTRAINT economy_log_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT economy_log_item_id_fkey FOREIGN KEY (item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT
);

CREATE INDEX economy_log_character_id_occurred_at_idx ON game.economy_log (character_id, occurred_at);
CREATE INDEX economy_log_item_id_idx ON game.economy_log (item_id);

COMMENT ON TABLE game.economy_log IS 'server: one row per committed item or gold exchange, append-only';
COMMENT ON COLUMN game.economy_log.log_id IS 'server: new; row number';
COMMENT ON COLUMN game.economy_log.occurred_at IS 'server: new; server time of the commit';
COMMENT ON COLUMN game.economy_log.character_id IS 'server: new; character whose items or gold changed';
COMMENT ON COLUMN game.economy_log.kind IS 'server: new; 1 = item, 2 = gold';
COMMENT ON COLUMN game.economy_log.reason IS 'server: new; why the row was written; decoded per row (>= 1000 server enum, gold EGoldLossType, item gain EGiveItemType, item removal EItemDeleteOperationType)';
COMMENT ON COLUMN game.economy_log.item_serial IS 'server: new; serial of the item involved; NULL for a gold row; no foreign key';
COMMENT ON COLUMN game.economy_log.item_id IS 'server: new; item table id of the item involved';
COMMENT ON COLUMN game.economy_log.amount IS 'server: new; signed item count, positive gained, negative removed';
COMMENT ON COLUMN game.economy_log.gold_delta IS 'server: new; signed change of carried gold';
COMMENT ON COLUMN game.economy_log.counterpart_kind IS 'server: new; other side kind; enum: EconomyCounterpartKind';
COMMENT ON COLUMN game.economy_log.counterpart_id IS 'server: new; npc id or, from Phase 4, the other character id; NULL for ground, gm and test shop';
