-- Phase 6 Task 3: clans, their members, applications and diary. Table documents:
-- docs/data/tables/{clan,clan_member,clan_application,clan_log}.md. Approved 2026-12-22 (K231).
-- Dynamic: written by the clan repository only (ro-db repo::clan), every change of a balance in the
-- transaction of the other side's change, with its clan_log row.

CREATE TABLE game.clan (
    clan_id                        integer GENERATED ALWAYS AS IDENTITY,
    name                           text NOT NULL,
    nation                         integer NOT NULL,
    type_flag                      smallint NOT NULL,
    grade                          smallint NOT NULL,
    notice                         text NOT NULL,
    description                    text NOT NULL,
    symbol                         integer NOT NULL,
    application_type               smallint NOT NULL,
    minimum_level                  integer NOT NULL,
    minimum_points                 bigint NOT NULL,
    leader_character_id            bigint NOT NULL,
    cape_id                        smallint,
    alliance_parent_clan_id        integer,
    alliance_left_at               timestamptz,
    gold                           bigint NOT NULL DEFAULT 0,
    battle_points                  bigint NOT NULL DEFAULT 0,
    cash                           bigint NOT NULL DEFAULT 0,
    action_points                  bigint NOT NULL DEFAULT 0,
    premium_ends_at                timestamptz,
    is_premium_nation_change_used  boolean NOT NULL DEFAULT false,
    created_at                     timestamptz NOT NULL,
    name_changed_at                timestamptz,
    disbanded_at                   timestamptz,
    CONSTRAINT clan_pkey PRIMARY KEY (clan_id),
    CONSTRAINT clan_leader_character_id_fkey FOREIGN KEY (leader_character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT clan_cape_id_fkey FOREIGN KEY (cape_id)
        REFERENCES content.clan_cape (cape_id) ON DELETE RESTRICT,
    CONSTRAINT clan_alliance_parent_clan_id_fkey FOREIGN KEY (alliance_parent_clan_id)
        REFERENCES game.clan (clan_id) ON DELETE RESTRICT,
    CONSTRAINT clan_name_check CHECK (char_length(name) BETWEEN 3 AND 21),
    CONSTRAINT clan_grade_check CHECK (grade BETWEEN 0 AND 6),
    CONSTRAINT clan_minimum_check CHECK (minimum_level >= 0 AND minimum_points >= 0),
    -- a negative balance is always a server bug
    CONSTRAINT clan_balance_check
        CHECK (gold >= 0 AND battle_points >= 0 AND cash >= 0 AND action_points >= 0),
    CONSTRAINT clan_alliance_check CHECK (alliance_parent_clan_id <> clan_id),
    -- a disbanded clan holds nothing and is nobody's ally
    CONSTRAINT clan_disbanded_check CHECK (disbanded_at IS NULL
        OR (gold = 0 AND battle_points = 0 AND cash = 0 AND action_points = 0
            AND alliance_parent_clan_id IS NULL))
);
-- A living clan's name is taken, letters in any case (the rule of the character names, K68).
CREATE UNIQUE INDEX clan_name_key ON game.clan (lower(name COLLATE "C")) WHERE disbanded_at IS NULL;
CREATE UNIQUE INDEX clan_leader_character_id_key ON game.clan (leader_character_id)
    WHERE disbanded_at IS NULL;
-- One ally (PN 12.0.0); also covers the foreign key.
CREATE UNIQUE INDEX clan_alliance_parent_clan_id_key ON game.clan (alliance_parent_clan_id);
-- Foreign key columns (N-28).
CREATE INDEX clan_leader_character_id_idx ON game.clan (leader_character_id);
CREATE INDEX clan_cape_id_idx ON game.clan (cape_id);

CREATE TABLE game.clan_member (
    character_id          bigint NOT NULL,
    clan_id               integer NOT NULL,
    authority             smallint NOT NULL,
    joined_at             timestamptz NOT NULL,
    donated_gold          bigint NOT NULL DEFAULT 0,
    donated_battle_points bigint NOT NULL DEFAULT 0,
    donated_cash          bigint NOT NULL DEFAULT 0,
    donated_action_points bigint NOT NULL DEFAULT 0,
    -- one clan per character
    CONSTRAINT clan_member_pkey PRIMARY KEY (character_id),
    CONSTRAINT clan_member_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT clan_member_clan_id_fkey FOREIGN KEY (clan_id)
        REFERENCES game.clan (clan_id) ON DELETE RESTRICT,
    CONSTRAINT clan_member_donated_check CHECK (donated_gold >= 0 AND donated_battle_points >= 0
        AND donated_cash >= 0 AND donated_action_points >= 0)
);
CREATE INDEX clan_member_clan_id_idx ON game.clan_member (clan_id);

CREATE TABLE game.clan_application (
    clan_application_id bigint GENERATED ALWAYS AS IDENTITY,
    clan_id             integer NOT NULL,
    character_id        bigint NOT NULL,
    created_at          timestamptz NOT NULL,
    CONSTRAINT clan_application_pkey PRIMARY KEY (clan_application_id),
    CONSTRAINT clan_application_clan_id_character_id_key UNIQUE (clan_id, character_id),
    CONSTRAINT clan_application_clan_id_fkey FOREIGN KEY (clan_id)
        REFERENCES game.clan (clan_id) ON DELETE RESTRICT,
    CONSTRAINT clan_application_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT
);
CREATE INDEX clan_application_character_id_idx ON game.clan_application (character_id);

CREATE TABLE game.clan_log (
    clan_log_id   bigint GENERATED ALWAYS AS IDENTITY,
    clan_id       integer NOT NULL,
    character_id  bigint,
    event_kind    smallint NOT NULL,
    currency_kind smallint,
    delta         bigint,
    balance_after bigint,
    item_id       integer,
    happened_at   timestamptz NOT NULL,
    CONSTRAINT clan_log_pkey PRIMARY KEY (clan_log_id),
    CONSTRAINT clan_log_clan_id_fkey FOREIGN KEY (clan_id)
        REFERENCES game.clan (clan_id) ON DELETE RESTRICT,
    CONSTRAINT clan_log_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT clan_log_item_id_fkey FOREIGN KEY (item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    -- a change of a balance names the currency, a change of the Warehouse the material, never both
    CONSTRAINT clan_log_payload_check CHECK (
        (currency_kind IS NULL OR item_id IS NULL)
        AND (delta IS NULL) = (currency_kind IS NULL AND item_id IS NULL)
        AND (delta IS NULL) = (balance_after IS NULL)
        AND delta <> 0 AND balance_after >= 0)
);
CREATE INDEX clan_log_clan_id_happened_at_idx ON game.clan_log (clan_id, happened_at);
CREATE INDEX clan_log_character_id_idx ON game.clan_log (character_id);
CREATE INDEX clan_log_item_id_idx ON game.clan_log (item_id);

COMMENT ON TABLE game.clan IS 'Rise: ClansDataStruct; one clan with its balances';
COMMENT ON COLUMN game.clan.clan_id IS 'Rise: ClansDataStruct.ID';
COMMENT ON COLUMN game.clan.name IS 'Rise: ClansDataStruct.Name';
COMMENT ON COLUMN game.clan.nation IS 'Rise: ClansDataStruct.Nation; enum: Nation';
COMMENT ON COLUMN game.clan.type_flag IS 'Rise: ClansDataStruct.Flag; enum: EClanTypeFlag';
COMMENT ON COLUMN game.clan.grade IS 'Rise: NativePlayerState.PlayerClanGrade; from the level of the Main Hall';
COMMENT ON COLUMN game.clan.notice IS 'Rise: ClansDataStruct.MOTD';
COMMENT ON COLUMN game.clan.description IS 'Rise: create-clan description';
COMMENT ON COLUMN game.clan.symbol IS 'Rise: create-clan symbol';
COMMENT ON COLUMN game.clan.application_type IS 'Rise: create-clan application_type';
COMMENT ON COLUMN game.clan.minimum_level IS 'Rise: create-clan min_level';
COMMENT ON COLUMN game.clan.minimum_points IS 'Rise: create-clan min_point';
COMMENT ON COLUMN game.clan.leader_character_id IS 'Rise: ClansDataStruct.Leader';
COMMENT ON COLUMN game.clan.cape_id IS 'Rise: ClansDataStruct.CapeSkinID; NULL = none';
COMMENT ON COLUMN game.clan.alliance_parent_clan_id IS 'Rise: ClansDataStruct.AllianceID; the clan that leads the alliance; NULL = this clan leads one or has none';
COMMENT ON COLUMN game.clan.alliance_left_at IS 'server: new; the last alliance ended; a new one after 7 days (PN 12.0.1)';
COMMENT ON COLUMN game.clan.gold IS 'server: new; gold of the clan';
COMMENT ON COLUMN game.clan.battle_points IS 'Rise: ClansDataStruct.ClanPointFund; donated battle points (loyalty, national points)';
COMMENT ON COLUMN game.clan.cash IS 'server: new; donated Rise Cash';
COMMENT ON COLUMN game.clan.action_points IS 'server: new; donated action points';
COMMENT ON COLUMN game.clan.premium_ends_at IS 'server: new; end of the Clan Premium (K227 (2)); NULL = never bought';
COMMENT ON COLUMN game.clan.is_premium_nation_change_used IS 'server: new; the one free faction change of the running Clan Premium was used';
COMMENT ON COLUMN game.clan.created_at IS 'Rise: ClansDataStruct.CreateTime';
COMMENT ON COLUMN game.clan.name_changed_at IS 'server: new';
COMMENT ON COLUMN game.clan.disbanded_at IS 'server: new; NULL = the clan lives';
COMMENT ON TABLE game.clan_member IS 'Rise: ClanMembersStructClinetInfo; who is in which clan';
COMMENT ON COLUMN game.clan_member.character_id IS 'Rise: ClanMembersStructClinetInfo.PlayerID';
COMMENT ON COLUMN game.clan_member.clan_id IS 'Rise: ClanMembersStructClinetInfo.nClanID';
COMMENT ON COLUMN game.clan_member.authority IS 'Rise: ClanMembersStructClinetInfo.PlayerYetki; enum: ECLANYETKI';
COMMENT ON COLUMN game.clan_member.joined_at IS 'Rise: ClanMembersStructClinetInfo.CreatedAt';
COMMENT ON COLUMN game.clan_member.donated_gold IS 'Rise: ClanMembersStructClinetInfo.DonatedGold';
COMMENT ON COLUMN game.clan_member.donated_battle_points IS 'Rise: ClanMembersStructClinetInfo.DonatedBP';
COMMENT ON COLUMN game.clan_member.donated_cash IS 'Rise: ClanMembersStructClinetInfo.DonatedCashPoint';
COMMENT ON COLUMN game.clan_member.donated_action_points IS 'server: new';
COMMENT ON TABLE game.clan_application IS 'server: new; open requests to join a clan';
COMMENT ON COLUMN game.clan_application.clan_application_id IS 'server: new';
COMMENT ON COLUMN game.clan_application.clan_id IS 'server: new';
COMMENT ON COLUMN game.clan_application.character_id IS 'server: new; who asks';
COMMENT ON COLUMN game.clan_application.created_at IS 'server: new';
COMMENT ON TABLE game.clan_log IS 'server: new; the diary of a clan, append-only';
COMMENT ON COLUMN game.clan_log.clan_log_id IS 'server: new';
COMMENT ON COLUMN game.clan_log.clan_id IS 'server: new';
COMMENT ON COLUMN game.clan_log.character_id IS 'server: new; who the entry is about; NULL = the server';
COMMENT ON COLUMN game.clan_log.event_kind IS 'server: new; enum: ClanLogEvent';
COMMENT ON COLUMN game.clan_log.currency_kind IS 'server: new; enum: ClanCurrency; NULL = no balance changed';
COMMENT ON COLUMN game.clan_log.delta IS 'server: new; signed change of the balance or of the material';
COMMENT ON COLUMN game.clan_log.balance_after IS 'server: new; the balance or the pieces of the material after it';
COMMENT ON COLUMN game.clan_log.item_id IS 'server: new; the material of the Warehouse; NULL = none';
COMMENT ON COLUMN game.clan_log.happened_at IS 'server: new; server time of the commit';
