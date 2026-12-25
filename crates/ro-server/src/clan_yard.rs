//! The buildings, the Warehouse and the balances of a clan as its windows show them (Phase 6 Task 12b): the
//! state of the clans' owner beside the content, at one moment.

use std::sync::Arc;

use jiff::Timestamp;
use ro_content::clan_building::{ClanBuildingPrice, ClanEffect};
use ro_content::{Content, Nation};
use ro_db::clan::ClanState;
use ro_game::social::clan::ClanRules;
use ro_game::social::clan::building::{material_places, standing};
use ro_game::social::clan::speed_up::{SPEED_UPS, percent_taken, speed_up_of};
use ro_protocol::enums::EExternalBonusTypes;
use ro_social::{
    Asked, BuildingBonus, BuildingEffect, BuildingView, ClanGood, ClanYard, Construction, Need,
};
use ro_util::{Clock, ItemId};

/// The number of Clan Premium in the clan shop (PN 17.0.0 sells it there). The official number is not known
/// (`guessed`); the client only sends it back, and has pictures for 4 to 12.
pub const CLAN_PREMIUM_GOOD: i32 = 13;
/// The number of the blueprint there: the one whose picture is the blueprint.
pub const BLUEPRINT_GOOD: i32 = 4;
/// The number of the first speed-up there; the others follow in the order of their time, as their pictures do.
pub const SPEED_UP_GOODS: i32 = 5;

/// The speed-up with the number `good` in the clan shop.
pub fn speed_up_good(good: i32) -> Option<ItemId> {
    let index = usize::try_from(good.checked_sub(SPEED_UP_GOODS)?).ok()?;
    SPEED_UPS.get(index).map(|known| known.item)
}

/// The speed-ups in the Warehouse of `state`, or its materials.
fn of_kind(state: &ClanState, speed_ups: bool) -> Vec<(i32, i64)> {
    let rows = state.materials.iter();
    rows.filter(|row| speed_up_of(ItemId(row.item_id)).is_some() == speed_ups)
        .map(|row| (row.item_id, row.amount))
        .collect()
}

/// What the views of clans need beside their state.
#[derive(Clone)]
pub struct ClanLook {
    /// The numbers of the clans.
    pub rules: ClanRules,
    /// The buildings and the names of the materials.
    pub content: Arc<Content>,
    /// The time.
    pub clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for ClanLook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClanLook").finish_non_exhaustive()
    }
}

/// Seconds from `at` to `end`, a begun one counted whole; 0 when it is over.
fn seconds_until(at: Timestamp, end: Timestamp) -> i32 {
    let ms = end
        .as_millisecond()
        .saturating_sub(at.as_millisecond())
        .max(0);
    i32::try_from(ms.saturating_add(999) / 1_000).unwrap_or(i32::MAX)
}

/// Whether the client reads the amount of `kind` as a percent (`ClanBuffBonuses`: the bonuses of which our
/// buildings fill the percent field).
const fn is_percent(kind: EExternalBonusTypes) -> bool {
    matches!(
        kind,
        EExternalBonusTypes::EarnedDropGold
            | EExternalBonusTypes::MonsterXp
            | EExternalBonusTypes::PhysicalAttackAgainstMonster
            | EExternalBonusTypes::PhysicalDefenseAgainstMonster
            | EExternalBonusTypes::DiscountMarketplace
    )
}

impl ClanLook {
    /// The yard of `state` now.
    pub fn yard(&self, state: &ClanState) -> ClanYard {
        let at =
            Timestamp::from_millisecond(self.clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH);
        let table = &self.content.clan_buildings;
        let clan = &state.clan;
        let blueprint = self.rules.blueprint;
        let buildings = standing(table, &self.rules, state).into_iter().map(|b| {
            let kind = table.kind(b.id);
            let is_lunaskar = u8::try_from(clan.nation)
                .is_ok_and(|nation| Nation::try_from(nation) == Ok(Nation::Karus));
            let name = kind.map_or("", |kind| {
                if is_lunaskar {
                    &kind.name_lunaskar
                } else {
                    &kind.name_protean
                }
            });
            let row = state.buildings.iter().find(|row| row.building_id == b.id);
            let now = table.price(self.rules.cost_version, b.id, b.level.max(1));
            let next_s = b.next.map_or(0, |price| price.upgrade_seconds);
            BuildingView {
                id: b.id,
                name: name.to_owned(),
                level: b.level,
                maximum_level: b.maximum_level,
                is_upgradable: b.is_upgradable,
                needs_repair: b.needs_repair,
                speed_up_percent: i32::try_from(self.rules.speed_up_percent).unwrap_or(0),
                construction: b.upgrade_ends_at.map(|end| {
                    let remaining_s = seconds_until(at, end);
                    Construction {
                        remaining_s,
                        // Another price list may have been chosen since it began.
                        total_s: next_s.max(remaining_s),
                        sped_percent: percent_taken(b.sped_up_seconds, next_s),
                    }
                }),
                next_s,
                needs: b.next.map(|price| self.needs(price)).unwrap_or_default(),
                repair: now
                    .map(|price| self.materials(&price.repair))
                    .unwrap_or_default(),
                levels: (1..=b.maximum_level)
                    .map(|level| effects(table.effects(b.id, level)))
                    .collect(),
                bonus: now
                    .filter(|price| !price.repair.is_empty())
                    .map(|_| BuildingBonus {
                        lasts_s: self.rules.bonus_time.as_secs(),
                        wait_s: self.rules.bonus_wait.as_secs(),
                        maximum_uses: self.rules.bonus_uses,
                        uses: row.map_or(0, |row| row.bonus_uses),
                        is_running: row
                            .and_then(|row| row.bonus_ends_at)
                            .is_some_and(|end| end > at),
                    }),
            }
        });
        let held = |item: ItemId| {
            let row = state.materials.iter().find(|row| row.item_id == item.0);
            row.map_or(0, |row| row.amount)
        };
        ClanYard {
            nation: clan.nation,
            buildings: buildings.collect(),
            material_places: i32::try_from(material_places(table, &self.rules, state))
                .unwrap_or(i32::MAX),
            speed_ups: of_kind(state, true),
            materials: of_kind(state, false),
            blueprints: held(blueprint),
            balances: crate::clans::amounts(clan.balances),
            goods: [
                ClanGood {
                    id: CLAN_PREMIUM_GOOD,
                    name: format!(
                        "Clan Premium, {} days (Rise Cash of the clan)",
                        self.rules.premium.time.as_hours() / 24
                    ),
                    price: self.rules.premium.cash,
                },
                ClanGood {
                    id: BLUEPRINT_GOOD,
                    name: "Blueprint (Rise Cash of the clan)".to_owned(),
                    price: self.rules.blueprint_cash,
                },
            ]
            .into_iter()
            .chain(
                (SPEED_UP_GOODS..)
                    .zip(&SPEED_UPS)
                    .map(|(id, known)| ClanGood {
                        id,
                        name: format!("{} (Rise Cash of the clan)", known.name),
                        price: known.cash,
                    }),
            )
            .collect(),
        }
    }

    fn needs(&self, price: &ClanBuildingPrice) -> Vec<Need> {
        let money = [
            (Asked::Gold, "Gold", price.gold),
            (Asked::BattlePoints, "Battle Points", price.battle_points),
        ];
        let mut needs: Vec<Need> = money
            .into_iter()
            .filter(|(.., amount)| *amount > 0)
            .map(|(what, name, amount)| Need {
                what,
                name: name.to_owned(),
                amount,
            })
            .collect();
        needs.extend(self.materials(&price.materials));
        if price.blueprints > 0 {
            needs.extend(self.materials(&[(self.rules.blueprint, price.blueprints)]));
        }
        needs
    }

    fn materials(&self, materials: &[(ItemId, i32)]) -> Vec<Need> {
        let need = |(item, amount): &(ItemId, i32)| Need {
            what: Asked::Item(item.0),
            name: self
                .content
                .items
                .get(*item)
                .map(|def| def.item.name.clone())
                .unwrap_or_default(),
            amount: i64::from(*amount),
        };
        materials.iter().map(need).collect()
    }
}

fn effects(of_level: &[(ClanEffect, i32)]) -> Vec<BuildingEffect> {
    let value = |wanted: ClanEffect| {
        let mut effects = of_level.iter();
        effects.find(|(e, _)| *e == wanted).map(|(_, value)| *value)
    };
    if let (Some(members), Some(grade)) =
        (value(ClanEffect::MemberPlaces), value(ClanEffect::Grade))
    {
        return vec![BuildingEffect::Hall { members, grade }];
    }
    let bonuses = of_level.iter().filter_map(|(effect, amount)| match effect {
        ClanEffect::Bonus(kind) => Some(BuildingEffect::Bonus {
            kind: i32::from(u8::from(*kind)),
            amount: *amount,
            is_percent: is_percent(*kind),
        }),
        ClanEffect::MemberPlaces | ClanEffect::Grade => None,
    });
    bonuses.collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    #[test]
    fn a_begun_second_is_counted_and_what_is_over_is_nothing() {
        let at = |ms| Timestamp::from_millisecond(ms).unwrap();
        let until = |end| seconds_until(at(10_000), at(end));
        assert_eq!([until(9_000), until(10_000), until(10_001)], [0, 0, 1]);
        assert_eq!([until(11_000), until(16_000)], [1, 6]);
    }

    #[test]
    fn the_hall_is_one_entry_and_a_bonus_says_whether_it_is_a_percent() {
        let hall = [(ClanEffect::MemberPlaces, 24), (ClanEffect::Grade, 6)];
        let expected = BuildingEffect::Hall {
            members: 24,
            grade: 6,
        };
        assert_eq!(effects(&hall), [expected]);
        let bonus = |kind, amount| effects(&[(ClanEffect::Bonus(kind), amount)]);
        let of = |kind, amount, is_percent| {
            vec![BuildingEffect::Bonus {
                kind,
                amount,
                is_percent,
            }]
        };
        assert_eq!(bonus(EExternalBonusTypes::StrStat, 24), of(2, 24, false));
        assert_eq!(bonus(EExternalBonusTypes::MonsterXp, 18), of(23, 18, true));
    }

    /// The client has pictures for 5 to 12: 5 minutes, 10, 30, 1 hour, 2, 4, 8 and a day.
    #[test]
    fn every_speed_up_has_the_number_of_its_picture() {
        assert_eq!(speed_up_good(4), None);
        assert_eq!(speed_up_good(5), Some(ItemId(607_020_000)));
        assert_eq!(speed_up_good(12), Some(ItemId(607_090_000)));
        assert_eq!(speed_up_good(13), None);
        assert_eq!(speed_up_good(i32::MIN), None);
    }
}
