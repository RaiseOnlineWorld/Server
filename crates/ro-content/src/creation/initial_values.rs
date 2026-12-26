//! The level-1 values of a new character (`docs/phase-1/character-values.md` §3, K98) and the start
//! template (K98 O-2, K101).
//!
//! - Stats, unspent points (10 for every class, K98 O-1), HP and MP/SP: the race's `content.class_start`
//!   row. Where its `vital_status` is guessed (Mage, Priest) HP and MP are computed with the formulas
//!   of class_start.md §1c ([`derived_max_health`], [`derived_max_mana`]), which reproduce the observed
//!   Warrior and Rogue values; current HP and MP equal the maximum (observed, §3c).
//! - Zone and place: the class start's zone, at a random point within its `random_radius` around its
//!   centre (K98 O-3, [`crate::placement::random_point_within`]), facing its yaw, on the ground of the
//!   zone's default level (K306, [`crate::GroundGrids::player_landing`]); a start point without ground
//!   under it in a level with ground data makes the class not creatable (a content gap).
//! - Level 1, experience 0, skill points 0 (§3c).
//! - The start template of the nation and class: gold, loyalty, action points, bank money (the
//!   repository gives it only to the account's first character ever), items and shortcuts. Item
//!   serials are drawn from the injected CSPRNG (K58, R-ARCH-8). The repository logs the gold and the
//!   items in `game.economy_log` as `ServerEconomyReason::NewCharacterGift` (P9-306, K284).

use rand::{CryptoRng, RngExt};
use ro_db::{NewCharacter, ReasonCode, SKILL_POINT_COLUMNS, StartGrant, StartItem, StartShortcut};
use ro_protocol::enums::ServerEconomyReason;
use ro_util::AccountId;

use super::{CreateRejection, CreateRequest, class_start, validate};
use crate::character_new::StartTemplate;
use crate::placement::random_point_within;
use crate::{ClassCoefficient, Content, ItemTable, PlayerClass, ValueStatus};

/// Level of a new character.
const START_LEVEL: i32 = 1;
/// Added to INT in the MP formula (class_start.md §1c: t = INT + 30).
const MANA_INTELLIGENCE_OFFSET: i32 = 30;
/// Divisor of the stat term `floor(stat / 5)` of the HP and MP formulas.
const STAT_DIVISOR: i32 = 5;
/// Constant term of the HP formula and of the INT-based MP formula.
const VITAL_BASE: f64 = 20.0;
/// Level factor of the STA term (HP, SP).
const STAMINA_LEVEL_FACTOR: f64 = 0.1;
/// Level factor of the INT term (MP).
const INTELLIGENCE_LEVEL_FACTOR: f64 = 0.2;

/// `trunc` towards zero into an `i32`; Rust's float cast saturates and maps NaN to 0.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the formulas truncate towards zero (class_start.md §1c); the cast saturates"
)]
fn truncate(value: f64) -> i32 {
    value.trunc() as i32
}

/// Maximum HP without items: trunc(hp·L²·STA + 0.1·L·STA + ⌊STA/5⌋ + 20) (class_start.md §1c, verified
/// on seven captured characters; prototype `docs/account-character-store.md` "Creation" item 4).
pub fn derived_max_health(c: &ClassCoefficient, level: i32, stamina: i32) -> i32 {
    let l = f64::from(level);
    let sta = f64::from(stamina);
    truncate(
        f64::from(c.health_factor) * l * l * sta
            + STAMINA_LEVEL_FACTOR * l * sta
            + f64::from(stamina.div_euclid(STAT_DIVISOR))
            + VITAL_BASE,
    )
}

/// Maximum MP (or SP) without items (class_start.md §1c). A class with an INT factor (`mp`):
/// t = INT + 30, trunc(mp·L²·t + 0.2·L·t + ⌊t/5⌋ + 20). Otherwise the STA factor (`SP`):
/// trunc(SP·L²·STA + 0.1·L·STA + ⌊STA/5⌋).
pub fn derived_max_mana(c: &ClassCoefficient, level: i32, stamina: i32, intelligence: i32) -> i32 {
    let l = f64::from(level);
    if c.intelligence_mana_factor != 0.0 {
        let t_int = intelligence.saturating_add(MANA_INTELLIGENCE_OFFSET);
        let t = f64::from(t_int);
        truncate(
            f64::from(c.intelligence_mana_factor) * l * l * t
                + INTELLIGENCE_LEVEL_FACTOR * l * t
                + f64::from(t_int.div_euclid(STAT_DIVISOR))
                + VITAL_BASE,
        )
    } else {
        let sta = f64::from(stamina);
        truncate(
            f64::from(c.stamina_mana_factor) * l * l * sta
                + STAMINA_LEVEL_FACTOR * l * sta
                + f64::from(stamina.div_euclid(STAT_DIVISOR)),
        )
    }
}

/// The new character of a valid request (it is validated again here), for `account`. `rng` places
/// the character within the start radius and draws the item serials; it must be a CSPRNG (K58).
pub fn initial_character<R: CryptoRng>(
    account: AccountId,
    req: &CreateRequest,
    content: &Content,
    rng: &mut R,
) -> Result<NewCharacter, CreateRejection> {
    validate(req, content)?;
    let start = class_start(req, content)?;
    let mut guessed_fields = Vec::new();
    if start.stat_status.is_guessed() {
        guessed_fields.extend([
            "strength",
            "stamina",
            "dexterity",
            "intelligence",
            "charisma",
            "stat_points",
        ]);
    }
    let (health, mana) = if start.vital_status == ValueStatus::Guessed {
        let coefficient = content
            .classes
            .coefficient(start.class)
            .ok_or(CreateRejection::ClassNotCreatable)?;
        guessed_fields.extend(["health", "mana"]);
        (
            derived_max_health(coefficient, START_LEVEL, start.stamina),
            derived_max_mana(coefficient, START_LEVEL, start.stamina, start.intelligence),
        )
    } else {
        (start.maximum_health, start.maximum_mana)
    };
    // class_start.md 2a: start zone and position are guessed for every row; the random point too (K98 O-3).
    guessed_fields.extend(["zone_id", "position"]);
    let template = content
        .start_templates
        .template(req.nation, req.character_class)
        .ok_or(CreateRejection::ClassNotCreatable)?;
    let level = content
        .zones
        .default_level(start.zone_id)
        .map(|level| level.level_path.as_str());
    // K343 (guessed): a level-1 character starts at its nation's camp where the level's castle town is for
    // higher levels (`PlayerLevelCap`); elsewhere at the class's start point.
    let camp = level.and_then(|path| {
        content
            .zones
            .town_points_at(path, req.nation, START_LEVEL)
            .into_iter()
            .find(|point| point.player_level_cap == 0 && point.level_number == 0)
    });
    let (center, radius) = camp.map_or((start.location_cm, start.random_radius_cm), |point| {
        (point.location_cm, point.random_radius_cm)
    });
    let spot = random_point_within(center, radius, rng);
    // K306: on the ground of the start zone's level; a start point without ground under it is a
    // content gap.
    let position = content
        .ground
        .player_landing(level, center, radius, spot)
        .ok_or(CreateRejection::ClassNotCreatable)?;
    let start_grant = grant(template, &content.items, rng)?;
    Ok(NewCharacter {
        account,
        name: req.name.clone(),
        nation: i32::from(u8::from(req.nation)),
        race: i32::from(u8::from(req.race)),
        class: class_code(start.class),
        level: START_LEVEL,
        experience: 0,
        health,
        mana,
        strength: start.strength,
        stamina: start.stamina,
        dexterity: start.dexterity,
        intelligence: start.intelligence,
        charisma: start.charisma,
        stat_points: start.stat_points,
        skill_points: [0; SKILL_POINT_COLUMNS],
        zone_id: start.zone_id.0,
        position,
        rotation_yaw: start.rotation_yaw_deg,
        appearance: req.appearance.clone(),
        start: start_grant,
        guessed_fields,
    })
}

fn class_code(class: PlayerClass) -> i32 {
    i32::from(u8::from(class))
}

/// The start template as a [`StartGrant`]: a fresh serial per item (1 ..= `i64::MAX`, K58) and the
/// item's full duration where the template names none.
fn grant<R: CryptoRng>(
    template: StartTemplate<'_>,
    items: &ItemTable,
    rng: &mut R,
) -> Result<StartGrant, CreateRejection> {
    let mut start_items = Vec::with_capacity(template.items.len());
    for row in template.items {
        // The loader checked every item (check_start_templates); a miss means inconsistent content.
        let item = items
            .item(row.item_id)
            .ok_or(CreateRejection::ClassNotCreatable)?;
        start_items.push(StartItem {
            serial: rng.random_range(1..=i64::MAX),
            item_id: row.item_id.0,
            container: i16::from(u8::from(row.container)),
            slot_number: row.slot_number,
            amount: row.amount,
            duration: row.duration.unwrap_or(item.duration),
            item_flag: i16::from(u8::from(row.item_flag)),
            expiration_hours: row.expiration_hours,
        });
    }
    let value = template.value;
    Ok(StartGrant {
        gold: value.gold,
        loyalty: value.loyalty,
        loyalty_monthly: value.loyalty_monthly,
        action_points: value.action_points,
        bank_money: value.bank_money,
        items: start_items,
        shortcuts: template
            .shortcuts
            .iter()
            .map(|s| StartShortcut {
                bar: s.bar,
                slot: s.slot,
                magic_id: s.magic_id,
            })
            .collect(),
        // P9-306: the gift is logged; no client enum names it (catalog/enums/server/economy.toml).
        gift_reason: ReasonCode::new(u16::from(ServerEconomyReason::NewCharacterGift)),
    })
}
