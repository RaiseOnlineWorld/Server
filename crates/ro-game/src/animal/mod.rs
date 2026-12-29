//! Mounts and pets (plan Phase 4 Task 13; K103, K113 Q9; `docs/phase-4/re-mount-pet.md`).
//!
//! **The list.** A mount (`Kind` 222) or pet (`Kind` 221) item becomes an entry of the character's
//! "Pets & Mounts" window ("P") when the player registers it: right-clicking it opens
//! `Mount_Apply_Info`, whose confirm button sends `ServerPlayerAnimalExchange(itemslot, ItemNum)`
//! ([`register`]). The item is used up and the entry made ([`AnimalEntry`], one per summon skill,
//! many per character); the client gets it as `ClientUpdateAnimal` ([`added`]) and the whole list at
//! the entry and when one ends as `ClientReciveAnimalsInfo` ([`list`]). An entry ends by its time (K191, [`AnimalEntry::lives_at`]).
//!
//! **Storage** (K202): `game.character_animal` (`docs/data/tables/character_animal.md`), one row per
//! entry, inserted by the registration's item transaction, read with the character's entry; an ended
//! row is deleted at the next entry. The ridden mount and the pet out are memory only.
//!
//! **The summon.** The window puts an entry's skill on the skill bar (`TypeSkillSlot::isMount`); the
//! skill is the item's `Effect1`, a `MAGIC_TYPE18` row of action 2 (mount) or 3 (pet) ([`summon_of`]).
//! Its c2s 0x19 cast lands through [`crate::magic::type18`] and [`ride`]: the server rides the mount
//! (s2c 0x33 `mount_id`, the 0x03 entries' `mount_item_num`, the mounted speed of the movement
//! check) or summons the pet. A cast of the skill of the mount ridden, or of the pet out, ends it
//! (guessed: no dismount record was read, `docs/phase-4/RE.md` P4-RE-16).
//!
//! **The pet's actor** is [`crate::pet`]'s (G-P4-83).
//!
//! **Not built** (R-PROTO-1): the `Level` of an entry (sent 0, as recorded; its meaning is open), and c2s
//! 0x33 (no shipped Blueprint sends it).
//!
//! **Emotes** (K241, G-P4-85): the client's window takes the emote items of `Kind` 223 like a mount
//! or pet, so they become an entry too, whose skill is the item's `Effect1`, a `MAGIC_TYPE18` row of action
//! 4 (guessed). Its cast changes nothing on the server; the cast's own records show it.

mod register;
pub mod ride;

pub use register::{RegisterRefusal, Registration, plan_registration, register_request};

/// The economy reason of a registration: the item is used up for its entry
/// (`EItemDeleteOperationType::DeleteOperationShopAnimal` = 5, K202, `re-mount-pet.md` §10a).
pub const REGISTERED: crate::item::EconomyReason = crate::item::EconomyReason::ItemRemoval(
    ro_protocol::enums::EItemDeleteOperationType::DeleteOperationShopAnimal,
);

use jiff::Timestamp;
use ro_content::{Content, ItemDef, ItemTable, MagicEffect, MagicId, MagicTable};
use ro_protocol::facts;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::structs::CharacterAnimals;
use ro_util::ItemId;

use crate::buff::Buff;
use crate::magic::type18::{ACTION_EMOTE, ACTION_MOUNT, ACTION_PET};
use crate::player::Player;
use crate::server_zone::ServerZone;
use crate::zone::channel_info::fact_i32;
use ro_protocol::enums::ItemFlag;
use ro_util::ItemSerial;

/// `Kind` of a pet item (`udp.animal.pet_item_kind`).
pub const PET_ITEM_KIND: i32 = fact_i32(facts::UDP_ANIMAL_PET_ITEM_KIND);
/// `Kind` of a mount item (`udp.animal.mount_item_kind`).
pub const MOUNT_ITEM_KIND: i32 = fact_i32(facts::UDP_ANIMAL_MOUNT_ITEM_KIND);
/// The third `Kind` the registration dialog takes: the emote items (`udp.animal.other_item_kind`).
pub const OTHER_ITEM_KIND: i32 = fact_i32(facts::UDP_ANIMAL_OTHER_ITEM_KIND);

/// `CharacterAnimals.Level`: its meaning is not resolved; 0 as in every recorded entry (K202, gap list).
const LEVEL: i32 = 0;

/// Whether an entry is a mount, a pet or an emote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimalKind {
    /// `Kind` 222, summoned by a type-18 action 2.
    Mount,
    /// `Kind` 221, summoned by a type-18 action 3.
    Pet,
    /// `Kind` 223, played by a type-18 action 4.
    Emote,
}

impl AnimalKind {
    /// The kind of an item of `Kind` `kind`.
    pub fn of_item_kind(kind: i32) -> Option<Self> {
        match kind {
            MOUNT_ITEM_KIND => Some(Self::Mount),
            PET_ITEM_KIND => Some(Self::Pet),
            OTHER_ITEM_KIND => Some(Self::Emote),
            _ => None,
        }
    }

    /// The `MAGIC_TYPE18.action_type` of its summon.
    pub const fn action(self) -> i32 {
        match self {
            Self::Mount => ACTION_MOUNT,
            Self::Pet => ACTION_PET,
            Self::Emote => ACTION_EMOTE,
        }
    }
}

/// What a mount or pet item summons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summon {
    /// Mount, pet or emote.
    pub kind: AnimalKind,
    /// The summon skill (the item's `Effect1`).
    pub skill: MagicId,
}

/// The summon of the item `def`: its kind, and its `Effect1` when that magic's first effect is the
/// type-18 action of the kind (150 of 150 such items of build 2026-12-04). `None` for any other item.
pub fn summon_of(def: &ItemDef, magic: &MagicTable) -> Option<Summon> {
    let kind = AnimalKind::of_item_kind(def.item.kind)?;
    let skill = MagicId(def.effect_magic);
    match magic.get(skill)?.first.as_ref()? {
        MagicEffect::Actor(row) if row.action_type == kind.action() => Some(Summon { kind, skill }),
        _ => None,
    }
}

/// Whether `player` owns a registered mount whose time has not passed at `now_unix_s` (the mount race asks for
/// one: official guide F 16917).
pub fn has_living_mount(player: &Player, items: &ItemTable, now_unix_s: i64) -> bool {
    player.animals.entries.iter().any(|entry| {
        entry.lives_at(now_unix_s)
            && items.get(entry.item).is_some_and(|def| {
                AnimalKind::of_item_kind(def.item.kind) == Some(AnimalKind::Mount)
            })
    })
}

/// One registered entry of the "Pets & Mounts" list (`CharacterAnimals`; the proposed
/// `game.character_animal` row, `docs/data/tables/character_animal.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimalEntry {
    /// The serial of the item it was made from: its identity.
    pub serial: ItemSerial,
    /// The mount or pet item number (`ItemId`).
    pub item: ItemId,
    /// Its end (`UnixExprationTime`); `None`: none.
    pub expires_at: Option<Timestamp>,
    /// The item's flag, carried over.
    pub flag: ItemFlag,
}

impl AnimalEntry {
    /// Whether its time has not passed at `now_unix_s` (an entry without an end never ends).
    pub fn lives_at(&self, now_unix_s: i64) -> bool {
        self.expires_at
            .is_none_or(|end| end.as_second() > now_unix_s)
    }
}

/// The living entry of `player` whose summon skill is `skill` at `now_unix_s`, with its summon.
pub fn entry_of_skill(
    player: &Player,
    content: &Content,
    skill: MagicId,
    now_unix_s: i64,
) -> Option<(AnimalEntry, Summon)> {
    player.animals.entries.iter().find_map(|entry| {
        let summon = summon_of(content.items.get(entry.item)?, &content.magic)?;
        (summon.skill == skill && entry.lives_at(now_unix_s)).then_some((*entry, summon))
    })
}

/// Whether `player` holds a living entry of the summon skill `skill`, or waits for the commit of a
/// registration of it (one entry per skill, guessed: the cast names the skill only). Judged when a
/// registration is planned and again when its Exchange starts, so two registrations of one skill in
/// one pass or before the first commits cannot both start (review M-1).
pub fn skill_taken(player: &Player, content: &Content, skill: MagicId, now_unix_s: i64) -> bool {
    entry_of_skill(player, content, skill, now_unix_s).is_some()
        || player
            .pending_txns()
            .iter()
            .filter_map(|pending| pending.txn.animal())
            .any(|entry| skill_of(content, entry.item) == Some(skill))
}

/// The summon skill of the mount or pet item `item`, if it is one.
pub fn skill_of(content: &Content, item: ItemId) -> Option<MagicId> {
    summon_of(content.items.get(item)?, &content.magic).map(|summon| summon.skill)
}

/// The list the client gets (`ClientReciveAnimalsInfo.NewPlayerAnimals`): one [`record`] per entry, in
/// the order they were registered.
pub fn list(entries: &[AnimalEntry], items: &ItemTable, zone: ServerZone) -> Vec<CharacterAnimals> {
    entries
        .iter()
        .map(|entry| record(entry, items, zone))
        .collect()
}

/// One entry as the client gets it: `SkillId` is the item's `Effect1`, `Type` its `Kind`, `Flag` the flag
/// the item had (all recorded on 2026-12-22), `UnixExprationTime` the end in Unix seconds of the
/// server's local time (0: none; an end
/// beyond the client's `i32` is sent as its maximum).
pub fn record(entry: &AnimalEntry, items: &ItemTable, zone: ServerZone) -> CharacterAnimals {
    let def = items.get(entry.item);
    CharacterAnimals {
        item_id: entry.item.0,
        skill_id: def.map_or(0, |def| def.effect_magic),
        level: LEVEL,
        type_value: def
            .and_then(|def| u8::try_from(def.item.kind).ok())
            .unwrap_or(0),
        unix_expration_time: entry
            .expires_at
            .map_or(0, |end| zone.wire_end(end.as_second())),
        item_flag: u8::from(entry.flag),
    }
}

/// `ClientUpdateAnimal` of the new entry `entry`: the client adds it to its list (`isfind` false).
pub fn added(
    entry: &AnimalEntry,
    items: &ItemTable,
    zone: ServerZone,
) -> pc::ClientUpdateAnimalParams {
    pc::ClientUpdateAnimalParams {
        isfind: false,
        info: Some(record(entry, items, zone)),
    }
}

impl Animals {
    /// The entries of the stored rows (`game.character_animal`), the list not projected yet (the
    /// entry's recalc does it). A flag outside `ItemFlag` is taken as none (logged).
    pub fn of_stored(rows: &[ro_db::CharacterAnimal]) -> Self {
        let entries = rows
            .iter()
            .map(|row| AnimalEntry {
                serial: ItemSerial(row.serial),
                item: ItemId(row.item_id),
                expires_at: row.expires_at,
                flag: u8::try_from(row.item_flag)
                    .ok()
                    .and_then(|flag| ItemFlag::try_from(flag).ok())
                    .unwrap_or_else(|| {
                        tracing::warn!(
                            serial = row.serial,
                            item_flag = row.item_flag,
                            "stored animal flag out of range: none"
                        );
                        ItemFlag::ItemFlagNone
                    }),
            })
            .collect();
        Self {
            entries,
            list: Vec::new(),
            pet: None,
            speed_aside: None,
        }
    }
}

/// The registered mounts and pets of a player and what it has out: the ridden mount is the player's
/// `activity.mount_item` (the 0x03 entries' `mount_item_num`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Animals {
    /// The entries, in the order they were registered. Changed in apply only.
    pub entries: Vec<AnimalEntry>,
    /// The list as the client last got it or gets it next ([`list`]): projected again whenever the
    /// entries change (apply phase), so the answer to `GetServerQuest` needs no content.
    pub list: Vec<CharacterAnimals>,
    /// The item of the pet out, `None` when none is.
    pub pet: Option<ItemId>,
    /// The run speed buff (`BuffType` 6) the ride set aside (`Instance::set_speed_aside`): it comes
    /// back at the dismounting, if its time has not run out. `None` on foot.
    pub speed_aside: Option<Buff>,
}
