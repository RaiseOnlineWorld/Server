-- Phase 7 Task 14 (P20 of the plan, approved: K240 (1)): a leave ban counts events, not minutes
-- (official, PN 4.2.0: barred from the next three). The row keeps the occurrence of the leave that brought the
-- ban; the occurrences after it are counted when the character registers. Additive; the table is empty.
ALTER TABLE game.character_event_ban
    ADD COLUMN banned_after_run_id bigint,
    ADD CONSTRAINT character_event_ban_banned_after_run_id_fkey FOREIGN KEY (banned_after_run_id) REFERENCES game.event_run (event_run_id) ON DELETE RESTRICT;
CREATE INDEX character_event_ban_banned_after_run_id_idx ON game.character_event_ban (banned_after_run_id);
COMMENT ON COLUMN game.character_event_ban.banned_after_run_id IS 'server: new';
