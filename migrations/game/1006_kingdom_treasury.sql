-- K412 (5) (2026-12-30, user approval of the WP-2.2 proposal): the treasury of a kingdom during a reign and the
-- events its king pays from it. docs/data/tables/kingdom_treasury.md, king_event.md.
-- Official (king guide F 18550, F 19669 note 2; K411 (11)): the king sets a tax of 0 to 3 % on purchases from NPCs;
-- the treasury starts every reign at 2,000,000,000 gold and never goes below 0; an event lasts at most 3 hours.
-- One row a reign, keyed by the election that began it: a new reign has a new full treasury.

CREATE TABLE game.kingdom_treasury (
    king_election_id bigint NOT NULL,
    nation integer NOT NULL,
    tax_percent smallint NOT NULL DEFAULT 0,
    gold bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    CONSTRAINT kingdom_treasury_pkey PRIMARY KEY (king_election_id),
    CONSTRAINT kingdom_treasury_king_election_id_fkey FOREIGN KEY (king_election_id) REFERENCES game.king_election (king_election_id) ON DELETE RESTRICT,
    CONSTRAINT kingdom_treasury_nation_check CHECK (nation IN (1, 2)),
    CONSTRAINT kingdom_treasury_tax_percent_check CHECK (tax_percent BETWEEN 0 AND 3),
    CONSTRAINT kingdom_treasury_gold_check CHECK (gold >= 0)
);
CREATE INDEX kingdom_treasury_nation_idx ON game.kingdom_treasury (nation, king_election_id);
COMMENT ON TABLE game.kingdom_treasury IS 'server: new; the treasury and the tax of a kingdom during one reign (official F 18550, K412 (5))';
COMMENT ON COLUMN game.kingdom_treasury.king_election_id IS 'server: new; the election whose count began the reign';
COMMENT ON COLUMN game.kingdom_treasury.nation IS 'server: new; enum: Nation';
COMMENT ON COLUMN game.kingdom_treasury.tax_percent IS 'server: new; the tax on purchases from NPCs, 0 to 3 percent (official)';
COMMENT ON COLUMN game.kingdom_treasury.gold IS 'server: new; the gold of the treasury; 2,000,000,000 at the start of the reign (K411 (11))';
COMMENT ON COLUMN game.kingdom_treasury.updated_at IS 'server: new';

CREATE TABLE game.king_event (
    king_event_id bigint NOT NULL GENERATED ALWAYS AS IDENTITY,
    king_election_id bigint NOT NULL,
    kind smallint NOT NULL,
    value integer NOT NULL,
    price bigint NOT NULL,
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    CONSTRAINT king_event_pkey PRIMARY KEY (king_event_id),
    CONSTRAINT king_event_king_election_id_fkey FOREIGN KEY (king_election_id) REFERENCES game.kingdom_treasury (king_election_id) ON DELETE RESTRICT,
    CONSTRAINT king_event_kind_check CHECK (kind BETWEEN 1 AND 5),
    CONSTRAINT king_event_price_check CHECK (price >= 0),
    CONSTRAINT king_event_times_check CHECK (ends_at > starts_at AND ends_at <= starts_at + interval '3 hours')
);
CREATE INDEX king_event_king_election_id_idx ON game.king_event (king_election_id, ends_at);
COMMENT ON TABLE game.king_event IS 'server: new; an event a king started and paid from the treasury (official F 18550, K412 (5))';
COMMENT ON COLUMN game.king_event.king_event_id IS 'server: new';
COMMENT ON COLUMN game.king_event.king_election_id IS 'server: new; the reign (its treasury)';
COMMENT ON COLUMN game.king_event.kind IS 'server: new; the kind: 1 experience, 2 gold, 3 battle points, 4 gathering experience, 5 crafting experience (ro_game kingdom::KingEventKind)';
COMMENT ON COLUMN game.king_event.value IS 'server: new; how much more (percent; points for battle points)';
COMMENT ON COLUMN game.king_event.price IS 'server: new; the gold the treasury paid';
COMMENT ON COLUMN game.king_event.starts_at IS 'server: new';
COMMENT ON COLUMN game.king_event.ends_at IS 'server: new; at most 3 hours after starts_at (official)';
