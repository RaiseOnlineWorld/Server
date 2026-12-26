//! The value groups of the player entity: stats, resistances, masteries and bonuses, combat stats,
//! weight, ranks, display, activity, rune and item slots, the skill bar entry, and the session
//! and entry values of the zone login.

use crate::unit::ActorId;
use ro_db::{CharacterItem, CharacterShortcut, SavedSkill};
use ro_protocol::enums::{
    ERuinFlagType, ERuinLimitedSlotType, ERuinType, ESetUserAbilityPacketBonusType, MerchantState,
    PlayerResHpType,
};
use ro_util::Gold;
use ro_util::credential::SessionKey;

/// The five base stats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    /// STR.
    pub strength: i32,
    /// STA.
    pub stamina: i32,
    /// DEX.
    pub dexterity: i32,
    /// INT.
    pub intelligence: i32,
    /// CHA.
    pub charisma: i32,
}

/// The six resistances (`iTotal<Kind>R`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Resistances {
    /// Fire.
    pub fire: i32,
    /// Cold.
    pub cold: i32,
    /// Lightning.
    pub lightning: i32,
    /// Magic.
    pub magic: i32,
    /// Disease.
    pub disease: i32,
    /// Poison.
    pub poison: i32,
}

/// The seven weapon masteries (`m_s<Kind>R`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeaponMasteries {
    /// Dagger.
    pub dagger: i32,
    /// Sword.
    pub sword: i32,
    /// Mace.
    pub mace: i32,
    /// Axe.
    pub axe: i32,
    /// Spear.
    pub spear: i32,
    /// Bow.
    pub bow: i32,
    /// Jamadar.
    pub jamadar: i32,
}

/// A percent bonus against each kind of target (`m_TotalPhysical<Attack|Defense>For<Target>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TargetBonus {
    /// Against warriors.
    pub warrior: u8,
    /// Against rogues.
    pub rogue: u8,
    /// Against mages.
    pub mage: u8,
    /// Against priests.
    pub priest: u8,
    /// Against monsters.
    pub monster: u8,
    /// Against bosses.
    pub boss: u8,
}

/// One tagged ability bonus of 0x13/0x02 (`attributes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbilityBonus {
    /// Which member the bonus sets.
    pub kind: ESetUserAbilityPacketBonusType,
    /// Its amount.
    pub value: u32,
}

/// The combat and bonus values the client shows (0x13/0x02). Items, sets, runes, skills and titles
/// feed them; in Phase 1 they come from the class formulas and the worn start items' stat bonuses
/// (`item_bonus`, Task 29), the rest in later phases.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CombatStats {
    /// Total attack power.
    pub attack_power: i32,
    /// Total defense.
    pub defense: i32,
    /// Stat points added by items.
    pub item_bonus: Stats,
    /// Stat points added by skills.
    pub skill_bonus: Stats,
    /// Resistances.
    pub resistances: Resistances,
    /// Weapon masteries.
    pub masteries: WeaponMasteries,
    /// Physical attack bonus per target kind, percent.
    pub attack_against: TargetBonus,
    /// Physical defense bonus per target kind, percent.
    pub defense_against: TargetBonus,
    /// `m_byAPBonusAmount`.
    pub ap_bonus_amount: u8,
    /// `m_sACAmount`.
    pub ac_amount: i32,
    /// `m_TotalMaxHPBonus`.
    pub max_hp_bonus: i32,
    /// `m_TotalMaxMPBonus`.
    pub max_mp_bonus: i32,
    /// `m_bItemExpGainAmount`.
    pub item_exp_gain: u8,
    /// `m_bItemNoahGainAmount`.
    pub item_noah_gain: u8,
    /// `m_bItemNPBonus`.
    pub item_np_bonus: u8,
    /// `m_sMaxWeightBonus`.
    pub max_weight_bonus: i32,
    /// `m_TotalGearScore`.
    pub gear_score: i32,
    /// Tagged ability bonuses.
    pub abilities: Vec<AbilityBonus>,
}

/// Carried and maximum weight (0x12, 0x13/0x02, 0x03/0x01 full).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Weight {
    /// Sum of the weights of the carried items.
    pub carried: i32,
    /// Maximum carried weight.
    pub maximum: i32,
}

/// Ranking positions and titles (0x03/0x01 compact); 0 = unranked / none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ranks {
    /// Personal ranking position.
    pub personal: u8,
    /// Clan (knights) ranking position.
    pub knights: u8,
    /// Player rank symbol.
    pub player: u8,
    /// King title id.
    pub king_title: u8,
}

/// Display options and states of the pawn (0x03/0x01 full).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Display {
    /// Helmet visual hidden.
    pub helmet_hidden: bool,
    /// Armour visual hidden.
    pub armor_hidden: bool,
    /// Wings visual hidden.
    pub wings_hidden: bool,
    /// Equipped helmet hidden.
    pub helmet_hidden_equip: bool,
    /// `AnimFxId` (meaning unresolved; 0 until resolved, `docs/data/tables/character.md`).
    pub anim_fx_id: u8,
    /// `GmModeType` (0 = visible).
    pub gm_mode_type: u8,
    /// `m_bInvisibilityType` of a player that holds no stealth (0; a stealth's number replaces it,
    /// [`crate::player::Player::invisibility_type`]).
    pub invisibility_type: u8,
    /// The player helper ("ROW Assistant") runs on the pawn (Phase 4 Task 33).
    pub is_player_helper: bool,
    /// The cape's bonus source the client chose (`ChangeCapeSkinBonusType`, Phase 4 Task 31,
    /// [`crate::appearance`]); never on the wire, `None` until the client names it.
    pub cape_bonus: Option<ro_protocol::enums::SkinUsedBonusType>,
}

/// What the player is doing at the moment (0x03/0x01 full).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Activity {
    /// Posture: standing, sitting, dead, gathering.
    pub posture: PlayerResHpType,
    /// Merchant stall state.
    pub merchant: MerchantState,
    /// Event team (0 outside team events).
    pub team: u8,
    /// Item number of the ridden mount, 0 on foot.
    pub mount_item: i32,
}

/// Repair warnings of the party frame (0x08/0x01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RepairAlerts {
    /// The armour needs repair.
    pub equipment: bool,
    /// The weapon needs repair.
    pub weapon: bool,
}

/// One rune (ruin) socket of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuneSlot {
    /// `isSlotEmpty`.
    pub is_empty: bool,
    /// `isSlotOpen`.
    pub is_open: bool,
    /// `SlotType`.
    pub kind: ERuinType,
    /// `SlotValue`.
    pub value: i32,
    /// `LimitedSlot`.
    pub limited: ERuinLimitedSlotType,
    /// `RuinFlag`.
    pub flag: ERuinFlagType,
    /// `RuinExpirationTime`.
    pub expiration_time: i32,
}

impl Default for RuneSlot {
    fn default() -> Self {
        Self {
            is_empty: false,
            is_open: false,
            kind: ERuinType::Lock,
            value: 0,
            limited: ERuinLimitedSlotType::None,
            flag: ERuinFlagType::None,
            expiration_time: 0,
        }
    }
}

/// The alignment bytes of an `InventorySlotInfo` (0x68 bytes): the official server copies the
/// struct's memory, holes included; no consumer reads them (catalog `*_alignment*` fields). Zero for
/// every record this server creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotFill {
    /// The byte after `SlotType` of each rune.
    pub after_rune_kind: [u8; 4],
    /// The two bytes after `RuinFlag` of each rune.
    pub after_rune_flag: [[u8; 2]; 4],
    /// The seven bytes after `bFlag`.
    pub tail: [u8; 7],
}

/// One `InventorySlotInfo`: an item in the equipment, an inventory, a bank or a bag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemSlot {
    /// Item number, 0 = empty record.
    pub item_num: i32,
    /// Stack size.
    pub amount: i32,
    /// Slot index.
    pub slot_number: i32,
    /// Durability.
    pub duration: i32,
    /// Rental time left (unit unresolved, 0 = not rented).
    pub remaining_rental_time: i32,
    /// Expiry (0 = never).
    pub expiration_time: i32,
    /// The four rune sockets.
    pub runes: [RuneSlot; 4],
    /// Item serial.
    pub serial: i64,
    /// `bFlag`.
    pub flag: u8,
    /// Alignment bytes.
    pub fill: SlotFill,
}

/// One skill bar entry (0x31/0x01 `skill_shortcuts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillShortcut {
    /// Bar column.
    pub column: u8,
    /// Slot on the bar.
    pub slot: u8,
    /// Alignment bytes after the slot (copied struct memory, never read).
    pub fill: [u8; 2],
    /// Skill number.
    pub skill: i32,
}

/// Values of the zone session, not of the character (prototype `docs/account-character-store.md`
/// "Session values are not in the store").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSession {
    /// The session key the client sent in its zone login (0x31 `SessionKey`). A credential: never
    /// logged (R-SEC-1).
    pub session_key: SessionKey,
    /// The player's server session slot (`NativePlayerState.SessionIdx`).
    pub session_idx: u32,
    /// Server time in seconds when the player entered (`APlayerState::StartTime`).
    pub start_time_s: u32,
    /// The player arrived through a zone or level transfer in this session.
    pub from_previous_level: bool,
}

/// Everything besides the character row a player entry needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerEntry {
    /// `game.account.authority` as stored (`HandedOver::authority`, K94 P4).
    pub authority: i32,
    /// The actor id the instance allocated for this entry (K94 P5).
    pub actor_id: ActorId,
    /// The account's bank coins (`game.account.bank_money`).
    pub bank_money: Gold,
    /// The hash of the account's item protection password (`game.account.seal_password_hash`).
    pub seal_password: Option<ro_db::PasswordHash>,
    /// The account's premiums as they stand at the entry ([`crate::premium::Premiums::from_stored`]).
    pub premiums: crate::premium::Premiums,
    /// The session values.
    pub session: PlayerSession,
    /// The character's stored inventory, equipment and bag items (`HandedOver::items`).
    pub items: Vec<CharacterItem>,
    /// The character's stored skill bar (`CharacterEntry::shortcuts`).
    pub shortcuts: Vec<CharacterShortcut>,
    /// The character's saved buffs (`CharacterEntry::saved_skills`, Phase 3 Task 28).
    pub saved_skills: Vec<SavedSkill>,
    /// The character's professions (`CharacterEntry::professions`, Phase 4 Task 32).
    pub professions: Vec<ro_db::CharacterProfession>,
    /// The character's registered mounts and pets (`CharacterEntry::animals`, Phase 4 Task 13).
    pub animals: Vec<ro_db::CharacterAnimal>,
    /// The player helper's stored time (`CharacterEntry::helper`, Phase 4 Task 33).
    pub helper: ro_db::CharacterHelper,
    /// The character's stored auto-loot filter (`CharacterEntry::auto_loot`, Phase 4 Task 35).
    pub auto_loot: Option<ro_db::CharacterAutoLoot>,
    /// The character's stored quest rows (`CharacterEntry::quests`, Phase 5 Task 8).
    pub quests: Vec<ro_db::QuestRow>,
    /// The account's places in the daily sign-in lists (`CharacterEntry::sign_ins`, Phase 7 Task 27).
    pub sign_ins: Vec<ro_db::AccountSignIn>,
    /// The account's bingo cards (`CharacterEntry::bingo`, Phase 7 Task 29).
    pub bingo: Vec<ro_db::StoredBingoCard>,
}
