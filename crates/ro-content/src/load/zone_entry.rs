//! Loading the closed zones (`content.zone_entry_closed`, Phase 5 Task 5b).

use ro_util::ZoneId;
use sqlx::PgConnection;

use crate::ContentError;
use crate::zone::ClosedZone;

/// The rows of `content.zone_entry_closed`, in zone order. The foreign key to `content.zone_definition`
/// guarantees that each names a zone the table has.
pub(super) async fn read_closed_zones(
    conn: &mut PgConnection,
) -> Result<Vec<ClosedZone>, ContentError> {
    let rows =
        sqlx::query!("SELECT zone_id, opened_by FROM content.zone_entry_closed ORDER BY zone_id")
            .fetch_all(&mut *conn)
            .await?;
    Ok(rows
        .into_iter()
        .map(|r| ClosedZone {
            zone_id: ZoneId(r.zone_id),
            opened_by: r.opened_by,
        })
        .collect())
}
