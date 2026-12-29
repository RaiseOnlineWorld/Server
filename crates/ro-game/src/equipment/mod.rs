//! Equipment (plan Phase 3 Task 22; K102, K103, K99, K141, D-3): the equip and unequip requests,
//! the stat recalc they run, durability and repair.
//!
//! | Request | Effect | Answer (in the tick it is carried out) | Evidence |
//! |---|---|---|---|
//! | c2s 0x29/0x01 `send_equip_item(inv_index, equip_type)` | Rearrange `Moves`: the other hand's item to the lowest free inventory slot when a two-handed weapon is involved ([`rules::displaced`], E2E-A), then inventory → equipment (a swap when the slot is filled) | s2c 0x12, for a taken-off item its s2c 0x29/0x01 (its bag slot and the freed hand, `ItemNum` 0: the only record the client writes `EquipmentArray` from, E2E-A m-1) and the visual of its emptied slot, the visual s2c 0x29/0x02 (owner and observers), s2c 0x29/0x01, s2c 0x08/0x00 and 0x08/0x01 when the maxima moved, s2c 0x13/0x02 | official session 2026-12-12 (stream 1, frames 16712–17660; stream 4, 207353–207363), D4-D frame 5609; the take-off: client RE (`docs/phase-3/task-e2e-a-shop-inventory-equip.md` Q3), its order `guessed` |
//! | c2s 0x29/0x00 `send_unequip_item(item_id, equip_slot_type)` | Rearrange `Move` equipment → the first free inventory slot | s2c 0x12, s2c 0x29/0x03, the visual, the 0x08 pushes, s2c 0x13/0x02 | official session (frames 16028–16035, 207258–207270), D4-D frames 5096–5776 |
//! | `EquipItemRepair(equipSlotIndex, NPC)`, `InventoryRepair(SlotIndex, NPC)` | the NPC interaction gate, then Consume `Repair`: the duration back to the maximum for `GetNeedRepairGold` | s2c 0x34/0x00 for the slot, then `ChangeGoldClinetSend(Type 1, price, balance)` for a price above 0 (`guessed`: no repair was captured) | `fpl` §6.4; R3-02; study S16 |
//! | `Repair Hammer` and the repairing foods (Phase 4 Task 37) | the cast's landing takes the use and restores every worn item in memory ([`repair_worn`]) | s2c 0x34/0x00 per changed slot | `fsd` §8.2 type 4; the texts "Repairs your items without repair cost", "Fully repairs your equipped items" |
//! | a damaging HP change (Task 24) | `SetDurations` applied in memory only ([`wear_effect`], [`Effect::WearItems`]); the character save writes the durations (K171 (1)) | s2c 0x34/0x00 per worn-down slot, in the hit's frame | `fsd` §8; official session §2, §6 |
//!
//! A refused request is answered with nothing (R3-02: there is no equip result code; the official
//! server left two equip requests unanswered). The equip rules are [`rules`]; the recalc is
//! [`crate::player::stats::recalc`], run by the instance after every change of the worn items
//! ([`crate::player::Player::refresh_stats`]). While an exchange of the player waits for its commit
//! an equipment change is refused: it could lower the maximum weight a pending purchase reserved.
//!
//! The NPC of a repair passes the NPC interaction gate of Task 23 ([`crate::npc_interaction`],
//! study S16) with [`NpcFunction::Repair`]: the reference resolves to a seeded NPC of the level of
//! a repairing type, within `NpcInteractionRangeCm`, the player alive, not busy and not leaving.

pub mod durability;
pub mod rules;
mod wire;

pub use durability::{
    DurabilityChange, Restore, WearKind, repair_price, restore, wear, wear_amount, wear_tool,
};
pub use rules::{
    EquipRefusal, SlotKind, check, costume_kind, displaced, equipment_slot, is_crafting_equipment,
    kind_of, resolve_slot, slot_kind,
};

use ro_content::{Content, ItemTable};
use ro_protocol::enums::{EItemClass, EquipmentType};
use ro_protocol::facts;
use ro_protocol::tcp::{SendEquipItem, SendUnequipItem};
use ro_util::{Gold, ItemSerial};
use serde::Deserialize;

use crate::effect::Effect;
use crate::instance::{InstancePlayer, InstanceView};
use crate::item::{
    Container, ItemTxn, SlotRef, TxnAction, TxnError, TxnId, TxnLimits, TxnNotice, TxnRequest, plan,
};
use crate::npc_interaction::{InteractionRefusal, NpcActorRef, NpcFunction, gate};
use crate::player::{Player, money};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::channel_info::fact_i32;

/// The `[items]` section of the server configuration (D-3, K102).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemsConfig {
    /// K102's development fallback: accept every equip into the slot the client asks for, with any
    /// item, the slot range-checked and every accept logged. `false` in production.
    pub permissive_equip: bool,
    /// Whether this server may open the developer test shop (list 1000, K55) at all (final review
    /// B m-6): `false` (the default, and production's) keeps it closed whatever
    /// `game.server_settings.test_shop_open` says; `true` (development) lets that setting decide.
    #[serde(default)]
    pub test_shop_open: bool,
    /// Whether the player helper ("ROW Assistant") runs on every channel this server serves (K211,
    /// Phase 4 Task 33); `false` (the default) lets `content.zone_channel_rule` decide.
    #[serde(default)]
    pub helper_every_channel: bool,
    /// Whether the pick-up of a unique item is announced to everybody with the top banner (K301
    /// (2), K308 (5), [`crate::loot::announce`]); `true` (the default) announces.
    #[serde(default = "announce_by_default")]
    pub announce_rare_drops: bool,
    /// After how many upgrade attempts the upgrade captcha comes (K324, [`crate::upgrade::tally`]);
    /// 0 turns it off. 50 by default (patch note 3.0.0).
    #[serde(default = "upgrade_captcha_every_by_default")]
    pub upgrade_captcha_every: u32,
    /// Development only (K401 (3)): turns off the server's own macro captchas (the check of the keys and the
    /// macro-report captcha), so that a character left standing during a live RE session is not blocked. A GM's
    /// captcha and the upgrade captcha still come. `false` (the default); production refuses `true`.
    #[serde(default)]
    pub macro_captchas_off: bool,
}

/// K301 (2): rare drops are announced unless the configuration turns it off.
const fn announce_by_default() -> bool {
    true
}

/// K324: the upgrade captcha every 50 upgrades unless the configuration names another number.
const fn upgrade_captcha_every_by_default() -> u32 {
    crate::upgrade::tally::DEFAULT_EVERY
}

impl Default for ItemsConfig {
    fn default() -> Self {
        Self {
            permissive_equip: false,
            test_shop_open: false,
            helper_every_channel: false,
            announce_rare_drops: announce_by_default(),
            upgrade_captcha_every: upgrade_captcha_every_by_default(),
            macro_captchas_off: false,
        }
    }
}

impl ItemsConfig {
    /// Whether the test shop is open: this configuration allows it and the server setting
    /// `test_shop_open` (`None`: no row, K55's default, open) says so.
    pub fn test_shop_open(&self, setting: Option<bool>) -> bool {
        self.test_shop_open && setting.unwrap_or(true)
    }
}

fn violation(
    player: &Player,
    kind: ViolationKind,
    opcode: Option<u8>,
    detail: &'static str,
) -> Effect {
    Effect::Violation(Violation {
        kind,
        severity: match kind {
            ViolationKind::MalformedPacket => Severity::Medium,
            _ => Severity::Low,
        },
        context: ViolationContext {
            character: Some(player.character),
            opcode,
            detail,
        },
    })
}

fn request(player: &Player, action: TxnAction) -> TxnRequest {
    TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action,
    }
}

/// A planner refusal: logged; a locked slot is normal play (the client cannot see the locks), any
/// other refusal of a request the client's own view allows is recorded (R-SEC-3, Low).
fn refused(
    player: &Player,
    error: TxnError,
    opcode: u8,
    detail: &'static str,
    out: &mut Vec<Effect>,
) {
    tracing::debug!(character_id = player.character.0, %error, detail, "equipment request refused");
    if !matches!(error, TxnError::SlotLocked(_)) {
        out.push(violation(
            player,
            ViolationKind::UnexpectedMessage,
            Some(opcode),
            detail,
        ));
    }
}

/// The equipment slot the permissive switch accepts: one of the 40 slots, or `None` resolved from
/// the item's verified slot code (K102: "the slot index is still range-checked").
fn permissive_slot(
    requested: EquipmentType,
    def: &ro_content::ItemDef,
    player: &Player,
) -> Option<EquipmentType> {
    if requested == EquipmentType::None {
        return resolve_slot(def, requested, &player.inventory).ok();
    }
    equipment_slot(requested).map(|_| requested)
}

/// c2s 0x29/0x01: wear the item of the inventory slot `inv_index` in `equip_type` (`None`: the
/// slot its code gives). `permissive`: [`ItemsConfig::permissive_equip`].
pub fn equip_request(
    player: &Player,
    id: PlayerId,
    msg: &SendEquipItem,
    items: &ItemTable,
    limits: &TxnLimits,
    permissive: bool,
) -> Vec<Effect> {
    let mut out = Vec::new();
    let opcode = Some(SendEquipItem::OPCODE);
    if !player.may_arrange_items() {
        tracing::debug!(
            character_id = player.character.0,
            "equip of a dead player or a stall keeper refused"
        );
        return out;
    }
    let Some(from) = u16::try_from(msg.inv_index)
        .ok()
        .and_then(|index| SlotRef::new(Container::Inventory, index))
    else {
        out.push(violation(
            player,
            ViolationKind::MalformedPacket,
            opcode,
            "equip names a slot outside the inventory",
        ));
        return out;
    };
    let Some(item) = player.inventory.get(from) else {
        out.push(violation(
            player,
            ViolationKind::UnexpectedMessage,
            opcode,
            "equip of an empty inventory slot",
        ));
        return out;
    };
    let Some(def) = items.get(item.item) else {
        tracing::error!(
            character_id = player.character.0,
            item_id = item.item.0,
            "equip of an item the content lacks"
        );
        return out;
    };
    if player.inventory.has_locks() {
        tracing::debug!(
            character_id = player.character.0,
            "equip while an exchange waits for its commit refused"
        );
        return out;
    }
    let slot = if permissive {
        let Some(slot) = permissive_slot(msg.equip_type, def, player) else {
            out.push(violation(
                player,
                ViolationKind::UnexpectedMessage,
                opcode,
                "permissive equip into a slot outside the equipment",
            ));
            return out;
        };
        tracing::info!(
            target: "item",
            item_id = item.item.0,
            slot = ?slot,
            "permissive equip accepted (K102)"
        );
        slot
    } else {
        let checked = resolve_slot(def, msg.equip_type, &player.inventory)
            .and_then(|slot| check(def, player, slot).map(|()| slot));
        match checked {
            Ok(slot) => slot,
            Err(refusal) => {
                tracing::debug!(
                    character_id = player.character.0,
                    item_id = item.item.0,
                    %refusal,
                    "equip refused; no answer (R3-02)"
                );
                if let EquipRefusal::UnmappedSlotCode(code) = refusal
                    && rules::NOT_WORN_SLOT_CODES.contains(&code)
                {
                    // K287 (1): the right-click of an item that is not worn; apply routes it to the
                    // item's use, or to nothing.
                    out.push(Effect::BagUse {
                        player: id,
                        at: from,
                        item: item.item,
                    });
                } else if matches!(refusal, EquipRefusal::UnmappedSlotCode(_)) {
                    // D-3: an unmapped slot code is never guessed.
                    out.push(violation(
                        player,
                        ViolationKind::UnexpectedMessage,
                        opcode,
                        "equip of an item whose slot code has no verified mapping",
                    ));
                }
                return out;
            }
        }
    };
    let Some(to) = equipment_slot(slot) else {
        // `ArrowSlot` (108) is none of the 40 equipment slots: the arrows stay in the inventory,
        // where the arrow skills take them (`rules`, `guessed`).
        tracing::debug!(
            character_id = player.character.0,
            item_id = item.item.0,
            slot = ?slot,
            "equip into a slot outside the equipment array; nothing moves"
        );
        return out;
    };
    // A two-handed weapon takes the other hand's item off in the same transaction, moved first to
    // the lowest free inventory slot (E2E-A Q3: the client empties no hand itself).
    let mut moves = Vec::with_capacity(2);
    let mut taken_off = Vec::new();
    if !permissive && let Some(other) = displaced(def, player, slot, items) {
        let (Some(worn), Some(free)) = (
            equipment_slot(other),
            player.inventory.first_free(Container::Inventory),
        ) else {
            tracing::debug!(
                character_id = player.character.0,
                item_id = item.item.0,
                "equip refused: no free inventory slot for the other hand's item; nothing changed"
            );
            return out;
        };
        moves.push((worn, free));
        taken_off.push((other, free));
    }
    moves.push((from, to));
    match plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        request(player, TxnAction::Moves { moves }),
    ) {
        Ok(txn) => out.push(Effect::ItemTxnNoticed {
            player: id,
            txn,
            notice: TxnNotice::Equip {
                inventory: from,
                slot,
                taken_off,
            },
        }),
        Err(error) => refused(
            player,
            error,
            SendEquipItem::OPCODE,
            "equip refused",
            &mut out,
        ),
    }
    out
}

/// c2s 0x29/0x00: take the item `item_id` worn in `equip_slot_type` off, into the first free
/// inventory slot. A full inventory is refused (no answer; the official answer is not observed).
pub fn unequip_request(
    player: &Player,
    id: PlayerId,
    msg: &SendUnequipItem,
    items: &ItemTable,
    limits: &TxnLimits,
) -> Vec<Effect> {
    let mut out = Vec::new();
    let opcode = Some(SendUnequipItem::OPCODE);
    if !player.may_arrange_items() {
        tracing::debug!(
            character_id = player.character.0,
            "unequip of a dead player or a stall keeper refused"
        );
        return out;
    }
    let Some(from) = equipment_slot(msg.equip_slot_type) else {
        out.push(violation(
            player,
            ViolationKind::MalformedPacket,
            opcode,
            "unequip names a slot outside the equipment",
        ));
        return out;
    };
    if player.inventory.get(from).map(|item| item.item.0) != Some(msg.item_id) {
        out.push(violation(
            player,
            ViolationKind::UnexpectedMessage,
            opcode,
            "unequip of an item that is not worn there",
        ));
        return out;
    }
    if player.inventory.has_locks() {
        tracing::debug!(
            character_id = player.character.0,
            "unequip while an exchange waits for its commit refused"
        );
        return out;
    }
    let Some(to) = player.inventory.first_free(Container::Inventory) else {
        tracing::debug!(
            character_id = player.character.0,
            "unequip with a full inventory refused"
        );
        return out;
    };
    match plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        request(player, TxnAction::Move { from, to }),
    ) {
        Ok(txn) => out.push(Effect::ItemTxnNoticed {
            player: id,
            txn,
            notice: TxnNotice::Unequip {
                slot: msg.equip_slot_type,
                inventory: to,
            },
        }),
        Err(error) => refused(
            player,
            error,
            SendUnequipItem::OPCODE,
            "unequip refused",
            &mut out,
        ),
    }
    out
}

/// `EquipItemRepair` or `InventoryRepair` of the item at `at` (an equipment slot, an inventory
/// slot) at the NPC `npc` names: the NPC interaction gate first ([`crate::npc_interaction::gate`],
/// [`NpcFunction::Repair`]: a seeded NPC of the level of a repairing type within reach, the player
/// alive, not busy and not leaving), then [`repair`]. A refusal of the gate is answered with
/// nothing (`guessed`: no repair refusal was captured); a reference to no NPC of the level, or to
/// an NPC that does not repair, is recorded (R-SEC-3).
pub fn repair_request(
    who: &InstancePlayer,
    id: PlayerId,
    at: SlotRef,
    npc: &NpcActorRef,
    view: &InstanceView<'_>,
) -> Vec<Effect> {
    let player = &who.player;
    let content = view.content();
    if let Err(refusal) = gate(who, npc, NpcFunction::Repair, view, &content.mechanics) {
        tracing::debug!(character_id = player.character.0, %refusal, "repair refused at the NPC gate");
        return match refusal {
            InteractionRefusal::UnknownNpc | InteractionRefusal::WrongFunction { .. } => {
                vec![violation(
                    player,
                    ViolationKind::UnexpectedMessage,
                    None,
                    "repair at no repairing NPC of the level",
                )]
            }
            InteractionRefusal::Dead
            | InteractionRefusal::Busy
            | InteractionRefusal::OutOfRange { .. } => Vec::new(),
        };
    }
    let cap = content.mechanics.gold_carry_cap();
    let limits = TxnLimits::for_player(player, cap);
    repair(player, id, at, content, &limits, cap)
}

/// The item kinds `ItemRepair` (`0x14579BCF0`) refuses, without an answer: costumes (252), the kind whose
/// duration counts uses or hours (255) and the accessories (91 to 94).
const NOT_REPAIRED: [i32; 6] = [
    fact_i32(facts::UDP_BANK_TIMED_ITEM_KIND),
    fact_i32(facts::UDP_ITEM_USES_KIND),
    EItemClass::ItemClassEarring as i32,
    EItemClass::ItemClassAmulet as i32,
    EItemClass::ItemClassRing as i32,
    EItemClass::ItemClassBelt as i32,
];

/// A repair of the item at `at` once its NPC passed the gate: its duration back to the content
/// row's maximum for [`repair_price`] less the discount of the player's premium, paid under the money policy ([`money::has_gold`],
/// [`money::POLICY`]; the planner checks the same against what pending exchanges hold back). An
/// kind the official repair refuses ([`NOT_REPAIRED`]) changes nothing and is answered with nothing, as
/// there; so does an empty slot, a stack, an item without a maximum or one that misses nothing
/// (`guessed`); not enough gold is refused, never clamped. Carried out, it
/// answers s2c 0x34/0x00 and, for a price above 0, `ChangeGoldClinetSend` (Type 1, as the shop's
/// purchase; [`TxnNotice::Repaired`]).
pub fn repair(
    player: &Player,
    id: PlayerId,
    at: SlotRef,
    content: &Content,
    limits: &TxnLimits,
    cap: Gold,
) -> Vec<Effect> {
    let items = &content.items;
    let mut out = Vec::new();
    let Some(item) = player.inventory.get(at) else {
        out.push(violation(
            player,
            ViolationKind::UnexpectedMessage,
            None,
            "repair of an empty slot",
        ));
        return out;
    };
    let Some(def) = items.get(item.item) else {
        return out;
    };
    let maximum = def.item.duration;
    let refused = NOT_REPAIRED.contains(&def.item.kind);
    if refused || def.is_stack() || maximum <= 0 || item.duration >= maximum {
        tracing::debug!(
            character_id = player.character.0,
            item_id = item.item.0,
            duration = item.duration,
            maximum,
            kind = def.item.kind,
            "repair of an item that is not repaired or misses no durability; nothing to do"
        );
        return out;
    }
    // `ItemRepair`'s price body takes the percent of the premium and the clan off (`0x1457CA7F0`, G-P3-61).
    let price = Gold(crate::premium::discounted(
        repair_price(def.buy_price, item.duration, maximum).0,
        player
            .premiums
            .modifiers(&content.premiums)
            .repair_discount_percent()
            .saturating_add(player.clan_bonuses.discount_percent),
    ));
    if let Err(error) = money::has_gold(player, price, money::POLICY) {
        tracing::debug!(
            character_id = player.character.0,
            %error,
            price = price.0,
            "repair refused by the money policy"
        );
        return out;
    }
    match plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        request(
            player,
            TxnAction::Repair {
                at,
                to: maximum,
                price,
            },
        ),
    ) {
        Ok(txn) => out.push(Effect::ItemTxnNoticed {
            player: id,
            txn,
            notice: TxnNotice::Repaired { cost: price, cap },
        }),
        Err(error) => tracing::debug!(
            character_id = player.character.0,
            %error,
            price = price.0,
            "repair refused"
        ),
    }
    out
}

/// The wear of one damaging HP change (Task 24 calls it; `fsd` §7.3, §7.4, §8): `Dealt` for the
/// attacker of every damaging change with a source, with the amount after the clamp to an NPC
/// target's HP; `Taken` for a player victim, before its own reductions. `None` when nothing wears
/// (a wear of 0, no worn item with duration left).
pub fn wear_effect(
    player: &Player,
    id: PlayerId,
    items: &ItemTable,
    limits: &TxnLimits,
    kind: WearKind,
    damage: i32,
) -> Option<Effect> {
    set_worn(
        player,
        id,
        items,
        limits,
        &wear(&player.inventory, items, kind, damage),
    )
}

/// The wear of the gathering tool `serial` by one turn (Phase 5 Task 15b).
pub fn tool_wear_effect(
    player: &Player,
    id: PlayerId,
    items: &ItemTable,
    limits: &TxnLimits,
    serial: ItemSerial,
    damage: i32,
) -> Option<Effect> {
    let change = wear_tool(&player.inventory, items, serial, damage)?;
    set_worn(player, id, items, limits, &[change])
}

/// The effect that sets the durations of `changes`; `None` without one.
fn set_worn(
    player: &Player,
    id: PlayerId,
    items: &ItemTable,
    limits: &TxnLimits,
    changes: &[DurabilityChange],
) -> Option<Effect> {
    if changes.is_empty() {
        return None;
    }
    let planned = plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        request(
            player,
            TxnAction::SetDurations {
                changes: changes.iter().map(|c| (c.at, c.to)).collect(),
            },
        ),
    );
    match planned {
        // K171 (1): the wear lives in memory; the character save writes it.
        Ok(txn) => Some(Effect::WearItems { player: id, txn }),
        Err(error) => {
            tracing::debug!(character_id = player.character.0, %error, "wear not planned");
            None
        }
    }
}

/// The repair of everything `player` wears by `percent` of each item's maximum, without a price
/// (`Repair Hammer`, Phase 4 Task 37): the port of `ItemWoreOut`'s type 4 ([`restore`]). `None` when no
/// worn item misses durability, or a pending exchange holds one of them. Applied in memory only, as
/// the wear it takes back ([`Effect::RepairWorn`]): the uses of the item and the durations go into the
/// same save.
pub fn repair_worn(player: &Player, items: &ItemTable, percent: i32) -> Option<ItemTxn> {
    let changes = restore(&player.inventory, items, Restore::Percent(percent));
    if changes.is_empty() {
        return None;
    }
    let action = TxnAction::SetDurations {
        changes: changes.iter().map(|c| (c.at, c.to)).collect(),
    };
    let limits = TxnLimits::for_player(player, Gold(0));
    match plan(
        &player.inventory,
        player.gold,
        items,
        &limits,
        request(player, action),
    ) {
        Ok(txn) => Some(txn),
        Err(error) => {
            tracing::debug!(character_id = player.character.0, %error, "worn items not repaired");
            None
        }
    }
}
