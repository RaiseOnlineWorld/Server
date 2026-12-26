-- Phase 8 Task 35: "Hide My Equipment Information" of client 17.0.0. Approved 2026-12-23 (K258 (3)).
-- Additive: every character is shown until its player says otherwise, as in the client.

ALTER TABLE game.character
    ADD COLUMN hides_equipment_info boolean NOT NULL DEFAULT false;
COMMENT ON COLUMN game.character.hides_equipment_info IS 'server: new';
