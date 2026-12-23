-- Phase 4 Task 38c (K242 (4)): the resurrection point a character chose, by the gate name of a start point
-- (content.map_start_point.gate_name). The skill `Escape` goes there; NULL = none chosen, then it goes to
-- the town. Nothing writes it until the request that sets it is known. No foreign key is added (K109: a
-- gate name is not unique in content.map_start_point).

ALTER TABLE game.character
    ADD COLUMN resurrection_gate_name text,
    ADD CONSTRAINT character_resurrection_gate_name_check
        CHECK (resurrection_gate_name IS NULL OR resurrection_gate_name <> '');

COMMENT ON COLUMN game.character.resurrection_gate_name IS 'server: new';
