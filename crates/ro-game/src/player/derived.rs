//! The derived values of a player: the recalc inputs built from its worn items and buffs, and the
//! stat refresh after a change ([`Player::refresh_stats`], K141).

use super::stats::{
    DerivedStats, RecalcInput, RecalcTerms, WornItem, title_bonuses, title_members,
};
use super::{AbilityBonus, CombatStats, Player, PlayerError, Stats};
use crate::combat::stats::ExternalBonuses;
use crate::craft::grandmaster::grand_master_level;
use crate::item::{Container, Inventory};
use ro_content::{CharacterClass, Content, CountKey, ItemTable, PlayerClass, Race};
use ro_db::SKILL_POINT_COLUMNS;
use ro_protocol::enums::{
    EPlayerRankingGroups, ESetUserAbilityPacketBonusType, PlayerResHpType, SkillPointCategory,
};

/// What a stat refresh changed ([`Player::refresh_stats`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatsChange {
    /// The maximum HP moved (s2c 0x08/0x00 follows; a lowered maximum clamped the current HP).
    pub max_health: bool,
    /// The maximum MP moved (s2c 0x08/0x01 follows).
    pub max_mana: bool,
    /// Any derived value moved (s2c 0x13/0x02 and 0x12 follow).
    pub any: bool,
    /// The maximum weight before the refresh: the official 0x12 of an equip or unequip carries it
    /// (`crate::instance` equipment answer, register row).
    pub previous_max_weight: i32,
}

/// The terms of the recalc in Phase 3: every term at its neutral value (porting rule 7), the
/// external-title switch (`ExternalTitleBonusesOn`, `0x14BEEB692`) and the warrior's passive bound
/// (`LevelCap`, `0x14BEEB660`) from `content.mechanic_setting`.
pub fn recalc_terms(content: &Content) -> RecalcTerms {
    let mechanics = &content.mechanics;
    RecalcTerms::neutral(
        mechanics.count(CountKey::ExternalTitleBonusesOn) != 0,
        u8::try_from(mechanics.count(CountKey::LevelCap)).unwrap_or(u8::MAX),
    )
}

/// Writes the skill points a passive of the recalc reads into `terms`: the warrior's 14 shield passives
/// (`Guard` to `Eternal Shield`, `Magic Protection` to `Divine Shield`) go by the points of the Defense
/// tree. The body reads the byte `pawn[0x30E2]`, `GetSkillPoint(6)` of the array at `0x30DC` (`fad` §1.6,
/// G-P3-73), and only for a warrior.
pub fn write_passives(points: &[i32; SKILL_POINT_COLUMNS], terms: &mut RecalcTerms) {
    let held = points
        .get(usize::from(u8::from(SkillPointCategory::SkillPointCat2)))
        .copied()
        .unwrap_or(0);
    terms.warrior_passive_points =
        u8::try_from(held.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX);
}

/// `ShieldDefenseRate` of the class category's `content.class_reduce` row
/// (`baseClassIndex` = category − 1, `0x1457C6940`); 100 without a row (`GetClassReduceValue`'s
/// default, `class_reduce.md`).
pub fn shield_defense_rate(content: &Content, class: PlayerClass) -> i32 {
    const NO_REDUCTION: i32 = 100;
    super::stats::class_category(u8::from(class))
        .checked_sub(1)
        .and_then(|index| CharacterClass::try_from(index).ok())
        .and_then(|class| content.class_reduce.shield_defense_rate_percent(class))
        .unwrap_or(NO_REDUCTION)
}

/// A time before every expiry: nothing has expired (a recalc without a clock).
pub(super) const BEFORE_ANY_EXPIRY: i64 = i64::MIN;

/// When the item's time ends in Unix seconds, if it has one.
fn item_expiry(item: &crate::item::ItemInstance) -> Option<i64> {
    item.expires_at.map(|at| at.as_second())
}

/// The earliest time after `now_unix_s` at which a worn item or a rune of one expires: the recalc has
/// to run again then.
fn next_expiry(inventory: &Inventory, now_unix_s: i64) -> Option<i64> {
    inventory
        .entries(Container::Equipment)
        .flat_map(|entry| {
            let runes = entry
                .item
                .runes
                .map(|rune| (rune.expiration_time != 0).then(|| i64::from(rune.expiration_time)));
            runes.into_iter().chain([item_expiry(entry.item)]).flatten()
        })
        .filter(|at| *at > now_unix_s)
        .min()
}

/// The worn items of `inventory` with their content rows, without those whose time has passed at
/// `now_unix_s` (the client's body leaves that to the server; the item gives nothing from that second on,
/// until the sweep has deleted it, [`crate::item::expiry`], K191).
///
/// # Errors
/// [`PlayerError::UnknownItem`] for an item the content lacks.
pub fn worn_items<'a>(
    inventory: &'a Inventory,
    items: &'a ItemTable,
    now_unix_s: i64,
) -> Result<Vec<WornItem<'a>>, PlayerError> {
    inventory
        .entries(Container::Equipment)
        .filter(|entry| item_expiry(entry.item).is_none_or(|at| at > now_unix_s))
        .map(|entry| {
            let def = items
                .get(entry.item.item)
                .ok_or(PlayerError::UnknownItem(entry.item.item.0))?;
            Ok(WornItem {
                slot: entry.at.index(),
                instance: entry.item,
                def,
            })
        })
        .collect()
}

/// The parts of a character the recalc reads besides its items.
pub(super) struct Shape {
    pub(super) class: PlayerClass,
    pub(super) race: Race,
    pub(super) level: i32,
    pub(super) stats: Stats,
    pub(super) posture: PlayerResHpType,
    /// The awake level (`m_bAwakeLevel`, Phase 4 Task 27).
    pub(super) awake_level: i32,
}

/// The recalc of a character of `shape` with the titles `external`, wearing the equipment of
/// `inventory` (`None`: nothing) at `now_unix_s`.
pub(super) fn derive(
    shape: &Shape,
    inventory: Option<&Inventory>,
    external: &ExternalBonuses,
    content: &Content,
    terms: &RecalcTerms,
    now_unix_s: i64,
) -> Result<DerivedStats, PlayerError> {
    let coefficient = content
        .classes
        .coefficient(shape.class)
        .ok_or(PlayerError::NoCoefficient(i32::from(u8::from(shape.class))))?;
    let worn = match inventory {
        Some(inventory) => worn_items(inventory, &content.items, now_unix_s)?,
        None => Vec::new(),
    };
    super::stats::recalc(&RecalcInput {
        class: shape.class,
        coefficient,
        shield_defense_rate: shield_defense_rate(content, shape.class),
        bonus_limits: &content.bonus_limits,
        set_bonuses: &content.set_bonuses,
        rune_scores: &content.rune_scores,
        external,
        now_unix_s,
        level: shape.level,
        race: shape.race,
        stats: shape.stats,
        posture: shape.posture,
        worn: &worn,
        terms,
        awake: content.awake.bonus_row(shape.awake_level),
    })
}

/// The ability pairs of 0x13/0x02 the worn gear gives, each only when it is above 0, in the enum's order
/// (observed: every captured 0x13/0x02 of the D4-D equipment changes and the official session
/// 2026-12-12 lists exactly the non-zero ones of `MaxWeightBonus`, `ItemMaxHp`, `ItemMaxMp`, `ItemPhyAc`
/// in this order; the first three pairs follow by name, register row).
fn item_abilities(derived: &DerivedStats) -> Vec<AbilityBonus> {
    let gear = &derived.gear;
    [
        (
            ESetUserAbilityPacketBonusType::ItemExpGainAmount,
            i32::from(gear.experience_gain),
        ),
        (
            ESetUserAbilityPacketBonusType::ItemGoldGainAmount,
            i32::from(gear.coin_gain),
        ),
        (
            ESetUserAbilityPacketBonusType::ItemBattlePointBonus,
            i32::from(gear.battle_points),
        ),
        (
            ESetUserAbilityPacketBonusType::MaxWeightBonus,
            gear.max_weight,
        ),
        (
            ESetUserAbilityPacketBonusType::ItemMaxHp,
            derived.item_max_health,
        ),
        (
            ESetUserAbilityPacketBonusType::ItemMaxMp,
            derived.item_max_mana,
        ),
        (ESetUserAbilityPacketBonusType::ItemPhyAc, derived.item_ac),
    ]
    .into_iter()
    .filter_map(|(kind, value)| {
        u32::try_from(value)
            .ok()
            .filter(|v| *v > 0)
            .map(|value| AbilityBonus { kind, value })
    })
    .collect()
}

/// The 0x13/0x02 values of a recalc.
pub(super) fn combat_of(derived: &DerivedStats) -> CombatStats {
    CombatStats {
        attack_power: derived.total_hit,
        defense: derived.total_ac,
        item_bonus: derived.item_stats,
        resistances: derived.resistances,
        masteries: derived.weapon_defense,
        ap_bonus_amount: derived.ap_bonus_amount,
        abilities: item_abilities(derived),
        attack_against: derived.gear.attack_against(),
        defense_against: derived.gear.defence_against(),
        item_exp_gain: derived.gear.experience_gain,
        item_noah_gain: derived.gear.coin_gain,
        item_np_bonus: derived.gear.battle_points,
        max_weight_bonus: derived.gear.max_weight,
        gear_score: derived.gear.gear_score,
        ..CombatStats::default()
    }
}

impl Player {
    /// The character the usable test reads (`0x14579EDD0`, `fad` §1.2): rank and title are the
    /// neutral inputs of [`RecalcTerms`] (no rank or title system exists yet).
    pub fn wearer(&self) -> super::stats::Wearer {
        super::stats::Wearer {
            class: self.class,
            race: self.race,
            level: self.level,
            stats: self.stats,
            posture: self.activity.posture,
            rank: super::stats::NO_RANK,
            title: super::stats::NO_TITLE,
        }
    }

    /// The recalc's terms of the player now: the neutral terms of [`recalc_terms`] with every active
    /// buff's amounts written into them (Phase 3 Task 28, [`crate::buff::fields`]) and the weight bonus
    /// of the active premium: a buff reaches the displayed attack, defence and maxima only through the
    /// recalc.
    pub fn buffed_terms(&self, content: &Content) -> RecalcTerms {
        let mut inputs = crate::buff::CombatInputs::new(recalc_terms(content));
        crate::buff::write(&self.unit.buffs.terms(), &mut inputs);
        write_passives(&self.skill_points, &mut inputs.recalc);
        inputs.recalc.full_gm = crate::gm::is_full_gm(self.authority);
        inputs.recalc.clan = self.clan_bonuses;
        inputs.recalc.max_weight_percent =
            self.premiums.modifiers(&content.premiums).weight_percent();
        inputs.recalc
    }

    /// The recalc of an entry, the first one with a clock: gear that expired while the character was
    /// away gives nothing. The HP that takes off waits with the saved buffs, as what the entry's first
    /// clamp took ([`Self::restore_health`]).
    ///
    /// # Errors
    /// As [`Self::refresh_stats`].
    pub fn recalc_at_entry(
        &mut self,
        content: &Content,
        now_unix_s: i64,
    ) -> Result<StatsChange, PlayerError> {
        // The bindings that ended while the character was away (K249).
        self.inventory.free_ended_bindings(now_unix_s);
        let before = self.unit.health;
        let change = self.refresh_stats(content, now_unix_s)?;
        // The registered mounts and pets the answer to `GetServerQuest` lists (Phase 4 Task 13).
        self.refresh_animals(&content.items);
        if !self.restore.is_empty() {
            let taken = before.saturating_sub(self.unit.health);
            self.restore_health = self.restore_health.saturating_add(taken);
        }
        Ok(change)
    }

    /// Projects the registered mounts and pets into [`crate::animal::Animals::list`] (Phase 4 Task 13):
    /// at the entry and after every change of the entries (apply phase).
    pub fn refresh_animals(&mut self, items: &ro_content::ItemTable) {
        self.animals.list = crate::animal::list(&self.animals.entries, items, self.server_zone);
    }

    /// Whether a worn item, a rune or a bonus of the clan has ended since the last recalc: it has to run
    /// again.
    pub fn gear_expired(&self, now_unix_s: i64) -> bool {
        self.gear_expires_at.is_some_and(|at| at <= now_unix_s)
    }

    /// Runs the stat recalc on the player as it is at `now_unix_s` (its worn items with their runes and
    /// sets, titles, level, stats, posture and buffs) and takes its values: the maxima (a lowered maximum clamps the current HP or MP first,
    /// Review Focus 5), the attack, defence, item sums and the maximum weight. Returns what moved,
    /// so the caller pushes 0x08/0x00, 0x08/0x01, 0x13/0x02 and 0x12 in the same tick (K99).
    ///
    /// # Errors
    /// As [`super::stats::recalc`]; no value is changed then.
    pub fn refresh_stats(
        &mut self,
        content: &Content,
        now_unix_s: i64,
    ) -> Result<StatsChange, PlayerError> {
        let shape = Shape {
            class: self.class,
            race: self.race,
            level: self.level,
            stats: self.stats,
            posture: self.activity.posture,
            awake_level: self.awake_level,
        };
        // Before the recalc can fail: an expiry is tried once, not every tick.
        let gear_end = next_expiry(&self.inventory, now_unix_s);
        let running = self
            .clan
            .as_ref()
            .map_or(&[][..], |clan| clan.bonuses.as_slice());
        let (clan_bonuses, clan_end) = super::stats::clan::running_at(running, now_unix_s);
        self.clan_bonuses = clan_bonuses;
        self.gear_expires_at = gear_end.into_iter().chain(clan_end).min();
        let terms = self.buffed_terms(content);
        // The body of `ext` reads the switch first (`0x14BEEB692`), so with it off no reader (damage,
        // crafts, gains) finds a bonus.
        let (external, king_title) = if terms.external_title_bonuses_on {
            let king = self
                .king_title
                .and_then(|title| content.king_titles.title(title));
            let mut external = title_bonuses(&content.title_bonuses, &self.titles);
            // The grand master title comes from the character's own professions, not from World
            // (`crate::craft::grandmaster`, forum F 20932).
            let grade = grand_master_level(&self.professions, content);
            external.entries.extend(title_members(
                content
                    .title_bonuses
                    .title(EPlayerRankingGroups::GrandmasterTitle, grade),
            ));
            external
                .entries
                .extend(king.map_or_else(Vec::new, |king| title_members(&king.bonuses)));
            (external, king.cloned())
        } else {
            (ExternalBonuses::default(), None)
        };
        let derived = derive(
            &shape,
            Some(&self.inventory),
            &external,
            content,
            &terms,
            now_unix_s,
        )?;
        if let Some(field) = derived.saturated {
            tracing::warn!(
                character_id = self.character.0,
                field,
                "a stat total left 32 bits and was stopped at the bound (damaged item or set data)"
            );
        }
        let combat = combat_of(&derived);
        let change = StatsChange {
            max_health: derived.max_health != self.unit.max_health,
            max_mana: derived.max_mana != self.unit.max_mana,
            any: derived != self.derived
                || combat != self.combat
                || derived.max_weight != self.weight.maximum,
            previous_max_weight: self.weight.maximum,
        };
        self.unit.max_health = derived.max_health;
        self.unit.max_mana = derived.max_mana;
        self.unit.health = self.unit.health.min(derived.max_health).max(0);
        self.unit.mana = self.unit.mana.min(derived.max_mana).max(0);
        self.weight.maximum = derived.max_weight;
        self.combat = CombatStats {
            skill_bonus: self.combat.skill_bonus,
            ac_amount: self.combat.ac_amount,
            max_hp_bonus: self.combat.max_hp_bonus,
            max_mp_bonus: self.combat.max_mp_bonus,
            ..combat
        };
        self.derived = derived;
        self.external = external;
        self.king_title_used = king_title;
        // A rider's speed bound follows the sets at once, whatever changed them (Phase 4 Task 13).
        self.unit.speed.mount_bonus_percent = crate::animal::ride::mount_bonus(self);
        Ok(change)
    }
}
