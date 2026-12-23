-- Gap G-P0-03 (Phase 0 cleanup): the index N-28 asks for on content.event_completion_reward.item_id, the
-- foreign key column that is not the first column of the primary key (event_id, reward_number). The 14h
-- migration (0008) and the cross-group migration (0011) added the other zone and key indexes; this one was
-- missing. Merged migrations are never edited (R-DATA-3), so it is a new file.

CREATE INDEX event_completion_reward_item_id_idx ON content.event_completion_reward (item_id);
