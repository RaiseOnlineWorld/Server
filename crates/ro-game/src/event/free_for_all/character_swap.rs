//! The prepared character a player plays in a room (`content.deathmatch_character_data`).
//!
//! **It is another character with the same name.** [`room_player`] builds it with [`Player::from_row`] from
//! a row of its own, so nothing of the player's character can be forgotten on it: level, points, items,
//! skill bar, buffs, mounts, professions and purse come from the prepared character or are empty. Only who
//! the player is stays: name, nation, account, looks, place, session, premium and battle points (shown,
//! not spendable).
//!
//! **Its items are nobody's.** They get new serials, for the ones in the data stand in many rows. No row of
//! the database ever has them, because nothing of a detached stay is written ([`Player::is_detached`]).

use ro_content::deathmatch::{DeathmatchTable, PreparedCharacter, PreparedItem, PreparedRune};
use ro_content::{CharacterClass, ClassStart, Content, MagicId, Nation, PlayerClass, Race};
use ro_db::{CharacterItem, CharacterRow, CharacterShortcut, ItemRune};
use ro_util::Gold;

use crate::gm::character::is_female;
use crate::item::{Container, SerialSource};
use crate::player::{Player, PlayerEntry, PlayerError, RuneSlot, Stats};

/// The set of Deathmatch at level 85: the one number captured in the zone information.
const SET_LEVEL_85: i32 = 1;
/// The set of its rounds at level 65 (the only one whose rows all have it).
const SET_LEVEL_65: i32 = 2;
/// The set whose characters hold nothing but snowballs.
const SET_SNOWBALL: i32 = 3;

/// The characters a room offers. The zone information tells the client the set, and the client lists no
/// other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    /// `death_match_preset_event_id`.
    pub set: i32,
    /// The level.
    pub level: u8,
}

impl Offer {
    /// Deathmatch at `level` (`deathmatch.character_level` or the level of the round); `None` for a level
    /// without a set.
    pub fn deathmatch(level: u8) -> Option<Self> {
        let set = match level {
            85 => SET_LEVEL_85,
            65 => SET_LEVEL_65,
            _ => return None,
        };
        Some(Self { set, level })
    }

    /// Snowball War.
    pub const fn snowball() -> Self {
        Self {
            set: SET_SNOWBALL,
            level: 85,
        }
    }

    /// The character `job` of the offer.
    pub fn character(self, table: &DeathmatchTable, job: i32) -> Option<&PreparedCharacter> {
        table.get(self.set, job, self.level)
    }
}

/// The sex of a prepared character. How `gender` of `sendDeathMatchReset` counts is not proven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sex {
    /// Male.
    Male,
    /// Female.
    Female,
}

/// Why a player does not get a prepared character. It keeps the one it plays.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SwapError {
    /// The player is not in the instance.
    #[error("the player is not here")]
    NotHere,
    /// The player's own character would be changed and saved.
    #[error("the stay is not detached from the stored character")]
    NotDetached,
    /// The instance has no source of serials.
    #[error("no serial source")]
    NoSerials,
    /// A drawn serial is held in the instance.
    #[error("a drawn serial is taken")]
    SerialTaken,
    /// The nation has no race of the class and sex.
    #[error("{nation:?} has no {class:?} of that sex")]
    NoIdentity {
        /// The nation.
        nation: Nation,
        /// The class.
        class: CharacterClass,
    },
    /// The points of the prepared character do not add up to its level: the load would reset them.
    #[error("the points of the prepared character do not fit its level")]
    Points,
    /// The character cannot be built.
    #[error(transparent)]
    Player(#[from] PlayerError),
}

/// The player that plays `character` in the place of `own`, detached, with full health and new serials
/// from `serials`. `own` may be the player's own character or one it played before in the room.
///
/// # Errors
/// [`SwapError`].
pub fn room_player(
    own: &Player,
    character: &PreparedCharacter,
    sex: Sex,
    serials: &mut dyn SerialSource,
    content: &Content,
) -> Result<Player, SwapError> {
    let identity = identity_of(content, own.nation, character.class, sex, own.race).ok_or(
        SwapError::NoIdentity {
            nation: own.nation,
            class: character.class,
        },
    )?;
    let mut items = Vec::with_capacity(
        character
            .inventory
            .len()
            .saturating_add(character.equipment.len()),
    );
    for (container, prepared) in [
        (Container::Inventory, &character.inventory),
        (Container::Equipment, &character.equipment),
    ] {
        for item in prepared {
            items.push(stored_item(container, item, serials.draw().0)?);
        }
    }
    let entry = PlayerEntry {
        authority: i32::from(u8::from(own.authority)),
        actor_id: own.actor_id,
        bank_money: Gold(0),
        seal_password: None,
        premiums: own.premiums.clone(),
        session: own.session.clone(),
        items,
        shortcuts: shortcuts_of(content, character, identity.class),
        saved_skills: Vec::new(),
        professions: Vec::new(),
        animals: Vec::new(),
        helper: ro_db::CharacterHelper::default(),
        auto_loot: None,
        quests: Vec::new(),
        sign_ins: Vec::new(),
        bingo: Vec::new(),
    };
    let mut player = Player::from_row(&row_of(own, character, identity), entry, content)?;
    let stats = stats_of(character);
    if player.stats != stats || player.skill_points != character.skill_points {
        return Err(SwapError::Points);
    }
    player.unit.position = own.unit.position;
    player.spawn_location = own.spawn_location;
    player.unit.motion = own.unit.motion;
    player.unit.streams = own.unit.streams;
    player.unit.next_regen_at = own.unit.next_regen_at;
    player.channel = own.channel;
    player.gm_mode = own.gm_mode;
    player.activity.team = own.activity.team;
    player.room = own.room;
    player.party = own.party;
    player.detach();
    Ok(player)
}

/// The start row of `class` and `sex` in `nation`: the player's own race when it is one, else the first.
fn identity_of(
    content: &Content,
    nation: Nation,
    class: CharacterClass,
    sex: Sex,
    own: Race,
) -> Option<&ClassStart> {
    let fits = |row: &&ClassStart| {
        row.nation == nation
            && row.character_class == class
            && is_female(row.race) == Some(sex == Sex::Female)
    };
    let mut rows = content.classes.starts().filter(fits);
    let first = rows.next()?;
    if first.race == own {
        return Some(first);
    }
    Some(rows.find(|row| row.race == own).unwrap_or(first))
}

fn stats_of(character: &PreparedCharacter) -> Stats {
    Stats {
        strength: character.strength,
        stamina: character.stamina,
        dexterity: character.dexterity,
        intelligence: character.intelligence,
        charisma: character.charisma,
    }
}

/// The row a prepared character would be stored as; it never is.
fn row_of(own: &Player, character: &PreparedCharacter, identity: &ClassStart) -> CharacterRow {
    CharacterRow {
        id: own.character,
        account: own.account,
        slot: 0,
        name: own.name.clone(),
        nation: i32::from(u8::from(own.nation)),
        race: i32::from(u8::from(identity.race)),
        class: i32::from(u8::from(identity.class)),
        level: i32::from(character.level),
        experience: 0,
        // The entry clamps both to the maximums.
        health: i32::MAX,
        mana: i32::MAX,
        strength: character.strength,
        stamina: character.stamina,
        dexterity: character.dexterity,
        intelligence: character.intelligence,
        charisma: character.charisma,
        stat_points: 0,
        skill_points: character.skill_points,
        awake_level: character.awake_level,
        action_points: 0,
        action_points_reset_day: None,
        gold: 0,
        loyalty: own.loyalty,
        loyalty_monthly: own.loyalty_monthly,
        loyalty_period: own.loyalty_period.map(|period| period.0),
        verify_rank: own.verify_rank,
        zone_id: own.zone.0,
        channel: Some(own.channel),
        position: own.unit.position.as_ivec3(),
        rotation_yaw: own.unit.yaw_deg,
        appearance: own.appearance.clone(),
        game_total_seconds: own.game_total_seconds,
        logged_out_at: own.logged_out_at,
        created_at: jiff::Timestamp::UNIX_EPOCH,
        // A room character chooses no place to come back to.
        resurrection_gate_name: None,
        // The player's own word on its equipment goes with it into the room.
        hides_equipment_info: own.equipment_info.is_hidden(),
    }
}

/// The shortcuts of the prepared bar that `class` can use. Most rows of the client's data hold the skills of
/// another class (a rogue with a mage's bar), and all of them one nation's; those places stay empty.
fn shortcuts_of(
    content: &Content,
    character: &PreparedCharacter,
    class: PlayerClass,
) -> Vec<CharacterShortcut> {
    let is_usable = |skill: MagicId| {
        content
            .magic
            .get(skill)
            .is_some_and(|def| def.base.class.is_none_or(|of| of == class))
    };
    character
        .skill_bar
        .iter()
        .filter(|place| is_usable(place.skill))
        .map(|place| CharacterShortcut {
            bar: i16::from(place.bar),
            slot: i16::from(place.slot),
            magic_id: place.skill.0,
        })
        .collect()
}

fn stored_item(
    container: Container,
    item: &PreparedItem,
    serial: i64,
) -> Result<CharacterItem, PlayerError> {
    Ok(CharacterItem {
        serial,
        item_id: item.item.0,
        container: i16::from(u8::from(container.source_type())),
        slot_number: i32::from(item.slot),
        amount: i32::try_from(item.amount).map_err(|_| PlayerError::OutOfRange("amount"))?,
        duration: item.duration,
        remaining_rental_time: 0,
        expires_at: None,
        item_flag: 0,
        is_test_shop_item: false,
        runes: item.runes.map(stored_rune),
    })
}

fn stored_rune(rune: PreparedRune) -> ItemRune {
    // The data has neither a limit nor a flag: the values of a plain item.
    let plain = RuneSlot::default();
    ItemRune {
        is_empty: rune.is_empty,
        is_open: rune.is_open,
        kind: i16::from(u8::from(rune.kind)),
        value: rune.value,
        limited_slot: i16::from(u8::from(plain.limited)),
        flag: i16::from(u8::from(plain.flag)),
        expires_at: None,
    }
}
