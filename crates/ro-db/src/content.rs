//! Read access to the imported content's identity.

use std::collections::HashSet;

use sqlx::PgPool;

use crate::DbError;

/// `content.build_info.client_build`: the client build the content was imported for, or `None`
/// while nothing has been imported (the table has no row). Fails if the schema is not migrated.
pub async fn content_build(pool: &PgPool) -> Result<Option<String>, DbError> {
    Ok(
        sqlx::query_scalar!("SELECT client_build FROM content.build_info WHERE id = 1")
            .fetch_optional(pool)
            .await?,
    )
}

/// The tables `ro-import import` fills, in name order: every mapping of kind `imported` in
/// `docs/data/mapping/` (compared by `ro-import::check_mappings`). The server asks
/// [`stale_imports`] at its boot whether each one was imported.
///
/// A migration that creates an imported table or gives one a column makes an older import
/// incomplete. It deletes the table's row of `content.import_meta`, so that the server asks for a
/// new import instead of running on empty or default values.
pub const IMPORTED_TABLES: &[&str] = &[
    "content.awake_level",
    "content.awake_level_bonus",
    "content.awake_level_required_item",
    "content.bonus_clamp_limit",
    "content.bonus_max_limit",
    "content.clan_cape",
    "content.class_coefficient",
    "content.class_reduce",
    "content.class_start",
    "content.costume_rune",
    "content.crafting_recipe",
    "content.crafting_recipe_input",
    "content.crafting_recipe_list",
    "content.crafting_recipe_profession",
    "content.crafting_recipe_reward",
    "content.deathmatch_character_data",
    "content.dismantle_rule",
    "content.dismantle_rule_reward",
    "content.dungeon",
    "content.dungeon_difficulty",
    "content.dungeon_displayed_drop",
    "content.dungeon_feature",
    "content.dungeon_quest",
    "content.event_calendar",
    "content.event_calendar_reward",
    "content.event_default_skill",
    "content.exchange_pool_item",
    "content.exchange_reward_info",
    "content.fish",
    "content.fishing_rod",
    "content.gathering_class_bonus",
    "content.gathering_equipment",
    "content.gathering_object",
    "content.gathering_tool",
    "content.gathering_tool_bonus",
    "content.item",
    "content.item_base",
    "content.item_change",
    "content.item_cross_exchange",
    "content.item_cross_exchange_item",
    "content.item_recovery",
    "content.item_rune_gear_score",
    "content.item_set",
    "content.item_set_extra",
    "content.level_exp",
    "content.magic",
    "content.magic_flying_effect",
    "content.magic_trigger",
    "content.magic_type_1",
    "content.magic_type_18",
    "content.magic_type_2",
    "content.magic_type_3",
    "content.magic_type_4",
    "content.magic_type_5",
    "content.magic_type_6",
    "content.magic_type_7",
    "content.magic_type_8",
    "content.magic_type_9",
    "content.map",
    "content.map_anvil",
    "content.map_fishing_area",
    "content.map_fishing_area_fish",
    "content.map_fishing_area_rod",
    "content.map_fishing_area_spline_point",
    "content.map_gate",
    "content.map_gate_destination",
    "content.map_gathering_node",
    "content.map_gathering_node_drop",
    "content.map_gathering_node_tool",
    "content.map_gathering_point",
    "content.map_gathering_spawner",
    "content.map_level_setting",
    "content.map_npc_presentation",
    "content.map_poi",
    "content.map_region",
    "content.map_region_point",
    "content.map_region_skill_rule",
    "content.map_replicated_actor",
    "content.map_start_point",
    "content.monster_drop_info",
    "content.monster_drop_pool_item",
    "content.morph_random_limit",
    "content.morph_slider_limit",
    "content.mount",
    "content.npc_agree_mode",
    "content.npc_agree_spawn",
    "content.npc_ai_behavior",
    "content.npc_ai_setting",
    "content.npc_ai_trigger",
    "content.npc_shop_item",
    "content.npc_template",
    "content.npc_template_variant",
    "content.pet",
    "content.premium_exp",
    "content.premium_type",
    "content.profession",
    "content.profession_level",
    "content.quest",
    "content.quest_bring_task",
    "content.quest_bring_task_slot",
    "content.quest_kill_task",
    "content.quest_kill_task_slot",
    "content.quest_registration",
    "content.quest_required_equipment",
    "content.quest_required_premium",
    "content.quest_required_zone",
    "content.quest_reward_item",
    "content.race_appearance_option",
    "content.race_tattoo_option",
    "content.rank_reward",
    "content.rewindable_upgrade",
    "content.rewindable_upgrade_material",
    "content.rune_stone",
    "content.rune_stone_type",
    "content.skill_actor",
    "content.skill_quest",
    "content.skill_quest_cost_item",
    "content.skill_tree_page",
    "content.skill_tree_page_skill",
    "content.specific_title_bonus",
    "content.specific_title_bonus_effect",
    "content.teleport_gate",
    "content.trigger_skill_pool",
    "content.trigger_skill_pool_skill",
    "content.upgrade_external_booster",
];

/// The tables of [`IMPORTED_TABLES`] that hold no import of `build` made from `source`, the stamp of
/// its snapshot and mapping ([`crate::content_stamp`]): never imported, imported from another build
/// or from another snapshot or mapping of the same build, or marked by a migration.
pub async fn stale_imports(
    pool: &PgPool,
    build: &str,
    source: &str,
) -> Result<Vec<&'static str>, DbError> {
    let rows = sqlx::query!(
        "SELECT table_name, client_build, source_sha256 FROM content.import_meta ORDER BY table_name"
    )
    .fetch_all(pool)
    .await?;
    let imported: HashSet<String> = rows
        .into_iter()
        .filter(|row| row.client_build == build && row.source_sha256 == source)
        .map(|row| row.table_name)
        .collect();
    Ok(IMPORTED_TABLES
        .iter()
        .copied()
        .filter(|table| !imported.contains(*table))
        .collect())
}
