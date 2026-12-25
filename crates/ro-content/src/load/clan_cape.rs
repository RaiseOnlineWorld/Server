//! Loading the capes of the clans (`content.clan_cape`, Phase 6 Task 13).

use sqlx::PgConnection;

use super::enum_value;
use crate::ContentError;
use crate::clan_cape::{ClanCape, ClanCapeTable};

pub(super) async fn read_clan_capes(
    conn: &mut PgConnection,
) -> Result<ClanCapeTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT cape_id, required_grade, price, pay_type FROM content.clan_cape ORDER BY cape_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let capes: Result<Vec<_>, ContentError> = rows
        .into_iter()
        .map(|r| {
            let cape = ClanCape {
                required_grade: r.required_grade,
                price: r.price,
                pay_type: enum_value("clan_cape", "pay_type", r.pay_type)?,
            };
            Ok((r.cape_id, cape))
        })
        .collect();
    Ok(ClanCapeTable::new(capes?))
}
