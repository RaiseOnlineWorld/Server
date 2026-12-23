//! Loading the character tables: the classes and their starts, the levels, the appearance options and
//! the start templates (K101).

use ro_util::{Exp, ItemId, ZoneId};
use sqlx::PgConnection;

use super::{enum_value, invalid_text, linear_color, status, vector};
use crate::ContentError;
use crate::character::{
    AppearanceList, AppearanceOption, AppearanceTable, AwakeLevel, ClassCoefficient, ClassStart,
    ClassTable, LevelTable, MorphLimit, TattooOption,
};
use crate::character_new::{
    CharacterNewItem, CharacterNewShortcut, CharacterNewValue, StartTemplateProblem,
    StartTemplateTable,
};

pub(super) async fn read_classes(conn: &mut PgConnection) -> Result<ClassTable, ContentError> {
    const TABLE: &str = "class_start";
    let rows = sqlx::query!(
        "SELECT race, nation, character_class, class, strength, stamina, dexterity, intelligence, \
         charisma, stat_points, stat_status, maximum_health, maximum_mana, vital_status, zone_id, \
         position_x, position_y, position_z, rotation_yaw, random_radius \
         FROM content.class_start ORDER BY race"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut starts = Vec::with_capacity(rows.len());
    for r in rows {
        starts.push(ClassStart {
            race: enum_value(TABLE, "race", r.race)?,
            nation: enum_value(TABLE, "nation", r.nation)?,
            character_class: enum_value(TABLE, "character_class", r.character_class)?,
            class: enum_value(TABLE, "class", r.class)?,
            strength: r.strength,
            stamina: r.stamina,
            dexterity: r.dexterity,
            intelligence: r.intelligence,
            charisma: r.charisma,
            stat_points: r.stat_points,
            stat_status: status(TABLE, "stat_status", &r.stat_status)?,
            maximum_health: r.maximum_health,
            maximum_mana: r.maximum_mana,
            vital_status: status(TABLE, "vital_status", &r.vital_status)?,
            zone_id: ZoneId(r.zone_id),
            location_cm: vector(r.position_x, r.position_y, r.position_z),
            rotation_yaw_deg: r.rotation_yaw,
            random_radius_cm: r.random_radius,
        });
    }
    let coefficients = sqlx::query!(
        "SELECT class, short_sword, sword, axe, club, spear, pole, staff, bow, jamadar, health_factor, \
         intelligence_mana_factor, stamina_mana_factor, defense_factor, hit_rate, evasion_rate \
         FROM content.class_coefficient ORDER BY class"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| ClassCoefficient {
        class_code: r.class,
        short_sword: r.short_sword,
        sword: r.sword,
        axe: r.axe,
        club: r.club,
        spear: r.spear,
        pole: r.pole,
        staff: r.staff,
        bow: r.bow,
        jamadar: r.jamadar,
        health_factor: r.health_factor,
        intelligence_mana_factor: r.intelligence_mana_factor,
        stamina_mana_factor: r.stamina_mana_factor,
        defense_factor: r.defense_factor,
        hit_rate: r.hit_rate,
        evasion_rate: r.evasion_rate,
    })
    .collect();
    Ok(ClassTable::new(starts, coefficients))
}

pub(super) async fn read_levels(conn: &mut PgConnection) -> Result<LevelTable, ContentError> {
    let rows =
        sqlx::query!("SELECT level, maximum_experience FROM content.level_exp ORDER BY level")
            .fetch_all(&mut *conn)
            .await?;
    // `InitMaxExpValue` reads the awake row of an awake level at the highest level (Task 26, the
    // death loss of K142; `formulas-progression-loot.md` §1.4).
    let awake = sqlx::query!(
        "SELECT awake_level, main_character_level, need_maximum_experience          FROM content.awake_level ORDER BY awake_level"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(LevelTable::new(
        rows.into_iter()
            .map(|r| (r.level, Exp(r.maximum_experience))),
    )
    .with_awake(awake.into_iter().map(|r| {
        (
            r.awake_level,
            AwakeLevel {
                main_character_level: r.main_character_level,
                need_maximum_experience: Exp(r.need_maximum_experience),
            },
        )
    })))
}

pub(super) async fn read_appearance(
    conn: &mut PgConnection,
) -> Result<AppearanceTable, ContentError> {
    const OPTION: &str = "race_appearance_option";
    let rows = sqlx::query!(
        "SELECT race, option_list, position, color_red, color_green, color_blue, color_alpha, \
         asset_path FROM content.race_appearance_option ORDER BY race, option_list, position"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut options = Vec::with_capacity(rows.len());
    for r in rows {
        let color = linear_color(r.color_red, r.color_green, r.color_blue, r.color_alpha)?;
        options.push((
            enum_value(OPTION, "race", r.race)?,
            AppearanceList::parse(&r.option_list)
                .ok_or_else(|| invalid_text(OPTION, "option_list", &r.option_list))?,
            AppearanceOption {
                position: r.position,
                color,
                asset_path: r.asset_path,
            },
        ));
    }

    let rows = sqlx::query!(
        "SELECT race, position, base_color_image FROM content.race_tattoo_option \
         ORDER BY race, position"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut tattoos = Vec::with_capacity(rows.len());
    for r in rows {
        tattoos.push((
            enum_value("race_tattoo_option", "race", r.race)?,
            TattooOption {
                position: r.position,
                base_color_image: r.base_color_image,
            },
        ));
    }

    let rows = sqlx::query!(
        "SELECT morph_table, morph_key, morph_index, minimum_value, maximum_value, default_value \
         FROM content.morph_slider_limit ORDER BY morph_table, morph_index, morph_key"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut morph_limits = Vec::with_capacity(rows.len());
    for r in rows {
        morph_limits.push((
            r.morph_table,
            MorphLimit {
                morph_key: r.morph_key,
                morph_index: enum_value("morph_slider_limit", "morph_index", r.morph_index)?,
                minimum_value: r.minimum_value,
                maximum_value: r.maximum_value,
                default_value: r.default_value,
            },
        ));
    }
    let rows = sqlx::query!(
        "SELECT morph_table, morph_key, morph_index, minimum_value, maximum_value, default_value \
         FROM content.morph_random_limit ORDER BY morph_table, morph_index, morph_key"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut creator_values = Vec::with_capacity(rows.len());
    for r in rows {
        creator_values.push((
            r.morph_table,
            MorphLimit {
                morph_key: r.morph_key,
                morph_index: enum_value("morph_random_limit", "morph_index", r.morph_index)?,
                minimum_value: r.minimum_value,
                maximum_value: r.maximum_value,
                default_value: r.default_value,
            },
        ));
    }
    Ok(AppearanceTable::new(
        options,
        tattoos,
        morph_limits,
        creator_values,
    ))
}

/// The start template (`content.character_new_*`). The magic of a shortcut is checked here, in the
/// query: `Content` holds no magic table (character_new_skillbar.md section 3).
pub(super) async fn read_start_templates(
    conn: &mut PgConnection,
) -> Result<StartTemplateTable, ContentError> {
    const VALUE: &str = "character_new_value";
    let rows = sqlx::query!(
        "SELECT nation, character_class, gold, bank_money, loyalty, loyalty_monthly, action_points, \
         premium_type, premium_hours, clan_id \
         FROM content.character_new_value ORDER BY nation, character_class"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut values = Vec::with_capacity(rows.len());
    for r in rows {
        values.push(CharacterNewValue {
            nation: enum_value(VALUE, "nation", r.nation)?,
            character_class: enum_value(VALUE, "character_class", r.character_class)?,
            gold: r.gold,
            bank_money: r.bank_money,
            loyalty: r.loyalty,
            loyalty_monthly: r.loyalty_monthly,
            action_points: r.action_points,
            premium_type: enum_value(VALUE, "premium_type", r.premium_type)?,
            premium_hours: r.premium_hours,
            clan_id: r.clan_id,
        });
    }

    const ITEM: &str = "character_new_item";
    let rows = sqlx::query!(
        "SELECT nation, character_class, container, slot_number, item_id, amount, duration, \
         item_flag, expiration_hours \
         FROM content.character_new_item ORDER BY nation, character_class, container, slot_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        items.push(CharacterNewItem {
            nation: enum_value(ITEM, "nation", r.nation)?,
            character_class: enum_value(ITEM, "character_class", r.character_class)?,
            container: enum_value(ITEM, "container", r.container)?,
            slot_number: r.slot_number,
            item_id: ItemId(r.item_id),
            amount: r.amount,
            duration: r.duration,
            item_flag: enum_value(ITEM, "item_flag", r.item_flag)?,
            expiration_hours: r.expiration_hours,
        });
    }

    const SKILLBAR: &str = "character_new_skillbar";
    let rows = sqlx::query!(
        r#"SELECT s.nation, s.character_class, s.bar, s.slot, s.magic_id,
               EXISTS (SELECT 1 FROM content.magic m WHERE m.magic_id = s.magic_id) AS "magic_exists!"
           FROM content.character_new_skillbar s
           ORDER BY s.nation, s.character_class, s.bar, s.slot"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut shortcuts = Vec::with_capacity(rows.len());
    for r in rows {
        if !r.magic_exists {
            return Err(ContentError::StartTemplate {
                table: SKILLBAR,
                nation: r.nation,
                character_class: r.character_class,
                problem: StartTemplateProblem::UnknownMagic(r.magic_id),
            });
        }
        shortcuts.push(CharacterNewShortcut {
            nation: enum_value(SKILLBAR, "nation", r.nation)?,
            character_class: enum_value(SKILLBAR, "character_class", r.character_class)?,
            bar: r.bar,
            slot: r.slot,
            magic_id: r.magic_id,
        });
    }
    Ok(StartTemplateTable::new(values, items, shortcuts))
}
