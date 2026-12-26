-- Phase 8 Task 20: which machines an account played on, as keyed hashes. Table document:
-- docs/data/tables/account_hardware.md. Approved 2026-12-22 (K234 (2), P2 of the Phase 8 plan): the hash
-- only, never the id itself.

CREATE TABLE game.account_hardware (
    account_id bigint NOT NULL,
    hardware_hash bytea NOT NULL,
    mac_hash bytea,
    first_seen_at timestamptz NOT NULL,
    last_seen_at timestamptz NOT NULL,
    sightings integer NOT NULL,
    CONSTRAINT account_hardware_pkey PRIMARY KEY (account_id, hardware_hash),
    CONSTRAINT account_hardware_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT account_hardware_hardware_hash_check CHECK (octet_length(hardware_hash) = 32),
    CONSTRAINT account_hardware_mac_hash_check CHECK (octet_length(mac_hash) = 32),
    CONSTRAINT account_hardware_last_seen_at_check CHECK (last_seen_at >= first_seen_at),
    CONSTRAINT account_hardware_sightings_check CHECK (sightings > 0)
);
CREATE INDEX account_hardware_hardware_hash_idx ON game.account_hardware (hardware_hash);

COMMENT ON TABLE game.account_hardware IS 'server: new; the machines an account played on, as keyed hashes';
COMMENT ON COLUMN game.account_hardware.account_id IS 'server: new';
COMMENT ON COLUMN game.account_hardware.hardware_hash IS 'server: new; HMAC-SHA256 of the hardware id the client reports, under a key outside the database';
COMMENT ON COLUMN game.account_hardware.mac_hash IS 'server: new; the same of the network adapter''s value; NULL = not reported';
COMMENT ON COLUMN game.account_hardware.first_seen_at IS 'server: new';
COMMENT ON COLUMN game.account_hardware.last_seen_at IS 'server: new; the oldest of an account gives way to a sixth machine';
COMMENT ON COLUMN game.account_hardware.sightings IS 'server: new; in how many stays the client reported it';
