-- K302 (1) (2026-12-24, user decision): the index for the one read of the kicks at the server's start
-- (`kicks_since`: kind 1 Kick, source 1 Policy, the last day). Partial: the other rows of the table never
-- need it. docs/data/tables/account_event.md section 3.

CREATE INDEX account_event_kick_occurred_at_idx
    ON game.account_event (occurred_at)
    WHERE kind = 1 AND source = 1;
