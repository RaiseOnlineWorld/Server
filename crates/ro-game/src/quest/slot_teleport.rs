//! "Teleport (Item)" of the quest window (Phase 5 Task 18): `Server_TeleportQuestSlot(QuestData, QuestIndex,
//! MonsterId)`, planned read-only.
//!
//! **It teleports, it does not walk.** The window has two buttons beside OK. "Walk" lets the client run the
//! character to the place and sends nothing. "Teleport (Item)" or "Teleport (Coins)" sends this request.
//! Read in the cooked blueprints of build 2026-12-04 (`Quest_Dialog`; `MMOPlayerCharacter`, function
//! `Quest Slot Teleportation`, the body the official server runs) and said by the item itself, 910352000:
//! "Instantly teleports you to the nearest location of quest-related monsters."
//!
//! **The official body, in order:**
//! 1. the cooldown has passed, else a line with the whole seconds left ([`WAIT_TEXT`]);
//! 2. the quest has the button (`IsTeleportableSlotQuest`);
//! 3. the slot names: of the kill task `QuestIndex` when `MonsterId` is above 0 and there is one, **else of
//!    the bring task `QuestIndex`** (110 of the 378 quests with the button bring items);
//! 4. the coins are there, if it costs coins;
//! 5. the nearest slot actor of the level with one of these names, less than [`FARTHEST_CM`] away
//!    (`GetMonsterSlotLocation`); without one nothing happens. Compared is the slot's stored `SlotName`,
//!    letter by letter (`FidTxtArray` with `EqualEqual_StrStr`), never the name of its actor;
//! 6. the coins (`GateTeleport`) and one item (`DeleteOperationQuest`) are taken;
//! 7. `UpdateRandomPosition(place, 5.0)`, and the cooldown starts: `SlotTeleportAddCooldown` seconds.
//!
//! **Ours, `guessed`:** the quest must be accepted, and the monster must belong to the task (the client's
//! window offers nothing else); the player must be free to act; a refusal but that of the cooldown says why.
//!
//! **Observed** in the recording of 2026-12-22 (`docs/phase-5/re-slot-teleport.md`; 9 teleports, 2 refusals by
//! the cooldown): the nearest slot every time, the landing ([`SPREAD_CM`], and [`crate::teleport::random_yaw`],
//! the facing of a town landing, in 9 of 9), one item, the line.

use glam::Vec3;
use jiff::Timestamp;
use ro_content::quest::KillTarget;
use ro_content::{Content, NamedSlot, Quest};
use ro_protocol::enums::{
    EGiveItemType, EGoldLossType, EItemDeleteOperationType, ELogWindowTypeGroup,
    ENativeSystemMessageType, EPlayerStateMessageType,
};
use ro_protocol::tcp::WriteLogFromServer;
use ro_util::{Gold, NpcId};
use std::time::Duration;

use super::items::pieces;
use crate::item::plan as plan_txn;
use crate::item::request::{Exchange, TxnAction, TxnLimits, TxnRequest};
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn, TxnId};
use crate::player::Player;

/// How far a slot may be, in cm: the start value of the body's search (10 km, more than any level).
pub const FARTHEST_CM: f32 = 1_000_000.0;
/// How far from the slot the player may land: the 5.0 of the body are centimetres (observed: 2.8 to 4.8 cm in 9
/// of 9). That every point of the circle is equally likely is `guessed`.
pub const SPREAD_CM: f32 = 5.0;

/// The body's line during the cooldown; `{CooldownSecond}` is the whole seconds left.
const WAIT_TEXT: &str =
    "You have teleported to different area recently. Please wait for {CooldownSecond} sec.";
const WAIT_PLACE: &str = "{CooldownSecond}";

/// Where the player goes and what follows, once it has paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotTrip {
    /// The slot's place in [`ro_content::SpawnTable::named_slots`] of the level.
    pub slot: usize,
    /// The coins it costs.
    pub price: Gold,
    /// `GoldCarryCap`, for the gold record.
    pub cap: Gold,
    /// How long the next one has to wait.
    pub cooldown: Duration,
}

/// A checked request.
#[derive(Debug, Clone)]
pub struct Planned {
    /// The trip.
    pub trip: SlotTrip,
    /// What takes the price; `None` for a free one.
    pub txn: Option<ItemTxn>,
}

/// Why nobody is teleported. Nothing was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotRefusal {
    /// The player may not act now.
    NotNow,
    /// The quest has no such button, task or monster: the client offers none of it.
    Impossible,
    /// The quest is not in the list (any more).
    NotAccepted,
    /// No slot of the task lies in this level.
    NoSlot,
    /// Not enough coins; the price.
    Gold(Gold),
    /// The item is not in the bag.
    Item,
    /// The item core refused it, or it was not written.
    Failed,
}

impl SlotRefusal {
    /// The chat line: the client's own words where its window has them (`Quest_Dialog`), else ours.
    pub fn text(self) -> String {
        match self {
            Self::NotNow => "You are busy right now!".to_owned(),
            Self::Impossible | Self::NotAccepted | Self::Failed => {
                "You cannot teleport to this quest now.".to_owned()
            }
            Self::NoSlot => "No slot found".to_owned(),
            Self::Gold(price) => format!("Not enough Gold! You need {} Gold.", price.0),
            Self::Item => "You need 1 items to use this feature".to_owned(),
        }
    }
}

/// The slot names of the task the request means (module documentation, 3); `None` when there is no such
/// task, or the monster is none of its.
fn names_of(quest: &Quest, task: i32, monster: i32) -> Option<&[String]> {
    let place = usize::try_from(task).ok()?;
    let kill = (monster > 0)
        .then(|| quest.tasks.kill_tasks().nth(place))
        .flatten();
    if let Some((_, kill)) = kill {
        let wanted = KillTarget::Monster(NpcId(monster));
        return kill
            .targets
            .contains(&wanted)
            .then_some(kill.slot_names.as_slice());
    }
    let bring = quest.tasks.bring_tasks().get(place)?;
    Some(&bring.slot_names)
}

/// The place in `slots` of the one nearest to `from` whose name is in `names`; of two equally near the
/// first.
fn nearest(slots: &[NamedSlot], names: &[String], from: Vec3) -> Option<usize> {
    let mut best = None;
    let mut range = FARTHEST_CM;
    for (place, slot) in slots.iter().enumerate() {
        let distance = slot.location_cm.distance(from);
        if distance < range && names.contains(&slot.name) {
            range = distance;
            best = Some(place);
        }
    }
    best
}

/// The teleport of `player` to the task `task` of `quest`, where `slots` are the named slots of its level,
/// at the wall-clock time `now` (the item counts as a quest item does, `quest::items`). The cooldown and
/// whether the player may act are the caller's questions.
///
/// # Errors
/// [`SlotRefusal`], the first check that fails.
pub fn plan(
    player: &Player,
    quest: &Quest,
    (task, monster): (i32, i32),
    slots: &[NamedSlot],
    content: &Content,
    now: Timestamp,
) -> Result<Planned, SlotRefusal> {
    let button = quest.slot_teleport.ok_or(SlotRefusal::Impossible)?;
    let names = names_of(quest, task, monster).ok_or(SlotRefusal::Impossible)?;
    if player.quests.get(quest.id).is_none() {
        return Err(SlotRefusal::NotAccepted);
    }
    if player.gold < button.price {
        return Err(SlotRefusal::Gold(button.price));
    }
    let slot = nearest(slots, names, player.unit.position).ok_or(SlotRefusal::NoSlot)?;
    let give = match button.item {
        Some(item) => pieces(player, item, 1, now).ok_or(SlotRefusal::Item)?,
        None => Vec::new(),
    };
    let cap = content.mechanics.gold_carry_cap();
    let trip = SlotTrip {
        slot,
        price: button.price,
        cap,
        cooldown: Duration::from_secs(u64::from(button.cooldown_seconds)),
    };
    let removal = EItemDeleteOperationType::DeleteOperationQuest;
    let fee = EGoldLossType::GateTeleport;
    let gold_delta = button.price.0.checked_neg().ok_or(SlotRefusal::Failed)?;
    let reason = match (give.is_empty(), gold_delta == 0) {
        (true, true) => return Ok(Planned { trip, txn: None }),
        (true, false) => {
            let txn = ItemTxn::without_items(
                player.character,
                gold_delta,
                EconomyReason::Gold(fee),
                Counterpart::None,
            );
            let txn = Some(txn);
            return Ok(Planned { trip, txn });
        }
        (false, true) => EconomyReason::ItemRemoval(removal),
        // No quest of this build asks for both.
        (false, false) => EconomyReason::ItemService {
            gain: EGiveItemType::QuestDrop,
            removal,
            fee: Some(fee),
        },
    };
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive: Vec::new(),
            give,
            gold_delta,
            reason,
            counterpart: Counterpart::None,
        }),
    };
    let limits = TxnLimits::for_player(player, cap);
    match plan_txn(
        &player.inventory,
        player.gold,
        &content.items,
        &limits,
        request,
    ) {
        Ok(txn) => Ok(Planned {
            trip,
            txn: Some(txn),
        }),
        Err(error) => {
            tracing::debug!(
                character_id = player.character.0,
                quest_id = quest.id.0,
                %error,
                "quest slot teleport refused by the item core"
            );
            Err(SlotRefusal::Failed)
        }
    }
}

impl Player {
    /// s2c 0x27/0x15 `write_log_from_server` during the cooldown, with the members of the official body:
    /// message type 16, system message type 2, no PvP reset, no window group.
    pub fn slot_teleport_wait(&self, left: Duration) -> WriteLogFromServer {
        let text = WAIT_TEXT.replace(WAIT_PLACE, &left.as_secs().to_string());
        WriteLogFromServer {
            message_type: EPlayerStateMessageType::ErrorMsg,
            log_text: text.as_str().into(),
            system_message_type: u8::from(ENativeSystemMessageType::Error),
            reset_pvp: false,
            log_window_type_group: u8::from(ELogWindowTypeGroup::None),
        }
    }
}
