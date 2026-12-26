//! Loading the area skill rule (`content.map_region_skill_rule`) with its regions
//! (`content.map_region`, the `Position` curve of `content.map_region_point`).

use std::collections::BTreeMap;

use glam::Vec3;
use sqlx::PgConnection;

use super::{coordinate, invalid_text, vector};
use crate::ContentError;
use crate::magic::MagicId;
use crate::npc::Rotation;
use crate::skill_area::{SkillArea, SkillAreaRegion, SkillAreaTable, SkillRuleList, class_of_list};

const RULE: &str = "map_region_skill_rule";

/// The rules of one area: (list, class) → skills in list order.
type AreaRules = BTreeMap<(SkillRuleList, u8), Vec<MagicId>>;

/// Every special skill area that holds a rule, with its region.
pub(super) async fn read_skill_areas(
    conn: &mut PgConnection,
) -> Result<SkillAreaTable, ContentError> {
    let mut rules: BTreeMap<(String, String), AreaRules> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT level_path, actor_name, rule_list, class_list, magic_id \
         FROM content.map_region_skill_rule \
         ORDER BY level_path, actor_name, rule_list, class_list, list_index"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let list = SkillRuleList::parse(&r.rule_list)
            .ok_or_else(|| invalid_text(RULE, "rule_list", &r.rule_list))?;
        let class = class_of_list(&r.class_list)
            .ok_or_else(|| invalid_text(RULE, "class_list", &r.class_list))?;
        rules
            .entry((r.level_path, r.actor_name))
            .or_default()
            .entry((list, u8::from(class)))
            .or_default()
            .push(MagicId(r.magic_id));
    }
    if rules.is_empty() {
        return Ok(SkillAreaTable::default());
    }
    let mut outlines: BTreeMap<(String, String), Vec<Vec3>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT p.level_path, p.actor_name, p.value_x, p.value_y, p.value_z \
         FROM content.map_region_point p \
         JOIN (SELECT DISTINCT level_path, actor_name FROM content.map_region_skill_rule) r \
         USING (level_path, actor_name) WHERE p.curve = 'Position' \
         ORDER BY p.level_path, p.actor_name, p.point_index"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        outlines
            .entry((r.level_path, r.actor_name))
            .or_default()
            .push(vector(r.value_x, r.value_y, r.value_z));
    }
    let mut areas = Vec::with_capacity(rules.len());
    for r in sqlx::query!(
        "SELECT g.level_path, g.actor_name, g.location_x, g.location_y, g.location_z, \
         g.rotation_pitch, g.rotation_yaw, g.rotation_roll, g.scale_x, g.scale_y, g.scale_z \
         FROM content.map_region g \
         JOIN (SELECT DISTINCT level_path, actor_name FROM content.map_region_skill_rule) r \
         USING (level_path, actor_name) ORDER BY g.level_path, g.actor_name"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let key = (r.level_path, r.actor_name);
        // The foreign key to map_region guarantees the region of every rule.
        let Some(area_rules) = rules.remove(&key) else {
            continue;
        };
        let region = SkillAreaRegion {
            location_cm: vector(r.location_x, r.location_y, r.location_z),
            rotation: Rotation {
                pitch_deg: coordinate(r.rotation_pitch),
                yaw_deg: coordinate(r.rotation_yaw),
                roll_deg: coordinate(r.rotation_roll),
            },
            scale: vector(r.scale_x, r.scale_y, r.scale_z),
            outline_cm: outlines.remove(&key).unwrap_or_default(),
        };
        let place = format!("{} of {}", key.1, key.0);
        let area = SkillArea::new(key.0, key.1, region, area_rules).map_err(|problem| {
            invalid_text("map_region", "actor_name", &format!("{place}: {problem}"))
        })?;
        areas.push(area);
    }
    Ok(SkillAreaTable::new(areas))
}
