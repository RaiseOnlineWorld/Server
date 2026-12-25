-- Phase 6 Task 3 (used by Task 19): reports of players about chat (ReportPMChat). Table document:
-- docs/data/tables/chat_report.md. Approved 2026-12-22 (K231).

CREATE TABLE game.chat_report (
    chat_report_id        bigint GENERATED ALWAYS AS IDENTITY,
    reporter_character_id bigint NOT NULL,
    target_character_id   bigint NOT NULL,
    title                 text NOT NULL,
    body                  text NOT NULL,
    created_at            timestamptz NOT NULL,
    CONSTRAINT chat_report_pkey PRIMARY KEY (chat_report_id),
    CONSTRAINT chat_report_reporter_character_id_fkey FOREIGN KEY (reporter_character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT chat_report_target_character_id_fkey FOREIGN KEY (target_character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    -- the last guard against a flood of text; the game cuts shorter
    CONSTRAINT chat_report_length_check CHECK (char_length(title) <= 200 AND char_length(body) <= 4000)
);
CREATE INDEX chat_report_created_at_idx ON game.chat_report (created_at);
CREATE INDEX chat_report_reporter_character_id_idx ON game.chat_report (reporter_character_id);
CREATE INDEX chat_report_target_character_id_idx ON game.chat_report (target_character_id);

COMMENT ON TABLE game.chat_report IS 'Rise: ReportPMChat; reports of players about chat';
COMMENT ON COLUMN game.chat_report.chat_report_id IS 'server: new';
COMMENT ON COLUMN game.chat_report.reporter_character_id IS 'server: new; who reports';
COMMENT ON COLUMN game.chat_report.target_character_id IS 'Rise: ReportPMChat.TargetUserName';
COMMENT ON COLUMN game.chat_report.title IS 'Rise: ReportPMChat.LogTitle';
COMMENT ON COLUMN game.chat_report.body IS 'Rise: ReportPMChat.LogBody';
COMMENT ON COLUMN game.chat_report.created_at IS 'server: new';
