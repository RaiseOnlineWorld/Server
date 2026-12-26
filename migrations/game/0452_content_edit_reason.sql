-- Phase 8 Task 22c: why a GM changed a value. Approved 2026-12-22 (K240 (2)).
-- The table is empty when this runs: the code that writes it comes with this column.

ALTER TABLE game.content_edit
    ADD COLUMN reason text NOT NULL,
    ADD CONSTRAINT content_edit_reason_check
        CHECK (btrim(reason) <> '' AND char_length(reason) <= 200);
COMMENT ON COLUMN game.content_edit.reason IS 'server: new; why; an edit from the client''s panel, which has no field for it, says so';
