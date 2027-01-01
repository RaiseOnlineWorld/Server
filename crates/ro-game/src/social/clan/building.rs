//! The buildings of a clan and its Warehouse (Phase 6 Task 12b, K220 (3), K227 (3)).
//!
//! - **An upgrade** is paid out of the clan's balances and its Warehouse when it starts, in one record
//!   with its end. A price list chosen later does not touch it. Its end is reached on the injected clock
//!   ([`super::sweep`]), also for what ended while the server was down.
//! - **A bonus** counts only while it runs: a leader or an assistant activates it, it lasts 3 hours, may
//!   be activated again a day later, and after three times the building wants a repair (recorded clan
//!   socket). Only [`super::ClanRules::bonus_active_max`] activated bonuses run at once (F 17332, `guessed`).
//!   A building whose official page names no repair (Main Hall, Warehouse, Marketplace) is never damaged and
//!   always on. The instance of a member drops a bonus at its last second by itself
//!   ([`crate::player::stats::RunningBonus`]).
//! - **The Warehouse** takes what the chosen price list uses, and the blueprints; nothing comes out again
//!   but as a price (client text C14).
//!
//! What a stopped construction gives back is not known (R9): refused. The speed-ups and the clan shop are
//! built (`super::speed_up`, the clan shop of the clan socket; P9-421).

use jiff::{SignedDuration, Timestamp};
use ro_content::clan_building::{ClanBuildingPrice, ClanEffect};
use ro_db::clan::{
    Balances, ClanBuildingRow, ClanChange, ClanCurrency, ClanMaterialRow, ClanState,
};
use ro_protocol::enums::{EExternalBonusTypes, ServerEconomyReason};
use ro_util::{CharacterId, ClanId, ItemId};

use super::rights::ClanRight;
use super::speed_up::speed_up_of;
use super::{ClanNote, Clans, Judged, MAIN_HALL, alone, member_of};
use crate::item::{Counterpart, EconomyReason};
use crate::player::stats::{ClanBonuses, RunningBonus};
use crate::social::actor::Step;
use crate::social::{CharacterSide, Handing, SocialChange, SocialRefusal};

/// `content.clan_building_type` of the Warehouse.
const WAREHOUSE: i32 = 13;

/// The building `building` of `state`; `None`: it was never begun.
pub(super) fn building(state: &ClanState, building: i32) -> Option<&ClanBuildingRow> {
    state.buildings.iter().find(|b| b.building_id == building)
}

/// The finished level of `building`.
pub(super) fn level(state: &ClanState, id: i32) -> i32 {
    building(state, id).map_or(0, |building| building.level)
}

/// Whether the clan has `price` in its balances.
pub(super) fn covers(held: Balances, price: Balances) -> Result<(), SocialRefusal> {
    let is_covered = |currency: &ClanCurrency| held.get(*currency) >= price.get(*currency);
    if ClanCurrency::ALL.iter().all(is_covered) {
        Ok(())
    } else {
        Err(SocialRefusal::ClanTooPoor)
    }
}

/// Whether the Warehouse holds `materials`.
fn holds(state: &ClanState, materials: &[(i32, i32)]) -> Result<(), SocialRefusal> {
    let held = |item: i32| {
        let row = state.materials.iter().find(|m| m.item_id == item);
        row.map_or(0, |row| row.amount)
    };
    if materials
        .iter()
        .all(|(item, n)| held(*item) >= i64::from(*n))
    {
        Ok(())
    } else {
        Err(SocialRefusal::ClanLacksMaterials)
    }
}

/// How the building stands for a socket's window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildingState<'a> {
    /// Its number.
    pub id: i32,
    /// The finished level.
    pub level: i32,
    /// The highest one.
    pub maximum_level: i32,
    /// When the next level is finished; `None`: nothing is being built.
    pub upgrade_ends_at: Option<Timestamp>,
    /// Seconds the speed-ups took off that.
    pub sped_up_seconds: i32,
    /// What the next level costs; `None` at the highest.
    pub next: Option<&'a ClanBuildingPrice>,
    /// Whether the buildings before the next level stand.
    pub is_upgradable: bool,
    /// Its bonus was used as often as it can be.
    pub needs_repair: bool,
}

impl<R> Clans<R> {
    /// The most members `state` may have now.
    pub(super) fn member_limit(&self, state: &ClanState) -> i64 {
        super::member_limit(self.rules.member_limit, &self.content.clan_buildings, state)
    }

    pub(super) fn price(&self, building: i32, level: i32) -> Option<&ClanBuildingPrice> {
        let table = &self.content.clan_buildings;
        table.price(self.rules.cost_version, building, level)
    }

    pub(super) fn upgrade(
        &self,
        by: CharacterId,
        id: i32,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Buildings)?;
        let table = &self.content.clan_buildings;
        table.kind(id).ok_or(SocialRefusal::Invalid)?;
        let from_level = level(state, id);
        if building(state, id).is_some_and(|row| row.upgrade_ends_at.is_some()) {
            return Err(SocialRefusal::BuildingBusy);
        }
        let next = from_level.checked_add(1).ok_or(SocialRefusal::Invalid)?;
        let price = self
            .price(id, next)
            .ok_or(SocialRefusal::BuildingComplete)?;
        if !stands_before(state, table.needs(id, next)) {
            return Err(SocialRefusal::NeedsBuilding);
        }
        let cost = Balances {
            gold: price.gold,
            battle_points: price.battle_points,
            ..Balances::default()
        };
        covers(state.clan.balances, cost)?;
        let mut materials = pieces(&price.materials);
        if price.blueprints > 0 {
            materials.push((self.rules.blueprint.0, price.blueprints));
        }
        holds(state, &materials)?;
        let time = SignedDuration::from_secs(i64::from(price.upgrade_seconds));
        let change = ClanChange::StartUpgrade {
            clan: state.clan.id,
            by,
            building_id: id,
            from_level,
            price: cost,
            materials,
            ends_at: at.checked_add(time).map_err(|_| SocialRefusal::Invalid)?,
            total_seconds: price.upgrade_seconds,
        };
        Ok(alone(change, at))
    }

    /// The constructions whose time is over.
    pub(super) fn due(&self, at: Timestamp) -> Vec<(ClanId, i32)> {
        let is_over = |row: &&ClanBuildingRow| row.upgrade_ends_at.is_some_and(|end| end <= at);
        self.clans
            .values()
            .flat_map(|state| {
                let clan = state.clan.id;
                let ended = state.buildings.iter().filter(is_over);
                ended.map(move |row| (clan, row.building_id))
            })
            .collect()
    }

    /// The server finishes a construction.
    pub(super) fn finish_upgrade(
        &self,
        clan: ClanId,
        id: i32,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.clans.get(&clan).ok_or(SocialRefusal::NoSuchClan)?;
        let from_level = building(state, id)
            .filter(|row| row.upgrade_ends_at.is_some_and(|end| end <= at))
            .ok_or(SocialRefusal::Invalid)?
            .level;
        let grade = self
            .content
            .clan_buildings
            .effect(id, from_level.saturating_add(1), ClanEffect::Grade)
            .and_then(|grade| i16::try_from(grade).ok());
        let change = ClanChange::FinishUpgrade {
            clan,
            building_id: id,
            from_level,
            grade,
        };
        Ok(alone(change, at))
    }

    /// Whether the effect of a building at `level` is always on.
    fn is_passive(&self, id: i32, level: i32) -> bool {
        self.price(id, level)
            .is_some_and(|price| price.repair.is_empty())
    }

    /// How many activated bonuses of `state` still run at `at`: a bonus ends at its end, as the instance drops it
    /// then. A building whose effect is always on is not counted.
    fn bonuses_running(&self, state: &ClanState, at: Timestamp) -> usize {
        state
            .buildings
            .iter()
            .filter(|row| row.bonus_ends_at.is_some_and(|end| end > at))
            .filter(|row| !self.is_passive(row.building_id, row.level))
            .count()
    }

    /// Activates the bonus `kind`: the client names it, not its building.
    pub(super) fn activate(
        &self,
        by: CharacterId,
        kind: EExternalBonusTypes,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Bonuses)?;
        let table = &self.content.clan_buildings;
        let row = state
            .buildings
            .iter()
            .find(|row| {
                let effect = table.effect(row.building_id, row.level, ClanEffect::Bonus(kind));
                effect.is_some() && !self.is_passive(row.building_id, row.level)
            })
            .ok_or(SocialRefusal::Invalid)?;
        if row.bonus_uses >= self.rules.bonus_uses {
            return Err(SocialRefusal::NeedsRepair);
        }
        if row.bonus_available_at.is_some_and(|again| again > at) {
            return Err(SocialRefusal::BonusWaits);
        }
        if self.bonuses_running(state, at) >= self.rules.bonus_active_max {
            return Err(SocialRefusal::ActiveBonusLimit);
        }
        let after = |wait| at.checked_add(wait).map_err(|_| SocialRefusal::Invalid);
        let change = ClanChange::ActivateBonus {
            clan: state.clan.id,
            by,
            building_id: row.building_id,
            uses_before: row.bonus_uses,
            maximum_uses: self.rules.bonus_uses,
            ends_at: after(self.rules.bonus_time)?,
            available_at: after(self.rules.bonus_wait)?,
        };
        Ok(alone(change, at))
    }

    pub(super) fn repair(
        &self,
        by: CharacterId,
        id: i32,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Buildings)?;
        let row = building(state, id)
            .filter(|row| row.bonus_uses > 0)
            .ok_or(SocialRefusal::NotDamaged)?;
        let price = self.price(id, row.level).ok_or(SocialRefusal::NotDamaged)?;
        let materials = pieces(&price.repair);
        holds(state, &materials)?;
        let change = ClanChange::Repair {
            clan: state.clan.id,
            by,
            building_id: id,
            uses_before: row.bonus_uses,
            materials,
        };
        Ok(alone(change, at))
    }

    /// Whether the Warehouse takes `amount` more pieces of `item`; the most kinds it holds now.
    fn room_for(&self, state: &ClanState, item: ItemId, amount: i32) -> Result<i64, SocialRefusal> {
        // The database counts every row; the speed-ups lie there and take no place ([`super::speed_up`]).
        let is_speed_up = |id: i32| speed_up_of(ItemId(id)).is_some();
        let mut speed_ups = 0_i64;
        for held in &state.materials {
            speed_ups = speed_ups.saturating_add(i64::from(is_speed_up(held.item_id)));
        }
        let places = material_places(&self.content.clan_buildings, &self.rules, state);
        let kind_limit = if is_speed_up(item.0) {
            i64::MAX
        } else {
            places.saturating_add(speed_ups)
        };
        let kinds = i64::try_from(state.materials.len()).unwrap_or(i64::MAX);
        match state.materials.iter().find(|m| m.item_id == item.0) {
            Some(held) if held.amount.checked_add(i64::from(amount)).is_none() => {
                Err(SocialRefusal::Invalid)
            }
            None if kinds >= kind_limit => Err(SocialRefusal::WarehouseFull),
            _ => Ok(kind_limit),
        }
    }

    /// What the clan shop asks for one `item`; `None`: it does not sell it into the Warehouse.
    fn shop_price(&self, item: ItemId) -> Option<i64> {
        if item == self.rules.blueprint {
            Some(self.rules.blueprint_cash)
        } else {
            speed_up_of(item).map(|known| known.cash)
        }
    }

    /// The clan shop sells `count` blueprints or speed-ups into the Warehouse (PN 17.0.0).
    pub(super) fn buy_goods(
        &self,
        by: CharacterId,
        item: ItemId,
        count: u32,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Shop)?;
        let one = self.shop_price(item).ok_or(SocialRefusal::Invalid)?;
        let amount = i32::try_from(count).map_err(|_| SocialRefusal::Invalid)?;
        if amount == 0 {
            return Err(SocialRefusal::Invalid);
        }
        let price = Balances {
            cash: i64::from(amount)
                .checked_mul(one)
                .ok_or(SocialRefusal::Invalid)?,
            ..Balances::default()
        };
        covers(state.clan.balances, price)?;
        let held = state.materials.iter().find(|m| m.item_id == item.0);
        let change = ClanChange::BuyMaterial {
            clan: state.clan.id,
            by,
            item_id: item.0,
            amount,
            held_before: held.map_or(0, |held| held.amount),
            price,
            kind_limit: self.room_for(state, item, amount)?,
        };
        Ok(alone(change, at))
    }

    /// The leader or an assistant destroys a material of the Warehouse with all its pieces (official, F 17974: a
    /// wrongly donated material is never given back, it can only be destroyed; WP-2.9).
    pub(super) fn destroy_material(
        &self,
        by: CharacterId,
        item: ItemId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Buildings)?;
        let held = state
            .materials
            .iter()
            .find(|m| m.item_id == item.0)
            .map(|m| m.amount)
            .filter(|amount| *amount > 0)
            .ok_or(SocialRefusal::ClanLacksMaterials)?;
        let change = ClanChange::DestroyMaterial {
            clan: state.clan.id,
            by,
            item_id: item.0,
            held,
        };
        Ok(alone(change, at))
    }

    pub(super) fn donate_material(
        &self,
        by: CharacterId,
        item: ItemId,
        count: u32,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.own(by)?;
        member_of(state, by).ok_or(SocialRefusal::NoClan)?;
        let version = self.rules.cost_version;
        if item != self.rules.blueprint && !self.content.clan_buildings.uses(version, item) {
            return Err(SocialRefusal::NotAMaterial);
        }
        let amount = i32::try_from(count).map_err(|_| SocialRefusal::Invalid)?;
        if amount == 0 {
            return Err(SocialRefusal::Invalid);
        }
        let kind_limit = self.room_for(state, item, amount)?;
        let id = state.clan.id;
        let change = ClanChange::DonateMaterial {
            clan: id,
            member: by,
            item_id: item.0,
            amount,
            kind_limit,
        };
        Ok(Step::Pay {
            side: CharacterSide {
                gold_delta: 0,
                // From the lowest slot on, passing over what may not change hands (K227 (2)).
                give: Handing::Kind { item, count },
                receive: Vec::new(),
                reason: EconomyReason::Server(ServerEconomyReason::ClanMaterialDonated),
                counterpart: Counterpart::Clan(Some(id)),
            },
            change: SocialChange::Clan(change.clone()),
            note: ClanNote::Change { change, at },
        })
    }

    /// What the members of `state` get, each part with its end.
    pub(super) fn running(&self, state: &ClanState) -> Vec<RunningBonus> {
        let table = &self.content.clan_buildings;
        let of = |row: &ClanBuildingRow| {
            let effects = table.effects(row.building_id, row.level).iter();
            effects.fold(ClanBonuses::default(), |sum, (effect, value)| {
                let bonus = match effect {
                    ClanEffect::Bonus(kind) => ClanBonuses::of(*kind, *value),
                    ClanEffect::MemberPlaces | ClanEffect::Grade => None,
                };
                bonus.map_or(sum, |bonus| sum.plus(bonus))
            })
        };
        let buildings = state.buildings.iter().filter_map(|row| {
            let ends_at = if self.is_passive(row.building_id, row.level) {
                None
            } else {
                Some(row.bonus_ends_at?.as_second())
            };
            let bonuses = of(row);
            (bonuses != ClanBonuses::default()).then_some(RunningBonus { bonuses, ends_at })
        });
        buildings.chain(self.premium_bonus(state)).collect()
    }
}

impl<R> Clans<R> {
    /// Memory after a committed change of a building, the Warehouse or the premium; the characters whose
    /// projection changed.
    pub(super) fn follow_building(
        &mut self,
        change: ClanChange,
        at: Timestamp,
    ) -> Option<Vec<CharacterId>> {
        let everybody = |state: &ClanState| state.members.iter().map(|m| m.character).collect();
        match change {
            ClanChange::DonateMaterial {
                clan,
                item_id,
                amount,
                ..
            } => {
                put_in(self.state(clan)?, item_id, amount)?;
                Some(Vec::new())
            }
            ClanChange::BuyMaterial {
                clan,
                item_id,
                amount,
                price,
                ..
            } => {
                let state = self.state(clan)?;
                pay(state, price)?;
                put_in(state, item_id, amount)?;
                Some(Vec::new())
            }
            ClanChange::DestroyMaterial {
                clan,
                item_id,
                held,
                ..
            } => {
                let state = self.state(clan)?;
                let all = i32::try_from(held).ok()?;
                use_up(state, &[(item_id, all)])?;
                Some(Vec::new())
            }
            ClanChange::StartUpgrade {
                clan,
                building_id,
                price,
                materials,
                ends_at,
                total_seconds,
                ..
            } => {
                let state = self.state(clan)?;
                pay(state, price)?;
                use_up(state, &materials)?;
                match row_of(state, building_id) {
                    Some(row) => {
                        row.upgrade_ends_at = Some(ends_at);
                        row.upgrade_total_seconds = Some(total_seconds);
                    }
                    None => {
                        state.buildings.push(ClanBuildingRow {
                            building_id,
                            level: 0,
                            upgrade_ends_at: Some(ends_at),
                            sped_up_seconds: 0,
                            upgrade_total_seconds: Some(total_seconds),
                            bonus_uses: 0,
                            bonus_ends_at: None,
                            bonus_available_at: None,
                        });
                        state.buildings.sort_by_key(|row| row.building_id);
                    }
                }
                Some(Vec::new())
            }
            ClanChange::FinishUpgrade {
                clan,
                building_id,
                grade,
                ..
            } => {
                let state = self.state(clan)?;
                let row = row_of(state, building_id)?;
                row.level = row.level.checked_add(1)?;
                row.upgrade_ends_at = None;
                row.sped_up_seconds = 0;
                row.upgrade_total_seconds = None;
                if let Some(grade) = grade {
                    state.clan.grade = grade;
                }
                Some(everybody(state))
            }
            ClanChange::SpeedUp {
                clan,
                building_id,
                item_id,
                to,
                seconds,
                ..
            } => {
                let state = self.state(clan)?;
                use_up(state, &[(item_id, 1)])?;
                let row = row_of(state, building_id)?;
                row.upgrade_ends_at = Some(to);
                row.sped_up_seconds = row.sped_up_seconds.checked_add(seconds)?;
                Some(Vec::new())
            }
            ClanChange::ActivateBonus {
                clan,
                building_id,
                ends_at,
                available_at,
                ..
            } => {
                let state = self.state(clan)?;
                let row = row_of(state, building_id)?;
                row.bonus_uses = row.bonus_uses.checked_add(1)?;
                row.bonus_ends_at = Some(ends_at);
                row.bonus_available_at = Some(available_at);
                Some(everybody(state))
            }
            ClanChange::Repair {
                clan,
                building_id,
                materials,
                ..
            } => {
                let state = self.state(clan)?;
                use_up(state, &materials)?;
                row_of(state, building_id)?.bonus_uses = 0;
                Some(Vec::new())
            }
            ClanChange::Premium {
                clan,
                from,
                until,
                price,
                ..
            } => {
                let state = self.state(clan)?;
                pay(state, price)?;
                state.clan.premium_ends_at = Some(until);
                // A purchase after the last premium ended gives the free faction change again (`guessed`,
                // registered; P9-420 (5)).
                state.clan.is_premium_nation_change_used &= from.is_some_and(|end| end > at);
                Some(everybody(state))
            }
            _ => None,
        }
    }
}

fn row_of(state: &mut ClanState, id: i32) -> Option<&mut ClanBuildingRow> {
    state.buildings.iter_mut().find(|row| row.building_id == id)
}

/// More pieces of a material in the Warehouse.
fn put_in(state: &mut ClanState, item_id: i32, amount: i32) -> Option<()> {
    let amount = i64::from(amount);
    match state.materials.iter_mut().find(|m| m.item_id == item_id) {
        Some(held) => held.amount = held.amount.checked_add(amount)?,
        None => {
            state.materials.push(ClanMaterialRow { item_id, amount });
            state.materials.sort_by_key(|m| m.item_id);
        }
    }
    Some(())
}

pub(super) fn pay(state: &mut ClanState, price: Balances) -> Option<()> {
    let mut left = state.clan.balances;
    for currency in ClanCurrency::ALL {
        let after = left.get(currency).checked_sub(price.get(currency))?;
        left = left.with(currency, after);
    }
    state.clan.balances = left;
    Some(())
}

/// Takes `materials` out of the Warehouse; a kind goes with its last piece.
fn use_up(state: &mut ClanState, materials: &[(i32, i32)]) -> Option<()> {
    for (item, amount) in materials {
        let held = state.materials.iter_mut().find(|m| m.item_id == *item)?;
        held.amount = held
            .amount
            .checked_sub(i64::from(*amount))
            .filter(|left| *left >= 0)?;
    }
    state.materials.retain(|m| m.amount > 0);
    Some(())
}

/// The buildings of `table` as they stand in `state`, for the window of a member.
pub fn standing<'a>(
    table: &'a ro_content::ClanBuildingTable,
    rules: &super::ClanRules,
    state: &ClanState,
) -> Vec<BuildingState<'a>> {
    let of = |(id, kind): (i32, &ro_content::clan_building::ClanBuildingType)| {
        let row = building(state, id);
        let level = row.map_or(0, |row| row.level);
        let next = level.saturating_add(1);
        BuildingState {
            id,
            level,
            maximum_level: kind.maximum_level,
            upgrade_ends_at: row.and_then(|row| row.upgrade_ends_at),
            sped_up_seconds: row.map_or(0, |row| row.sped_up_seconds),
            next: table.price(rules.cost_version, id, next),
            is_upgradable: next <= kind.maximum_level
                && stands_before(state, table.needs(id, next)),
            needs_repair: row.is_some_and(|row| row.bonus_uses >= rules.bonus_uses),
        }
    };
    table.types().map(of).collect()
}

/// How many kinds of material the Warehouse of `state` holds.
pub fn material_places(
    table: &ro_content::ClanBuildingTable,
    rules: &super::ClanRules,
    state: &ClanState,
) -> i64 {
    let places = table.effect(
        WAREHOUSE,
        level(state, WAREHOUSE),
        ClanEffect::Bonus(EExternalBonusTypes::ClanBuildingItemSlot),
    );
    places.map_or(0, i64::from).max(rules.material_places)
}

/// Whether every building `needs` names stands at its level or above.
fn stands_before(state: &ClanState, needs: &[(i32, i32)]) -> bool {
    needs.iter().all(|(other, at)| level(state, *other) >= *at)
}

fn pieces(materials: &[(ItemId, i32)]) -> Vec<(i32, i32)> {
    materials.iter().map(|(item, n)| (item.0, *n)).collect()
}

/// The members a finished Main Hall adds.
pub(super) fn hall_places(table: &ro_content::ClanBuildingTable, state: &ClanState) -> i64 {
    let hall = level(state, MAIN_HALL);
    let places = table.effect(MAIN_HALL, hall, ClanEffect::MemberPlaces);
    places.map_or(0, i64::from)
}
