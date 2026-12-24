//! Loading the upgrade anvils (`content.map_anvil`, Phase 4 Task 26).

use sqlx::PgConnection;

use super::vector;
use crate::ContentError;
use crate::anvil::{Anvil, AnvilTable};

/// `content.map_anvil`, every level.
pub(super) async fn read_anvils(conn: &mut PgConnection) -> Result<AnvilTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT level_path, actor_name, location_x, location_y, location_z, cell FROM content.map_anvil \
         ORDER BY level_path COLLATE \"C\", actor_name COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(AnvilTable::new(rows.into_iter().map(|r| {
        (
            r.level_path,
            Anvil {
                actor_name: r.actor_name,
                location_cm: vector(r.location_x, r.location_y, r.location_z),
                cell: r.cell,
            },
        )
    })))
}
