-- Phase 5 (K285, K288, 2026-12-23): what the official recordings show of the gathering nodes. Two server-owned
-- tables, written only by the generated migrations of tools/gathering-stats (data/official-values/gathering/);
-- no import touches them.
--
-- gathering_point_seen: a random gathering point (content.map_gathering_point) at which a recording showed a node
-- of the point's spawn type, how often, and on which days. The server does not read it; it is the evidence
-- that the level's point is the official one.
-- gathering_respawn_measured: per node class, the time between a node's breaking and its next appearance, as the
-- recordings measured it. The server takes the median where a sample exists, else the level's SpawnTime
-- (content.map_gathering_node.spawn_time). A class without a sample may carry the longest time a broken node
-- was seen still away (a lower bound, guessed).
--
-- No foreign key to the imported tables: an import rewrites them (K109); the generator checks the names.

CREATE TABLE content.gathering_point_seen (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    times_seen integer NOT NULL,
    first_seen_on date NOT NULL,
    last_seen_on date NOT NULL,
    client_build text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT gathering_point_seen_pkey PRIMARY KEY (level_path, actor_name),
    CONSTRAINT gathering_point_seen_times_seen_check CHECK (times_seen >= 1),
    CONSTRAINT gathering_point_seen_days_check CHECK (first_seen_on <= last_seen_on),
    CONSTRAINT gathering_point_seen_row_basis_check CHECK (row_basis <> '')
);

COMMENT ON TABLE content.gathering_point_seen IS 'server: new; K288: a random gathering point a recording showed in use';
COMMENT ON COLUMN content.gathering_point_seen.level_path IS 'server: new';
COMMENT ON COLUMN content.gathering_point_seen.actor_name IS 'server: new';
COMMENT ON COLUMN content.gathering_point_seen.times_seen IS 'server: new';
COMMENT ON COLUMN content.gathering_point_seen.first_seen_on IS 'server: new';
COMMENT ON COLUMN content.gathering_point_seen.last_seen_on IS 'server: new';
COMMENT ON COLUMN content.gathering_point_seen.client_build IS 'server: new';
COMMENT ON COLUMN content.gathering_point_seen.row_basis IS 'server: new';

CREATE TABLE content.gathering_respawn_measured (
    node_class text NOT NULL,
    samples integer NOT NULL,
    minimum_seconds real,
    median_seconds real,
    maximum_seconds real,
    lower_bound_seconds real,
    measured_on date,
    value_status text NOT NULL,
    value_basis text NOT NULL,
    CONSTRAINT gathering_respawn_measured_pkey PRIMARY KEY (node_class),
    CONSTRAINT gathering_respawn_measured_samples_check CHECK (samples >= 0),
    CONSTRAINT gathering_respawn_measured_sample_check CHECK (
        (samples = 0) = (median_seconds IS NULL)
        AND (median_seconds IS NULL) = (minimum_seconds IS NULL)
        AND (median_seconds IS NULL) = (maximum_seconds IS NULL)),
    CONSTRAINT gathering_respawn_measured_order_check CHECK (
        minimum_seconds IS NULL OR (0 < minimum_seconds AND minimum_seconds <= median_seconds
                                    AND median_seconds <= maximum_seconds)),
    CONSTRAINT gathering_respawn_measured_lower_bound_check CHECK (lower_bound_seconds IS NULL OR lower_bound_seconds > 0),
    CONSTRAINT gathering_respawn_measured_something_check CHECK (samples > 0 OR lower_bound_seconds IS NOT NULL),
    CONSTRAINT gathering_respawn_measured_value_status_check CHECK (value_status IN ('observed', 'guessed')),
    CONSTRAINT gathering_respawn_measured_value_basis_check CHECK (value_basis <> '')
);

COMMENT ON TABLE content.gathering_respawn_measured IS 'server: new; K288: the respawn of a node class as the recordings measured it';
COMMENT ON COLUMN content.gathering_respawn_measured.node_class IS 'server: new';
COMMENT ON COLUMN content.gathering_respawn_measured.samples IS 'server: new';
COMMENT ON COLUMN content.gathering_respawn_measured.minimum_seconds IS 'server: new; unit: seconds';
COMMENT ON COLUMN content.gathering_respawn_measured.median_seconds IS 'server: new; unit: seconds';
COMMENT ON COLUMN content.gathering_respawn_measured.maximum_seconds IS 'server: new; unit: seconds';
COMMENT ON COLUMN content.gathering_respawn_measured.lower_bound_seconds IS 'server: new; unit: seconds';
COMMENT ON COLUMN content.gathering_respawn_measured.measured_on IS 'server: new';
COMMENT ON COLUMN content.gathering_respawn_measured.value_status IS 'server: new';
COMMENT ON COLUMN content.gathering_respawn_measured.value_basis IS 'server: new';
