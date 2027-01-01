-- Phase 11 events, work package D (docs/research/guide/events-2026-12-29.md section 9.2 WP-D item 3): a player with
-- several tickets may win several prizes (official events page /events/lucky-draw, 10 Nov 2022: "users with more
-- than one ticket can win more than one prize"). The ticket row held one prize (`winning_group`, unique per round);
-- it now holds the list of the prizes won, at most one per ticket. Rounds drawn before keep their one prize.
-- Table document: docs/data/tables/lucky_draw_ticket.md. The column change is approved by the user (K410 (3),
-- 2026-12-29).

-- A JSON array of whole numbers, as `paid_items` is a JSON object: `[1, 3]`.
ALTER TABLE game.lucky_draw_ticket ADD COLUMN winning_groups jsonb NOT NULL DEFAULT '[]'::jsonb;

UPDATE game.lucky_draw_ticket SET winning_groups = jsonb_build_array(winning_group) WHERE winning_group IS NOT NULL;

ALTER TABLE game.lucky_draw_ticket
    DROP CONSTRAINT lucky_draw_ticket_outcome_check,
    DROP CONSTRAINT lucky_draw_ticket_winning_group_check,
    DROP CONSTRAINT lucky_draw_ticket_event_run_id_winning_group_key,
    DROP COLUMN winning_group,
    ADD CONSTRAINT lucky_draw_ticket_winning_groups_check CHECK (
        jsonb_typeof(winning_groups) = 'array'
        AND jsonb_array_length(winning_groups) <= ticket_count
        AND NOT jsonb_path_exists(winning_groups, '$[*] ? (@.type() != "number" || @ < 1)')),
    ADD CONSTRAINT lucky_draw_ticket_outcome_check CHECK (jsonb_array_length(winning_groups) = 0 OR refunded_at IS NULL);

COMMENT ON COLUMN game.lucky_draw_ticket.winning_groups IS 'server: new; the prizes the character won, a JSON array of group_number (1 = drawn first) in order, at most one per ticket; [] = none';
