//! Loading the titles a king gives (Phase 7 Task 26, [`crate::king_title`]).

use sqlx::PgConnection;

use super::enum_value;
use super::gear::read_bonus_clamps;
use crate::ContentError;
use crate::king_title::{KingTitleRow, KingTitleTable};
use crate::title_bonus::TitleBonus;

/// Every title with its bonuses.
pub(super) async fn read_king_titles(
    conn: &mut PgConnection,
) -> Result<KingTitleTable, ContentError> {
    let titles: Vec<KingTitleRow> = sqlx::query!(
        "SELECT title_id, title_name, required_class, required_gender \
         FROM content.king_title ORDER BY title_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| KingTitleRow {
        title: r.title_id,
        name: r.title_name,
        required_class: r.required_class,
        required_gender: r.required_gender,
    })
    .collect();
    let rows = sqlx::query!(
        "SELECT title_id, bonus_type, value, is_percent \
         FROM content.king_title_bonus ORDER BY title_id, bonus_type"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut bonuses = Vec::with_capacity(rows.len());
    for r in rows {
        bonuses.push((
            r.title_id,
            TitleBonus {
                kind: enum_value("king_title_bonus", "bonus_type", r.bonus_type)?,
                value: r.value,
                is_percent: r.is_percent,
            },
        ));
    }
    let clamps = read_bonus_clamps(conn).await?;
    KingTitleTable::new(titles, bonuses, clamps)
        .map_err(|(title, problem)| ContentError::KingTitle { title, problem })
}
