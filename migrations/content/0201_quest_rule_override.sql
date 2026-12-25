-- Phase 5 Task 2 (K228 (3), approved with K230 (3)): the rules of a quest that we change against the
-- data, each with its reason. Design: docs/data/tables/quest_rule_override.md.

CREATE TABLE content.quest_rule_override (
    quest_id     integer NOT NULL,
    repeat_hours integer,
    reason       text NOT NULL,
    CONSTRAINT quest_rule_override_pkey PRIMARY KEY (quest_id),
    CONSTRAINT quest_rule_override_quest_id_fkey FOREIGN KEY (quest_id)
        REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT,
    CONSTRAINT quest_rule_override_repeat_hours_check CHECK (repeat_hours > 0),
    CONSTRAINT quest_rule_override_reason_check CHECK (reason <> '')
);
COMMENT ON TABLE content.quest_rule_override IS 'server: rules of a quest changed against content.quest, with the reason; never changed by the import';
COMMENT ON COLUMN content.quest_rule_override.quest_id IS 'server: new';
COMMENT ON COLUMN content.quest_rule_override.repeat_hours IS 'server: new; unit: hours';
COMMENT ON COLUMN content.quest_rule_override.reason IS 'server: new';

-- The decided rows of both tables come with the next run of `ro-import import`. Without them the 33
-- sponsor quests would be offered (K230 (2), K236 (2)) and two rich quests would repeat every hour. So a server
-- that is imported already asks for a new import, as content 0101 does.
DELETE FROM content.import_meta WHERE table_name = 'content.quest';
