//! Content of character creation and selection: start values per race (`content.class_start`), the
//! class factors (`content.class_coefficient`), the level table (`content.level_exp`), the creator's
//! appearance lists (`race_appearance_option`, `race_tattoo_option`, `morph_slider_limit`) and the
//! items a character list shows (`content.item`).

use std::collections::BTreeMap;

use glam::Vec3;
use ro_protocol::enums::EMorfKey;
use ro_util::{Exp, ZoneId};

use crate::{CharacterClass, Nation, PlayerClass, Race, ValueStatus};

/// What a new character of one race starts with (`content.class_start`, one row per creatable race;
/// class_start.md). Stats and vitals are guessed except where `stat_status` / `vital_status` say
/// otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassStart {
    /// Race of the row (the table key).
    pub race: Race,
    /// Nation the race belongs to.
    pub nation: Nation,
    /// The class family the creation request names.
    pub character_class: CharacterClass,
    /// The class id stored for the character.
    pub class: PlayerClass,
    /// Base strength at level 1.
    pub strength: i32,
    /// Base stamina at level 1.
    pub stamina: i32,
    /// Base dexterity at level 1.
    pub dexterity: i32,
    /// Base intelligence at level 1.
    pub intelligence: i32,
    /// Base charisma at level 1.
    pub charisma: i32,
    /// Unspent stat points.
    pub stat_points: i32,
    /// Status of the five stats and `stat_points`.
    pub stat_status: ValueStatus,
    /// Maximum HP at level 1 without items.
    pub maximum_health: i32,
    /// Maximum MP or SP at level 1 without items.
    pub maximum_mana: i32,
    /// Status of `maximum_health` and `maximum_mana`.
    pub vital_status: ValueStatus,
    /// Start zone (guessed column, class_start.md 2a).
    pub zone_id: ZoneId,
    /// Centre of the start area, UE units (cm); f32 inside the server (spec 6.4).
    pub location_cm: Vec3,
    /// Facing, degrees.
    pub rotation_yaw_deg: f32,
    /// Radius around the centre, UE units (cm).
    pub random_radius_cm: f32,
}

/// Factors of the stat formulas of one class (`content.class_coefficient`, Rise `COEFFICIENT`). The
/// stat recalc reads every column (`fad` §1.4–§1.7, Phase 3 Task 22): the weapon factors, the HP and
/// mana factors, `Ac`, and `Hitrate` / `Evasionrate` (the class factors of the hit rate and evasion,
/// `fad` §1.7; this settles `class_coefficient.md` open question 1).
#[derive(Debug, Clone, PartialEq)]
pub struct ClassCoefficient {
    /// `EPlayerClass` value of the row. A plain number because the table also holds the Kurian rows
    /// 113-115 and 213-215, which `EPlayerClass` has no member for (class_start.md section 4, K45).
    pub class_code: i32,
    /// Rise `ShortSword` weapon factor.
    pub short_sword: f32,
    /// Rise `Sword` weapon factor.
    pub sword: f32,
    /// Rise `Axe` weapon factor.
    pub axe: f32,
    /// Rise `club` weapon factor.
    pub club: f32,
    /// Rise `spear` weapon factor.
    pub spear: f32,
    /// Rise `Pole` weapon factor.
    pub pole: f32,
    /// Rise `Staff` weapon factor.
    pub staff: f32,
    /// Rise `bow` weapon factor.
    pub bow: f32,
    /// Rise `jamadar` weapon factor.
    pub jamadar: f32,
    /// Rise `hp`.
    pub health_factor: f32,
    /// Rise `mp`.
    pub intelligence_mana_factor: f32,
    /// Rise `SP`.
    pub stamina_mana_factor: f32,
    /// Rise `Ac`.
    pub defense_factor: f32,
    /// Rise `Hitrate`: the class factor of `m_fTotalHitrate` (`fad` §1.7).
    pub hit_rate: f32,
    /// Rise `Evasionrate`: the class factor of `m_fTotalEvasionrate` (`fad` §1.7).
    pub evasion_rate: f32,
}

/// Start rows by race and class factors by class.
#[derive(Debug, Default)]
pub struct ClassTable {
    starts: BTreeMap<u8, ClassStart>,
    coefficients: BTreeMap<i32, ClassCoefficient>,
}

impl ClassTable {
    pub(crate) fn new(starts: Vec<ClassStart>, coefficients: Vec<ClassCoefficient>) -> Self {
        Self {
            starts: starts.into_iter().map(|s| (u8::from(s.race), s)).collect(),
            coefficients: coefficients
                .into_iter()
                .map(|c| (c.class_code, c))
                .collect(),
        }
    }

    /// The start row of `race` if its class is `class` (a race belongs to exactly one class).
    pub fn start(&self, race: Race, class: PlayerClass) -> Option<&ClassStart> {
        self.starts
            .get(&u8::from(race))
            .filter(|start| start.class == class)
    }

    /// Every start row, ordered by race.
    pub fn starts(&self) -> impl Iterator<Item = &ClassStart> {
        self.starts.values()
    }

    /// The factors of `class`, if the table has its row.
    pub fn coefficient(&self, class: PlayerClass) -> Option<&ClassCoefficient> {
        self.coefficients.get(&i32::from(u8::from(class)))
    }

    /// Number of start rows.
    pub fn start_count(&self) -> usize {
        self.starts.len()
    }

    /// Number of class factor rows (Kurian rows included).
    pub fn coefficient_count(&self) -> usize {
        self.coefficients.len()
    }
}

/// The share of a shield's `Ac` that counts for each class (`content.class_reduce`, Rise
/// `CLASS_REDUCE.ShieldDefenseRate`; `class_reduce.md`; read by the recalc, `fad` §1.2): rogue 50, the
/// others 100 in this build. The table holds no attacker × target matrix (formula amendment F4).
#[derive(Debug, Clone, Default)]
pub struct ClassReduceTable {
    rates: BTreeMap<u8, i32>,
}

impl ClassReduceTable {
    /// The table of `(class, shield_defense_rate_percent)` rows.
    pub fn new(rows: impl IntoIterator<Item = (CharacterClass, i32)>) -> Self {
        Self {
            rates: rows
                .into_iter()
                .map(|(class, rate)| (u8::from(class), rate))
                .collect(),
        }
    }

    /// `shield_defense_rate_percent` of `class`.
    pub fn shield_defense_rate_percent(&self, class: CharacterClass) -> Option<i32> {
        self.rates.get(&u8::from(class)).copied()
    }

    /// Number of rows.
    pub fn len(&self) -> usize {
        self.rates.len()
    }

    /// `true` if no row is loaded.
    pub fn is_empty(&self) -> bool {
        self.rates.is_empty()
    }
}

/// The highest total of each bonus kind (`content.bonus_max_limit`, Rise `BONUS_MAXLIMIT`;
/// `bonus_max_limit.md`): the recalc clamps the six weapon-kind fields with id 55 and the six
/// resistances with id 56 (`fad` §1.3); the other ids bound rune and set bonuses (Phase 4).
#[derive(Debug, Clone, Default)]
pub struct BonusLimitTable {
    limits: BTreeMap<i32, i32>,
}

impl BonusLimitTable {
    /// The table of `(limit_type, value)` rows.
    pub fn new(rows: impl IntoIterator<Item = (i32, i32)>) -> Self {
        Self {
            limits: rows.into_iter().collect(),
        }
    }

    /// The limit of bonus kind `id` (`limit_type`).
    pub fn limit(&self, id: i32) -> Option<i32> {
        self.limits.get(&id).copied()
    }

    /// Number of rows.
    pub fn len(&self) -> usize {
        self.limits.len()
    }

    /// `true` if no row is loaded.
    pub fn is_empty(&self) -> bool {
        self.limits.is_empty()
    }
}

/// Experience that completes each level (`content.level_exp`, Rise `LEVEL_UP`) and each awake level
/// (`content.awake_level`, Rise `DT_PlayerAwakening`).
#[derive(Debug, Default)]
pub struct LevelTable {
    maximum_experience: BTreeMap<i32, Exp>,
    /// By awake level: the character level the row needs (`main_character_level`) and the
    /// experience that fills it (`need_maximum_experience`).
    awake: BTreeMap<i32, AwakeLevel>,
}

/// One `content.awake_level` row as `InitMaxExpValue` reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwakeLevel {
    /// `main_character_level`: the character level of the row (85 in every row).
    pub main_character_level: i32,
    /// `need_maximum_experience`: the experience that fills the awake level.
    pub need_maximum_experience: Exp,
}

impl LevelTable {
    pub(crate) fn new(rows: impl IntoIterator<Item = (i32, Exp)>) -> Self {
        Self {
            maximum_experience: rows.into_iter().collect(),
            awake: BTreeMap::new(),
        }
    }

    /// The table with the awake levels `rows` (awake level, its row).
    pub(crate) fn with_awake(mut self, rows: impl IntoIterator<Item = (i32, AwakeLevel)>) -> Self {
        self.awake = rows.into_iter().collect();
        self
    }

    /// Experience that completes `level`; `None` above the highest level.
    pub fn exp_for(&self, level: i32) -> Option<Exp> {
        self.maximum_experience.get(&level).copied()
    }

    /// The experience maximum a character of `level` and awake level `awake` holds (the client's
    /// `m_iMaxExp`, `InitMaxExpValue` 0x145797690, `formulas-progression-loot.md` §1.4, verified): at
    /// the highest level `level_cap` with an awake level, the awake row whose character level is
    /// `level`; otherwise, or when that row is missing, `content.level_exp` of the level. `None`
    /// when neither has a row (the client then logs "PROBLEM!! InitMaxExpValue" and keeps 0).
    pub fn maximum_experience(&self, level: i32, awake: i32, level_cap: i64) -> Option<Exp> {
        let awake_row = (i64::from(level) == level_cap && awake != 0)
            .then(|| self.awake.get(&awake))
            .flatten()
            .filter(|row| row.main_character_level == level);
        match awake_row {
            Some(row) => Some(row.need_maximum_experience),
            None => self.exp_for(level),
        }
    }

    /// Number of levels.
    pub fn len(&self) -> usize {
        self.maximum_experience.len()
    }

    /// `true` if no level is loaded.
    pub fn is_empty(&self) -> bool {
        self.maximum_experience.is_empty()
    }
}

/// The creator list an appearance option belongs to (`race_appearance_option.option_list`, the Rise
/// struct member of `CharacterSkinMaterialRow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppearanceList {
    /// `Skin_Color`, indexed by the request's `SkinColorIndex`.
    SkinColor,
    /// `Eye_Texture`, indexed by `EyeIndex`.
    EyeTexture,
    /// `Hair_Mesh`, indexed by `HairIndex`.
    HairMesh,
    /// `Hair_Texture`.
    HairTexture,
}

impl AppearanceList {
    /// Parses the stored Rise member name.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "Skin_Color" => Some(Self::SkinColor),
            "Eye_Texture" => Some(Self::EyeTexture),
            "Hair_Mesh" => Some(Self::HairMesh),
            "Hair_Texture" => Some(Self::HairTexture),
            _ => None,
        }
    }
}

/// A linear colour (`FLinearColor`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearColor {
    /// Red channel (linear).
    pub red: f32,
    /// Green channel (linear).
    pub green: f32,
    /// Blue channel (linear).
    pub blue: f32,
    /// Alpha channel.
    pub alpha: f32,
}

/// One choosable option of a creator list.
#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceOption {
    /// 0-based index the client sends in `create-character`.
    pub position: i32,
    /// Only for `SkinColor`.
    pub color: Option<LinearColor>,
    /// Texture or mesh; only for the eye and hair lists.
    pub asset_path: Option<String>,
}

/// One choosable head tattoo (`race_tattoo_option`).
#[derive(Debug, Clone, PartialEq)]
pub struct TattooOption {
    /// 0-based index the client sends as `TattoImageIdxHead` (255 = no tattoo, no row).
    pub position: i32,
    /// Soft object path of the tattoo texture.
    pub base_color_image: String,
}

/// Bounds of one face or body slider (`morph_slider_limit`). `MorphSlider` and `Status` are not
/// loaded: their use is not traced (morph_slider_limit.md 2a).
#[derive(Debug, Clone, PartialEq)]
pub struct MorphLimit {
    /// `EMorfKey` member name.
    pub morph_key: String,
    /// The slider; its value is the byte position in `MorfArray`.
    pub morph_index: EMorfKey,
    /// Lowest slider value (`MorfArray` stores trunc(value * 10) as int8).
    pub minimum_value: f32,
    /// Highest slider value.
    pub maximum_value: f32,
    /// Default slider value.
    pub default_value: f32,
}

/// The creator's lists per race, the slider bounds per slider set and the values of the creator's
/// random and preset buttons per table (`content.morph_random_limit`, G-P2-21).
#[derive(Debug, Default)]
pub struct AppearanceTable {
    options: BTreeMap<(u8, AppearanceList), Vec<AppearanceOption>>,
    tattoos: BTreeMap<u8, Vec<TattooOption>>,
    morph_limits: BTreeMap<String, Vec<MorphLimit>>,
    creator_values: BTreeMap<String, Vec<MorphLimit>>,
}

impl AppearanceTable {
    /// Rows must come ordered by position (options, tattoos) and by morph index (limits, creator
    /// values).
    pub(crate) fn new(
        options: Vec<(Race, AppearanceList, AppearanceOption)>,
        tattoos: Vec<(Race, TattooOption)>,
        morph_limits: Vec<(String, MorphLimit)>,
        creator_values: Vec<(String, MorphLimit)>,
    ) -> Self {
        let mut table = Self::default();
        for (race, list, option) in options {
            table
                .options
                .entry((u8::from(race), list))
                .or_default()
                .push(option);
        }
        for (race, tattoo) in tattoos {
            table
                .tattoos
                .entry(u8::from(race))
                .or_default()
                .push(tattoo);
        }
        for (set, limit) in morph_limits {
            table.morph_limits.entry(set).or_default().push(limit);
        }
        for (set, value) in creator_values {
            table.creator_values.entry(set).or_default().push(value);
        }
        table
    }

    /// The options of one list of `race`, ordered by position; empty if the race has none.
    pub fn options(&self, race: Race, list: AppearanceList) -> &[AppearanceOption] {
        self.options
            .get(&(u8::from(race), list))
            .map_or(&[], Vec::as_slice)
    }

    /// The head tattoos of `race`, ordered by position.
    pub fn tattoos(&self, race: Race) -> &[TattooOption] {
        self.tattoos.get(&u8::from(race)).map_or(&[], Vec::as_slice)
    }

    /// The slider bounds of one set (`DT_MorphSliderGroupDB_00` or `_01`; which races use which set is
    /// open, morph_slider_limit.md section 5), ordered by morph index.
    pub fn morph_limits(&self, set: &str) -> &[MorphLimit] {
        self.morph_limits.get(set).map_or(&[], Vec::as_slice)
    }

    /// The slider bounds of every set (`_00` and `_01`), set by set.
    pub fn all_morph_limits(&self) -> impl Iterator<Item = &MorphLimit> {
        self.morph_limits.values().flatten()
    }

    /// The values of one creator table (`DT_Male_RandomMorphSliderBaseDB`, ...; morph_random_limit.md):
    /// the range its random button rolls (`minimum_value`..`maximum_value`) and its preset value
    /// (`default_value`), ordered by morph index.
    pub fn creator_values(&self, table: &str) -> &[MorphLimit] {
        self.creator_values.get(table).map_or(&[], Vec::as_slice)
    }

    /// The values of every creator table, table by table.
    pub fn all_creator_values(&self) -> impl Iterator<Item = &MorphLimit> {
        self.creator_values.values().flatten()
    }

    /// Number of appearance options over all races and lists.
    pub fn option_count(&self) -> usize {
        self.options.values().map(Vec::len).sum()
    }

    /// Number of tattoo options over all races.
    pub fn tattoo_count(&self) -> usize {
        self.tattoos.values().map(Vec::len).sum()
    }

    /// Number of slider bounds over both sets.
    pub fn morph_limit_count(&self) -> usize {
        self.morph_limits.values().map(Vec::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(race: Race, class: PlayerClass) -> ClassStart {
        ClassStart {
            race,
            nation: Nation::Karus,
            character_class: CharacterClass::Warrior,
            class,
            strength: 70,
            stamina: 70,
            dexterity: 60,
            intelligence: 50,
            charisma: 40,
            stat_points: 10,
            stat_status: ValueStatus::Observed,
            maximum_health: 41,
            maximum_mana: 21,
            vital_status: ValueStatus::Observed,
            zone_id: ZoneId(7000),
            location_cm: Vec3::ZERO,
            rotation_yaw_deg: 0.0,
            random_radius_cm: 0.0,
        }
    }

    #[test]
    fn start_needs_the_race_and_its_own_class() {
        let table = ClassTable::new(
            vec![start(Race::OrcWarriorMale, PlayerClass::Warlord)],
            vec![],
        );
        assert!(
            table
                .start(Race::OrcWarriorMale, PlayerClass::Warlord)
                .is_some()
        );
        assert!(
            table
                .start(Race::OrcWarriorMale, PlayerClass::BountyHunter)
                .is_none()
        );
        assert!(
            table
                .start(Race::OrcRogueMale, PlayerClass::Warlord)
                .is_none()
        );
    }

    #[test]
    fn appearance_list_names_parse_and_others_are_refused() {
        assert_eq!(
            AppearanceList::parse("Skin_Color"),
            Some(AppearanceList::SkinColor)
        );
        assert_eq!(
            AppearanceList::parse("Eye_Texture"),
            Some(AppearanceList::EyeTexture)
        );
        assert_eq!(
            AppearanceList::parse("Hair_Mesh"),
            Some(AppearanceList::HairMesh)
        );
        assert_eq!(
            AppearanceList::parse("Hair_Texture"),
            Some(AppearanceList::HairTexture)
        );
        assert_eq!(AppearanceList::parse("skin_color"), None);
    }

    #[test]
    fn a_race_without_options_has_empty_lists() {
        let table = AppearanceTable::new(
            vec![(
                Race::OrcWarriorMale,
                AppearanceList::HairMesh,
                AppearanceOption {
                    position: 0,
                    color: None,
                    asset_path: Some("/Game/Hair".to_owned()),
                },
            )],
            vec![],
            vec![],
            vec![],
        );
        assert_eq!(
            table
                .options(Race::OrcWarriorMale, AppearanceList::HairMesh)
                .len(),
            1
        );
        assert!(
            table
                .options(Race::HumanWarriorMale, AppearanceList::HairMesh)
                .is_empty()
        );
        assert!(table.tattoos(Race::OrcWarriorMale).is_empty());
        assert!(table.morph_limits("DT_MorphSliderGroupDB_00").is_empty());
        assert!(table.creator_values("DT_MaleMorf").is_empty());
        assert_eq!(table.option_count(), 1);
    }
}
