//! The one-shot commands of the `ro-server` binary for operators and `scripts/deploy.sh` (Phase 8
//! Tasks 5 and 7). None of them starts the game.
//!
//! | Command | Runs as | Does |
//! |---|---|---|
//! | `ro-server migrate` | the owner role | the pending migrations, then the rights (`scripts/db/grants.sql`) |
//! | `ro-server schema-status` | any role | prints one word ([`status_word`]); writes nothing |
//! | `ro-server firewall` | any role | prints the nftables rules of this server's rows |

use anyhow::{Context, bail};
use ro_db::{PgPool, PoolSettings, Rights, RoleNames, SchemaStatus};

use crate::boot::load_network;
use crate::config::{Config, DB_URL_VARIABLE, Mode, require_environment};
use crate::firewall::{FirewallOptions, PerSource, ruleset};
use crate::public_sockets::public_sockets;

/// The word `schema-status` prints. `scripts/deploy.sh` compares these texts.
pub const fn status_word(status: SchemaStatus) -> &'static str {
    match status {
        SchemaStatus::UpToDate => "up-to-date",
        SchemaStatus::Behind => "behind",
        SchemaStatus::Ahead => "ahead",
        SchemaStatus::Dirty => "dirty",
        SchemaStatus::ChecksumMismatch => "checksum-mismatch",
    }
}

async fn connect(cfg: &Config) -> anyhow::Result<PgPool> {
    require_environment(cfg.mode, &[DB_URL_VARIABLE], |name| {
        std::env::var(name).ok()
    })?;
    let one = PoolSettings {
        max_connections: 1,
        ..PoolSettings::default()
    };
    Ok(ro_db::connect_with(cfg.db.url.expose(), &one).await?)
}

/// `migrate`: brings the schema to this binary's version and gives the roles their rights. Returns
/// the lines to print.
///
/// # Errors
/// A migration or the rights failed, or (production) a role does not exist.
pub async fn migrate(cfg: &Config) -> anyhow::Result<Vec<String>> {
    let pool = connect(cfg).await?;
    let done = migrate_pool(&pool, cfg.mode, &RoleNames::default()).await;
    pool.close().await;
    done
}

/// [`migrate`] on a pool, for given role names.
///
/// # Errors
/// As [`migrate`].
pub async fn migrate_pool(
    pool: &PgPool,
    mode: Mode,
    roles: &RoleNames,
) -> anyhow::Result<Vec<String>> {
    let before = ro_db::schema_versions_match(pool).await?;
    ro_db::migrate_all(pool).await.context("migrations")?;
    let after = ro_db::schema_versions_match(pool).await?;
    if after != SchemaStatus::UpToDate {
        bail!("the schema is {} after the migrations", status_word(after));
    }
    let mut lines = vec![format!("schema: {} -> up-to-date", status_word(before))];
    match ro_db::apply_rights(pool, roles).await.context("rights")? {
        Rights::Applied => lines.push("rights: given".to_owned()),
        Rights::RolesMissing(missing) => {
            let text = format!(
                "rights: not given, these roles do not exist: {} (scripts/db/roles.sql)",
                missing.join(", ")
            );
            if mode == Mode::Production {
                bail!(text);
            }
            lines.push(text);
        }
    }
    Ok(lines)
}

/// `schema-status`: how the database compares with the migrations of this binary.
///
/// # Errors
/// The database cannot be read.
pub async fn schema_status(cfg: &Config) -> anyhow::Result<&'static str> {
    let pool = connect(cfg).await?;
    let status = ro_db::schema_versions_match(&pool).await;
    pool.close().await;
    Ok(status_word(status?))
}

/// `firewall`: the nftables rules for the rows of `cfg.server_id`.
///
/// # Errors
/// Rows the server would not boot with, or that are no public setup.
pub async fn firewall(cfg: &Config, options: &FirewallOptions) -> anyhow::Result<String> {
    let pool = connect(cfg).await?;
    let network = load_network(cfg, &pool).await;
    pool.close().await;
    let limits = cfg.limits.clone().unwrap_or_default();
    let endpoints = cfg.zone_endpoint_limits.unwrap_or_default();
    let per_source = PerSource {
        players: limits.players_per_address.get(),
        datagrams_per_player: endpoints.udp_inbound.packets_per_s.get(),
    };
    Ok(ruleset(&public_sockets(&network?)?, options, per_source)?)
}
