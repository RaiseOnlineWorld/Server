-- Phase 7 (K226 (4), K229 (4)): the record of an event and the records of its rooms are separate, and the
-- moment a player really arrived in a room is kept. Design: docs/data/tables/event_room_run.md,
-- character_event_room.md, character_event_reward.md.
-- The three existing tables are empty: no code writes them yet. A row would stop this migration at the
-- first NOT NULL column or at the check of character_event_reward; nothing is dropped silently.

-- One row per opened room. A room of a scheduled event names its occurrence (game.event_run); a dungeon
-- a party opens has none, so the trigger check of game.event_run stays as it is.
CREATE TABLE game.event_room_run (
    event_room_run_id bigint NOT NULL GENERATED ALWAYS AS IDENTITY,
    event_run_id bigint,
    event_id integer NOT NULL,
    zone_id integer NOT NULL,
    room_id integer NOT NULL,
    difficulty smallint,
    opened_by text NOT NULL,
    state smallint NOT NULL,
    started_at timestamptz,
    ends_at timestamptz,
    ended_at timestamptz,
    end_reason text,
    winner smallint,
    team_a_score integer,
    team_b_score integer,
    CONSTRAINT event_room_run_pkey PRIMARY KEY (event_room_run_id),
    CONSTRAINT event_room_run_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_room_run_event_run_id_event_id_fkey FOREIGN KEY (event_run_id, event_id) REFERENCES game.event_run (event_run_id, event_id) ON DELETE RESTRICT,
    CONSTRAINT event_room_run_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT,
    CONSTRAINT event_room_run_event_room_run_id_event_id_key UNIQUE (event_room_run_id, event_id),
    CONSTRAINT event_room_run_opened_by_check CHECK (opened_by IN ('match', 'player', 'admin')),
    CONSTRAINT event_room_run_difficulty_check CHECK (difficulty IS NULL OR difficulty >= 0),
    CONSTRAINT event_room_run_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL) AND (ended_at IS NULL OR started_at IS NULL OR ended_at >= started_at))
);
CREATE UNIQUE INDEX event_room_run_open_room_key ON game.event_room_run (zone_id, room_id) WHERE ended_at IS NULL;
CREATE INDEX event_room_run_event_id_event_run_id_fk_idx ON game.event_room_run (event_id, event_run_id);
CREATE INDEX event_room_run_zone_id_idx ON game.event_room_run (zone_id);
COMMENT ON TABLE game.event_room_run IS 'Rise: SDK MMOEventRoom; one opened room of an event or dungeon (K226)';
COMMENT ON COLUMN game.event_room_run.event_room_run_id IS 'server: new';
COMMENT ON COLUMN game.event_room_run.event_run_id IS 'server: new';
COMMENT ON COLUMN game.event_room_run.event_id IS 'server: new';
COMMENT ON COLUMN game.event_room_run.zone_id IS 'server: new';
COMMENT ON COLUMN game.event_room_run.room_id IS 'Rise: RoomID';
COMMENT ON COLUMN game.event_room_run.difficulty IS 'server: new; enum: EDungeonDifficulty';
COMMENT ON COLUMN game.event_room_run.opened_by IS 'server: new';
COMMENT ON COLUMN game.event_room_run.state IS 'Rise: EventRoomState; enum: EEVTRoomStatement';
COMMENT ON COLUMN game.event_room_run.started_at IS 'Rise: EventStartDT';
COMMENT ON COLUMN game.event_room_run.ends_at IS 'Rise: EventEndDT';
COMMENT ON COLUMN game.event_room_run.ended_at IS 'server: new';
COMMENT ON COLUMN game.event_room_run.end_reason IS 'server: new';
COMMENT ON COLUMN game.event_room_run.winner IS 'server: new; enum: EEventRoomWinnerType';
COMMENT ON COLUMN game.event_room_run.team_a_score IS 'Rise: TeamAScore';
COMMENT ON COLUMN game.event_room_run.team_b_score IS 'Rise: TeamBScore';

-- The character's record names the room, not the occurrence. Dropping the column drops its foreign key and
-- both indexes that hold it.
ALTER TABLE game.character_event_room
    DROP COLUMN event_run_id,
    ADD COLUMN event_room_run_id bigint NOT NULL,
    ADD COLUMN arrived_at timestamptz,
    ADD CONSTRAINT character_event_room_event_room_run_id_event_id_fkey FOREIGN KEY (event_room_run_id, event_id) REFERENCES game.event_room_run (event_room_run_id, event_id) ON DELETE RESTRICT,
    ADD CONSTRAINT character_event_room_arrived_at_check CHECK (arrived_at IS NULL OR arrived_at >= entered_at);
CREATE INDEX character_event_room_event_id_event_room_run_id_fk_idx ON game.character_event_room (event_id, event_room_run_id);
CREATE INDEX character_event_room_event_room_run_id_idx ON game.character_event_room (event_room_run_id);
COMMENT ON COLUMN game.character_event_room.event_room_run_id IS 'server: new';
COMMENT ON COLUMN game.character_event_room.arrived_at IS 'server: new';

-- A reward is given once per character and room, or once per character and occurrence for an event
-- without rooms (collection race, Sevenfold). Two unique indexes take the place of the primary key,
-- whose columns can no longer be NULL.
ALTER TABLE game.character_event_reward
    DROP CONSTRAINT character_event_reward_pkey,
    ALTER COLUMN event_run_id DROP NOT NULL,
    ADD COLUMN event_room_run_id bigint,
    ADD CONSTRAINT character_event_reward_event_room_run_id_fkey FOREIGN KEY (event_room_run_id) REFERENCES game.event_room_run (event_room_run_id) ON DELETE RESTRICT,
    ADD CONSTRAINT character_event_reward_run_check CHECK ((event_run_id IS NULL) <> (event_room_run_id IS NULL));
CREATE UNIQUE INDEX character_event_reward_character_id_event_run_id_key ON game.character_event_reward (character_id, event_run_id) WHERE event_run_id IS NOT NULL;
CREATE UNIQUE INDEX character_event_reward_character_id_event_room_run_id_key ON game.character_event_reward (character_id, event_room_run_id) WHERE event_room_run_id IS NOT NULL;
CREATE INDEX character_event_reward_character_id_fk_idx ON game.character_event_reward (character_id);
CREATE INDEX character_event_reward_event_room_run_id_idx ON game.character_event_reward (event_room_run_id);
COMMENT ON COLUMN game.character_event_reward.event_room_run_id IS 'server: new';
COMMENT ON TABLE game.character_event_reward IS 'server: new; exactly-once grant record of an event reward, per room or per occurrence (K66, K229)';
