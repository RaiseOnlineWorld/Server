-- Server-owned settings: the DB is the single source of truth (spec 11.1.1).
CREATE TABLE game.server_settings (
    key         text PRIMARY KEY,
    value       text NOT NULL,
    description text NOT NULL DEFAULT '',
    updated_at  timestamptz NOT NULL DEFAULT now()
);

INSERT INTO game.server_settings (key, value, description)
VALUES ('auto_register', 'true', 'K21: login with an unknown username creates an account');
