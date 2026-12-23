-- Baseline of the `game` schema (decision K100): the squash of the archived migrations
-- migrations/archive/game/*.sql, concatenated unchanged in version order. A database that already
-- applied the whole archived chain gets this baseline marked as applied instead (ro-db migrate.rs);
-- new databases are built from it. Later schema changes are new migrations next to this file.

-- ==== archived 0001_init.sql ====

-- Server-owned settings: the DB is the single source of truth (spec 11.1.1).
CREATE TABLE game.server_settings (
    key         text PRIMARY KEY,
    value       text NOT NULL,
    description text NOT NULL DEFAULT '',
    updated_at  timestamptz NOT NULL DEFAULT now()
);

INSERT INTO game.server_settings (key, value, description)
VALUES ('auto_register', 'true', 'K21: login with an unknown username creates an account');

-- ==== archived 0002_character.sql ====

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

-- ==== archived 0003_items.sql ====

-- Group 14b (items), game tables: docs/data/tables/{item_instance,inventory_slot}.md. Approved 2026-12-07
-- (K57, K58, K59). Dynamic: written by the server only, no rows here.
-- Serials (K58) are drawn by the server from a CSPRNG in 1 .. 2^63 - 1; uniqueness comes from the primary
-- key (no sequence, no identity, no default). The rules the database cannot hold are in item_instance.md
-- section 4.
-- Planned foreign keys inventory_slot.character_id -> game.character and inventory_slot.account_id ->
-- game.account (inventory_slot.md section 3) are not created here: those tables (group 14a) do not exist yet.
-- They are added by the final cross-group migration (ruling P64), which also updates the constraint list
-- asserted by group_14b.rs game_constraints_and_indexes_are_as_designed.

CREATE TABLE game.item_instance (
    item_serial bigint NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL DEFAULT 0,
    remaining_rental_time integer NOT NULL DEFAULT 0,
    expires_at timestamptz,
    item_flag smallint NOT NULL DEFAULT 0,
    is_test_shop_item boolean NOT NULL DEFAULT false,
    is_rune1_slot_empty boolean NOT NULL DEFAULT false,
    is_rune1_slot_open boolean NOT NULL DEFAULT false,
    rune1_type smallint NOT NULL DEFAULT 0,
    rune1_value integer NOT NULL DEFAULT 0,
    rune1_limited_slot smallint NOT NULL DEFAULT 0,
    rune1_flag smallint NOT NULL DEFAULT 0,
    rune1_expires_at timestamptz,
    is_rune2_slot_empty boolean NOT NULL DEFAULT false,
    is_rune2_slot_open boolean NOT NULL DEFAULT false,
    rune2_type smallint NOT NULL DEFAULT 0,
    rune2_value integer NOT NULL DEFAULT 0,
    rune2_limited_slot smallint NOT NULL DEFAULT 0,
    rune2_flag smallint NOT NULL DEFAULT 0,
    rune2_expires_at timestamptz,
    is_rune3_slot_empty boolean NOT NULL DEFAULT false,
    is_rune3_slot_open boolean NOT NULL DEFAULT false,
    rune3_type smallint NOT NULL DEFAULT 0,
    rune3_value integer NOT NULL DEFAULT 0,
    rune3_limited_slot smallint NOT NULL DEFAULT 0,
    rune3_flag smallint NOT NULL DEFAULT 0,
    rune3_expires_at timestamptz,
    is_rune4_slot_empty boolean NOT NULL DEFAULT false,
    is_rune4_slot_open boolean NOT NULL DEFAULT false,
    rune4_type smallint NOT NULL DEFAULT 0,
    rune4_value integer NOT NULL DEFAULT 0,
    rune4_limited_slot smallint NOT NULL DEFAULT 0,
    rune4_flag smallint NOT NULL DEFAULT 0,
    rune4_expires_at timestamptz,
    CONSTRAINT item_instance_pkey PRIMARY KEY (item_serial),
    CONSTRAINT item_instance_item_serial_check CHECK (item_serial > 0),
    CONSTRAINT item_instance_amount_check CHECK (amount > 0),
    CONSTRAINT item_instance_duration_check CHECK (duration >= 0),
    CONSTRAINT item_instance_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

COMMENT ON TABLE game.item_instance IS 'Rise: SDK InventorySlotInfo';
COMMENT ON COLUMN game.item_instance.item_serial IS 'Rise: SerialNum';
COMMENT ON COLUMN game.item_instance.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN game.item_instance.amount IS 'Rise: Amount';
COMMENT ON COLUMN game.item_instance.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN game.item_instance.remaining_rental_time IS 'Rise: RemainingRentalTime; unit: unresolved';
COMMENT ON COLUMN game.item_instance.expires_at IS 'Rise: ExpirationTime';
COMMENT ON COLUMN game.item_instance.item_flag IS 'Rise: bFlag; enum: ItemFlag';
COMMENT ON COLUMN game.item_instance.is_test_shop_item IS 'server: new';
COMMENT ON COLUMN game.item_instance.is_rune1_slot_empty IS 'Rise: Ruin.Slot1.isSlotEmpty';
COMMENT ON COLUMN game.item_instance.is_rune1_slot_open IS 'Rise: Ruin.Slot1.isSlotOpen';
COMMENT ON COLUMN game.item_instance.rune1_type IS 'Rise: Ruin.Slot1.SlotType; enum: ERuinType';
COMMENT ON COLUMN game.item_instance.rune1_value IS 'Rise: Ruin.Slot1.SlotValue';
COMMENT ON COLUMN game.item_instance.rune1_limited_slot IS 'Rise: Ruin.Slot1.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN game.item_instance.rune1_flag IS 'Rise: Ruin.Slot1.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN game.item_instance.rune1_expires_at IS 'Rise: Ruin.Slot1.RuinExpirationTime';
COMMENT ON COLUMN game.item_instance.is_rune2_slot_empty IS 'Rise: Ruin.Slot2.isSlotEmpty';
COMMENT ON COLUMN game.item_instance.is_rune2_slot_open IS 'Rise: Ruin.Slot2.isSlotOpen';
COMMENT ON COLUMN game.item_instance.rune2_type IS 'Rise: Ruin.Slot2.SlotType; enum: ERuinType';
COMMENT ON COLUMN game.item_instance.rune2_value IS 'Rise: Ruin.Slot2.SlotValue';
COMMENT ON COLUMN game.item_instance.rune2_limited_slot IS 'Rise: Ruin.Slot2.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN game.item_instance.rune2_flag IS 'Rise: Ruin.Slot2.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN game.item_instance.rune2_expires_at IS 'Rise: Ruin.Slot2.RuinExpirationTime';
COMMENT ON COLUMN game.item_instance.is_rune3_slot_empty IS 'Rise: Ruin.Slot3.isSlotEmpty';
COMMENT ON COLUMN game.item_instance.is_rune3_slot_open IS 'Rise: Ruin.Slot3.isSlotOpen';
COMMENT ON COLUMN game.item_instance.rune3_type IS 'Rise: Ruin.Slot3.SlotType; enum: ERuinType';
COMMENT ON COLUMN game.item_instance.rune3_value IS 'Rise: Ruin.Slot3.SlotValue';
COMMENT ON COLUMN game.item_instance.rune3_limited_slot IS 'Rise: Ruin.Slot3.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN game.item_instance.rune3_flag IS 'Rise: Ruin.Slot3.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN game.item_instance.rune3_expires_at IS 'Rise: Ruin.Slot3.RuinExpirationTime';
COMMENT ON COLUMN game.item_instance.is_rune4_slot_empty IS 'Rise: Ruin.Slot4.isSlotEmpty';
COMMENT ON COLUMN game.item_instance.is_rune4_slot_open IS 'Rise: Ruin.Slot4.isSlotOpen';
COMMENT ON COLUMN game.item_instance.rune4_type IS 'Rise: Ruin.Slot4.SlotType; enum: ERuinType';
COMMENT ON COLUMN game.item_instance.rune4_value IS 'Rise: Ruin.Slot4.SlotValue';
COMMENT ON COLUMN game.item_instance.rune4_limited_slot IS 'Rise: Ruin.Slot4.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN game.item_instance.rune4_flag IS 'Rise: Ruin.Slot4.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN game.item_instance.rune4_expires_at IS 'Rise: Ruin.Slot4.RuinExpirationTime';

CREATE TABLE game.inventory_slot (
    item_serial bigint NOT NULL,
    container smallint NOT NULL,
    character_id bigint,
    account_id bigint,
    slot_number integer NOT NULL,
    CONSTRAINT inventory_slot_pkey PRIMARY KEY (item_serial),
    CONSTRAINT inventory_slot_item_serial_fkey FOREIGN KEY (item_serial) REFERENCES game.item_instance (item_serial) ON DELETE RESTRICT,
    CONSTRAINT inventory_slot_character_id_container_slot_number_key UNIQUE (character_id, container, slot_number) DEFERRABLE INITIALLY IMMEDIATE,
    CONSTRAINT inventory_slot_account_id_container_slot_number_key UNIQUE (account_id, container, slot_number) DEFERRABLE INITIALLY IMMEDIATE,
    CONSTRAINT inventory_slot_owner_check CHECK ((container = 5 AND account_id IS NOT NULL AND character_id IS NULL) OR (container <> 5 AND character_id IS NOT NULL AND account_id IS NULL)),
    CONSTRAINT inventory_slot_slot_number_check CHECK (slot_number >= 0 AND ((container = 2 AND slot_number < 32) OR (container = 3 AND slot_number < 40) OR (container = 4 AND slot_number < 100) OR (container = 5 AND slot_number < 160)))
);

COMMENT ON TABLE game.inventory_slot IS 'Rise: SDK MMO_Native_Player InventoryArray, EquipmentArray, BagsArray, BankaArray';
COMMENT ON COLUMN game.inventory_slot.item_serial IS 'Rise: SerialNum';
COMMENT ON COLUMN game.inventory_slot.container IS 'Rise: ELogTimingProcessSourceType; enum: ELogTimingProcessSourceType';
COMMENT ON COLUMN game.inventory_slot.character_id IS 'server: new';
COMMENT ON COLUMN game.inventory_slot.account_id IS 'HDKO: warehouses.account_id';
COMMENT ON COLUMN game.inventory_slot.slot_number IS 'Rise: SlotNumber';

-- At commit every item has a place. Added after both tables exist (cyclic reference).
ALTER TABLE game.item_instance
    ADD CONSTRAINT item_instance_item_serial_fkey FOREIGN KEY (item_serial)
    REFERENCES game.inventory_slot (item_serial) DEFERRABLE INITIALLY DEFERRED;

-- Foreign key column (N-28).
CREATE INDEX item_instance_item_id_idx ON game.item_instance (item_id);
-- The expiry sweep for offline owners.
CREATE INDEX item_instance_expires_at_idx ON game.item_instance (expires_at) WHERE expires_at IS NOT NULL;

-- ==== archived 0004_quests.sql ====

-- Group 14d (quests), game tables: docs/data/tables/{quest_progress,character_skill_quest,
-- player_event_timing,character_quest_reset,account_quest_reset}.md. Approved 2026-12-07 (K61).
-- Dynamic: written by the server only, no rows here.
-- Planned foreign keys to game.character and game.account (group 14a, game migration 0002, not merged
-- when this was written) are not created here: quest_progress.character_id, character_skill_quest.
-- character_id, player_event_timing.character_id and .account_id, character_quest_reset.character_id,
-- account_quest_reset.account_id (all ON DELETE RESTRICT, table documents section 3). They are added by
-- the final cross-group migration (ruling P64), which also updates the constraint list asserted by
-- group_14d.rs.

CREATE TABLE game.quest_progress (
    character_id bigint NOT NULL,
    quest_id integer NOT NULL,
    quest_hash integer NOT NULL,
    completed integer NOT NULL,
    task1 integer NOT NULL,
    task2 integer NOT NULL,
    task3 integer NOT NULL,
    task4 integer NOT NULL,
    task5 integer NOT NULL,
    accepted_at timestamptz NOT NULL,
    completed_at timestamptz,
    count integer NOT NULL,
    repeatable_at timestamptz,
    expires_at timestamptz,
    CONSTRAINT quest_progress_pkey PRIMARY KEY (character_id, quest_id),
    CONSTRAINT quest_progress_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT,
    CONSTRAINT quest_progress_task1_check CHECK (task1 >= 0),
    CONSTRAINT quest_progress_task2_check CHECK (task2 >= 0),
    CONSTRAINT quest_progress_task3_check CHECK (task3 >= 0),
    CONSTRAINT quest_progress_task4_check CHECK (task4 >= 0),
    CONSTRAINT quest_progress_task5_check CHECK (task5 >= 0),
    CONSTRAINT quest_progress_count_check CHECK (count >= 0)
);
CREATE UNIQUE INDEX quest_progress_character_id_quest_hash_key ON game.quest_progress (character_id, quest_hash) WHERE completed = 0;
CREATE INDEX quest_progress_quest_id_idx ON game.quest_progress (quest_id);
COMMENT ON TABLE game.quest_progress IS 'Rise: SDK QuestDb';
COMMENT ON COLUMN game.quest_progress.character_id IS 'server: new';
COMMENT ON COLUMN game.quest_progress.quest_id IS 'Rise: Quest';
COMMENT ON COLUMN game.quest_progress.quest_hash IS 'Rise: QuestHash';
COMMENT ON COLUMN game.quest_progress.completed IS 'Rise: completed';
COMMENT ON COLUMN game.quest_progress.task1 IS 'Rise: task1';
COMMENT ON COLUMN game.quest_progress.task2 IS 'Rise: task2';
COMMENT ON COLUMN game.quest_progress.task3 IS 'Rise: task3';
COMMENT ON COLUMN game.quest_progress.task4 IS 'Rise: task4';
COMMENT ON COLUMN game.quest_progress.task5 IS 'Rise: task5';
COMMENT ON COLUMN game.quest_progress.accepted_at IS 'Rise: AccepDate';
COMMENT ON COLUMN game.quest_progress.completed_at IS 'Rise: ComplateDate';
COMMENT ON COLUMN game.quest_progress.count IS 'Rise: Count';
COMMENT ON COLUMN game.quest_progress.repeatable_at IS 'Rise: RepeatableDate';
COMMENT ON COLUMN game.quest_progress.expires_at IS 'Rise: QuestExpirationDate';

CREATE TABLE game.character_skill_quest (
    character_id bigint NOT NULL,
    magic_id integer NOT NULL,
    CONSTRAINT character_skill_quest_pkey PRIMARY KEY (character_id, magic_id),
    CONSTRAINT character_skill_quest_magic_id_fkey FOREIGN KEY (magic_id) REFERENCES content.skill_quest (magic_id) ON DELETE RESTRICT
);
CREATE INDEX character_skill_quest_magic_id_idx ON game.character_skill_quest (magic_id);
COMMENT ON TABLE game.character_skill_quest IS 'Rise: SDK PlayerControllerNative.SkillQuestDb';
COMMENT ON COLUMN game.character_skill_quest.character_id IS 'server: new';
COMMENT ON COLUMN game.character_skill_quest.magic_id IS 'Rise: SkillQuest';

CREATE TABLE game.player_event_timing (
    player_event_timing_id integer NOT NULL GENERATED ALWAYS AS IDENTITY,
    data_type integer NOT NULL,
    character_id bigint,
    account_id bigint,
    dynamic_wheel_time integer NOT NULL,
    random_anti_defence_time integer NOT NULL,
    CONSTRAINT player_event_timing_pkey PRIMARY KEY (player_event_timing_id),
    CONSTRAINT player_event_timing_owner_check CHECK (character_id IS NOT NULL OR account_id IS NOT NULL)
);
CREATE INDEX player_event_timing_character_id_idx ON game.player_event_timing (character_id);
CREATE INDEX player_event_timing_account_id_idx ON game.player_event_timing (account_id);
COMMENT ON TABLE game.player_event_timing IS 'Rise: SDK PLAYER_EVENT_TIMING';
COMMENT ON COLUMN game.player_event_timing.player_event_timing_id IS 'Rise: ID';
COMMENT ON COLUMN game.player_event_timing.data_type IS 'Rise: data_type';
COMMENT ON COLUMN game.player_event_timing.character_id IS 'Rise: character_id';
COMMENT ON COLUMN game.player_event_timing.account_id IS 'Rise: account_id';
COMMENT ON COLUMN game.player_event_timing.dynamic_wheel_time IS 'Rise: dynamicwheeltime; unit: unresolved';
COMMENT ON COLUMN game.player_event_timing.random_anti_defence_time IS 'Rise: randomantideftime; unit: unresolved';

CREATE TABLE game.character_quest_reset (
    character_id bigint NOT NULL,
    reset_at timestamptz NOT NULL,
    CONSTRAINT character_quest_reset_pkey PRIMARY KEY (character_id)
);
COMMENT ON TABLE game.character_quest_reset IS 'server: new; last daily quest reset of a character (EQuestDailyResetType Character)';
COMMENT ON COLUMN game.character_quest_reset.character_id IS 'server: new';
COMMENT ON COLUMN game.character_quest_reset.reset_at IS 'server: new';

CREATE TABLE game.account_quest_reset (
    account_id bigint NOT NULL,
    reset_at timestamptz NOT NULL,
    CONSTRAINT account_quest_reset_pkey PRIMARY KEY (account_id)
);
COMMENT ON TABLE game.account_quest_reset IS 'server: new; last daily quest reset of an account (EQuestDailyResetType Account)';
COMMENT ON COLUMN game.account_quest_reset.account_id IS 'server: new';
COMMENT ON COLUMN game.account_quest_reset.reset_at IS 'server: new';

-- ==== archived 0006_economy.sql ====

-- Group 14e: economy (approved 2026-12-07, K55, K59; docs/data/tables/npc_shop_item.md 2d.4, 2d.5).
-- The developer test shop (selling list 1000) is imported and open (K55). The server answers
-- Server_GetFreeShop with this setting; `false` closes the shop without a new import, and every
-- test-shop request is then refused and recorded. Items it gives carry game.item_instance.is_test_shop_item
-- (group 14b, game 0003; K59). Group 14e has no game table of its own.
INSERT INTO game.server_settings (key, value, description)
VALUES ('test_shop_open', 'true', 'K55: the developer test shop (selling list 1000) is open; false refuses and records every test-shop request (npc_shop_item.md 2d.4)');

-- ==== archived 0007_events.sql ====

-- Group 14h (events, schedules, spawns), game tables: docs/data/tables/{event_run,character_event_room,
-- event_state,character_event_ban,character_dungeon_entry}.md. Approved 2026-12-07 (K64, K69).
-- Dynamic: written by the server only; game.spawn_state is not created (decision 4 A).
-- Foreign keys to tables of groups that are not merged when this was written are not created here (ruling
-- P64; added by the final cross-group migration, which also updates group_14h/schema.rs):
--   event_run.zone_id                 -> content.zone_definition (zone_id)   (14f)
--   character_event_room.old_zone_id  -> content.zone_definition (zone_id)   (14f)
--   event_state.zone_id               -> content.zone_definition (zone_id)   (14f)
--   character_event_ban.zone_id       -> content.zone_definition (zone_id)   (14f)
--   character_dungeon_entry.zone_id   -> content.dungeon (zone_id)           (14g)
-- all ON DELETE RESTRICT.

CREATE TABLE game.event_run (
    event_run_id bigint NOT NULL GENERATED ALWAYS AS IDENTITY,
    event_id integer NOT NULL,
    schedule_number smallint,
    planned_start_at timestamptz,
    trigger text NOT NULL,
    requested_by text,
    zone_id integer,
    channel_number smallint,
    room_id integer,
    room_unique_tag text,
    exclusive_group text,
    state smallint NOT NULL,
    stage_number smallint,
    registration_opened_at timestamptz,
    started_at timestamptz,
    prepare_completed_at timestamptz,
    paused_at timestamptz,
    pause_until_at timestamptz,
    ends_at timestamptz,
    ended_at timestamptz,
    end_reason text,
    winner smallint,
    team_a_score integer,
    team_b_score integer,
    updated_at timestamptz NOT NULL,
    CONSTRAINT event_run_pkey PRIMARY KEY (event_run_id),
    CONSTRAINT event_run_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_run_event_id_schedule_number_fkey FOREIGN KEY (event_id, schedule_number) REFERENCES content.event_schedule (event_id, schedule_number) ON DELETE RESTRICT,
    CONSTRAINT event_run_event_run_id_event_id_key UNIQUE (event_run_id, event_id),
    CONSTRAINT event_run_trigger_check CHECK (trigger IN ('schedule', 'admin', 'script') AND (trigger = 'schedule') = (schedule_number IS NOT NULL)),
    CONSTRAINT event_run_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL) AND (ended_at IS NULL OR started_at IS NULL OR ended_at >= started_at))
);
CREATE UNIQUE INDEX event_run_event_id_schedule_number_planned_start_at_key ON game.event_run (event_id, schedule_number, planned_start_at) WHERE schedule_number IS NOT NULL;
CREATE UNIQUE INDEX event_run_exclusive_group_key ON game.event_run (exclusive_group) WHERE ended_at IS NULL AND exclusive_group IS NOT NULL;
CREATE INDEX event_run_active_idx ON game.event_run (event_id) WHERE ended_at IS NULL;
COMMENT ON TABLE game.event_run IS 'Rise: SDK NativeEVTRoomBase, MMOEventRoom; one run of an event (also every collection race run, K69)';
COMMENT ON COLUMN game.event_run.event_run_id IS 'server: new';
COMMENT ON COLUMN game.event_run.event_id IS 'server: new';
COMMENT ON COLUMN game.event_run.schedule_number IS 'server: new';
COMMENT ON COLUMN game.event_run.planned_start_at IS 'server: new';
COMMENT ON COLUMN game.event_run.trigger IS 'server: new';
COMMENT ON COLUMN game.event_run.requested_by IS 'server: new';
COMMENT ON COLUMN game.event_run.zone_id IS 'server: new';
COMMENT ON COLUMN game.event_run.channel_number IS 'server: new';
COMMENT ON COLUMN game.event_run.room_id IS 'Rise: RoomID';
COMMENT ON COLUMN game.event_run.room_unique_tag IS 'Rise: EventRoomUniqueTag';
COMMENT ON COLUMN game.event_run.exclusive_group IS 'server: new';
COMMENT ON COLUMN game.event_run.state IS 'Rise: EventRoomState; enum: EEVTRoomStatement';
COMMENT ON COLUMN game.event_run.stage_number IS 'server: new';
COMMENT ON COLUMN game.event_run.registration_opened_at IS 'server: new';
COMMENT ON COLUMN game.event_run.started_at IS 'Rise: EventStartDT';
COMMENT ON COLUMN game.event_run.prepare_completed_at IS 'Rise: EventPrepareCompleteDT';
COMMENT ON COLUMN game.event_run.paused_at IS 'Rise: EventPauseDT';
COMMENT ON COLUMN game.event_run.pause_until_at IS 'Rise: EventMaxPauseDT';
COMMENT ON COLUMN game.event_run.ends_at IS 'Rise: EventEndDT';
COMMENT ON COLUMN game.event_run.ended_at IS 'server: new';
COMMENT ON COLUMN game.event_run.end_reason IS 'server: new';
COMMENT ON COLUMN game.event_run.winner IS 'server: new; enum: EEventRoomWinnerType';
COMMENT ON COLUMN game.event_run.team_a_score IS 'Rise: TeamAScore';
COMMENT ON COLUMN game.event_run.team_b_score IS 'Rise: TeamBScore';
COMMENT ON COLUMN game.event_run.updated_at IS 'server: new';

CREATE TABLE game.character_event_room (
    character_id bigint NOT NULL,
    event_run_id bigint NOT NULL,
    old_zone_id integer NOT NULL,
    room_id integer NOT NULL,
    event_id integer NOT NULL,
    room_type smallint NOT NULL,
    team_number smallint NOT NULL,
    pvp_gold bigint NOT NULL,
    entered_at timestamptz NOT NULL,
    CONSTRAINT character_event_room_pkey PRIMARY KEY (character_id),
    CONSTRAINT character_event_room_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_room_event_run_id_event_id_fkey FOREIGN KEY (event_run_id, event_id) REFERENCES game.event_run (event_run_id, event_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_room_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_room_pvp_gold_check CHECK (pvp_gold >= 0)
);
CREATE INDEX character_event_room_event_run_id_idx ON game.character_event_room (event_run_id);
COMMENT ON TABLE game.character_event_room IS 'Rise: SDK PlayerInfoDb OldZone, RoomID, EventId, PRoomType, TeamNumber, PvPGold (the event-room record of 14a, K68)';
COMMENT ON COLUMN game.character_event_room.character_id IS 'server: new';
COMMENT ON COLUMN game.character_event_room.event_run_id IS 'server: new';
COMMENT ON COLUMN game.character_event_room.old_zone_id IS 'Rise: OldZone';
COMMENT ON COLUMN game.character_event_room.room_id IS 'Rise: RoomID';
COMMENT ON COLUMN game.character_event_room.event_id IS 'Rise: EventId';
COMMENT ON COLUMN game.character_event_room.room_type IS 'Rise: PRoomType; enum: RoomType';
COMMENT ON COLUMN game.character_event_room.team_number IS 'Rise: TeamNumber';
COMMENT ON COLUMN game.character_event_room.pvp_gold IS 'Rise: PvPGold';
COMMENT ON COLUMN game.character_event_room.entered_at IS 'server: new';

CREATE TABLE game.event_state (
    event_id integer NOT NULL,
    zone_id integer NOT NULL,
    channel_number smallint NOT NULL,
    state smallint NOT NULL,
    next_state_change_at timestamptz,
    cancel_at timestamptz,
    owner_clan_id integer,
    owner_alliance_id integer,
    owner_nation smallint,
    gold_balance bigint,
    data jsonb NOT NULL,
    updated_at timestamptz NOT NULL,
    CONSTRAINT event_state_pkey PRIMARY KEY (event_id, zone_id, channel_number),
    CONSTRAINT event_state_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_state_gold_balance_check CHECK (gold_balance IS NULL OR gold_balance >= 0),
    CONSTRAINT event_state_data_check CHECK (jsonb_typeof(data) = 'object')
);
COMMENT ON TABLE game.event_state IS 'Rise: SDK CDWOptions, SevenFoldOptions; lasting state of an event per zone and channel';
COMMENT ON COLUMN game.event_state.event_id IS 'server: new';
COMMENT ON COLUMN game.event_state.zone_id IS 'server: new';
COMMENT ON COLUMN game.event_state.channel_number IS 'server: new';
COMMENT ON COLUMN game.event_state.state IS 'Rise: EventState';
COMMENT ON COLUMN game.event_state.next_state_change_at IS 'Rise: dtNextStateChange';
COMMENT ON COLUMN game.event_state.cancel_at IS 'Rise: dtCancel';
COMMENT ON COLUMN game.event_state.owner_clan_id IS 'Rise: OwnerClanId';
COMMENT ON COLUMN game.event_state.owner_alliance_id IS 'Rise: OwnerClanAllianceID';
COMMENT ON COLUMN game.event_state.owner_nation IS 'Rise: OwnerNation; enum: Nation';
COMMENT ON COLUMN game.event_state.gold_balance IS 'Rise: TaxGoldBalance';
COMMENT ON COLUMN game.event_state.data IS 'server: new';
COMMENT ON COLUMN game.event_state.updated_at IS 'server: new';

CREATE TABLE game.character_event_ban (
    character_id bigint NOT NULL,
    zone_id integer NOT NULL,
    escape_count integer NOT NULL,
    ban_count integer NOT NULL,
    last_operation_at timestamptz NOT NULL,
    last_escape_at timestamptz,
    CONSTRAINT character_event_ban_pkey PRIMARY KEY (character_id, zone_id),
    CONSTRAINT character_event_ban_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_ban_count_check CHECK (escape_count >= 0 AND ban_count >= 0)
);
COMMENT ON TABLE game.character_event_ban IS 'Rise: SDK Events_Ban (PlayerControllerNative.Events_BanDb)';
COMMENT ON COLUMN game.character_event_ban.character_id IS 'server: new';
COMMENT ON COLUMN game.character_event_ban.zone_id IS 'Rise: map_port';
COMMENT ON COLUMN game.character_event_ban.escape_count IS 'Rise: escape_count';
COMMENT ON COLUMN game.character_event_ban.ban_count IS 'Rise: ban_count';
COMMENT ON COLUMN game.character_event_ban.last_operation_at IS 'Rise: last_operation_time';
COMMENT ON COLUMN game.character_event_ban.last_escape_at IS 'Rise: last_escape_time';

CREATE TABLE game.character_dungeon_entry (
    character_id bigint NOT NULL,
    zone_id integer NOT NULL,
    entry_count integer NOT NULL,
    CONSTRAINT character_dungeon_entry_pkey PRIMARY KEY (character_id, zone_id),
    CONSTRAINT character_dungeon_entry_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_dungeon_entry_entry_count_check CHECK (entry_count >= 0)
);
COMMENT ON TABLE game.character_dungeon_entry IS 'Rise: SDK Dungeon_Characters_Info (PlayerControllerNative.DungeonCharacterInfoDb)';
COMMENT ON COLUMN game.character_dungeon_entry.character_id IS 'server: new';
COMMENT ON COLUMN game.character_dungeon_entry.zone_id IS 'Rise: ZonePort';
COMMENT ON COLUMN game.character_dungeon_entry.entry_count IS 'Rise: counter';

-- Decision 5 A (K64): every schedule time is local wall-clock time in one fixed zone, UTC+3 as the client
-- calendar prints it (POSIX sign: Etc/GMT-3 is three hours east of UTC).
INSERT INTO game.server_settings (key, value, description)
VALUES ('event_time_zone', 'Etc/GMT-3', 'K64 decision 5: time zone of all event schedules (fixed UTC+3)');

-- ==== archived 0008_pak_datatables.sql ====

-- Group 14g, game tables: docs/data/tables/{character_event_reward,collection_race_run,
-- character_collection_race,character_collection_race_kill_counter,character_collection_race_gather_counter,
-- character_collection_race_fish_counter}.md. Approved 2026-12-07 (K66, K67, K69). Dynamic: written by the
-- server only, no rows here.
-- character_event_reward_event_run_id_fkey and collection_race_run_event_run_id_fkey refer to game.event_run
-- (group 14h, game 0007, which runs before this migration).
-- The foreign keys of the three counter tables to game.character_collection_race are named
-- <table>_character_id_fkey: the documented names <table>_character_id_event_serial_fkey exceed the
-- PostgreSQL identifier limit of 63 bytes.

CREATE TABLE game.character_event_reward (
    character_id bigint NOT NULL,
    event_run_id bigint NOT NULL,
    team_number smallint,
    placement integer,
    reward_group smallint,
    granted_at timestamptz NOT NULL,
    CONSTRAINT character_event_reward_pkey PRIMARY KEY (character_id, event_run_id),
    CONSTRAINT character_event_reward_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_reward_event_run_id_fkey FOREIGN KEY (event_run_id) REFERENCES game.event_run (event_run_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_reward_placement_check CHECK (placement IS NULL OR placement >= 1)
);
CREATE INDEX character_event_reward_event_run_id_idx ON game.character_event_reward (event_run_id);
COMMENT ON TABLE game.character_event_reward IS 'server: new; exactly-once grant record of an event reward (K66)';
COMMENT ON COLUMN game.character_event_reward.character_id IS 'server: new';
COMMENT ON COLUMN game.character_event_reward.event_run_id IS 'server: new';
COMMENT ON COLUMN game.character_event_reward.team_number IS 'Rise: TeamNumber';
COMMENT ON COLUMN game.character_event_reward.placement IS 'server: new';
COMMENT ON COLUMN game.character_event_reward.reward_group IS 'server: new';
COMMENT ON COLUMN game.character_event_reward.granted_at IS 'server: new';

CREATE TABLE game.collection_race_run (
    event_serial integer NOT NULL,
    event_run_id bigint NOT NULL,
    scenario_id integer NOT NULL,
    title text NOT NULL,
    completed_total integer NOT NULL,
    maximum_completions integer NOT NULL,
    per_user_limit integer NOT NULL,
    count_per_completion integer NOT NULL,
    CONSTRAINT collection_race_run_pkey PRIMARY KEY (event_serial),
    CONSTRAINT collection_race_run_event_run_id_key UNIQUE (event_run_id),
    CONSTRAINT collection_race_run_event_run_id_fkey FOREIGN KEY (event_run_id) REFERENCES game.event_run (event_run_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_run_scenario_id_fkey FOREIGN KEY (scenario_id) REFERENCES content.collection_race_scenario (scenario_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_run_completed_total_check CHECK (completed_total >= 0)
);
COMMENT ON TABLE game.collection_race_run IS 'Rise: SDK CollectionRacePlusEventState';
COMMENT ON COLUMN game.collection_race_run.event_serial IS 'Rise: EventSerial';
COMMENT ON COLUMN game.collection_race_run.event_run_id IS 'server: new';
COMMENT ON COLUMN game.collection_race_run.scenario_id IS 'Rise: ScenarioId';
COMMENT ON COLUMN game.collection_race_run.title IS 'Rise: Title';
COMMENT ON COLUMN game.collection_race_run.completed_total IS 'Rise: CompletedTotal';
COMMENT ON COLUMN game.collection_race_run.maximum_completions IS 'Rise: MaxCompletions';
COMMENT ON COLUMN game.collection_race_run.per_user_limit IS 'Rise: PerUserLimit';
COMMENT ON COLUMN game.collection_race_run.count_per_completion IS 'Rise: CountPerCompletion';

CREATE TABLE game.character_collection_race (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    is_accepted boolean NOT NULL,
    accepted_at timestamptz,
    completed_count integer NOT NULL,
    CONSTRAINT character_collection_race_pkey PRIMARY KEY (character_id, event_serial),
    CONSTRAINT character_collection_race_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_event_serial_fkey FOREIGN KEY (event_serial) REFERENCES game.collection_race_run (event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_completed_count_check CHECK (completed_count >= 0),
    CONSTRAINT character_collection_race_accepted_check CHECK (is_accepted = (accepted_at IS NOT NULL))
);
COMMENT ON TABLE game.character_collection_race IS 'Rise: SDK CollectionRacePlusCurrentStatus';
COMMENT ON COLUMN game.character_collection_race.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race.is_accepted IS 'Rise: bAccepted';
COMMENT ON COLUMN game.character_collection_race.accepted_at IS 'Rise: AcceptUnixTimeUTC';
COMMENT ON COLUMN game.character_collection_race.completed_count IS 'Rise: CompletedCount';

CREATE TABLE game.character_collection_race_kill_counter (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    character_class smallint NOT NULL,
    rule_id integer NOT NULL,
    npc_id integer NOT NULL,
    solo_count integer NOT NULL,
    party2_count integer NOT NULL,
    party3_count integer NOT NULL,
    party4_count integer NOT NULL,
    party5_count integer NOT NULL,
    party6_count integer NOT NULL,
    party7_count integer NOT NULL,
    party8_count integer NOT NULL,
    CONSTRAINT character_collection_race_kill_counter_pkey PRIMARY KEY (character_id, event_serial, character_class, rule_id, npc_id),
    CONSTRAINT character_collection_race_kill_counter_character_id_fkey FOREIGN KEY (character_id, event_serial) REFERENCES game.character_collection_race (character_id, event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_kill_counter_count_check CHECK (solo_count >= 0 AND party2_count >= 0 AND party3_count >= 0 AND party4_count >= 0 AND party5_count >= 0 AND party6_count >= 0 AND party7_count >= 0 AND party8_count >= 0)
);
COMMENT ON TABLE game.character_collection_race_kill_counter IS 'Rise: SDK CollectionRacePlusKillCounter';
COMMENT ON COLUMN game.character_collection_race_kill_counter.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_kill_counter.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_kill_counter.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN game.character_collection_race_kill_counter.rule_id IS 'Rise: KillId';
COMMENT ON COLUMN game.character_collection_race_kill_counter.npc_id IS 'Rise: Ssid';
COMMENT ON COLUMN game.character_collection_race_kill_counter.solo_count IS 'Rise: Solo';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party2_count IS 'Rise: Party2';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party3_count IS 'Rise: Party3';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party4_count IS 'Rise: Party4';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party5_count IS 'Rise: Party5';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party6_count IS 'Rise: Party6';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party7_count IS 'Rise: Party7';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party8_count IS 'Rise: Party8';

CREATE TABLE game.character_collection_race_gather_counter (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    character_class smallint NOT NULL,
    rule_id integer NOT NULL,
    gathering_object_id integer NOT NULL,
    gathered_count integer NOT NULL,
    CONSTRAINT character_collection_race_gather_counter_pkey PRIMARY KEY (character_id, event_serial, character_class, rule_id, gathering_object_id),
    CONSTRAINT character_collection_race_gather_counter_character_id_fkey FOREIGN KEY (character_id, event_serial) REFERENCES game.character_collection_race (character_id, event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_gather_counter_count_check CHECK (gathered_count >= 0)
);
COMMENT ON TABLE game.character_collection_race_gather_counter IS 'Rise: SDK CollectionRacePlusGatherCounter';
COMMENT ON COLUMN game.character_collection_race_gather_counter.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_gather_counter.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_gather_counter.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN game.character_collection_race_gather_counter.rule_id IS 'Rise: KillId';
COMMENT ON COLUMN game.character_collection_race_gather_counter.gathering_object_id IS 'Rise: ObjectId';
COMMENT ON COLUMN game.character_collection_race_gather_counter.gathered_count IS 'Rise: Count';

CREATE TABLE game.character_collection_race_fish_counter (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    character_class smallint NOT NULL,
    rule_id integer NOT NULL,
    catch_count integer NOT NULL,
    escape_count integer NOT NULL,
    CONSTRAINT character_collection_race_fish_counter_pkey PRIMARY KEY (character_id, event_serial, character_class, rule_id),
    CONSTRAINT character_collection_race_fish_counter_character_id_fkey FOREIGN KEY (character_id, event_serial) REFERENCES game.character_collection_race (character_id, event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_fish_counter_count_check CHECK (catch_count >= 0 AND escape_count >= 0)
);
COMMENT ON TABLE game.character_collection_race_fish_counter IS 'Rise: SDK CollectionRacePlusFishCounter';
COMMENT ON COLUMN game.character_collection_race_fish_counter.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_fish_counter.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_fish_counter.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN game.character_collection_race_fish_counter.rule_id IS 'Rise: KillId';
COMMENT ON COLUMN game.character_collection_race_fish_counter.catch_count IS 'Rise: CatchCount';
COMMENT ON COLUMN game.character_collection_race_fish_counter.escape_count IS 'Rise: EscapeCount';

-- ==== archived 0009_professions.sql ====

-- Group 14i (professions), game table: docs/data/tables/character_profession.md, mapping in
-- docs/data/mapping. Approved 2026-12-07 (K70). Written by the running server (dynamic).

CREATE TABLE game.character_profession (
    character_id bigint NOT NULL,
    crafting_type smallint NOT NULL,
    experience bigint NOT NULL,
    CONSTRAINT character_profession_pkey PRIMARY KEY (character_id, crafting_type),
    CONSTRAINT character_profession_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT
);

CREATE INDEX character_profession_character_id_idx ON game.character_profession (character_id);

COMMENT ON TABLE game.character_profession IS 'Rise: SDK PlayerCraftInfo (PlayerControllerNative.PlayerCraftArrayDb)';
COMMENT ON COLUMN game.character_profession.character_id IS 'server: new';
COMMENT ON COLUMN game.character_profession.crafting_type IS 'Rise: cType; enum: CraftSytemType';
COMMENT ON COLUMN game.character_profession.experience IS 'Rise: cXP';

-- ==== archived 0010_cross_group_keys.sql ====

-- Final cross-group migration, game side (ruling P64, task 14Z): the foreign keys that a group could not
-- create because the referenced table belonged to a group whose migration was not merged yet. Merged
-- migrations are never edited (checksums); the keys are added here, after all groups. The content
-- migrations run first (crates/ro-db/src/migrate.rs), so the content targets exist.
-- Each key is exactly as section 3 of the table document says (name, columns, target, ON DELETE RESTRICT,
-- not deferrable); the documents name the group that listed it:
--   character.zone_id                     -> content.zone_definition (zone_id)   (14a -> 14f)
--   inventory_slot.character_id           -> game.character (character_id)       (14b -> 14a)
--   inventory_slot.account_id             -> game.account (account_id)           (14b -> 14a)
--   quest_progress.character_id           -> game.character (character_id)       (14d -> 14a)
--   character_skill_quest.character_id    -> game.character (character_id)       (14d -> 14a)
--   player_event_timing.character_id      -> game.character (character_id)       (14d -> 14a)
--   player_event_timing.account_id        -> game.account (account_id)           (14d -> 14a)
--   character_quest_reset.character_id    -> game.character (character_id)       (14d -> 14a)
--   account_quest_reset.account_id        -> game.account (account_id)           (14d -> 14a)
--   event_run.zone_id                     -> content.zone_definition (zone_id)   (14h -> 14f)
--   character_event_room.old_zone_id      -> content.zone_definition (zone_id)   (14h -> 14f)
--   event_state.zone_id                   -> content.zone_definition (zone_id)   (14h -> 14f)
--   character_event_ban.zone_id           -> content.zone_definition (zone_id)   (14h -> 14f)
--   character_dungeon_entry.zone_id       -> content.dungeon (zone_id)           (14h -> 14g)
-- content.dungeon is imported: the key names its whole primary key, so ro-import accepts it and refuses to
-- delete a dungeon a character entry still names (db/check.rs, db/sync.rs).
-- character_event_reward / collection_race_run -> game.event_run were created in game 0008 (14g fix round);
-- character.awake_level stays a checked reference (0 = not awakened has no content.awake_level row).
-- Indexes (N-28) for the key columns that are not the first column of a key or of an index; the others are
-- covered by character_zone_id_idx, the inventory_slot unique keys, the player_event_timing indexes and the
-- primary keys.

ALTER TABLE game.character
    ADD CONSTRAINT character_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.inventory_slot
    ADD CONSTRAINT inventory_slot_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    ADD CONSTRAINT inventory_slot_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT;

ALTER TABLE game.quest_progress
    ADD CONSTRAINT quest_progress_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT;

ALTER TABLE game.character_skill_quest
    ADD CONSTRAINT character_skill_quest_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT;

ALTER TABLE game.player_event_timing
    ADD CONSTRAINT player_event_timing_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    ADD CONSTRAINT player_event_timing_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT;

ALTER TABLE game.character_quest_reset
    ADD CONSTRAINT character_quest_reset_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT;

ALTER TABLE game.account_quest_reset
    ADD CONSTRAINT account_quest_reset_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT;

ALTER TABLE game.event_run
    ADD CONSTRAINT event_run_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.character_event_room
    ADD CONSTRAINT character_event_room_old_zone_id_fkey FOREIGN KEY (old_zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.event_state
    ADD CONSTRAINT event_state_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.character_event_ban
    ADD CONSTRAINT character_event_ban_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.character_dungeon_entry
    ADD CONSTRAINT character_dungeon_entry_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.dungeon (zone_id) ON DELETE RESTRICT;

CREATE INDEX event_run_zone_id_idx ON game.event_run (zone_id);
CREATE INDEX character_event_room_old_zone_id_idx ON game.character_event_room (old_zone_id);
CREATE INDEX event_state_zone_id_idx ON game.event_state (zone_id);
CREATE INDEX character_event_ban_zone_id_idx ON game.character_event_ban (zone_id);
CREATE INDEX character_dungeon_entry_zone_id_idx ON game.character_dungeon_entry (zone_id);
