//! The names, texts and users of the skills, read from the imported content. Only what `ro-content` does
//! not load is read here; the skills themselves come from `ro_content::Content`.

use std::collections::{BTreeMap, BTreeSet};

use sqlx::PgPool;

/// A skill's name and text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// `english_name`, in one line.
    pub name: String,
    /// `description`, in one line.
    pub description: String,
}

/// One scripted turn of a monster that names a skill (`npc_agree_mode`).
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// The monster.
    pub npc: i32,
    /// `trigger_info`: 0 time, 1 random time, 2 HP.
    pub trigger: i16,
    /// `health_threshold`.
    pub health_threshold: f32,
    /// `trigger_wait_seconds`.
    pub wait_seconds: f32,
    /// `trigger_radius`, cm.
    pub radius_cm: f32,
}

/// Where a monster stands.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The zone.
    pub zone: i32,
    /// Its name, else the last part of the level's path.
    pub name: String,
    /// The level is the one the zone uses.
    pub is_default_level: bool,
    /// A spawn group of it is switched on.
    pub is_enabled: bool,
}

/// How a player gets an item.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ItemSource {
    /// `web shop`, `NPC shop`, `drop`, `chest`, `crafting`, `gathering`, `quest`, `event`, `start`.
    pub how: String,
    /// The product of the web shop.
    pub product: Option<i32>,
    /// The product is on sale.
    pub on_sale: bool,
}

/// Everything read from the database.
#[derive(Debug, Clone, Default)]
pub struct Source {
    /// The texts by skill.
    pub texts: BTreeMap<i32, Text>,
    /// The items whose `effect1` is a skill: item, name, skill.
    pub effect_items: Vec<(i32, String, i32)>,
    /// How each item is had.
    pub item_sources: BTreeMap<i32, BTreeSet<ItemSource>>,
    /// The turns by skill.
    pub turns: BTreeMap<i32, Vec<Turn>>,
    /// The names of the monsters.
    pub npc_names: BTreeMap<i32, String>,
    /// The places of the monsters.
    pub places: BTreeMap<i32, BTreeSet<Place>>,
    /// The sets by skill: the column and the set's name.
    pub sets: BTreeMap<i32, BTreeSet<(String, String)>>,
    /// The skills a skill-tree page shows.
    pub tree: BTreeSet<i32>,
    /// The skills a quest unlocks.
    pub quests: BTreeSet<i32>,
    /// The events that give a skill.
    pub events: BTreeMap<i32, BTreeSet<String>>,
}

/// One line of a text: a page is a Markdown table.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Source {
    /// Reads the content of `pool`. It writes nothing.
    ///
    /// # Errors
    /// The database's.
    pub async fn read(pool: &PgPool) -> Result<Self, sqlx::Error> {
        let mut out = Self::default();
        for r in sqlx::query!("SELECT magic_id, english_name, description FROM content.magic")
            .fetch_all(pool)
            .await?
        {
            out.texts.insert(
                r.magic_id,
                Text {
                    name: one_line(&r.english_name),
                    description: one_line(&r.description),
                },
            );
        }
        for r in sqlx::query!(
            "SELECT i.item_id, i.name, i.effect1 FROM content.item i \
             JOIN content.magic m ON m.magic_id = i.effect1 ORDER BY i.item_id"
        )
        .fetch_all(pool)
        .await?
        {
            out.effect_items
                .push((r.item_id, one_line(&r.name), r.effect1));
        }
        out.read_item_sources(pool).await?;
        out.read_monsters(pool).await?;
        out.read_sets(pool).await?;
        for r in sqlx::query!("SELECT DISTINCT magic_id FROM content.skill_tree_page_skill")
            .fetch_all(pool)
            .await?
        {
            out.tree.insert(r.magic_id);
        }
        for r in sqlx::query!("SELECT magic_id FROM content.skill_quest")
            .fetch_all(pool)
            .await?
        {
            out.quests.insert(r.magic_id);
        }
        for r in
            sqlx::query!("SELECT DISTINCT magic_id, level_name FROM content.event_default_skill")
                .fetch_all(pool)
                .await?
        {
            out.events
                .entry(r.magic_id)
                .or_default()
                .insert(r.level_name);
        }
        Ok(out)
    }

    async fn read_item_sources(&mut self, pool: &PgPool) -> Result<(), sqlx::Error> {
        for r in sqlx::query!(
            r#"SELECT DISTINCT item_id AS "item_id!", how AS "how!", product, on_sale AS "on_sale!" FROM (
                 SELECT i.item_id, 'web shop' AS how, p.cash_shop_product_id AS product, p.is_on_sale AS on_sale
                   FROM content.cash_shop_product_item i JOIN content.cash_shop_product p USING (cash_shop_product_id)
                 UNION ALL SELECT item_id, 'NPC shop', NULL::integer, false FROM content.npc_shop_item
                 UNION ALL SELECT item_id, 'drop', NULL, false FROM content.monster_drop_slot
                 UNION ALL SELECT item_id, 'drop', NULL, false FROM content.monster_drop_group_item
                 UNION ALL SELECT item_id, 'chest', NULL, false FROM content.exchange_reward
                 UNION ALL SELECT item_id, 'chest', NULL, false FROM content.exchange_reward_group_item
                 UNION ALL SELECT item_or_pool_id, 'chest', NULL, false FROM content.exchange_reward_info
                 UNION ALL SELECT item_id, 'chest', NULL, false FROM content.exchange_pool_item
                 UNION ALL SELECT item_id, 'crafting', NULL, false FROM content.crafting_recipe_reward
                 UNION ALL SELECT item_id, 'gathering', NULL, false FROM content.gathering_item_group
                 UNION ALL SELECT item_id, 'gathering', NULL, false FROM content.map_gathering_node_drop
                 UNION ALL SELECT drop_item_id, 'fishing', NULL, false FROM content.fish
                 UNION ALL SELECT item_id, 'quest', NULL, false FROM content.quest_reward_item
                 UNION ALL SELECT item_id, 'event', NULL, false FROM content.event_calendar_reward
                 UNION ALL SELECT item_id, 'event', NULL, false FROM content.event_completion_reward
                 UNION ALL SELECT item_id, 'event', NULL, false FROM content.rank_reward
                 UNION ALL SELECT item_id, 'start', NULL, false FROM content.character_new_item
               ) sources WHERE item_id IS NOT NULL AND item_id <> 0"#
        )
        .fetch_all(pool)
        .await?
        {
            self.item_sources
                .entry(r.item_id)
                .or_default()
                .insert(ItemSource {
                    how: r.how,
                    product: r.product,
                    on_sale: r.on_sale,
                });
        }
        Ok(())
    }

    async fn read_monsters(&mut self, pool: &PgPool) -> Result<(), sqlx::Error> {
        for r in sqlx::query!(
            "SELECT DISTINCT magic_id, npc_id, trigger_info, health_threshold, trigger_wait_seconds, \
             trigger_radius FROM content.npc_agree_mode WHERE magic_id <> 0 \
             ORDER BY magic_id, npc_id, trigger_info, health_threshold, trigger_wait_seconds, \
             trigger_radius"
        )
        .fetch_all(pool)
        .await?
        {
            self.turns.entry(r.magic_id).or_default().push(Turn {
                npc: r.npc_id,
                trigger: r.trigger_info,
                health_threshold: r.health_threshold,
                wait_seconds: r.trigger_wait_seconds,
                radius_cm: r.trigger_radius,
            });
        }
        for r in sqlx::query!("SELECT npc_id, name FROM content.npc_template")
            .fetch_all(pool)
            .await?
        {
            self.npc_names.insert(r.npc_id, one_line(&r.name));
        }
        for r in sqlx::query!(
            r#"SELECT e.npc_id, z.zone_id, z.is_default, e.level_path, d.zone_name AS "zone_name?",
                      bool_or(g.is_enabled) AS "is_enabled!"
               FROM content.spawn_point_entry e
               JOIN content.spawn_point p USING (level_path, slot_object_name)
               JOIN content.spawn_group g ON g.spawn_group_code = p.spawn_group_code
               JOIN content.zone_map z ON z.level_path = e.level_path
               LEFT JOIN content.zone_definition d ON d.zone_id = z.zone_id
               GROUP BY e.npc_id, z.zone_id, z.is_default, e.level_path, d.zone_name"#
        )
        .fetch_all(pool)
        .await?
        {
            let level = r
                .level_path
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned();
            self.places.entry(r.npc_id).or_default().insert(Place {
                zone: r.zone_id,
                name: r.zone_name.unwrap_or(level),
                is_default_level: r.is_default,
                is_enabled: r.is_enabled,
            });
        }
        Ok(())
    }

    /// The skills the sets name. A value below 1,000,000 is a pool of `trigger_skill_pool_skill`
    /// (`item_set.md`); a `trigger_extras_id` names no skill and no pool (open).
    async fn read_sets(&mut self, pool: &PgPool) -> Result<(), sqlx::Error> {
        let mut pools: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
        for r in
            sqlx::query!("SELECT trigger_pool_id, magic_id FROM content.trigger_skill_pool_skill")
                .fetch_all(pool)
                .await?
        {
            pools.entry(r.trigger_pool_id).or_default().push(r.magic_id);
        }
        for r in sqlx::query!(
            r#"SELECT DISTINCT s.set_name AS "set_name!", v.name AS "name!", v.value AS "value!" FROM (
                 SELECT set_name, use_skill_at_health_10, use_skill_at_health_20,
                        receive_damage_skill_monster, receive_damage_skill_player,
                        cause_damage_skill_monster, cause_damage_skill_player,
                        use_automatic_anti_defense_skill FROM content.item_set
                 UNION ALL
                 SELECT set_name, use_skill_at_health_10, use_skill_at_health_20,
                        receive_damage_skill_monster, receive_damage_skill_player,
                        cause_damage_skill_monster, cause_damage_skill_player,
                        use_automatic_anti_defense_skill FROM content.item_set_extra) s
               CROSS JOIN LATERAL (VALUES
                 ('at 10% HP', s.use_skill_at_health_10), ('at 20% HP', s.use_skill_at_health_20),
                 ('hit by a monster', s.receive_damage_skill_monster),
                 ('hit by a player', s.receive_damage_skill_player),
                 ('hitting a monster', s.cause_damage_skill_monster),
                 ('hitting a player', s.cause_damage_skill_player),
                 ('by itself', s.use_automatic_anti_defense_skill)) AS v (name, value)
               WHERE v.value <> 0"#
        )
        .fetch_all(pool)
        .await?
        {
            let of_pool = pools.get(&r.value).cloned();
            for magic in of_pool.unwrap_or_else(|| vec![r.value]) {
                self.sets
                    .entry(magic)
                    .or_default()
                    .insert((r.name.clone(), one_line(&r.set_name)));
            }
        }
        Ok(())
    }
}
