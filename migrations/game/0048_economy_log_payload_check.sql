-- Phase 4 Task 9 (G-P3-25, K183): the payload check of game.economy_log refuses the four malformed
-- rows it let through. The only writer (ro-db repo::economy_log) cannot build one of them, so no
-- stored row breaks the new check:
--   * an item row that also changes gold;
--   * a gold row that names an item, a serial or an amount;
--   * a counterpart id without its kind;
--   * a negative reason.

ALTER TABLE game.economy_log
    DROP CONSTRAINT economy_log_payload_check,
    ADD CONSTRAINT economy_log_payload_check CHECK (
        reason >= 0
        AND (counterpart_id IS NULL OR counterpart_kind IS NOT NULL)
        AND (
            (kind = 1 AND item_id IS NOT NULL AND amount IS NOT NULL AND amount <> 0
                AND gold_delta IS NULL)
            OR (kind = 2 AND gold_delta IS NOT NULL
                AND item_id IS NULL AND amount IS NULL AND item_serial IS NULL)
        )
    );
