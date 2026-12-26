//! The rights of the three database roles (Phase 8 Task 5): `scripts/db/grants.sql`, built into the
//! binary and run after every migration by `ro-server migrate`.

use sqlx::PgPool;

use crate::DbError;

/// The script. It runs in one transaction and gives the whole state each time.
const GRANTS: &str = include_str!("../../../scripts/db/grants.sql");

/// The names of the roles `scripts/db/roles.sql` creates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleNames {
    /// Owns every table; runs the migrations and the import.
    pub owner: String,
    /// The running game.
    pub server: String,
    /// Reads and copies.
    pub backup: String,
}

impl Default for RoleNames {
    fn default() -> Self {
        Self {
            owner: "rizeonline_owner".to_owned(),
            server: "rizeonline_server".to_owned(),
            backup: "rizeonline_backup".to_owned(),
        }
    }
}

/// What [`apply_rights`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rights {
    /// Every role has exactly the rights of the script.
    Applied,
    /// These roles do not exist, so nothing was changed.
    RolesMissing(Vec<String>),
}

/// Gives the roles their rights. Can run any number of times; needs a login that owns the tables, or
/// an administrator while some still belong to somebody else.
pub async fn apply_rights(pool: &PgPool, roles: &RoleNames) -> Result<Rights, DbError> {
    let names = [
        roles.owner.clone(),
        roles.server.clone(),
        roles.backup.clone(),
    ];
    let missing = sqlx::query_scalar!(
        r#"SELECT name AS "name!" FROM unnest($1::text[]) AS name
           WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = name) ORDER BY name"#,
        &names[..]
    )
    .fetch_all(pool)
    .await?;
    if !missing.is_empty() {
        return Ok(Rights::RolesMissing(missing));
    }
    let mut tx = pool.begin().await?;
    // runtime: session settings of this transaction and DDL (K81)
    for (setting, role) in [
        ("rizeonline.owner_role", &roles.owner),
        ("rizeonline.server_role", &roles.server),
        ("rizeonline.backup_role", &roles.backup),
    ] {
        sqlx::query("SELECT set_config($1, $2, true)")
            .bind(setting)
            .bind(role)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::raw_sql(GRANTS).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Rights::Applied)
}
