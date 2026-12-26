-- Phase 7 Task 36: the election of the kings. Table documents: docs/data/tables/king_election.md,
-- king_candidate.md, king_vote.md. Approved: K244 (4) (P21 to P23 of the Phase 7 plan).

CREATE TABLE game.king_election (
    king_election_id bigint NOT NULL GENERATED ALWAYS AS IDENTITY,
    nation integer NOT NULL,
    nomination_starts_at timestamptz NOT NULL,
    voting_starts_at timestamptz NOT NULL,
    counting_starts_at timestamptz NOT NULL,
    reign_starts_at timestamptz NOT NULL,
    reign_ends_at timestamptz NOT NULL,
    elected_character_id bigint,
    closed_at timestamptz,
    CONSTRAINT king_election_pkey PRIMARY KEY (king_election_id),
    CONSTRAINT king_election_elected_character_id_fkey FOREIGN KEY (elected_character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT king_election_nation_check CHECK (nation IN (1, 2)),
    CONSTRAINT king_election_times_check CHECK (nomination_starts_at < voting_starts_at AND voting_starts_at < counting_starts_at AND counting_starts_at <= reign_starts_at AND reign_starts_at < reign_ends_at),
    CONSTRAINT king_election_elected_check CHECK (elected_character_id IS NULL OR closed_at IS NOT NULL)
);
CREATE UNIQUE INDEX king_election_open_nation_key ON game.king_election (nation) WHERE closed_at IS NULL;
CREATE INDEX king_election_elected_character_id_idx ON game.king_election (elected_character_id);
COMMENT ON TABLE game.king_election IS 'server: new; one election of a king, per nation (official since PN 7.0.0)';
COMMENT ON COLUMN game.king_election.king_election_id IS 'server: new';
COMMENT ON COLUMN game.king_election.nation IS 'server: new; enum: Nation';
COMMENT ON COLUMN game.king_election.nomination_starts_at IS 'server: new';
COMMENT ON COLUMN game.king_election.voting_starts_at IS 'server: new';
COMMENT ON COLUMN game.king_election.counting_starts_at IS 'server: new';
COMMENT ON COLUMN game.king_election.reign_starts_at IS 'server: new';
COMMENT ON COLUMN game.king_election.reign_ends_at IS 'server: new';
COMMENT ON COLUMN game.king_election.elected_character_id IS 'server: new';
COMMENT ON COLUMN game.king_election.closed_at IS 'server: new';

CREATE TABLE game.king_candidate (
    king_election_id bigint NOT NULL,
    character_id bigint NOT NULL,
    clan_id integer NOT NULL,
    nominated_by_character_id bigint NOT NULL,
    created_at timestamptz NOT NULL,
    CONSTRAINT king_candidate_pkey PRIMARY KEY (king_election_id, character_id),
    CONSTRAINT king_candidate_king_election_id_clan_id_key UNIQUE (king_election_id, clan_id),
    CONSTRAINT king_candidate_king_election_id_fkey FOREIGN KEY (king_election_id) REFERENCES game.king_election (king_election_id) ON DELETE RESTRICT,
    CONSTRAINT king_candidate_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT king_candidate_nominated_by_character_id_fkey FOREIGN KEY (nominated_by_character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT
);
CREATE INDEX king_candidate_character_id_idx ON game.king_candidate (character_id);
CREATE INDEX king_candidate_nominated_by_character_id_idx ON game.king_candidate (nominated_by_character_id);
COMMENT ON TABLE game.king_candidate IS 'server: new; a candidate of an election';
COMMENT ON COLUMN game.king_candidate.king_election_id IS 'server: new';
COMMENT ON COLUMN game.king_candidate.character_id IS 'server: new';
COMMENT ON COLUMN game.king_candidate.clan_id IS 'server: new';
COMMENT ON COLUMN game.king_candidate.nominated_by_character_id IS 'server: new';
COMMENT ON COLUMN game.king_candidate.created_at IS 'server: new';

CREATE TABLE game.king_vote (
    king_election_id bigint NOT NULL,
    account_id bigint NOT NULL,
    voter_character_id bigint NOT NULL,
    candidate_character_id bigint NOT NULL,
    created_at timestamptz NOT NULL,
    CONSTRAINT king_vote_pkey PRIMARY KEY (king_election_id, account_id),
    CONSTRAINT king_vote_king_election_id_fkey FOREIGN KEY (king_election_id) REFERENCES game.king_election (king_election_id) ON DELETE RESTRICT,
    CONSTRAINT king_vote_account_id_fkey FOREIGN KEY (account_id) REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT king_vote_voter_character_id_fkey FOREIGN KEY (voter_character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT king_vote_king_election_id_candidate_character_id_fkey FOREIGN KEY (king_election_id, candidate_character_id) REFERENCES game.king_candidate (king_election_id, character_id) ON DELETE RESTRICT
);
CREATE INDEX king_vote_account_id_idx ON game.king_vote (account_id);
CREATE INDEX king_vote_voter_character_id_idx ON game.king_vote (voter_character_id);
CREATE INDEX king_vote_king_election_id_candidate_character_id_idx ON game.king_vote (king_election_id, candidate_character_id);
COMMENT ON TABLE game.king_vote IS 'server: new; a vote of an account in an election';
COMMENT ON COLUMN game.king_vote.king_election_id IS 'server: new';
COMMENT ON COLUMN game.king_vote.account_id IS 'server: new';
COMMENT ON COLUMN game.king_vote.voter_character_id IS 'server: new';
COMMENT ON COLUMN game.king_vote.candidate_character_id IS 'server: new';
COMMENT ON COLUMN game.king_vote.created_at IS 'server: new';
