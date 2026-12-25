-- Phase 6 Task 3: friend lists. Table document: docs/data/tables/character_friend.md. Approved 2026-12-22 (K231).
-- A friendship is two rows, one per side, written and removed in one statement.

CREATE TABLE game.character_friend (
    character_id        bigint NOT NULL,
    friend_character_id bigint NOT NULL,
    created_at          timestamptz NOT NULL,
    CONSTRAINT character_friend_pkey PRIMARY KEY (character_id, friend_character_id),
    CONSTRAINT character_friend_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_friend_friend_character_id_fkey FOREIGN KEY (friend_character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_friend_other_check CHECK (character_id <> friend_character_id),
    -- the other side's row: half a friendship cannot be stored
    CONSTRAINT character_friend_mirror_fkey FOREIGN KEY (friend_character_id, character_id)
        REFERENCES game.character_friend (character_id, friend_character_id)
        DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX character_friend_friend_character_id_idx
    ON game.character_friend (friend_character_id, character_id);

COMMENT ON TABLE game.character_friend IS 'Rise: FriendInfo; the friend list, two rows per friendship';
COMMENT ON COLUMN game.character_friend.character_id IS 'server: new; whose list';
COMMENT ON COLUMN game.character_friend.friend_character_id IS 'Rise: FriendInfo.iFriendID';
COMMENT ON COLUMN game.character_friend.created_at IS 'server: new';
