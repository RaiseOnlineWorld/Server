-- K412 (3) (2026-12-29, user decision): the New Year pool of broken items. Official (patch 17.0.0, F 31188 the 2027
-- text; K411 (23)): during the New Year event a Common, Rare, Epic or Unique item that breaks in an upgrade attempt to
-- +7 or higher goes into a server-wide pool as its +1 form; the Christmas present box gives one of the pool's items
-- with 10 %, else a Christmas stocking. Table document: docs/data/tables/event_broken_item.md.
--
-- A row is written in the database transaction of the failed upgrade (K171: never per event, never read by the tick)
-- and marked drawn in the database transaction of the box that gives it: a conditional update on `drawn_at IS NULL`,
-- so a pooled item is drawn once (spec 11.4). The pool belongs to one occurrence of the event (`event_run_id`).

CREATE TABLE game.event_broken_item (
    event_broken_item_id   bigint GENERATED ALWAYS AS IDENTITY,
    event_run_id           bigint NOT NULL,
    character_id           bigint NOT NULL,
    broken_item_id         integer NOT NULL,
    pool_item_id           integer NOT NULL,
    broken_at              timestamptz NOT NULL,
    drawn_at               timestamptz,
    drawn_by_character_id  bigint,
    CONSTRAINT event_broken_item_pkey PRIMARY KEY (event_broken_item_id),
    CONSTRAINT event_broken_item_event_run_id_fkey FOREIGN KEY (event_run_id)
        REFERENCES game.event_run (event_run_id) ON DELETE RESTRICT,
    CONSTRAINT event_broken_item_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT event_broken_item_drawn_by_character_id_fkey FOREIGN KEY (drawn_by_character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT event_broken_item_broken_item_id_fkey FOREIGN KEY (broken_item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT event_broken_item_pool_item_id_fkey FOREIGN KEY (pool_item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    -- The +1 form is another item than the one that broke.
    CONSTRAINT event_broken_item_pool_item_check CHECK (pool_item_id <> broken_item_id),
    -- A draw names its time and its character together, never one without the other.
    CONSTRAINT event_broken_item_drawn_check CHECK ((drawn_at IS NULL) = (drawn_by_character_id IS NULL)),
    CONSTRAINT event_broken_item_drawn_at_check CHECK (drawn_at IS NULL OR drawn_at >= broken_at)
);
-- The box's read: the oldest undrawn item of the occurrence's pool.
CREATE INDEX event_broken_item_event_run_id_undrawn_idx
    ON game.event_broken_item (event_run_id, broken_at, event_broken_item_id) WHERE drawn_at IS NULL;
-- The foreign keys' indexes (R-DATA; 0011_fk_indexes).
CREATE INDEX event_broken_item_event_run_id_idx ON game.event_broken_item (event_run_id);
CREATE INDEX event_broken_item_character_id_idx ON game.event_broken_item (character_id);
CREATE INDEX event_broken_item_drawn_by_character_id_idx ON game.event_broken_item (drawn_by_character_id);
CREATE INDEX event_broken_item_broken_item_id_idx ON game.event_broken_item (broken_item_id);
CREATE INDEX event_broken_item_pool_item_id_idx ON game.event_broken_item (pool_item_id);

COMMENT ON TABLE game.event_broken_item IS 'server: new (K412 (3)); an item a failed upgrade to +7 or higher broke during the New Year event, kept in the server-wide pool as its +1 form until a Christmas present box draws it once';
COMMENT ON COLUMN game.event_broken_item.event_broken_item_id IS 'server: new; the number a draw marks';
COMMENT ON COLUMN game.event_broken_item.event_run_id IS 'server: new; the occurrence of the New Year event whose pool holds the item';
COMMENT ON COLUMN game.event_broken_item.character_id IS 'server: new; the character whose upgrade broke the item';
COMMENT ON COLUMN game.event_broken_item.broken_item_id IS 'server: new; content.item, the item that broke in an attempt to +7 or higher (the item as it was before the attempt)';
COMMENT ON COLUMN game.event_broken_item.pool_item_id IS 'server: new; content.item, its +1 form, the item a draw gives (a fresh item: no runes, guessed)';
COMMENT ON COLUMN game.event_broken_item.broken_at IS 'server: new; the server''s time of the failed upgrade';
COMMENT ON COLUMN game.event_broken_item.drawn_at IS 'server: new; the server''s time of the box that gave it; NULL = still in the pool. Set once, by a conditional update';
COMMENT ON COLUMN game.event_broken_item.drawn_by_character_id IS 'server: new; the character whose box gave it; NULL while it is in the pool';
