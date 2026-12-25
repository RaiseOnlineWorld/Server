//! The skill quests (Phase 5 Task 16, R14 as revised): a skill of `content.skill_quest` is closed until
//! its character has opened it. The client opens one by using the skill book: it sends
//! `NativeServerPlayerSkillQuest(OpenGuest, ItemGroup)` with the skill quest's asset and the way to pay.
//! No NPC takes part.
//!
//! **One list decides.** [`Player::unlocked_skills`] is what the gate of every cast asks (K221) and what
//! `ClinetRecvSkillOpen` tells the client, at the login and after every change. It follows from the stored
//! set and the present class and nation ([`super::unlocks`]); the set grows only by the commit of the
//! transaction that takes the price ([`ro_db::SkillUnlockChange`]). No save writes it.
//!
//! **The checks**, in order: the skill quest exists; the class is exactly its class (the body of the client
//! asks the same) and the nation its nation; the level is reached; the skill is closed; the payment is
//! group 1 or 2; the gold and the items are there.

use ro_content::quest::{SkillQuest, SkillQuestCost};
use ro_content::{Content, Nation};
use ro_db::{SkillUnlock, SkillUnlockChange, SkillUnlockSource};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::{Gold, ItemId};

use crate::item::protection::is_protected;
use crate::item::request::{Exchange, Give, TxnAction, TxnLimits, TxnRequest};
use crate::item::service::asset_path;
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn, TxnId};
use crate::item::{Container, plan as plan_txn};
use crate::player::Player;

/// `ItemGroup` of the first way to pay (`skill_quest_cost_item.item_group`).
const PRIMARY_GROUP: u8 = 1;
/// `ItemGroup` of the second way.
const SECONDARY_GROUP: u8 = 2;

/// The chat line of an opened skill (our own text, `guessed`, as [`refusal_text`]).
pub const DONE_TEXT: &str = "You have learned a new skill.";

/// Why a skill was not opened. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRefusal {
    /// The player may not act now, or asks too soon.
    NotNow,
    /// The request names no skill quest, or no way to pay: the client offers neither.
    Impossible,
    /// Another class or nation.
    OtherClass,
    /// The level is too low.
    LevelTooLow,
    /// The skill is open already.
    Open,
    /// Not enough gold.
    Gold,
    /// Not enough pieces of an item (protected, locked and test shop pieces do not count).
    Items(ItemId),
    /// The planner refused it.
    Failed,
}

impl Player {
    /// `OpenClinetPlayerSkillQuest(SkillId)`: the client opens the window of `skill`. **Nothing sends it:** the
    /// player opens the window from the skill menu, and when the official server opens it is not known (R19,
    /// `docs/phase-5/re-peer-answers.md`); the request names its skill itself.
    pub fn skill_quest_window(&self, skill: &SkillQuest) -> pc::OpenClinetPlayerSkillQuestParams {
        pc::OpenClinetPlayerSkillQuestParams {
            skill_id: Some(skill.magic.0),
        }
    }
}

/// The chat line of a refusal.
pub fn refusal_text(refusal: OpenRefusal) -> &'static str {
    match refusal {
        OpenRefusal::NotNow => "You are busy right now!",
        OpenRefusal::Impossible | OpenRefusal::Failed => "The skill could not be learned.",
        OpenRefusal::OtherClass => "Your class cannot learn this skill.",
        OpenRefusal::LevelTooLow => "Your level is not high enough to learn this skill.",
        OpenRefusal::Open => "You have already learned this skill.",
        OpenRefusal::Gold => "Not enough Gold!",
        OpenRefusal::Items(_) => "You do not have the required items.",
    }
}

/// An opening ready to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// Takes the price and unlocks the skill.
    pub txn: ItemTxn,
    /// The gold it takes.
    pub cost: Gold,
}

/// The way to pay `group` names.
fn payment(skill: &SkillQuest, group: u8) -> Option<(&SkillQuestCost, SkillUnlockSource)> {
    match group {
        PRIMARY_GROUP => Some((&skill.primary, SkillUnlockSource::PrimaryCost)),
        SECONDARY_GROUP => Some((&skill.secondary, SkillUnlockSource::SecondaryCost)),
        _ => None,
    }
}

/// The pieces the inventory gives for `amount` of `item`: the first stacks in slot order that no pending
/// exchange holds, no protection keeps (K193 (1)) and the test shop did not give (K59).
pub(super) fn pieces(player: &Player, item: ItemId, amount: u32) -> Result<Vec<Give>, OpenRefusal> {
    let inventory = &player.inventory;
    let mut left = amount;
    let mut give = Vec::new();
    for (at, held) in inventory.iter(Container::Inventory) {
        if left == 0 {
            break;
        }
        let kept = is_protected(held.flag) || held.is_test_shop_item;
        if held.item != item || inventory.is_locked(at) || kept {
            continue;
        }
        let count = left.min(held.amount);
        give.push(Give { at, count });
        left = left.saturating_sub(count);
    }
    if left > 0 {
        return Err(OpenRefusal::Items(item));
    }
    Ok(give)
}

/// The opening `params` asks for (read-only; module documentation). Whether the player may act at all is
/// the caller's question.
///
/// # Errors
/// [`OpenRefusal`], the first check that fails.
pub fn plan_opening(
    player: &Player,
    params: &pc::NativeServerPlayerSkillQuestParams,
    content: &Content,
) -> Result<Opening, OpenRefusal> {
    let skill = params
        .open_guest
        .as_ref()
        .and_then(asset_path)
        .and_then(|path| content.quests.skill_quest_by_path(&path))
        .ok_or(OpenRefusal::Impossible)?;
    let nation_fits = skill.nation == Nation::All || skill.nation == player.nation;
    if skill.class != player.class || !nation_fits {
        return Err(OpenRefusal::OtherClass);
    }
    if player.level < skill.minimum_level {
        return Err(OpenRefusal::LevelTooLow);
    }
    if player.skill_unlocks.source(skill.magic).is_some() {
        return Err(OpenRefusal::Open);
    }
    let (cost, source) =
        payment(skill, params.item_group.unwrap_or(0)).ok_or(OpenRefusal::Impossible)?;
    if player.gold.0 < cost.gold.0 {
        return Err(OpenRefusal::Gold);
    }
    let mut give = Vec::new();
    for (item, amount) in &cost.items {
        give.extend(pieces(player, *item, *amount)?);
    }
    let gold_delta = cost.gold.0.checked_neg().ok_or(OpenRefusal::Failed)?;
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive: Vec::new(),
            give,
            gold_delta,
            reason: EconomyReason::SkillQuest,
            counterpart: Counterpart::None,
        }),
    };
    let txn = plan_txn(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        request,
    )
    .map_err(|error| {
        tracing::debug!(
            character_id = player.character.0,
            magic_id = skill.magic.0,
            %error,
            "skill quest refused by the item core"
        );
        OpenRefusal::Failed
    })?;
    Ok(Opening {
        txn: txn.with_skill_unlock(SkillUnlockChange::Open(SkillUnlock {
            magic: skill.magic.0,
            source,
        })),
        cost: cost.gold,
    })
}
