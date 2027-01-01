//! The migration of the group (`archive/content/0004_character.sql`, `archive/game/0002_character.sql`) against the
//! mappings and table documents: columns, comments (N-24), identities, defaults, constraints, indexes.

use ro_db::test_support::TestDb;
use ro_import::mapping::{Column, Kind, ValueSource};

use super::common::{count, texts};
use super::{GAME, GROUP, mapping};

/// Table comments (N-24). Tables without a Rise table name their SDK struct or HDKO inspiration.
const TABLE_COMMENTS: [(&str, &str); 8] = [
    (
        "content.level_exp",
        "Rise: LEVEL_UP; experience that completes each level",
    ),
    (
        "content.class_coefficient",
        "Rise: COEFFICIENT; factors of the stat formulas per class",
    ),
    (
        "content.class_start",
        "Rise: DT_CharacterGenderDefineGroupDB; start values of a new character",
    ),
    (
        "game.account",
        "HDKO: users; login account (Rise has no server-side account struct)",
    ),
    (
        "game.character",
        "Rise: SDK PlayerInfoDb, DataBasePlayerSkinSavedStruct",
    ),
    (
        "game.character_punishment",
        "Rise: SDK PunishmentDetails; restrictions on a character or a whole account",
    ),
    (
        "game.character_skillbar",
        "Rise: SDK SKILLSHOTCUT; skills on the shortcut bars",
    ),
    (
        "game.character_saved_skill",
        "Rise: SDK PlayerControllerNative.m_savedMagicMapDb; buffs that outlast the session",
    ),
];

/// Comments that do not follow from the mapping alone: the extractor fields of `class_start` (the path in
/// the prototype's creation rules, from which the rows came when the table was made, or `server: new` for a
/// derived value), the columns of COEFFICIENT whose comment has the spelling of the SDK struct and not
/// that of the client schema, the map key and value of `m_savedMagicMapDb`, and the login pause of game 0920
/// (K392), whose comment says what the column means after `server: new`.
const EXPLICIT_COMMENTS: [(&str, &str, &str); 33] = [
    ("content.class_coefficient", "club", "Rise: club"),
    ("content.class_coefficient", "spear", "Rise: spear"),
    ("content.class_coefficient", "bow", "Rise: bow"),
    ("content.class_coefficient", "jamadar", "Rise: jamadar"),
    ("content.class_coefficient", "health_factor", "Rise: hp"),
    (
        "content.class_coefficient",
        "intelligence_mana_factor",
        "Rise: mp",
    ),
    (
        "content.class_coefficient",
        "stamina_mana_factor",
        "Rise: SP",
    ),
    ("content.class_start", "race", "Rise: legalCombos[].race"),
    (
        "content.class_start",
        "nation",
        "Rise: legalCombos[].nation",
    ),
    (
        "content.class_start",
        "character_class",
        "Rise: legalCombos[].classid",
    ),
    ("content.class_start", "class", "Rise: legalCombos[].class"),
    ("content.class_start", "strength", DERIVED),
    ("content.class_start", "stamina", DERIVED),
    ("content.class_start", "dexterity", DERIVED),
    ("content.class_start", "intelligence", DERIVED),
    ("content.class_start", "charisma", DERIVED),
    ("content.class_start", "stat_points", DERIVED),
    ("content.class_start", "stat_status", "server: new"),
    ("content.class_start", "maximum_health", DERIVED),
    ("content.class_start", "maximum_mana", DERIVED),
    ("content.class_start", "vital_status", "server: new"),
    (
        "content.class_start",
        "zone_id",
        "Rise: startLocation[].zone",
    ),
    (
        "content.class_start",
        "position_x",
        "Rise: startLocation[].x",
    ),
    (
        "content.class_start",
        "position_y",
        "Rise: startLocation[].y",
    ),
    (
        "content.class_start",
        "position_z",
        "Rise: startLocation[].z",
    ),
    (
        "content.class_start",
        "rotation_yaw",
        "Rise: startLocation[].yaw",
    ),
    (
        "content.class_start",
        "random_radius",
        "Rise: startLocation[].randomRadius",
    ),
    (
        "game.character_saved_skill",
        "magic_id",
        "Rise: m_savedMagicMapDb key",
    ),
    (
        "game.character_saved_skill",
        "expires_at",
        "Rise: m_savedMagicMapDb value",
    ),
    (
        "game.account",
        "login_paused_until",
        "server: new; no login of the account before this time (the 10 minutes of a clan nation change, K391 (2), K392); NULL or a past time: no pause",
    ),
    (
        "game.account",
        "totp_secret_encrypted",
        "server: new; the TOTP secret of the account's two-factor authentication, encrypted with the server's key (K412 (2)); NULL: none",
    ),
    (
        "game.account",
        "totp_enabled_at",
        "server: new; when the two-factor authentication was switched on (K412 (2)); NULL: off, or a setup that waits for its first code",
    ),
    (
        "game.account",
        "nation_changed_at",
        "server: new; the last nation change of the account (K412 (5)); NULL: none known",
    ),
];
const DERIVED: &str = "server: new; derived, class_start.md 1c";

/// The comment N-24 asks for: the original name, then unit and enum.
fn expected_comment(table: &str, column: &Column) -> String {
    let explicit = EXPLICIT_COMMENTS
        .iter()
        .find(|(t, c, _)| *t == table && *c == column.target)
        .map(|(_, _, text)| (*text).to_owned());
    let mut parts = vec![explicit.unwrap_or_else(|| match &column.value {
        ValueSource::Key { name, .. } => format!("Rise: {name}"),
        ValueSource::NotImported {
            original: Some(original),
        } => format!("Rise: {original}"),
        ValueSource::NotImported { original: None } => "server: new".to_owned(),
        other => panic!("{table}.{}: {other:?}", column.target),
    })];
    if let Some(unit) = column.unit {
        parts.push(format!("unit: {}", unit.comment_word()));
    }
    if let Some(name) = &column.enum_name {
        parts.push(format!("enum: {name}"));
    }
    parts.join("; ")
}

#[tokio::test]
async fn every_table_and_column_carries_its_rise_name() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for name in GROUP {
        let mapping = mapping(name);
        let table = mapping.target.to_string();
        let comment = TABLE_COMMENTS
            .iter()
            .find(|(t, _)| *t == table)
            .map(|(_, c)| *c)
            .unwrap();
        assert_eq!(
            texts(
                db.pool(),
                &format!("SELECT coalesce(obj_description('{table}'::regclass, 'pg_class'), '')")
            )
            .await,
            [comment]
        );
        for column in &mapping.columns {
            let stored = texts(
                db.pool(),
                &format!(
                    "SELECT coalesce(col_description('{table}'::regclass, attnum), '') FROM pg_attribute WHERE attrelid = '{table}'::regclass AND attname = '{}'",
                    column.target
                ),
            )
            .await;
            assert_eq!(
                stored,
                [expected_comment(&table, column)],
                "{table}.{}",
                column.target
            );
            columns += 1;
        }
    }
    // vacuum guard: 2 + 16 + 20 + 14 + 64 + 9 + 4 + 3 + 2 + 1 columns (account and character with the
    // K123 columns of game 0017, the item protection password of game 0047, the K127 channel of
    // game 0019 and the resurrection point of game 0092 (K242 (4), commit d1f7f8ef0), the Rise
    // Cash of game 0051, the equipment setting of game 0454, the action points' reset day of game 0235, Phase 6
    // Task 3, the season of the loyalty points of game 0541, Phase 7 Task 25, the login pause of
    // game 0920, K392, the two 2FA columns of game 1003, K412 (2), and the nation change time of game 1005,
    // K412 (5))
    assert_eq!(columns, 135);
}

#[tokio::test]
async fn the_tables_have_the_designed_columns_and_the_game_tables_no_rows() {
    let db = TestDb::tx().await;
    let mut compared = 0;
    for name in GROUP {
        let mapping = mapping(name);
        let table = mapping.target.to_string();
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) || ' ' || CASE WHEN attnotnull THEN 'not null' ELSE 'null' END FROM pg_attribute WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum"
            ),
        )
        .await;
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                format!(
                    "{} {} {}",
                    c.target,
                    c.ty.sql_name(),
                    if c.nullable { "null" } else { "not null" }
                )
            })
            .collect();
        assert_eq!(stored, designed, "{table}");
        compared += designed.len();
        let expected_kind = if table.starts_with("game.") {
            Kind::Dynamic
        } else {
            Kind::Imported
        };
        assert_eq!(mapping.kind, expected_kind, "{table}");
    }
    // the same 135 columns (the vacuum guard above; Phase 6 Task 3 added `action_points_reset_day`, Phase 7
    // Task 25 `loyalty_period_id`, game 0454 `hides_equipment_info`, game 0920 `login_paused_until`, game 1003
    // `totp_secret_encrypted` and `totp_enabled_at`, game 1005 `nation_changed_at`)
    assert_eq!(compared, 135);
    for table in GAME {
        assert_eq!(count(db.pool(), table).await, 0, "{table}");
    }
}

#[tokio::test]
async fn identities_and_defaults_are_as_designed() {
    let db = TestDb::tx().await;
    // account.md, character.md, character_punishment.md section 3: identities that never reuse a number
    let identities = texts(
        db.pool(),
        "SELECT replace(attrelid::regclass::text, '\"', '') || '.' || attname || ' ' || attidentity::text FROM pg_attribute WHERE attrelid IN ('game.account'::regclass, 'game.character'::regclass, 'game.character_punishment'::regclass, 'game.character_skillbar'::regclass, 'game.character_saved_skill'::regclass, 'content.level_exp'::regclass, 'content.class_coefficient'::regclass, 'content.class_start'::regclass) AND attidentity <> '' ORDER BY 1",
    )
    .await;
    assert_eq!(
        identities,
        [
            "game.account.account_id a",
            "game.character.character_id a",
            "game.character_punishment.character_punishment_id a",
        ]
    );
    // the defaults the documents name (section 2: "default ...")
    let defaults = texts(
        db.pool(),
        "SELECT c.relname || '.' || a.attname || ' = ' || pg_get_expr(d.adbin, d.adrelid) FROM pg_attrdef d JOIN pg_class c ON c.oid = d.adrelid JOIN pg_attribute a ON a.attrelid = d.adrelid AND a.attnum = d.adnum WHERE d.adrelid IN ('game.account'::regclass, 'game.character'::regclass, 'game.character_punishment'::regclass, 'game.character_skillbar'::regclass, 'game.character_saved_skill'::regclass, 'content.level_exp'::regclass, 'content.class_coefficient'::regclass, 'content.class_start'::regclass) ORDER BY c.relname, a.attnum",
    )
    .await;
    assert_eq!(
        defaults,
        [
            "account.authority = 1",
            "account.status = 'active'::text",
            "account.created_at = now()",
            "account.bank_money = 0",
            // game 0017 (K123): a random subject per account
            "account.sub = gen_random_uuid()",
            // game 0051 (K204): the account's Rise Cash
            "account.cash = 0",
            "character.level = 1",
            "character.experience = 0",
            "character.skill_point1 = 0",
            "character.skill_point2 = 0",
            "character.skill_point3 = 0",
            "character.skill_point4 = 0",
            "character.skill_point5 = 0",
            "character.skill_point6 = 0",
            "character.skill_point7 = 0",
            "character.skill_point8 = 0",
            "character.skill_point9 = 0",
            "character.skill_point10 = 0",
            "character.awake_level = 0",
            "character.action_points = 0",
            "character.gold = 0",
            "character.loyalty = 0",
            "character.loyalty_monthly = 0",
            "character.verify_rank = 0",
            "character.game_total_seconds = 0",
            "character.created_at = now()",
            // game 0454 (K258 (3)): everybody's equipment is shown at first
            "character.hides_equipment_info = false",
            "character_punishment.is_ip_address_affected = false",
            "character_punishment.is_hardware_affected = false",
            "character_punishment.parameters = ''::text",
        ]
    );
}

/// `name type [target on-delete] deferral [definition of a check]`, sorted by name.
async fn constraints(pool: &ro_db::PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT conname || ' ' || contype::text || ' ' || CASE WHEN contype = 'f' THEN confrelid::regclass::text || ' ' || confdeltype::text || ' ' ELSE '' END || CASE WHEN condeferrable THEN CASE WHEN condeferred THEN 'deferred' ELSE 'immediate' END ELSE 'not-deferrable' END || CASE WHEN contype = 'c' THEN ' ' || pg_get_constraintdef(oid) ELSE '' END FROM pg_constraint WHERE conrelid = '{table}'::regclass AND contype <> 'n' ORDER BY conname"
        ),
    )
    .await
}

async fn indexes(pool: &ro_db::PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT indexname || ': ' || indexdef FROM pg_indexes WHERE schemaname || '.' || tablename = '{table}' ORDER BY indexname"
        ),
    )
    .await
}

#[tokio::test]
async fn content_constraints_and_indexes_are_as_designed() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    assert_eq!(
        constraints(pool, "content.level_exp").await,
        [
            "level_exp_maximum_experience_check c not-deferrable CHECK ((maximum_experience > 0))",
            "level_exp_pkey p not-deferrable",
        ]
    );
    assert_eq!(
        constraints(pool, "content.class_coefficient").await,
        ["class_coefficient_pkey p not-deferrable"]
    );
    assert_eq!(
        constraints(pool, "content.class_start").await,
        [
            "class_start_class_fkey f content.class_coefficient r not-deferrable",
            "class_start_pkey p not-deferrable",
            "class_start_race_nation_class_key u not-deferrable",
        ]
    );
    assert_eq!(
        indexes(pool, "content.level_exp").await,
        [
            "level_exp_pkey: CREATE UNIQUE INDEX level_exp_pkey ON content.level_exp USING btree (level)"
        ]
    );
    assert_eq!(
        indexes(pool, "content.class_coefficient").await,
        [
            "class_coefficient_pkey: CREATE UNIQUE INDEX class_coefficient_pkey ON content.class_coefficient USING btree (class)"
        ]
    );
    assert_eq!(
        indexes(pool, "content.class_start").await,
        [
            "class_start_class_idx: CREATE INDEX class_start_class_idx ON content.class_start USING btree (class)",
            "class_start_pkey: CREATE UNIQUE INDEX class_start_pkey ON content.class_start USING btree (race)",
            "class_start_race_nation_class_key: CREATE UNIQUE INDEX class_start_race_nation_class_key ON content.class_start USING btree (race, nation, class)",
        ]
    );
}

#[tokio::test]
async fn game_constraints_and_indexes_are_as_designed() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    assert_eq!(
        constraints(pool, "game.account").await,
        [
            "account_account_id_check c not-deferrable CHECK ((account_id <= 2147483647))",
            "account_account_id_nation_key u not-deferrable",
            "account_bank_money_check c not-deferrable CHECK ((bank_money >= 0))",
            "account_cash_check c not-deferrable CHECK ((cash >= 0))",
            "account_email_check c not-deferrable CHECK (((email IS NULL) OR ((length(email) <= 254) AND (email ~ '^[!-?A-~]+@[!-?A-~]+$'::text))))",
            "account_login_name_check c not-deferrable CHECK ((login_name ~ '^[A-Za-z0-9_.-]{3,32}$'::text))",
            "account_password_hash_check c not-deferrable CHECK ((password_hash ~~ '$argon2id$%'::text))",
            "account_pkey p not-deferrable",
            "account_seal_password_hash_check c not-deferrable CHECK ((seal_password_hash ~~ '$argon2id$%'::text))",
            "account_status_check c not-deferrable CHECK ((status = ANY (ARRAY['active'::text, 'closed'::text])))",
            "account_sub_key u not-deferrable",
            // game 1003 (K412 (2)): 2FA on only with a secret
            "account_totp_check c not-deferrable CHECK (((totp_enabled_at IS NULL) OR (totp_secret_encrypted IS NOT NULL)))",
        ]
    );
    let mut expected = vec![
        "character_account_id_nation_fkey f game.account r immediate".to_owned(),
        "character_level_fkey f content.level_exp r not-deferrable".to_owned(),
        "character_race_nation_class_fkey f content.class_start r immediate".to_owned(),
        // added by the cross-group migration (game 0010, ruling P64)
        "character_zone_id_fkey f content.zone_definition r not-deferrable".to_owned(),
        // added by game 0541 (Phase 7 Task 25): the season of the points of the month
        "character_loyalty_period_id_fkey f game.ranking_period r not-deferrable".to_owned(),
        "character_name_check c not-deferrable CHECK ((name ~ '^[A-Za-z0-9_]{3,20}$'::text))"
            .to_owned(),
        "character_slot_check c not-deferrable CHECK (((slot >= 0) AND (slot <= 3)))".to_owned(),
        "character_character_id_check c not-deferrable CHECK ((character_id <= 2147483647))"
            .to_owned(),
        "character_morph_array_check c not-deferrable CHECK ((octet_length(morph_array) = 123))"
            .to_owned(),
        "character_pkey p not-deferrable".to_owned(),
        // added by game 0019 (K127): the channel last saved on
        "character_channel_check c not-deferrable CHECK (((channel IS NULL) OR (channel >= 1)))"
            .to_owned(),
        // added by game 0017 (K123): the stored world route and its instance
        "character_world_route_check c not-deferrable CHECK ((world_route ~ '^[0-9a-f]{64}$'::text))"
            .to_owned(),
        "character_world_route_zone_id_check c not-deferrable CHECK (((world_route IS NULL) = (world_route_zone_id IS NULL)))"
            .to_owned(),
        // added by game 0092 (K242 (4), commit d1f7f8ef0): the chosen resurrection point
        "character_resurrection_gate_name_check c not-deferrable CHECK (((resurrection_gate_name IS NULL) OR (resurrection_gate_name <> ''::text)))"
            .to_owned(),
    ];
    // character.md section 3: the 20 "negative amount" checks and the 11 range checks
    for column in [
        "experience",
        "gold",
        "loyalty",
        "loyalty_monthly",
        "health",
        "mana",
        "stat_points",
        "skill_point0",
        "skill_point1",
        "skill_point2",
        "skill_point3",
        "skill_point4",
        "skill_point5",
        "skill_point6",
        "skill_point7",
        "skill_point8",
        "skill_point9",
        "skill_point10",
        "awake_level",
        "action_points",
        "game_total_seconds",
    ] {
        expected.push(format!(
            "character_{column}_check c not-deferrable CHECK (({column} >= 0))"
        ));
    }
    for column in [
        "strength",
        "stamina",
        "dexterity",
        "intelligence",
        "charisma",
        "skin_color_index",
        "eye_index",
        "hair_index",
        "head_tattoo_image_index",
        "mask_scalar",
        "fade_distance",
    ] {
        expected.push(format!(
            "character_{column}_check c not-deferrable CHECK ((({column} >= 0) AND ({column} <= 255)))"
        ));
    }
    expected.sort();
    let stored = constraints(pool, "game.character").await;
    // vacuum guard: 40 checks (character.md section 3; the 40th of game 0092, commit d1f7f8ef0), five
    // foreign keys, the primary key
    assert_eq!(stored.iter().filter(|c| c.contains(" c ")).count(), 40);
    assert_eq!(stored, expected);
    assert_eq!(
        constraints(pool, "game.character_punishment").await,
        [
            "character_punishment_account_id_fkey f game.account r not-deferrable",
            "character_punishment_character_id_fkey f game.\"character\" r not-deferrable",
            "character_punishment_ends_at_check c not-deferrable CHECK ((ends_at >= starts_at))",
            "character_punishment_owner_check c not-deferrable CHECK ((num_nonnulls(account_id, character_id) = 1))",
            "character_punishment_pkey p not-deferrable",
        ]
    );
    assert_eq!(
        constraints(pool, "game.character_skillbar").await,
        [
            "character_skillbar_bar_check c not-deferrable CHECK (((bar >= 0) AND (bar <= 7)))",
            "character_skillbar_character_id_fkey f game.\"character\" r not-deferrable",
            "character_skillbar_magic_id_fkey f content.magic r not-deferrable",
            "character_skillbar_pkey p not-deferrable",
            "character_skillbar_slot_check c not-deferrable CHECK (((slot >= 0) AND (slot <= 9)))",
        ]
    );
    assert_eq!(
        constraints(pool, "game.character_saved_skill").await,
        [
            "character_saved_skill_character_id_fkey f game.\"character\" r not-deferrable",
            "character_saved_skill_magic_id_fkey f content.magic r not-deferrable",
            "character_saved_skill_pkey p not-deferrable",
        ]
    );

    assert_eq!(
        indexes(pool, "game.account").await,
        [
            "account_account_id_nation_key: CREATE UNIQUE INDEX account_account_id_nation_key ON game.account USING btree (account_id, nation)",
            // added by game 0459 (K309 (2)): one account per e-mail address, without regard to case
            "account_email_key: CREATE UNIQUE INDEX account_email_key ON game.account USING btree (lower((email COLLATE \"C\")))",
            "account_login_name_key: CREATE UNIQUE INDEX account_login_name_key ON game.account USING btree (lower((login_name COLLATE \"C\")))",
            "account_pkey: CREATE UNIQUE INDEX account_pkey ON game.account USING btree (account_id)",
            "account_sub_key: CREATE UNIQUE INDEX account_sub_key ON game.account USING btree (sub)",
        ]
    );
    assert_eq!(
        indexes(pool, "game.character").await,
        [
            "character_account_id_nation_idx: CREATE INDEX character_account_id_nation_idx ON game.\"character\" USING btree (account_id, nation)",
            "character_account_id_slot_key: CREATE UNIQUE INDEX character_account_id_slot_key ON game.\"character\" USING btree (account_id, slot) WHERE (deleted_at IS NULL)",
            "character_level_idx: CREATE INDEX character_level_idx ON game.\"character\" USING btree (level)",
            "character_loyalty_period_id_idx: CREATE INDEX character_loyalty_period_id_idx ON game.\"character\" USING btree (loyalty_period_id)",
            "character_name_idx: CREATE INDEX character_name_idx ON game.\"character\" USING btree (lower((name COLLATE \"C\")))",
            "character_name_key: CREATE UNIQUE INDEX character_name_key ON game.\"character\" USING btree (lower((name COLLATE \"C\"))) WHERE (deleted_at IS NULL)",
            "character_pkey: CREATE UNIQUE INDEX character_pkey ON game.\"character\" USING btree (character_id)",
            "character_race_nation_class_idx: CREATE INDEX character_race_nation_class_idx ON game.\"character\" USING btree (race, nation, class)",
            "character_zone_id_idx: CREATE INDEX character_zone_id_idx ON game.\"character\" USING btree (zone_id)",
        ]
    );
    assert_eq!(
        indexes(pool, "game.character_punishment").await,
        [
            "character_punishment_account_id_idx: CREATE INDEX character_punishment_account_id_idx ON game.character_punishment USING btree (account_id)",
            "character_punishment_character_id_idx: CREATE INDEX character_punishment_character_id_idx ON game.character_punishment USING btree (character_id)",
            "character_punishment_pkey: CREATE UNIQUE INDEX character_punishment_pkey ON game.character_punishment USING btree (character_punishment_id)",
        ]
    );
    assert_eq!(
        indexes(pool, "game.character_skillbar").await,
        [
            "character_skillbar_magic_id_idx: CREATE INDEX character_skillbar_magic_id_idx ON game.character_skillbar USING btree (magic_id)",
            "character_skillbar_pkey: CREATE UNIQUE INDEX character_skillbar_pkey ON game.character_skillbar USING btree (character_id, bar, slot)",
        ]
    );
    assert_eq!(
        indexes(pool, "game.character_saved_skill").await,
        [
            "character_saved_skill_magic_id_idx: CREATE INDEX character_saved_skill_magic_id_idx ON game.character_saved_skill USING btree (magic_id)",
            "character_saved_skill_pkey: CREATE UNIQUE INDEX character_saved_skill_pkey ON game.character_saved_skill USING btree (character_id, magic_id)",
        ]
    );
}
