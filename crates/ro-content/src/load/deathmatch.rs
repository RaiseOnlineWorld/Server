//! Loading the prepared characters of Deathmatch and Snowball War (Phase 7 Task 17,
//! [`crate::deathmatch`]).

use sqlx::PgConnection;

use crate::deathmatch::{DeathmatchRow, DeathmatchTable};
use crate::{ContentError, ItemTable};

/// `content.deathmatch_character_data`.
pub(super) async fn read_deathmatch(
    conn: &mut PgConnection,
    items: &ItemTable,
) -> Result<DeathmatchTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT deathmatch_preset_id, job_id, preset_name, level, awake_level, skill_point_0,
             skill_point_1, skill_point_2, skill_point_3, skill_point_4, skill_point_5, skill_point_6,
             skill_point_7, skill_point_8, skill_point_9, skill_point_10, strength, stamina, dexterity,
             intelligence, charisma, skill_bar_data, inventory_slots, equipment_slots, bag_slots
         FROM content.deathmatch_character_data ORDER BY deathmatch_preset_id, job_id, level"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| DeathmatchRow {
        set: r.deathmatch_preset_id,
        job: r.job_id,
        name: r.preset_name,
        level: r.level,
        awake_level: r.awake_level,
        skill_points: [
            r.skill_point_0,
            r.skill_point_1,
            r.skill_point_2,
            r.skill_point_3,
            r.skill_point_4,
            r.skill_point_5,
            r.skill_point_6,
            r.skill_point_7,
            r.skill_point_8,
            r.skill_point_9,
            r.skill_point_10,
        ],
        strength: r.strength,
        stamina: r.stamina,
        dexterity: r.dexterity,
        intelligence: r.intelligence,
        charisma: r.charisma,
        skill_bar: r.skill_bar_data,
        inventory: r.inventory_slots,
        equipment: r.equipment_slots,
        bags: r.bag_slots,
    })
    .collect();
    DeathmatchTable::new(rows, items)
}
