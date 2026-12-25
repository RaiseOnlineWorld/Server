//! Buffs and debuffs: the type-4 effects of skills (plan Phase 3 Task 28; K96, K138, K141; study
//! S22–S24, `docs/phase-3/hdko-magic-engine.md` (`magst`) §3.4, §4).
//!
//! **What the client bodies give** (K141, formula amendment F11). The type-4 apply has no body in
//! the client (`ExecType4Buff` ends in a stripped stub; `MagicType4DamageEvent` and
//! `MagicType4DamageRemoveEvent` are Blueprint relays, `fsd` §5.2), so the amount a buff adds, the
//! column it reads, its stacking and its resist roll are `guessed (HDKO)`. What the bodies do give is
//! where a buff's effect ends up: the inputs the ported recalc and damage bodies read (`fad` §0.3,
//! §1.5, §1.6, §8 point 4). A buff writes its amounts into those inputs ([`fields`]) and the ported
//! bodies compute the buffed values themselves; a buff never adds to a final attack or defence.
//!
//! - [`BuffSet`] (in the unit): one entry per [`BuffType`], each with the exact amounts it wrote
//!   ([`AppliedAmounts`]), so a removal subtracts exactly what the entry added;
//! - [`columns`]: one buff type, one set of columns; an unknown type applies nothing;
//! - [`plan`]: what a type-4 row does to each victim, in HDKO's order (`magst` §3.4);
//! - [`speed`]: the one pure fold from the buff set to the movement layer's speed slot, and the
//!   separate freeze slot (K96; `blk3` R3-07);
//! - [`gains`]: the buffs that raise what a kill gives (experience, battle points);
//! - [`profession`]: the foods and scrolls that speed up or raise gathering, fishing and crafting;
//! - [`entry`]: the kinds that write no amount and are read from their entry where they act;
//! - [`records`]: s2c 0x23, the buff end s2c 0x11 and s2c 0x08/0x03;
//! - [`cancel`]: the player's cancel of one of its buffs (c2s 0x22);
//! - [`saved`]: the buffs a final save keeps and their restore at the next entry.

pub mod cancel;
mod columns;
pub mod entry;
pub mod fields;
pub mod gains;
mod kinds;
pub mod plan;
pub mod profession;
pub mod records;
pub mod saved;
mod set;
pub mod speed;

pub use columns::{ColumnSet, Unbuffed, amounts, columns, has_effect, is_debuff};
pub use fields::{CombatInputs, FieldInputs, erase, write};
pub use saved::{Pending, SavedBuff};
pub use set::{AppliedAmounts, Buff, BuffChange, BuffEnd, BuffSet, BuffTerms};
pub use speed::{Frozen, SpeedChange, fold};

use ro_protocol::enums::Type4SpeedType;

/// `MAGIC_TYPE4.BuffType` (`content.magic_type_4.buff_type`): the kind of a buff, also the byte of
/// s2c 0x23 and of the buff end. The values with a meaning are the named constants (Rise's
/// descriptions, `docs/data/tables/magic_type_4.md` 4.2; the speed kinds from the client enum
/// `Type4SpeedType`, verified).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BuffType(pub i32);

impl BuffType {
    /// 1: maximum HP.
    pub const MAX_HEALTH: Self = Self(1);
    /// 2: physical defence.
    pub const DEFENCE: Self = Self(2);
    /// 4: attack power.
    pub const ATTACK: Self = Self(4);
    /// 6: movement speed (`Type4SpeedType::BUFF_TYPE_SPEED`).
    pub const SPEED: Self = Self(Type4SpeedType::BuffTypeSpeed as i32);
    /// 7: stat points.
    pub const STATS: Self = Self(7);
    /// 8: resistances.
    pub const RESISTANCES: Self = Self(8);
    /// 10: magic attack power.
    pub const MAGIC_ATTACK: Self = Self(10);
    /// 11: experience scroll.
    pub const EXPERIENCE: Self = Self(11);
    /// 13: basic attack scroll.
    pub const WEAPON_DAMAGE: Self = Self(13);
    /// 14: basic defence scroll.
    pub const WEAPON_DEFENCE: Self = Self(14);
    /// 16: gold gain.
    pub const GOLD: Self = Self(16);
    /// 5: the marker rows of the monsters' curses (no effect type names them).
    pub const CURSE_MARK: Self = Self(5);
    /// 18: attack up to a cap, defence down (`Frenzy`).
    pub const FRENZY: Self = Self(18);
    /// 20: blind ("blinds the enemy for 2 seconds", "interrupt their skills").
    pub const BLIND: Self = Self(20);
    /// 22: freeze (`Type4SpeedType::BUFF_TYPE_FREEZE`; the data holds no such row).
    pub const FREEZE: Self = Self(Type4SpeedType::BuffTypeFreeze as i32);
    /// 23: the next skill gets no cooldown (`Fresh Mind`).
    pub const INSTANT_CAST: Self = Self(23);
    /// 25: the first weapon hit of a player goes back (`Reflecting Blaze`).
    pub const REFLECT_HIT: Self = Self(25);
    /// 29: immune to debuffs.
    pub const DEBUFF_IMMUNITY: Self = Self(29);
    /// 30: reflects debuffs.
    pub const DEBUFF_REFLECTION: Self = Self(30);
    /// 32: silence (`Kaleb's Silence`: "not let him to use any melee skill").
    pub const SILENCE: Self = Self(32);
    /// 33: the attack and defence potions.
    pub const POTION: Self = Self(33);
    /// 40: movement speed down (`Type4SpeedType::BUFF_TYPE_SPEED2`).
    pub const SLOW: Self = Self(Type4SpeedType::BuffTypeSpeed2 as i32);
    /// 45: dagger defence down.
    pub const DAGGER_DEFENCE: Self = Self(45);
    /// 47: stun (`Type4SpeedType::BUFF_TYPE_STUN`).
    pub const STUN: Self = Self(Type4SpeedType::BuffTypeStun as i32);
    /// 55: battle point gain.
    pub const BATTLE_POINTS: Self = Self(55);
    /// 165: maximum HP of a food.
    pub const FOOD_MAX_HEALTH: Self = Self(165);
    /// 176: Rise's passive "defence at low HP" (`Undying`, observed: +`ACPct` on the secondary
    /// defence percent).
    pub const UNDYING: Self = Self(176);
    /// 172: more MP regeneration (`Energy Regeneration`, `Awe`, `Pray`).
    pub const MANA_REGENERATION: Self = Self(172);
    /// 173: damage taken comes off the MP first (`Resilient`).
    pub const MANA_FIRST: Self = Self(173);
    /// 175: attack percent after a kill (`Warlord's Instinct`).
    pub const ATTACK_AFTER_KILL: Self = Self(175);
    /// 177: a chance of critical hits (`Hunter's Insight`, `Who is next`, `Assasination`).
    pub const CRITICAL: Self = Self(177);
    /// 178: the critical chance of a passive (`Deadly Touch`); never an entry.
    pub const CRITICAL_PASSIVE: Self = Self(178);
    /// 180: no damage from players (`Invincible` after a kill).
    pub const IMMORTAL: Self = Self(180);
    /// 181: resistances down, by percent.
    pub const RESISTANCES_DOWN: Self = Self(181);
    /// 182: woodcutting experience (`Fish Soup`; [`profession`] for the professions' kinds up to 225).
    pub const WOODCUTTING_EXPERIENCE: Self = Self(182);
    /// 183: woodcutting speed (`Carrot Soup`).
    pub const WOODCUTTING_SPEED: Self = Self(183);
    /// 185: quarrying experience (`Bacon Wrapped Asparagus`).
    pub const QUARRYING_EXPERIENCE: Self = Self(185);
    /// 186: quarrying speed (`Omelette`).
    pub const QUARRYING_SPEED: Self = Self(186);
    /// 188: mining experience (`Filet Mignon`).
    pub const MINING_EXPERIENCE: Self = Self(188);
    /// 189: mining speed (`Tomato Soup`).
    pub const MINING_SPEED: Self = Self(189);
    /// 191: archaeology experience (`Cream of Asparagus Soup`).
    pub const ARCHAEOLOGY_EXPERIENCE: Self = Self(191);
    /// 192: archaeology speed (`Salmon Steak`).
    pub const ARCHAEOLOGY_SPEED: Self = Self(192);
    /// 194: fishing experience (`Puffer`).
    pub const FISHING_EXPERIENCE: Self = Self(194);
    /// 195: fishing speed (`Blue Marlin`).
    pub const FISHING_SPEED: Self = Self(195);
    /// 196: fishing success (`Swordfish`, `Mystic Leviathan`).
    pub const FISHING_SUCCESS: Self = Self(196);
    /// 197: harvesting experience (`Sweet Corn Soup`).
    pub const HARVESTING_EXPERIENCE: Self = Self(197);
    /// 198: harvesting speed (`Baked Bonito`).
    pub const HARVESTING_SPEED: Self = Self(198);
    /// 200: skinning experience (`Roast Chicken`).
    pub const SKINNING_EXPERIENCE: Self = Self(200);
    /// 201: skinning speed (`Asparagus with Poached Egg`).
    pub const SKINNING_SPEED: Self = Self(201);
    /// 203: herbalism experience (`Cream of Mushroom Soup`).
    pub const HERBALISM_EXPERIENCE: Self = Self(203);
    /// 204: herbalism speed (`Grilled Perch`).
    pub const HERBALISM_SPEED: Self = Self(204);
    /// 206: the speed of every gathering profession (`Gathering Speed Scroll`, `Zucchini with Sauce`).
    pub const GATHERING_SPEED: Self = Self(206);
    /// 209: crafting experience (`Stuffed Eggplant`).
    pub const CRAFTING_EXPERIENCE: Self = Self(209);
    /// 225: crafting speed (`Crafting Speed Potion`).
    pub const CRAFTING_SPEED: Self = Self(225);
    /// 215: shuffles the skill bar (`Confuse`).
    pub const CONFUSE: Self = Self(215);
    /// 217: less healing and energy gain (`Missing Recovery`).
    pub const LESS_RECOVERY: Self = Self(217);
    /// 218: no teleport (`TP Block`).
    pub const NO_TELEPORT: Self = Self(218);
    /// 210: `Meditate` (`Type4SpeedType::BUFF_TYPE_PROTECTIONMODE`).
    pub const MEDITATE: Self = Self(Type4SpeedType::BuffTypeProtectionmode as i32);
    /// 213: experience of a food.
    pub const FOOD_EXPERIENCE: Self = Self(213);
    /// 214: maximum MP of a food.
    pub const FOOD_MAX_MANA: Self = Self(214);
    /// 219: no magic damage.
    pub const MAGIC_BARRIER: Self = Self(219);
    /// 221: attack up, defence and resistances down (`Rampage`).
    pub const RAMPAGE: Self = Self(221);
    /// 222: a share of the damage dealt heals (`Vital Surge`).
    pub const HEALING_HITS: Self = Self(222);
    /// 223: attack against monsters.
    pub const ATTACK_AGAINST_MONSTERS: Self = Self(223);
    /// 224: defence against monsters.
    pub const DEFENCE_AGAINST_MONSTERS: Self = Self(224);
    /// 226: dagger defence scroll.
    pub const DAGGER_DEFENCE_SCROLL: Self = Self(226);
    /// 227: sword defence scroll.
    pub const SWORD_DEFENCE_SCROLL: Self = Self(227);
    /// 228: axe defence scroll.
    pub const AXE_DEFENCE_SCROLL: Self = Self(228);
    /// 229: club (mace) defence scroll.
    pub const CLUB_DEFENCE_SCROLL: Self = Self(229);
    /// 230: spear defence scroll.
    pub const SPEAR_DEFENCE_SCROLL: Self = Self(230);
    /// 231: bow defence scroll.
    pub const BOW_DEFENCE_SCROLL: Self = Self(231);
    /// 232: claw (jamadar) defence scroll.
    pub const CLAW_DEFENCE_SCROLL: Self = Self(232);
    /// 233: staff defence scroll ("Increases staff defense by 5 for 20 min.").
    pub const STAFF_DEFENCE_SCROLL: Self = Self(233);
    /// 234: every weapon defence.
    pub const ALL_WEAPON_DEFENCES: Self = Self(234);
    /// 236: the debuffs that land on the holder are shorter (`De Buff Reduce %20`, `%10`).
    pub const SHORTER_DEBUFFS: Self = Self(236);
    /// 242: maximum HP, an accessory's proc.
    pub const PROC_MAX_HEALTH: Self = Self(242);
    /// 243: defence, an accessory's proc.
    pub const PROC_DEFENCE: Self = Self(243);
    /// 244: attack, an accessory's proc; magic attack, a food.
    pub const PROC_ATTACK: Self = Self(244);
    /// 248: the first hit does nothing, the attack is lower until then (`Last Bastion`).
    pub const ABSORB_HIT: Self = Self(248);
    /// 252: weapon defences down (`Fragility`).
    pub const WEAPON_DEFENCE_DOWN: Self = Self(252);
    /// 253: the next skill hit burns MP (`Mana Judgment`).
    pub const MANA_BURN_HIT: Self = Self(253);
    /// A monster's sleep (Task 31, type-7 `target_change` 2): a server-side lock entry, no
    /// `MAGIC_TYPE4` row. Its number is the negative of the effect type 7, outside every Rise
    /// `BuffType` (1 ..= 253) and outside the record's byte, so it writes no s2c 0x23 or 0x11 (the
    /// client's sleep is the replicated `IsNpcSleep`, whose catalog meaning differs: R-PROTO-1,
    /// G-P3-133).
    pub const SLEEP: Self = Self(-7);

    /// Whether the kind's `Speed` goes into the movement layer's slot ([`speed::fold`]): the speed
    /// kinds of `Type4SpeedType` that are not a lock (6, 40, 210).
    pub fn is_speed(self) -> bool {
        self == Self::SPEED || self == Self::SLOW || self == Self::MEDITATE
    }

    /// Whether applying the kind sets the client's one speed factor and its end resets it to 1.0: the
    /// client's `IsSpeedType` (mask `0x810000400040` and 210: 6, 22, 40, 47, 210; RE-15).
    pub fn sets_speed_factor(self) -> bool {
        self.is_speed() || self.fills_freeze_slot()
    }

    /// Whether the kind is an action lock (47 stun, 22 freeze; study S23; Task 31's sleep): the unit
    /// neither attacks nor casts, and a monster neither moves nor decides, until the entry ends.
    pub fn is_lock(self) -> bool {
        self == Self::STUN || self == Self::FREEZE || self == Self::SLEEP
    }

    /// Whether the kind fills the movement layer's freeze slot with the client's clamp (47 stun, 22
    /// freeze; `SetFrezePlayer`): a sleep does not (it holds monsters only, and is no client freeze).
    pub fn fills_freeze_slot(self) -> bool {
        self == Self::STUN || self == Self::FREEZE
    }

    /// Whether a kind without a column set harms its holder. Read from the texts and the targets of the
    /// rows of build 2026-12-04: the skills of these kinds are cast at enemies, those of every other
    /// such kind (food, scrolls, potions, shields, passives) help whoever holds them.
    pub fn is_harmful(self) -> bool {
        matches!(self, Self::CURSE_MARK | Self::CONFUSE)
    }

    /// The byte of s2c 0x23 and 0x11; `None` beyond a byte (no Rise row: 1..=253).
    pub fn wire(self) -> Option<u8> {
        u8::try_from(self.0).ok()
    }
}
