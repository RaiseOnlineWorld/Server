-- Group 14a (character, level, account), game tables: docs/data/tables/{account,character,
-- character_punishment,character_skillbar,character_saved_skill}.md. Approved 2026-12-07 (K68).
-- Dynamic: written by the server only, no rows here. Column order = mapping order.
-- Account, character and punishment ids are identities that never reuse a number; the int32 fields of
-- the wire bound them by a check (account.md and character.md section 3).
-- Not created here (tables of later groups, ruling P64; the final cross-group migration adds them):
--   character.zone_id -> content.zone_definition(zone_id) (14f), and the checked reference
--   character.awake_level = 0 or a row of content.awake_level (14g; server and content loader check it).
-- The foreign keys of game.inventory_slot (14b, game 0003) to game.character and game.account are not
-- added here either: merged migrations stay untouched (P64).

CREATE TABLE game.account (
    account_id bigint GENERATED ALWAYS AS IDENTITY,
    login_name text NOT NULL,
    password_hash text NOT NULL,
    authority integer NOT NULL DEFAULT 1,
    nation integer,
    status text NOT NULL DEFAULT 'active',
    created_at timestamptz NOT NULL DEFAULT now(),
    last_login_at timestamptz,
    bank_money bigint NOT NULL DEFAULT 0,
    CONSTRAINT account_pkey PRIMARY KEY (account_id),
    -- the id must fit the int32 fields of the wire
    CONSTRAINT account_account_id_check CHECK (account_id <= 2147483647),
    CONSTRAINT account_bank_money_check CHECK (bank_money >= 0),
    -- target of game.character_account_id_nation_fkey: one nation per account
    CONSTRAINT account_account_id_nation_key UNIQUE (account_id, nation),
    CONSTRAINT account_login_name_check CHECK (login_name ~ '^[A-Za-z0-9_.-]{3,32}$'),
    -- a readable password can never be stored by mistake
    CONSTRAINT account_password_hash_check CHECK (password_hash LIKE '$argon2id$%'),
    CONSTRAINT account_status_check CHECK (status IN ('active', 'closed'))
);

COMMENT ON TABLE game.account IS 'HDKO: users; login account (Rise has no server-side account struct)';
COMMENT ON COLUMN game.account.account_id IS 'Rise: user_id';
COMMENT ON COLUMN game.account.login_name IS 'Rise: AccountName';
COMMENT ON COLUMN game.account.password_hash IS 'server: new';
COMMENT ON COLUMN game.account.authority IS 'Rise: Authority; enum: AuthorityTypes';
COMMENT ON COLUMN game.account.nation IS 'server: new; enum: Nation';
COMMENT ON COLUMN game.account.status IS 'server: new';
COMMENT ON COLUMN game.account.created_at IS 'server: new';
COMMENT ON COLUMN game.account.last_login_at IS 'server: new';
COMMENT ON COLUMN game.account.bank_money IS 'Rise: BankaMoneyDb';

-- One account per name without regard to case; the "C" rules make I equal i in every locale.
CREATE UNIQUE INDEX account_login_name_key ON game.account (lower(login_name COLLATE "C"));

CREATE TABLE game.character (
    character_id bigint GENERATED ALWAYS AS IDENTITY,
    account_id bigint NOT NULL,
    slot smallint NOT NULL,
    name text NOT NULL,
    nation integer NOT NULL,
    race integer NOT NULL,
    class integer NOT NULL,
    level integer NOT NULL DEFAULT 1,
    experience bigint NOT NULL DEFAULT 0,
    health integer NOT NULL,
    mana integer NOT NULL,
    strength integer NOT NULL,
    stamina integer NOT NULL,
    dexterity integer NOT NULL,
    intelligence integer NOT NULL,
    charisma integer NOT NULL,
    stat_points integer NOT NULL,
    skill_point0 integer NOT NULL,
    skill_point1 integer NOT NULL DEFAULT 0,
    skill_point2 integer NOT NULL DEFAULT 0,
    skill_point3 integer NOT NULL DEFAULT 0,
    skill_point4 integer NOT NULL DEFAULT 0,
    skill_point5 integer NOT NULL DEFAULT 0,
    skill_point6 integer NOT NULL DEFAULT 0,
    skill_point7 integer NOT NULL DEFAULT 0,
    skill_point8 integer NOT NULL DEFAULT 0,
    skill_point9 integer NOT NULL DEFAULT 0,
    skill_point10 integer NOT NULL DEFAULT 0,
    awake_level integer NOT NULL DEFAULT 0,
    action_points integer NOT NULL DEFAULT 0,
    gold bigint NOT NULL DEFAULT 0,
    loyalty bigint NOT NULL DEFAULT 0,
    loyalty_monthly bigint NOT NULL DEFAULT 0,
    verify_rank smallint NOT NULL DEFAULT 0,
    zone_id integer NOT NULL,
    position_x integer NOT NULL,
    position_y integer NOT NULL,
    position_z integer NOT NULL,
    rotation_yaw real NOT NULL,
    skin_color_index smallint NOT NULL,
    eye_index smallint NOT NULL,
    hair_index smallint NOT NULL,
    hair_color integer NOT NULL,
    eye_color integer NOT NULL,
    lip_edge_color integer NOT NULL,
    lip_center_color integer NOT NULL,
    eye_shadow_color integer NOT NULL,
    eyelash_color integer NOT NULL,
    head_tattoo_image_index smallint NOT NULL,
    tattoo_color integer NOT NULL,
    mask_scalar smallint NOT NULL,
    fade_distance smallint NOT NULL,
    morph_array bytea NOT NULL,
    game_total_seconds integer NOT NULL DEFAULT 0,
    logged_out_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    CONSTRAINT character_pkey PRIMARY KEY (character_id),
    -- every character has its account's nation; a nation transfer defers the check
    CONSTRAINT character_account_id_nation_fkey FOREIGN KEY (account_id, nation)
        REFERENCES game.account (account_id, nation) ON DELETE RESTRICT DEFERRABLE INITIALLY IMMEDIATE,
    -- only combinations the client can create (and through class_start a COEFFICIENT row)
    CONSTRAINT character_race_nation_class_fkey FOREIGN KEY (race, nation, class)
        REFERENCES content.class_start (race, nation, class) ON DELETE RESTRICT DEFERRABLE INITIALLY IMMEDIATE,
    CONSTRAINT character_level_fkey FOREIGN KEY (level) REFERENCES content.level_exp (level) ON DELETE RESTRICT,
    CONSTRAINT character_name_check CHECK (name ~ '^[A-Za-z0-9_]{3,20}$'),
    CONSTRAINT character_slot_check CHECK (slot BETWEEN 0 AND 3),
    -- the id must fit the int32 field of the wire
    CONSTRAINT character_character_id_check CHECK (character_id <= 2147483647),
    -- a negative amount is always a server bug
    CONSTRAINT character_experience_check CHECK (experience >= 0),
    CONSTRAINT character_gold_check CHECK (gold >= 0),
    CONSTRAINT character_loyalty_check CHECK (loyalty >= 0),
    CONSTRAINT character_loyalty_monthly_check CHECK (loyalty_monthly >= 0),
    CONSTRAINT character_health_check CHECK (health >= 0),
    CONSTRAINT character_mana_check CHECK (mana >= 0),
    CONSTRAINT character_stat_points_check CHECK (stat_points >= 0),
    CONSTRAINT character_skill_point0_check CHECK (skill_point0 >= 0),
    CONSTRAINT character_skill_point1_check CHECK (skill_point1 >= 0),
    CONSTRAINT character_skill_point2_check CHECK (skill_point2 >= 0),
    CONSTRAINT character_skill_point3_check CHECK (skill_point3 >= 0),
    CONSTRAINT character_skill_point4_check CHECK (skill_point4 >= 0),
    CONSTRAINT character_skill_point5_check CHECK (skill_point5 >= 0),
    CONSTRAINT character_skill_point6_check CHECK (skill_point6 >= 0),
    CONSTRAINT character_skill_point7_check CHECK (skill_point7 >= 0),
    CONSTRAINT character_skill_point8_check CHECK (skill_point8 >= 0),
    CONSTRAINT character_skill_point9_check CHECK (skill_point9 >= 0),
    CONSTRAINT character_skill_point10_check CHECK (skill_point10 >= 0),
    CONSTRAINT character_awake_level_check CHECK (awake_level >= 0),
    CONSTRAINT character_action_points_check CHECK (action_points >= 0),
    CONSTRAINT character_game_total_seconds_check CHECK (game_total_seconds >= 0),
    -- 0x13/02 sends base stats as u8
    CONSTRAINT character_strength_check CHECK (strength BETWEEN 0 AND 255),
    CONSTRAINT character_stamina_check CHECK (stamina BETWEEN 0 AND 255),
    CONSTRAINT character_dexterity_check CHECK (dexterity BETWEEN 0 AND 255),
    CONSTRAINT character_intelligence_check CHECK (intelligence BETWEEN 0 AND 255),
    CONSTRAINT character_charisma_check CHECK (charisma BETWEEN 0 AND 255),
    -- u8 in the SDK struct
    CONSTRAINT character_skin_color_index_check CHECK (skin_color_index BETWEEN 0 AND 255),
    CONSTRAINT character_eye_index_check CHECK (eye_index BETWEEN 0 AND 255),
    CONSTRAINT character_hair_index_check CHECK (hair_index BETWEEN 0 AND 255),
    CONSTRAINT character_head_tattoo_image_index_check CHECK (head_tattoo_image_index BETWEEN 0 AND 255),
    CONSTRAINT character_mask_scalar_check CHECK (mask_scalar BETWEEN 0 AND 255),
    CONSTRAINT character_fade_distance_check CHECK (fade_distance BETWEEN 0 AND 255),
    -- the length of create-character and /characters (character.md decision 6)
    CONSTRAINT character_morph_array_check CHECK (octet_length(morph_array) = 123)
);

COMMENT ON TABLE game.character IS 'Rise: SDK PlayerInfoDb, DataBasePlayerSkinSavedStruct';
COMMENT ON COLUMN game.character.character_id IS 'Rise: ID';
COMMENT ON COLUMN game.character.account_id IS 'Rise: user_id';
COMMENT ON COLUMN game.character.slot IS 'server: new';
COMMENT ON COLUMN game.character.name IS 'Rise: PlayerName';
COMMENT ON COLUMN game.character.nation IS 'Rise: Nation; enum: Nation';
COMMENT ON COLUMN game.character.race IS 'Rise: Race; enum: ClassRace';
COMMENT ON COLUMN game.character.class IS 'Rise: PlayerClass; enum: EPlayerClass';
COMMENT ON COLUMN game.character.level IS 'Rise: Level';
COMMENT ON COLUMN game.character.experience IS 'Rise: experience';
COMMENT ON COLUMN game.character.health IS 'Rise: health';
COMMENT ON COLUMN game.character.mana IS 'Rise: mana';
COMMENT ON COLUMN game.character.strength IS 'Rise: Strong';
COMMENT ON COLUMN game.character.stamina IS 'Rise: Sta';
COMMENT ON COLUMN game.character.dexterity IS 'Rise: dex';
COMMENT ON COLUMN game.character.intelligence IS 'Rise: Intel';
COMMENT ON COLUMN game.character.charisma IS 'Rise: Cha';
COMMENT ON COLUMN game.character.stat_points IS 'Rise: Points';
COMMENT ON COLUMN game.character.skill_point0 IS 'Rise: Skill_Po0';
COMMENT ON COLUMN game.character.skill_point1 IS 'Rise: Skill_Po1';
COMMENT ON COLUMN game.character.skill_point2 IS 'Rise: Skill_Po2';
COMMENT ON COLUMN game.character.skill_point3 IS 'Rise: Skill_Po3';
COMMENT ON COLUMN game.character.skill_point4 IS 'Rise: Skill_Po4';
COMMENT ON COLUMN game.character.skill_point5 IS 'Rise: Skill_Po5';
COMMENT ON COLUMN game.character.skill_point6 IS 'Rise: Skill_Po6';
COMMENT ON COLUMN game.character.skill_point7 IS 'Rise: Skill_Po7';
COMMENT ON COLUMN game.character.skill_point8 IS 'Rise: Skill_Po8';
COMMENT ON COLUMN game.character.skill_point9 IS 'Rise: Skill_Po9';
COMMENT ON COLUMN game.character.skill_point10 IS 'Rise: Skill_Po10';
COMMENT ON COLUMN game.character.awake_level IS 'Rise: AwakeLevel';
COMMENT ON COLUMN game.character.action_points IS 'Rise: ActionPoints';
COMMENT ON COLUMN game.character.gold IS 'Rise: Gold';
COMMENT ON COLUMN game.character.loyalty IS 'Rise: Loyalty';
COMMENT ON COLUMN game.character.loyalty_monthly IS 'Rise: LoyaltyMonthly';
COMMENT ON COLUMN game.character.verify_rank IS 'Rise: VerifyRank';
COMMENT ON COLUMN game.character.zone_id IS 'Rise: Zone';
COMMENT ON COLUMN game.character.position_x IS 'Rise: PosX';
COMMENT ON COLUMN game.character.position_y IS 'Rise: PosY';
COMMENT ON COLUMN game.character.position_z IS 'Rise: PosZ';
COMMENT ON COLUMN game.character.rotation_yaw IS 'Rise: rotation_yaw';
COMMENT ON COLUMN game.character.skin_color_index IS 'Rise: SkinColorIndex';
COMMENT ON COLUMN game.character.eye_index IS 'Rise: EyeIndex';
COMMENT ON COLUMN game.character.hair_index IS 'Rise: HairIndex';
COMMENT ON COLUMN game.character.hair_color IS 'Rise: HairRgb';
COMMENT ON COLUMN game.character.eye_color IS 'Rise: EyeRgb';
COMMENT ON COLUMN game.character.lip_edge_color IS 'Rise: LipKenar';
COMMENT ON COLUMN game.character.lip_center_color IS 'Rise: LipOrta';
COMMENT ON COLUMN game.character.eye_shadow_color IS 'Rise: eyeshadow';
COMMENT ON COLUMN game.character.eyelash_color IS 'Rise: EyeLash';
COMMENT ON COLUMN game.character.head_tattoo_image_index IS 'Rise: TattoImageIdxHead';
COMMENT ON COLUMN game.character.tattoo_color IS 'Rise: TattoRgb';
COMMENT ON COLUMN game.character.mask_scalar IS 'Rise: MaskScalar';
COMMENT ON COLUMN game.character.fade_distance IS 'Rise: FadeDistance';
COMMENT ON COLUMN game.character.morph_array IS 'Rise: MorfArray';
COMMENT ON COLUMN game.character.game_total_seconds IS 'Rise: GameTotalSeconds; unit: seconds';
COMMENT ON COLUMN game.character.logged_out_at IS 'Rise: LogOutUnixTime';
COMMENT ON COLUMN game.character.created_at IS 'server: new';
COMMENT ON COLUMN game.character.deleted_at IS 'server: new';

-- Names of living characters are unique without regard to case; a deleted character's name is free at
-- once (K68, character.md decision 9).
CREATE UNIQUE INDEX character_name_key ON game.character (lower(name COLLATE "C")) WHERE deleted_at IS NULL;
-- Lookup of deleted characters by name for an admin restore.
CREATE INDEX character_name_idx ON game.character (lower(name COLLATE "C"));
-- At most four living characters, also when two creation requests arrive together.
CREATE UNIQUE INDEX character_account_id_slot_key ON game.character (account_id, slot) WHERE deleted_at IS NULL;
-- Foreign key columns (N-28).
CREATE INDEX character_account_id_nation_idx ON game.character (account_id, nation);
CREATE INDEX character_race_nation_class_idx ON game.character (race, nation, class);
CREATE INDEX character_level_idx ON game.character (level);
CREATE INDEX character_zone_id_idx ON game.character (zone_id);

CREATE TABLE game.character_punishment (
    character_punishment_id bigint GENERATED ALWAYS AS IDENTITY,
    account_id bigint,
    character_id bigint,
    punishment_type smallint NOT NULL,
    starts_at timestamptz NOT NULL,
    ends_at timestamptz,
    is_ip_address_affected boolean NOT NULL DEFAULT false,
    is_hardware_affected boolean NOT NULL DEFAULT false,
    parameters text NOT NULL DEFAULT '',
    CONSTRAINT character_punishment_pkey PRIMARY KEY (character_punishment_id),
    CONSTRAINT character_punishment_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT character_punishment_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    -- exactly one owner: an account punishment or a character punishment
    CONSTRAINT character_punishment_owner_check CHECK (num_nonnulls(account_id, character_id) = 1),
    -- equal is allowed: lifting a punishment that has not started yet sets ends_at = starts_at
    CONSTRAINT character_punishment_ends_at_check CHECK (ends_at >= starts_at)
);

COMMENT ON TABLE game.character_punishment IS 'Rise: SDK PunishmentDetails; restrictions on a character or a whole account';
COMMENT ON COLUMN game.character_punishment.character_punishment_id IS 'server: new';
COMMENT ON COLUMN game.character_punishment.account_id IS 'server: new';
COMMENT ON COLUMN game.character_punishment.character_id IS 'server: new';
COMMENT ON COLUMN game.character_punishment.punishment_type IS 'Rise: PunishmentType; enum: EPunishmentTypes';
COMMENT ON COLUMN game.character_punishment.starts_at IS 'Rise: PunishmentStartAt';
COMMENT ON COLUMN game.character_punishment.ends_at IS 'Rise: PunishmentEndAt';
COMMENT ON COLUMN game.character_punishment.is_ip_address_affected IS 'Rise: AffectIP';
COMMENT ON COLUMN game.character_punishment.is_hardware_affected IS 'Rise: AffectHardware';
COMMENT ON COLUMN game.character_punishment.parameters IS 'Rise: PunishmentParameters';

-- Read at login (account) and at character selection (character).
CREATE INDEX character_punishment_account_id_idx ON game.character_punishment (account_id);
CREATE INDEX character_punishment_character_id_idx ON game.character_punishment (character_id);

-- Empty slots have no row; the encoder fills up to 80 entries in the order bar, slot.
CREATE TABLE game.character_skillbar (
    character_id bigint NOT NULL,
    bar smallint NOT NULL,
    slot smallint NOT NULL,
    magic_id integer NOT NULL,
    CONSTRAINT character_skillbar_pkey PRIMARY KEY (character_id, bar, slot),
    CONSTRAINT character_skillbar_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_skillbar_magic_id_fkey FOREIGN KEY (magic_id)
        REFERENCES content.magic (magic_id) ON DELETE RESTRICT,
    -- the fixed size of the list: 8 bars x 10 slots
    CONSTRAINT character_skillbar_bar_check CHECK (bar BETWEEN 0 AND 7),
    CONSTRAINT character_skillbar_slot_check CHECK (slot BETWEEN 0 AND 9)
);

COMMENT ON TABLE game.character_skillbar IS 'Rise: SDK SKILLSHOTCUT; skills on the shortcut bars';
COMMENT ON COLUMN game.character_skillbar.character_id IS 'server: new';
COMMENT ON COLUMN game.character_skillbar.bar IS 'Rise: Colum';
COMMENT ON COLUMN game.character_skillbar.slot IS 'Rise: slot';
COMMENT ON COLUMN game.character_skillbar.magic_id IS 'Rise: SkillNo';

-- Foreign key column (N-28).
CREATE INDEX character_skillbar_magic_id_idx ON game.character_skillbar (magic_id);

CREATE TABLE game.character_saved_skill (
    character_id bigint NOT NULL,
    magic_id integer NOT NULL,
    expires_at timestamptz NOT NULL,
    CONSTRAINT character_saved_skill_pkey PRIMARY KEY (character_id, magic_id),
    CONSTRAINT character_saved_skill_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_saved_skill_magic_id_fkey FOREIGN KEY (magic_id)
        REFERENCES content.magic (magic_id) ON DELETE RESTRICT
);

COMMENT ON TABLE game.character_saved_skill IS 'Rise: SDK PlayerControllerNative.m_savedMagicMapDb; buffs that outlast the session';
COMMENT ON COLUMN game.character_saved_skill.character_id IS 'server: new';
COMMENT ON COLUMN game.character_saved_skill.magic_id IS 'Rise: m_savedMagicMapDb key';
-- guessed: that the stored instant is the end of the buff (character_saved_skill.md section 2)
COMMENT ON COLUMN game.character_saved_skill.expires_at IS 'Rise: m_savedMagicMapDb value';

-- Foreign key column (N-28).
CREATE INDEX character_saved_skill_magic_id_idx ON game.character_saved_skill (magic_id);
