//! Loading `content.npc_swing_skill` (Phase 4 Task 38c): the switched-on rows.

use ro_util::NpcId;
use sqlx::PgConnection;

use super::invalid_text;
use crate::magic::MagicId;
use crate::swing_skill::{SwingSkill, SwingSkillTable};
use crate::{ContentError, InvalidValue};

const TABLE: &str = "npc_swing_skill";

/// The skills of the monsters' swings. A monster whose chances exceed every swing stops the boot.
pub(super) async fn read_swing_skills(
    conn: &mut PgConnection,
) -> Result<SwingSkillTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT npc_id, magic_id, chance_percent FROM content.npc_swing_skill \
         WHERE is_enabled ORDER BY npc_id, magic_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut skills = Vec::with_capacity(rows.len());
    for r in rows {
        let chance_percent =
            u32::try_from(r.chance_percent).map_err(|_| ContentError::InvalidValue {
                table: TABLE,
                column: "chance_percent",
                value: InvalidValue::Number(i64::from(r.chance_percent)),
            })?;
        skills.push((
            NpcId(r.npc_id),
            SwingSkill {
                magic: MagicId(r.magic_id),
                chance_percent,
            },
        ));
    }
    let table = SwingSkillTable::new(skills);
    if let Some(npc) = table.overfull() {
        return Err(invalid_text(
            TABLE,
            "chance_percent",
            &format!("npc {}: above 100 together", npc.0),
        ));
    }
    Ok(table)
}
