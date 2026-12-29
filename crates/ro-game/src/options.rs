//! The player's own settings (Phase 4 Task 35): the auto-loot filter and the walk style.
//!
//! **Auto-loot filter** (`AutoLootSettings`). The options window sends the whole filter
//! (`Server_SetAutoLootingOptions`), and the client's filter is what the server answers
//! (`Client_SetAutoLootingOptionsResult` 0x1456788F0 copies it), so an accepted filter goes back as it
//! came; the entry sends the kept one. The client applies it itself (`CheckLootOptions` 0x145677830),
//! so the server only keeps it, in `game.character_auto_loot` with the save (K210 (1)). A character without a filter has the window's full one: every group,
//! every class the window offers, countable items and no price limit (the captured official join).
//!
//! **Walk style** (`LocamatifEnum`). The pawn's server body multicasts the style with no condition; the
//! style itself is not kept, because the client keeps no replicated value of it either. The multicast
//! is reliable, so every one takes a place in the reliable buffer of every observer. [`WalkStyles`]
//! therefore lets one style out per [`WALK_STYLE_INTERVAL`], the last one asked for: a changed client
//! cannot fill the buffers of the players around it (ours; R-PROTO-7).
//!
//! **"Hide My Equipment Information"** (client 17.0.0; Phase 8 Task 35). The client keeps the setting itself
//! and tells it once in each login, before anything is said to it; the server answers with the value
//! (`Client_StatusChangePlayerEquipmentEnabled`, 74 ms later in the recording of 2026-12-22, three logins of
//! three). So the client's word counts, and the stored one ([`KeptEquipmentInfo`]) holds from the entry until
//! it comes.

use std::time::{Duration, Instant};

use ro_db::CharacterAutoLoot;
use ro_protocol::enums::{AutoLootItemGroup, EItemClassQuality, LocamatifEnum};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::AutoLootSettings;
use ro_protocol::ue::ObjectRef;
use ro_util::CharacterId;

use crate::progression::PawnTarget;

/// A settings request of the client.
#[derive(Debug, Clone, PartialEq)]
pub enum OptionRpc {
    /// `Server_SetAutoLootingOptions`: the filter the options window sends, not checked yet.
    AutoLoot(AutoLootSettings),
    /// `ServerChangeLocamatif`: the walk style.
    WalkStyle(LocamatifEnum),
    /// `Server_StatusChangePlayerEquipmentEnabled`: whether others may look at the equipment.
    ShowEquipmentInfo(bool),
    /// `Server_GetPlayerEquipmentInformation` and its form by name.
    LookAt(LookTarget),
}

/// Whose equipment a player wants to see.
#[derive(Debug, Clone, PartialEq)]
pub enum LookTarget {
    /// The pawn it picked; `None`: none.
    Pawn(Option<ObjectRef>),
    /// The name it typed (`/playerinfo <name>`); `None`: no text.
    Name(Option<String>),
}

/// A settings RPC queued on a player's UDP session in apply, written in the replicate phase.
#[derive(Debug, Clone, PartialEq)]
pub enum OptionCall {
    /// `Client_SetAutoLootingOptionsResult` on the own controller.
    AutoLoot(pc::ClientSetAutoLootingOptionsResultParams),
    /// `ClientExternalBonusInfo` on the own pawn: the titles changed (Phase 7 Task 26).
    ExternalBonus(Box<pawn::ClientExternalBonusInfoParams>),
    /// `MultiChangeLocamatif` on a pawn.
    WalkStyle(PawnTarget, pawn::MultiChangeLocamatifParams),
    /// `Client_StatusChangePlayerEquipmentEnabled` on the own controller.
    ShowEquipmentInfo(pc::ClientStatusChangePlayerEquipmentEnabledParams),
    /// `Client_GetPlayerEquipmentInformation` on the own controller.
    EquipmentInfo(Box<pc::ClientGetPlayerEquipmentInformationParams>),
    /// `Client_GetPlayerEquipmentInformationError` on the own controller.
    EquipmentInfoRefused(pc::ClientGetPlayerEquipmentInformationErrorParams),
    /// `Client_ReceiveSystemMessage` on the own controller's `SocialSystemComponent`.
    SystemLine(social::ClientReceiveSystemMessageParams),
    /// `Client_UpdatePunishment` on the own pawn: the client's line about what a punishment forbids (Phase 6
    /// Task 19).
    Forbidden(Box<pawn::ClientUpdatePunishmentParams>),
    /// `Client_KingTitleChange` on the own PlayerState: the king's title changed
    /// ([`crate::player::titles::king_title_change`]).
    KingTitle(ps::ClientKingTitleChangeParams),
}

/// Whether others may look at a player's equipment, and whether the player changed it in this entry (then
/// every save carries it, K171).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeptEquipmentInfo {
    is_hidden: bool,
    is_changed: bool,
}

impl KeptEquipmentInfo {
    /// The stored setting.
    pub fn of_stored(is_hidden: bool) -> Self {
        Self {
            is_hidden,
            is_changed: false,
        }
    }

    /// Whether nobody may look.
    pub fn is_hidden(self) -> bool {
        self.is_hidden
    }

    /// Takes the player's word. The login repeats the setting, which changes nothing.
    pub(crate) fn set_hidden(&mut self, is_hidden: bool) {
        self.is_changed |= self.is_hidden != is_hidden;
        self.is_hidden = is_hidden;
    }

    /// What a save writes; `None` while nothing changed.
    pub(crate) fn save(self) -> Option<bool> {
        self.is_changed.then_some(self.is_hidden)
    }
}

/// The least time between two walk styles of one player (ours, `docs/phase-3/guessed-values.md`).
pub const WALK_STYLE_INTERVAL: Duration = Duration::from_secs(1);
/// The most styles a player may ask for in one interval; more is a flood (ours).
pub const WALK_STYLE_REQUESTS: u32 = 20;

/// The walk styles a player asked for and has not shown yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WalkStyles {
    /// The last style asked for since the last one shown.
    wanted: Option<LocamatifEnum>,
    shown_at: Option<Instant>,
    /// The requests since the interval began.
    asked: u32,
}

impl WalkStyles {
    /// The player asks for `style`. Whether this request makes a flood of it: true once per interval.
    pub fn ask(&mut self, style: LocamatifEnum) -> bool {
        self.wanted = Some(style);
        self.asked = self.asked.saturating_add(1);
        self.asked == WALK_STYLE_REQUESTS + 1
    }

    /// The style to show at `now`, if one waits and the interval of the last one is over.
    pub fn due(&mut self, now: Instant) -> Option<LocamatifEnum> {
        let is_waiting = self
            .shown_at
            .is_some_and(|at| now.saturating_duration_since(at) < WALK_STYLE_INTERVAL);
        if is_waiting {
            return None;
        }
        self.asked = 0;
        let style = self.wanted.take()?;
        self.shown_at = Some(now);
        Some(style)
    }
}

/// The item groups of the options window, in its order.
const GROUPS: [AutoLootItemGroup; 13] = [
    AutoLootItemGroup::Weapon,
    AutoLootItemGroup::Armor,
    AutoLootItemGroup::Shield,
    AutoLootItemGroup::Jewelry,
    AutoLootItemGroup::Misc,
    AutoLootItemGroup::WarriorArmor,
    AutoLootItemGroup::WarriorWeapon,
    AutoLootItemGroup::RogueArmor,
    AutoLootItemGroup::RogueWeapon,
    AutoLootItemGroup::MageArmor,
    AutoLootItemGroup::MageWeapon,
    AutoLootItemGroup::PriestArmor,
    AutoLootItemGroup::PriestWeapon,
];

/// The item classes the options window offers, in its order. It has no box for the regenerated
/// classes and the rewindable one.
const CLASSES: [EItemClassQuality; 10] = [
    EItemClassQuality::CommonArmorWeapon,
    EItemClassQuality::RareArmorWeapon,
    EItemClassQuality::EpicArmorWeapon,
    EItemClassQuality::UniqueArmorWeapon,
    EItemClassQuality::UniqueJewelries,
    EItemClassQuality::LegendaryArmorWeapon,
    EItemClassQuality::LegendaryJewelries,
    EItemClassQuality::MythicArmorWeapon,
    EItemClassQuality::MythicJewelries,
    EItemClassQuality::AncientArmorWeapon,
];

/// Why a filter is refused: the options window cannot send it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FilterError {
    /// A group that does not exist or is listed twice.
    #[error("auto-loot filter with a wrong item group")]
    Group,
    /// A class the window does not offer or that is listed twice.
    #[error("auto-loot filter with a wrong item class")]
    Class,
    /// A negative price.
    #[error("auto-loot filter with a negative price")]
    Price,
}

/// A checked auto-loot filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoLootFilter {
    groups: Vec<i32>,
    classes: Vec<i32>,
    countable: bool,
    minimum_price: i32,
}

impl Default for AutoLootFilter {
    fn default() -> Self {
        Self {
            groups: GROUPS.iter().map(|group| *group as i32).collect(),
            classes: CLASSES.iter().map(|class| *class as i32).collect(),
            countable: true,
            minimum_price: 0,
        }
    }
}

/// Whether every value of `list` is in `allowed`, each at most once.
fn distinct_members(list: &[i32], allowed: impl Fn(i32) -> bool) -> bool {
    list.iter()
        .enumerate()
        .all(|(at, value)| allowed(*value) && !list.iter().take(at).any(|seen| seen == value))
}

impl TryFrom<AutoLootSettings> for AutoLootFilter {
    type Error = FilterError;

    fn try_from(sent: AutoLootSettings) -> Result<Self, FilterError> {
        if !distinct_members(&sent.item_kind_list, |v| {
            GROUPS.iter().any(|group| *group as i32 == v)
        }) {
            return Err(FilterError::Group);
        }
        if !distinct_members(&sent.item_class_list, |v| {
            CLASSES.iter().any(|class| *class as i32 == v)
        }) {
            return Err(FilterError::Class);
        }
        if sent.min_sell_price < 0 {
            return Err(FilterError::Price);
        }
        Ok(Self {
            groups: sent.item_kind_list,
            classes: sent.item_class_list,
            countable: sent.is_counteable_loot,
            minimum_price: sent.min_sell_price,
        })
    }
}

impl AutoLootFilter {
    /// The groups it takes; empty: every group.
    pub fn groups(&self) -> &[i32] {
        &self.groups
    }

    /// Whether it takes the item class `class`.
    pub fn takes_class(&self, class: i32) -> bool {
        self.classes.contains(&class)
    }

    /// Whether it takes countable items.
    pub fn takes_countable(&self) -> bool {
        self.countable
    }

    /// The lowest price an NPC pays for what it takes; 0: no limit.
    pub fn minimum_price(&self) -> i32 {
        self.minimum_price
    }

    /// `Client_SetAutoLootingOptionsResult` with this filter.
    pub fn result(&self) -> pc::ClientSetAutoLootingOptionsResultParams {
        pc::ClientSetAutoLootingOptionsResultParams {
            loot_settings: Some(AutoLootSettings {
                item_kind_list: self.groups.clone(),
                item_class_list: self.classes.clone(),
                is_counteable_loot: self.countable,
                min_sell_price: self.minimum_price,
            }),
        }
    }
}

/// The filter a player has, and whether it set one in this entry (then every save carries it, K171).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptAutoLoot {
    filter: AutoLootFilter,
    is_changed: bool,
}

impl KeptAutoLoot {
    /// The filter of a stored row; the default without one, and for a row whose values the window
    /// does not know (logged).
    pub fn of_stored(character: CharacterId, row: Option<&CharacterAutoLoot>) -> Self {
        let Some(row) = row else {
            return Self::default();
        };
        let numbers = |list: &[i16]| list.iter().copied().map(i32::from).collect();
        let stored = AutoLootSettings {
            item_kind_list: numbers(&row.item_groups),
            item_class_list: numbers(&row.item_classes),
            is_counteable_loot: row.takes_countable,
            min_sell_price: row.minimum_sell_price,
        };
        let filter = AutoLootFilter::try_from(stored).unwrap_or_else(|error| {
            tracing::warn!(character_id = character.0, %error, "stored filter not used");
            AutoLootFilter::default()
        });
        Self {
            filter,
            is_changed: false,
        }
    }

    /// The filter.
    pub fn filter(&self) -> &AutoLootFilter {
        &self.filter
    }

    /// Checks and takes the filter `sent`, as the player's request does.
    ///
    /// # Errors
    /// [`FilterError`] when the options window cannot send it.
    pub fn replace(&mut self, sent: AutoLootSettings) -> Result<(), FilterError> {
        self.set(AutoLootFilter::try_from(sent)?);
        Ok(())
    }

    /// Takes the filter the player set.
    pub(crate) fn set(&mut self, filter: AutoLootFilter) {
        self.filter = filter;
        self.is_changed = true;
    }

    /// The row a save writes; `None` while the player set nothing.
    pub(crate) fn save(&self) -> Option<CharacterAutoLoot> {
        let numbers = |list: &[i32]| list.iter().filter_map(|v| i16::try_from(*v).ok()).collect();
        self.is_changed.then(|| CharacterAutoLoot {
            item_groups: numbers(&self.filter.groups),
            item_classes: numbers(&self.filter.classes),
            takes_countable: self.filter.countable,
            minimum_sell_price: self.filter.minimum_price,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_equipment_setting_is_saved_once_it_changed() {
        let mut kept = KeptEquipmentInfo::of_stored(false);
        kept.set_hidden(false);
        assert_eq!(kept.save(), None, "the login's repeat");
        kept.set_hidden(true);
        assert_eq!((kept.is_hidden(), kept.save()), (true, Some(true)));
        // A save may have written the change, so the way back is written too.
        kept.set_hidden(false);
        assert_eq!((kept.is_hidden(), kept.save()), (false, Some(false)));
    }

    #[test]
    fn a_flood_is_reported_once_per_interval() {
        let start = Instant::now();
        let mut styles = WalkStyles::default();
        let floods = |styles: &mut WalkStyles, count: u32| {
            (0..count)
                .filter(|_| styles.ask(LocamatifEnum::Walk1))
                .count()
        };
        assert_eq!(floods(&mut styles, WALK_STYLE_REQUESTS), 0);
        assert_eq!(floods(&mut styles, 1), 1);
        assert_eq!(floods(&mut styles, 500), 0, "once");
        assert_eq!(styles.due(start), Some(LocamatifEnum::Walk1));
        // The next interval counts anew.
        assert_eq!(floods(&mut styles, WALK_STYLE_REQUESTS), 0);
        assert_eq!(styles.due(start), None);
        assert_eq!(floods(&mut styles, 1), 1);
        let next = start + WALK_STYLE_INTERVAL;
        assert_eq!(styles.due(next), Some(LocamatifEnum::Walk1));
        assert_eq!(styles.due(next + WALK_STYLE_INTERVAL), None, "none waits");
    }
}
