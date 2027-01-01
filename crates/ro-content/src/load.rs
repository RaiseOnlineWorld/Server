//! Loading the content from the database: every table in one read-only `REPEATABLE READ` transaction,
//! so a concurrent import is either seen whole or not at all. Fixed-text SQL through `query!` (K81).

use glam::Vec3;
use ro_db::PgPool;
use ro_util::ClientBuild;
use sqlx::{PgConnection, Postgres, Transaction};

use crate::character::{ClassTable, LinearColor};
use crate::character_new::check_start_templates;
use crate::drop::check_references;
use crate::overrides::{ApplyReport, OverrideLayer};
use crate::shop::check_sell_back;
use crate::zone::ZoneTable;
use crate::{Content, ContentError, InvalidValue, ValueStatus};

mod ai;
mod anvil;
mod awake;
mod bingo;
mod cash_shop;
mod character;
mod clan_building;
mod clan_cape;
mod collection_race;
mod deathmatch;
mod drops;
mod edits;
mod event;
mod fishing;
mod gathering;
mod gear;
mod item_service;
mod items;
mod king_title;
mod level_rule;
mod lucky_draw;
mod magic;
mod magic_correction;
mod mechanic;
mod npc;
mod npc_stat;
mod premium;
mod profession;
mod quest;
mod quest_area;
mod rank_reward;
mod rune;
mod sign_in;
mod skill_area;
mod spawn;
mod spin_board;
mod swing_skill;
mod teleport_block;
mod upgrade;
mod world;
mod zone_entry;

use character::{read_appearance, read_classes, read_levels, read_start_templates};
use drops::{read_chests, read_drop_limits, read_drops};
use items::{read_items, read_mounts, read_pets, read_shops};
use npc::read_npcs;
use premium::read_premiums;
use world::{read_channel_rules, read_gates, read_zones};

/// Loads all content in one `REPEATABLE READ`, read-only transaction. Fails if nothing was imported,
/// if a value lies outside its enum or status set, if a class start names a zone that
/// `content.zone_definition` does not hold, or if a start-template row breaks a rule of its table
/// document (K101). The values GMs edited lie over the imported ones; one that breaks a rule is set aside
/// and named in [`Content::edits`], and never fails the load.
pub async fn load_content(pool: &PgPool) -> Result<Content, ContentError> {
    let mut tx: Transaction<'_, Postgres> = pool.begin().await?;
    // runtime: transaction control (K81)
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let content = edits::read_with_edits(&mut tx).await?;
    tx.commit().await?;
    Ok(content)
}

/// [`load_content`] inside a transaction the caller has open, with everything that transaction wrote and
/// has not committed: a GM's edit is written, loaded as at a start, and committed only if that load
/// succeeds and [`Content::edits`] sets nothing aside (Phase 8 Task 22c, [`crate::overrides`]). The transaction is neither ended nor made read-only.
///
/// # Errors
/// As [`load_content`]; [`ContentError::Isolation`] for a transaction below `REPEATABLE READ`. After a
/// database error the transaction can only be rolled back.
pub async fn load_content_in(conn: &mut PgConnection) -> Result<Content, ContentError> {
    // runtime: a setting of the session (K81)
    let isolation: String = sqlx::query_scalar("SHOW transaction_isolation")
        .fetch_one(&mut *conn)
        .await?;
    if !matches!(isolation.as_str(), "repeatable read" | "serializable") {
        return Err(ContentError::Isolation(isolation));
    }
    edits::read_with_edits(conn).await
}

/// The Collection Race Plus scenarios alone, as [`load_content`] reads them (K391 (1)): for a check of the seven
/// tables without the rest of the content.
///
/// # Errors
/// [`ContentError`] of the database.
pub async fn load_collection_races(
    pool: &PgPool,
) -> Result<crate::collection_race::ScenarioTable, ContentError> {
    let mut conn = pool.acquire().await?;
    collection_race::read_collection_races(&mut conn).await
}

fn is_database_fault(error: &ContentError) -> bool {
    error.is_of_the_database()
}

/// One pass over every table, with the edits of `layer` over the rows.
async fn read_over(
    conn: &mut PgConnection,
    layer: &mut OverrideLayer<'_>,
) -> Result<Content, ContentError> {
    let build = read_build(conn).await?;
    let zones = read_zones(conn)
        .await?
        .with_closed(zone_entry::read_closed_zones(conn).await?);
    let gates = read_gates(conn, &zones).await?;
    let premiums = read_premiums(conn).await?;
    let (magic, magic_triggers, skill_tree) = magic::read_magic(conn, layer).await?;
    let items = read_items(conn, layer).await?;
    let upgrades = upgrade::read_upgrades(conn, &items).await?;
    let npcs = read_npcs(conn).await?;
    let quests = quest::read_quests(conn, &items, &npcs).await?;
    let events = event::read_events(conn, &items, &zones).await?;
    let sign_ins = sign_in::read_sign_ins(conn, &items).await?;
    let bingo = bingo::read_bingo(conn, &items).await?;
    let lucky_draws = lucky_draw::read_lucky_draws(conn, &items).await?;
    let spin_board = spin_board::read_spin_board(conn, &items).await?;
    let deathmatch = deathmatch::read_deathmatch(conn, &items).await?;
    let (mechanics, event_settings) = mechanic::read_mechanics(conn).await?;
    let mut content = Content {
        classes: read_classes(conn).await?,
        levels: read_levels(conn).await?,
        awake: awake::read_awake(conn).await?,
        zones,
        channel_rules: read_channel_rules(conn).await?,
        gates,
        level_rules: level_rule::read_level_rules(conn).await?,
        npcs,
        items,
        item_services: item_service::read_item_services(conn).await?,
        professions: profession::read_professions(conn).await?,
        fishing: fishing::read_fishing(conn).await?,
        gathering: gathering::read_gathering(conn).await?,
        shops: read_shops(conn, premiums.highest_sell_percent(), layer).await?,
        drops: read_drops(conn).await?,
        drop_limits: read_drop_limits(conn).await?,
        chests: read_chests(conn).await?,
        appearance: read_appearance(conn).await?,
        start_templates: read_start_templates(conn).await?,
        mounts: read_mounts(conn).await?,
        pets: read_pets(conn).await?,
        premiums,
        magic,
        magic_triggers,
        trigger_pools: magic::read_trigger_pools(conn).await?,
        skill_tree,
        npc_stats: npc_stat::read_npc_stats(conn, layer).await?,
        swing_skills: swing_skill::read_swing_skills(conn).await?,
        spawns: spawn::read_spawns(conn).await?,
        ai: ai::read_ai_profiles(conn).await?,
        mechanics,
        event_settings,
        class_reduce: mechanic::read_class_reduce(conn).await?,
        bonus_limits: mechanic::read_bonus_limits(conn).await?,
        set_bonuses: gear::read_set_bonuses(conn, layer).await?,
        rune_scores: gear::read_rune_scores(conn).await?,
        runes: rune::read_runes(conn).await?,
        title_bonuses: gear::read_title_bonuses(conn).await?,
        king_titles: king_title::read_king_titles(conn).await?,
        rank_rewards: rank_reward::read_rank_rewards(conn).await?,
        collection_races: collection_race::read_collection_races(conn).await?,
        upgrades,
        anvils: anvil::read_anvils(conn).await?,
        cash_shop: cash_shop::read_cash_shop(conn).await?,
        skill_areas: skill_area::read_skill_areas(conn).await?,
        quests,
        events,
        dungeons: event::read_dungeons(conn).await?,
        sign_ins,
        bingo,
        lucky_draws,
        spin_board,
        deathmatch,
        quest_areas: quest_area::read_quest_areas(conn).await?,
        teleport_blocks: teleport_block::read_teleport_blocks(conn).await?,
        clan_buildings: clan_building::read_clan_buildings(conn).await?,
        clan_capes: clan_cape::read_clan_capes(conn).await?,
        build,
        // The grids are files, not tables: the server's boot reads them (Phase 4 Task 4b).
        ground: crate::GroundGrids::new(),
        edits: ApplyReport::default(),
        client_rows: Vec::new(),
    };
    let quest_items = gathered_quest_items(&content);
    content.gathering.set_quest_items(quest_items);
    check_start_zones(&content.classes, &content.zones)?;
    check_start_templates(&content.classes, &content.items, &content.start_templates)?;
    check_sell_back(&content.shops, &content.items)?;
    check_references(
        &content.items,
        &content.zones,
        &content.drops,
        &content.drop_limits,
        &content.chests,
    )?;
    Ok(content)
}

/// The items the quests' bring tasks ask for that no crafting recipe takes and no NPC shop sells: a gathering
/// turn gives them by a chance (K298 (2), [`crate::gathering::quest_only_items`]).
fn gathered_quest_items(content: &Content) -> std::collections::BTreeSet<ro_util::ItemId> {
    let asked = content
        .quests
        .iter()
        .flat_map(|quest| quest.tasks.bring_tasks().iter().map(|task| task.item));
    let materials = content
        .professions
        .recipes()
        .flat_map(|recipe| recipe.inputs.iter().map(|input| input.item));
    let sold = content.shops.lists().flat_map(|list| list.items());
    crate::gathering::quest_only_items(asked, materials.chain(sold))
}

/// `class_start.zone_id -> zone_definition` is not a foreign key (an imported table must not depend on
/// a server-owned one); class_start.md section 3 makes the loader check it.
pub(crate) fn check_start_zones(
    classes: &ClassTable,
    zones: &ZoneTable,
) -> Result<(), ContentError> {
    for start in classes.starts() {
        if zones.definition(start.zone_id).is_none() {
            return Err(ContentError::UnknownStartZone {
                race: i32::from(u8::from(start.race)),
                zone_id: start.zone_id.0,
            });
        }
    }
    Ok(())
}

/// A stored double coordinate as the server's f32 (spec 6.4: f32 inside the server, ~0.06 uu precision
/// at 10 km; f64 only at the wire conversion). Rounds to the nearest f32.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the narrowing to f32 is the intended precision of server coordinates (spec 6.4)"
)]
fn coordinate(value: f64) -> f32 {
    value as f32
}

fn vector(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(coordinate(x), coordinate(y), coordinate(z))
}

/// The four channels of a stored colour: all present (a skin colour) or all null (an asset option).
fn linear_color(
    red: Option<f32>,
    green: Option<f32>,
    blue: Option<f32>,
    alpha: Option<f32>,
) -> Result<Option<LinearColor>, ContentError> {
    match (red, green, blue, alpha) {
        (Some(red), Some(green), Some(blue), Some(alpha)) => Ok(Some(LinearColor {
            red,
            green,
            blue,
            alpha,
        })),
        (None, None, None, None) => Ok(None),
        _ => Err(ContentError::InvalidValue {
            table: "race_appearance_option",
            column: "color_red",
            value: InvalidValue::Text("a colour with some channels null".to_owned()),
        }),
    }
}

/// Converts a stored number to a catalog enum (`#[repr(u8)]`, `TryFrom<u8>`).
fn enum_value<E: TryFrom<u8>>(
    table: &'static str,
    column: &'static str,
    value: impl Into<i64>,
) -> Result<E, ContentError> {
    let value: i64 = value.into();
    u8::try_from(value)
        .ok()
        .and_then(|byte| E::try_from(byte).ok())
        .ok_or(ContentError::InvalidValue {
            table,
            column,
            value: InvalidValue::Number(value),
        })
}

fn status(
    table: &'static str,
    column: &'static str,
    text: &str,
) -> Result<ValueStatus, ContentError> {
    ValueStatus::parse(text).ok_or_else(|| invalid_text(table, column, text))
}

fn invalid_text(table: &'static str, column: &'static str, text: &str) -> ContentError {
    ContentError::InvalidValue {
        table,
        column,
        value: InvalidValue::Text(text.to_owned()),
    }
}

/// A stored count or amount as `u32`; a negative number is refused.
fn unsigned(
    table: &'static str,
    column: &'static str,
    value: impl Into<i64>,
) -> Result<u32, ContentError> {
    let value: i64 = value.into();
    u32::try_from(value).map_err(|_| ContentError::InvalidValue {
        table,
        column,
        value: InvalidValue::Number(value),
    })
}

async fn read_build(conn: &mut PgConnection) -> Result<ClientBuild, ContentError> {
    let build = sqlx::query_scalar!("SELECT client_build FROM content.build_info WHERE id = 1")
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(ContentError::NotImported)?;
    Ok(ClientBuild::new(&build)?)
}

#[cfg(test)]
mod tests;
