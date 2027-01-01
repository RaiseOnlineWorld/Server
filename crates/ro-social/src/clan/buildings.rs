//! The windows of the clan's buildings, its Warehouse and its balances (Phase 6 Task 12b): what they ask on
//! the clan socket, and the answers with the keys their Blueprints read
//! (`docs/phase-6/re-clan.md`, the windows of the buildings).
//!
//! A key the client only stores and shows nowhere, or whose unit is not known, is left out: `start_time`
//! and `current_status` of a building, `end_time` of a running bonus. What the server cannot do yet is
//! refused by a line of the chat window ([`ClanAct::NotYet`]).

use ro_protocol::sio::StringOrNumber;
use ro_protocol::socketio::{
    Buffs, BuffsReply, Building, BuildingLevelsReply, BuildingReply, BuildingUpgrade,
    BuildingUpgradeReply, ClanBalancesReply, Deposit, DepositReply, GetBuildingLevels,
    GetClanBalances, GetWarehouse, Store, StoreShopReply, StoreSpeedReply, WarehouseReply,
};
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;

use super::SERVICE;
use super::seat::ClanSeat;
use super::service::{
    Asked, BuildingEffect, BuildingView, ClanAct, ClanGood, ClanMoney, ClanYard, Need,
};
use crate::sio::{self, SioTap};

/// Whether `event` is one of this module's.
pub(super) fn takes(event: &str) -> bool {
    [
        Building::EVENT,
        BuildingUpgrade::EVENT,
        GetBuildingLevels::EVENT,
        GetClanBalances::EVENT,
        GetWarehouse::EVENT,
        Deposit::EVENT,
        Store::EVENT,
        Buffs::EVENT,
    ]
    .contains(&event)
}

/// Carries out and answers one event of `seat`.
pub(super) async fn on_event(
    seat: &ClanSeat,
    tap: &SioTap,
    socket: &SocketRef,
    event: &str,
    payload: Value,
) {
    match event {
        Building::EVENT => {
            if sio::decode::<Building>(tap, SERVICE, Building::EVENT, payload).is_some() {
                show_buildings(seat, tap, socket).await;
            }
        }
        BuildingUpgrade::EVENT => {
            let request =
                sio::decode::<BuildingUpgrade>(tap, SERVICE, BuildingUpgrade::EVENT, payload);
            if let Some(request) = request {
                on_upgrade(seat, tap, socket, &request).await;
            }
        }
        GetBuildingLevels::EVENT => {
            let request =
                sio::decode::<GetBuildingLevels>(tap, SERVICE, GetBuildingLevels::EVENT, payload);
            if let Some(id) = request.and_then(|request| request.building_id.as_i64()) {
                show_levels(seat, tap, socket, id).await;
            }
        }
        GetClanBalances::EVENT => {
            let request =
                sio::decode::<GetClanBalances>(tap, SERVICE, GetClanBalances::EVENT, payload);
            if let Some(request) = request {
                let kind = request.kind.unwrap_or_default();
                let reply = balances(&seat.yard().await, kind);
                sio::emit(tap, socket, SERVICE, ClanBalancesReply::EVENT, &reply);
            }
        }
        GetWarehouse::EVENT => {
            let request = sio::decode::<GetWarehouse>(tap, SERVICE, GetWarehouse::EVENT, payload);
            match request.map(|request| (request.action.unwrap_or_default(), request.entry_id)) {
                Some((action, entry)) if action == "delete" => {
                    // WP-2.9: the entry goes; the window then reads the list it shows again.
                    let act = entry
                        .and_then(|entry| entry.as_i64())
                        .map(ClanAct::DestroyMaterial);
                    if seat.act(socket, act).await {
                        let reply = warehouse(&seat.yard().await, "list");
                        sio::emit(tap, socket, SERVICE, WarehouseReply::EVENT, &reply);
                    }
                }
                Some((action, _)) => {
                    let reply = warehouse(&seat.yard().await, &action);
                    sio::emit(tap, socket, SERVICE, WarehouseReply::EVENT, &reply);
                }
                None => {}
            }
        }
        Deposit::EVENT => {
            let request = sio::decode::<Deposit>(tap, SERVICE, Deposit::EVENT, payload);
            let Some(request) = request else {
                return;
            };
            let act = donation(&request);
            let of_material = matches!(act, Some(ClanAct::DonateMaterial { .. }));
            if seat.act(socket, act).await {
                let kind = if of_material { "item" } else { "balance" };
                let reply = DepositReply::new(kind.to_owned());
                sio::emit(tap, socket, SERVICE, DepositReply::EVENT, &reply);
            }
        }
        Store::EVENT => {
            let request = sio::decode::<Store>(tap, SERVICE, Store::EVENT, payload);
            let Some(request) = request else {
                return;
            };
            match (request.kind.as_deref(), request.action.as_deref()) {
                (Some("shop"), _) => {
                    let reply = StoreShopReply::new(goods(&seat.yard().await));
                    sio::emit(tap, socket, SERVICE, StoreShopReply::EVENT, &reply);
                }
                // The window asks by itself when it opens: no line for the player. What `field` of its
                // rows means is open (R9).
                (_, Some("history")) => {}
                // The window has no answer to a purchase: what was bought is told by the clan's own line.
                (_, Some("buy")) if request.purchase.as_deref() == Some("ITEM") => {
                    seat.act(socket, purchase(&request)).await;
                }
                (_, Some("use")) if request.purchase.as_deref() == Some("UseSpeed") => {
                    speed_up(seat, tap, socket, &request).await;
                }
                _ => {
                    seat.act(socket, Some(ClanAct::NotYet)).await;
                }
            }
        }
        Buffs::EVENT => {
            // The request for the list has no payload at all.
            let payload = if payload.is_null() {
                json!({})
            } else {
                payload
            };
            let request = sio::decode::<Buffs>(tap, SERVICE, Buffs::EVENT, payload);
            if let Some(request) = request {
                on_buffs(seat, tap, socket, &request).await;
            }
        }
        _ => {}
    }
}

/// Uses a speed-up and tells the window what is left of the construction. Its client asks for the list of
/// speed-ups again by itself.
async fn speed_up(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, request: &Store) {
    let number = |id: &Option<StringOrNumber>| id.as_ref().and_then(StringOrNumber::as_i64);
    let (building, item) = (number(&request.building_id), number(&request.resource_id));
    let act = building
        .zip(item)
        .map(|(building, item)| ClanAct::SpeedUp { building, item });
    if !seat.act(socket, act).await {
        return;
    }
    let yard = seat.yard().await;
    let Some(sped) = yard
        .buildings
        .iter()
        .find(|b| Some(i64::from(b.id)) == building)
    else {
        return;
    };
    // None any more: it was finished meanwhile.
    let left = sped.construction.map_or(0, |c| c.remaining_s);
    let reply = StoreSpeedReply::new(sped.id, left);
    sio::emit(tap, socket, SERVICE, StoreSpeedReply::EVENT, &reply);
}

async fn show_buildings(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef) {
    let yard = seat.yard().await;
    let entries = yard.buildings.iter().map(|b| building(yard.nation, b));
    let reply = BuildingReply::new(entries.collect());
    sio::emit(tap, socket, SERVICE, BuildingReply::EVENT, &reply);
}

async fn on_upgrade(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, request: &BuildingUpgrade) {
    let id = request.building_id.as_i64();
    match request.kind.as_deref() {
        None => {
            if !seat.act(socket, id.map(ClanAct::Upgrade)).await {
                return;
            }
            let yard = seat.yard().await;
            let begun = yard
                .buildings
                .iter()
                .find(|b| Some(i64::from(b.id)) == id)
                .and_then(|b| Some((b.id, b.construction?)));
            // The shortest levels can be finished by now.
            match begun {
                Some((id, construction)) => {
                    let reply = BuildingUpgradeReply::new(
                        id,
                        construction.remaining_s,
                        construction.total_s,
                    );
                    sio::emit(tap, socket, SERVICE, BuildingUpgradeReply::EVENT, &reply);
                }
                None => show_buildings(seat, tap, socket).await,
            }
        }
        Some("repair") => {
            // No answer of its own is known: the window is filled anew.
            if seat.act(socket, id.map(ClanAct::Repair)).await {
                show_buildings(seat, tap, socket).await;
            }
        }
        Some("cancel") => {
            seat.act(socket, Some(ClanAct::NotYet)).await;
        }
        Some(_) => {
            seat.act(socket, None).await;
        }
    }
}

async fn show_levels(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, id: i64) {
    let yard = seat.yard().await;
    let Some(building) = yard.buildings.iter().find(|b| i64::from(b.id) == id) else {
        return;
    };
    let levels = (1..=building.maximum_level).map(|level| {
        let effects = building.effects(level);
        let (buffs, passives) = split(building, effects);
        json!({"level": level, "buffs": buffs, "passives": passives})
    });
    let reply = BuildingLevelsReply::new(
        building.name.clone(),
        building.id,
        building.level,
        levels.collect(),
    );
    sio::emit(tap, socket, SERVICE, BuildingLevelsReply::EVENT, &reply);
}

async fn on_buffs(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, request: &Buffs) {
    match request.action.as_deref() {
        None => {}
        Some("active") => {
            let kind = request.buff.as_ref().and_then(|buff| buff.as_i64());
            if !seat.act(socket, kind.map(ClanAct::Activate)).await {
                return;
            }
        }
        Some(_) => {
            seat.act(socket, None).await;
            return;
        }
    }
    let results = buffs(&seat.yard().await);
    let marker = request.self_marker.clone().unwrap_or_default();
    let reply = BuffsReply::new(results, None, marker);
    sio::emit(tap, socket, SERVICE, BuffsReply::EVENT, &reply);
}

/// The purchase in `store`; `None` without a number for the good or the count.
fn purchase(request: &Store) -> Option<ClanAct> {
    Some(ClanAct::Buy {
        good: request.entry_id.as_ref()?.as_i64()?,
        count: request.quantity.as_ref()?.as_i64()?,
    })
}

/// The entries of the clan shop. The client leaves out what has the `status` 0.
fn goods(yard: &ClanYard) -> Vec<Value> {
    let entry = |good: &ClanGood| json!({"id": good.id, "name": good.name, "price": good.price, "status": 1});
    yard.goods.iter().map(entry).collect()
}

/// The donation in `deposit`; `None` for a kind or a number that is none.
fn donation(request: &Deposit) -> Option<ClanAct> {
    let quantity = request.quantity.as_i64()?;
    let money = match request.kind.as_str() {
        "GOLD" => ClanMoney::Gold,
        "BP" => ClanMoney::BattlePoints,
        "CASH" => ClanMoney::Cash,
        "ACP" => ClanMoney::ActionPoints,
        "ITEM" => {
            return Some(ClanAct::DonateMaterial {
                item: request.value.as_ref()?.as_i64()?,
                count: quantity,
            });
        }
        _ => return None,
    };
    Some(ClanAct::Donate {
        money,
        amount: quantity,
    })
}

/// `value` of an effect, under the key the client reads it from.
fn amount(is_percent: bool, amount: i32) -> Value {
    if is_percent {
        json!({"percent": amount})
    } else {
        json!({"value": amount})
    }
}

/// `effects` as the client takes them: the bonuses that are activated, and the one object of a building
/// that is always on.
fn split(building: &BuildingView, effects: &[BuildingEffect]) -> (Vec<Value>, Value) {
    let mut buffs = Vec::new();
    let mut passive = Value::Null;
    for effect in effects {
        match *effect {
            BuildingEffect::Hall { members, grade } => {
                passive = json!({"member": members, "grade": grade});
            }
            BuildingEffect::Bonus {
                kind,
                amount: value,
                is_percent,
            } => {
                let mut entry = amount(is_percent, value);
                if let Some(entry) = entry.as_object_mut() {
                    entry.insert("type".to_owned(), json!(kind));
                }
                if building.bonus.is_some() {
                    buffs.push(entry);
                } else {
                    passive = entry;
                }
            }
        }
    }
    (buffs, passive)
}

fn needs(needs: &[Need]) -> Vec<Value> {
    let row = |need: &Need| {
        let (kind, item) = match need.what {
            Asked::Gold => ("GOLD", 0),
            Asked::BattlePoints => ("BP", 0),
            Asked::Item(item) => ("ITEM", item),
        };
        json!({
            "type": kind,
            "item_id": item.to_string(),
            "name": need.name,
            "requirement": need.amount,
        })
    };
    needs.iter().map(row).collect()
}

/// An entry of `building`. Left out: `start_time` and `current_status`, which the client only stores.
fn building(nation: i32, b: &BuildingView) -> Value {
    let next = b.level.saturating_add(1).min(b.maximum_level);
    let (current_buffs, current_passives) = split(b, b.effects(b.level));
    let (next_buffs, next_passives) = split(b, b.effects(b.level.saturating_add(1)));
    let (remaining, total) = b
        .construction
        .map_or((0, 0), |c| (c.remaining_s, c.total_s));
    json!({
        "id": b.id,
        "name": b.name,
        "clan_nation": nation,
        "current_level": b.level,
        "next_level": next,
        "max_level": b.maximum_level,
        "is_upgradable": b.is_upgradable,
        "repair_required": b.needs_repair,
        "remaining_time": remaining,
        "total_time": total,
        "upgrade_time": b.next_s,
        "next_upgrade_time": b.next_s,
        "max_speed_up": b.speed_up_percent,
        "current_speed_up": b.construction.map_or(0, |c| c.sped_percent),
        "requirements": needs(&b.needs),
        "repair_items": needs(&b.repair),
        "current_buffs": current_buffs,
        "next_buffs": next_buffs,
        "current_passives": current_passives,
        "next_passives": next_passives,
    })
}

/// The lists of `buffs`: one entry per bonus of a finished building.
fn buffs(yard: &ClanYard) -> Value {
    let (mut buffs, mut passives, mut active) = (Vec::new(), Vec::new(), Vec::new());
    for b in yard.buildings.iter().filter(|b| b.level > 0) {
        for effect in b.effects(b.level) {
            let (mut entry, kind) = match *effect {
                BuildingEffect::Hall { members, grade } => {
                    (json!({"member": members, "grade": grade}), None)
                }
                BuildingEffect::Bonus {
                    kind,
                    amount: value,
                    is_percent,
                } => (amount(is_percent, value), Some(kind)),
            };
            let Some(fields) = entry.as_object_mut() else {
                continue;
            };
            fields.insert("building_id".to_owned(), json!(b.id));
            fields.insert("level".to_owned(), json!(b.level));
            if let Some(kind) = kind {
                fields.insert("type".to_owned(), json!(kind));
            }
            let Some(bonus) = b.bonus else {
                fields.insert("building_level".to_owned(), json!(b.level));
                passives.push(entry);
                continue;
            };
            for (key, value) in [
                ("time", json!(bonus.lasts_s)),
                ("couldown", json!(bonus.wait_s)),
                ("max_buff_use", json!(bonus.maximum_uses)),
                ("used_buff_count", json!(bonus.uses)),
                ("repair_required", json!(b.needs_repair)),
            ] {
                fields.insert(key.to_owned(), value);
            }
            if bonus.is_running {
                active.push(json!({"type": kind}));
            }
            buffs.push(entry);
        }
    }
    json!({"buffs": buffs, "passives": passives, "active_buffs": active})
}

fn balances(yard: &ClanYard, kind: String) -> ClanBalancesReply {
    let held = yard.balances;
    ClanBalancesReply::new(
        kind,
        held.cash.to_string(),
        held.gold.to_string(),
        held.battle_points.to_string(),
        held.action_points.to_string(),
        yard.blueprints.to_string(),
        materials(yard),
    )
}

/// The materials, one entry per kind: the client names a kind by its item number and nothing else.
fn materials(yard: &ClanYard) -> Vec<Value> {
    stored("item", &yard.materials)
}

fn stored(kind: &str, held: &[(i32, i64)]) -> Vec<Value> {
    let row = |(item, pieces): &(i32, i64)| {
        json!({
            "type": kind,
            "id": item,
            "resource_id": item,
            "resource_quantity": pieces.to_string(),
        })
    };
    held.iter().map(row).collect()
}

/// The answer to `get-warehouse`: the materials, or the speed-ups.
fn warehouse(yard: &ClanYard, action: &str) -> WarehouseReply {
    let (action, rows) = if action == "speed" {
        ("speed", stored("speed", &yard.speed_ups))
    } else {
        ("list", materials(yard))
    };
    WarehouseReply::new(action.to_owned(), yard.material_places, rows)
}
