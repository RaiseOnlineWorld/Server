-- Phase 5 Task 2 (K219 (3), approved with K230 (3)): switching single quests on or off. Design:
-- docs/data/tables/quest_offer_switch.md.
--
-- content.quest_registration belongs to the import, so a change there would be lost with the next
-- one. The table starts empty. Its decided rows name quests, whose numbers exist only after an
-- import: `ro-import import` writes them (tools/ro-import/src/quest_decisions.rs). Content 0201 asks
-- for that import.

CREATE TABLE content.quest_offer_switch (
    quest_id     integer NOT NULL,
    quest_type   smallint NOT NULL,
    npc_id       integer NOT NULL,
    zone_base_id integer NOT NULL,
    is_offered   boolean NOT NULL DEFAULT false,
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT quest_offer_switch_pkey PRIMARY KEY (quest_id, quest_type, npc_id, zone_base_id),
    CONSTRAINT quest_offer_switch_quest_id_fkey FOREIGN KEY (quest_id)
        REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT,
    CONSTRAINT quest_offer_switch_quest_type_check CHECK (quest_type IN (1, 2, 10, 11)),
    -- An NPC starts (1) or ends (2) a quest; the wheel (10, 11) has none.
    CONSTRAINT quest_offer_switch_npc_id_check
        CHECK (npc_id >= 0 AND (npc_id = 0) = (quest_type >= 10)),
    CONSTRAINT quest_offer_switch_zone_base_id_check
        CHECK (zone_base_id >= 0 AND zone_base_id % 1000 = 0)
);
COMMENT ON TABLE content.quest_offer_switch IS 'server: switches a quest on or off at an NPC or on the wheel, over content.quest_registration; never changed by the import';
COMMENT ON COLUMN content.quest_offer_switch.quest_id IS 'server: new';
COMMENT ON COLUMN content.quest_offer_switch.quest_type IS 'server: new';
COMMENT ON COLUMN content.quest_offer_switch.npc_id IS 'server: new';
COMMENT ON COLUMN content.quest_offer_switch.zone_base_id IS 'server: new';
COMMENT ON COLUMN content.quest_offer_switch.is_offered IS 'server: new';
COMMENT ON COLUMN content.quest_offer_switch.updated_at IS 'server: new';
