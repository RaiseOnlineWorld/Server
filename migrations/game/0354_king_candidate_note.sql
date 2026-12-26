-- Phase 7 Task 36 (approved: K258 (1)): the note of a king's candidate, written by the clan leader with the
-- nomination and changed by the candidate until the count. Additive; NULL = no note. At most 255 characters
-- (guessed, the length of a chat line); never empty, so that "no note" has one form.
ALTER TABLE game.king_candidate
    ADD COLUMN note text,
    ADD CONSTRAINT king_candidate_note_check CHECK (note IS NULL OR (char_length(note) BETWEEN 1 AND 255));
COMMENT ON COLUMN game.king_candidate.note IS 'server: new (K258 (1))';
