-- K325, K331 (2026-12-25, approved: "Ekle"): the king writes a note of his own after the election, which the kingdom
-- window shows as `lunaskar_note` / `protean_note`. It stands on the king's row of game.king_title_holder, so a new
-- king (the count deletes and writes the rows, KingTitleRepo::crown) starts without one. Additive; NULL = no note.
-- At most 255 characters, never empty, like the candidate's note (game 0354, K258 (1)); only the king's title holds
-- one; it carries the time it was written.
ALTER TABLE game.king_title_holder
    ADD COLUMN note text,
    ADD COLUMN note_written_at timestamptz,
    ADD CONSTRAINT king_title_holder_note_check CHECK (note IS NULL OR (char_length(note) BETWEEN 1 AND 255)),
    ADD CONSTRAINT king_title_holder_note_title_check CHECK (note IS NULL OR title_id = 1),
    ADD CONSTRAINT king_title_holder_note_written_at_check CHECK ((note IS NULL) = (note_written_at IS NULL));
COMMENT ON COLUMN game.king_title_holder.note IS 'server: new';
COMMENT ON COLUMN game.king_title_holder.note_written_at IS 'server: new';
