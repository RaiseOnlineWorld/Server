//! What a change of a clan writes, and which records are none.

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId};

use super::codes::{Balances, ClanCurrency};
use super::item_bank::{self, BankGate, BankItem};
use crate::repo::economy_log::{EconomyLogEntry, LogCounterpart, LoggedCurrency, ReasonCode};
use crate::repo::identity::{RaceMapping, SkillTreeMapping};
use crate::repo::item::{ItemOpRecord, ItemTxnRecord};
use crate::repo::market::moves_pieces_and_gold;
use crate::repo::pieces;
use crate::repo::points::{PointChange, PointDelta, PointPeriod};
use crate::repo::service::NationMapExit;
use crate::repo::trade::writes_what_it_logs;

/// What a clan says about itself and who may ask to join (`create-clan`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recruitment {
    /// Its description.
    pub description: String,
    /// The join rule: the selected index of the client's combo box, 0 Join, 1 Request, 2 Decline (RE-2.2; catalog
    /// facts `socketio.clan.application_type`, which `ro_game::social::clan` reads).
    pub application_type: i16,
    /// The lowest level that may ask.
    pub minimum_level: i32,
    /// The fewest battle points that may ask.
    pub minimum_points: i64,
}

/// The join rule Request, the default of the client's combo box (RE-2.2; catalog fact
/// `socketio.clan.application_type.request`). This crate does not depend on `ro-protocol`; `ro-game` checks that the
/// two agree.
pub const APPLICATION_REQUEST: i16 = 1;

impl Default for Recruitment {
    /// No description, no requirement, the join rule Request.
    fn default() -> Self {
        Self {
            description: String::new(),
            application_type: APPLICATION_REQUEST,
            minimum_level: 0,
            minimum_points: 0,
        }
    }
}

/// A new clan. Its nation is the leader's stored one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Founding {
    /// 3 to 21 characters.
    pub name: String,
    /// The founder and leader.
    pub leader: CharacterId,
    /// `EClanTypeFlag` it starts with.
    pub type_flag: i16,
    /// The grade it starts with.
    pub grade: i16,
    /// The number of the emblem.
    pub symbol: i32,
    /// The rest of the form.
    pub recruitment: Recruitment,
}

/// What a removed member gets back: for each currency the percent of its donations, rounded down (K227 (1)). A kick
/// is refused while the clan holds less of a currency than the member donated of it ([`Self::covers`]; official,
/// F 17977 / F 17971; K411 (9), which supersedes K227 (1)'s kick that is never refused).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefundRule {
    /// Percent of the donations, 0 to 100.
    pub percent: i64,
    /// The game day of the kick, for the action points.
    pub period: PointPeriod,
    /// The economy reason of the Rise Cash and action point rows (`EGoldLossType::ClanRefund`).
    pub reason: ReasonCode,
    /// The clan as the other side of those rows (`EconomyCounterpartKind::Clan`).
    pub counterpart: LogCounterpart,
}

impl RefundRule {
    /// Whether a clan that holds `held` may remove a member that donated `donated`: it holds at least as much of
    /// every currency as the member gave (K411 (9)).
    pub fn covers(donated: Balances, held: Balances) -> bool {
        [
            ClanCurrency::Gold,
            ClanCurrency::BattlePoints,
            ClanCurrency::Cash,
            ClanCurrency::ActionPoints,
        ]
        .into_iter()
        .all(|currency| held.get(currency) >= donated.get(currency))
    }

    /// What a member that donated `donated` gets out of `held`.
    pub(crate) fn refund(&self, donated: Balances, held: Balances) -> Option<Balances> {
        donated.map(|currency, donated| {
            // In 128 bits, so that no donated total refuses the kick (K227 (1), P9-419).
            let share = i128::from(donated) * i128::from(self.percent) / 100;
            let share = i64::try_from(share)
                .unwrap_or(i64::MAX)
                .min(held.get(currency));
            // The character's action points are an `integer`.
            Some(match currency {
                ClanCurrency::ActionPoints => share.min(i64::from(i32::MAX)),
                _ => share,
            })
        })
    }
}

/// The whole clan moves to the other nation with every account of its members (K391 (2)): each account goes through
/// the character nation change ([`crate::IdentityChange::Nation`]), all or nothing, and its logins wait. The members'
/// characters that stand on a map of the nation left go to Dorion, as a paid change of one account puts them there
/// (K423 (6), K411 (12)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanNation {
    /// The clan.
    pub clan: ClanId,
    /// Its leader, who asks.
    pub by: CharacterId,
    /// The nation it has (catalog enum `Nation`).
    pub from: i32,
    /// The other one.
    pub to: i32,
    /// The counterpart of each race of `from`.
    pub races: Vec<RaceMapping>,
    /// The classes whose skill bar is translated; every other bar empties.
    pub trees: Vec<SkillTreeMapping>,
    /// What the clan pays: its donated Rise Cash; nothing for the free change of Clan Premium.
    pub price: Balances,
    /// It is the one free nation change of the running Clan Premium (PN 17.0.0): the clan's
    /// `is_premium_nation_change_used` becomes true.
    pub free: bool,
    /// No member account logs in before this time (10 minutes, official forum guide).
    pub logins_paused_until: Timestamp,
    /// Where every living character of a member account that stands on a map of `from` goes (K423 (6)).
    pub exit: NationMapExit,
}

/// One change of a clan.
#[derive(Debug, Clone, PartialEq)]
pub enum ClanChange {
    /// A character founds a clan and leads it; its applications elsewhere go. Its side pays the gold.
    Found(Founding),
    /// A new name is bought and waits until `shows_at` (K392): the clan pays `price` from its balances (2,750
    /// Rise Cash, official), or the character side uses up the item that allows it and the price is nothing.
    Rename {
        /// The clan.
        clan: ClanId,
        /// The name the server read.
        from: String,
        /// The new one.
        to: String,
        /// Who changed it.
        by: CharacterId,
        /// What the clan pays; nothing for the item.
        price: Balances,
        /// When the new name shows.
        shows_at: Timestamp,
    },
    /// The waiting name becomes the clan's name; only the server asks.
    ShowName {
        /// The clan.
        clan: ClanId,
        /// The name it has.
        from: String,
        /// The waiting one.
        to: String,
    },
    /// The whole clan moves to the other nation.
    Nation(ClanNation),
    /// Another notice of the day.
    Notice {
        /// The clan.
        clan: ClanId,
        /// The text.
        notice: String,
    },
    /// Another description or join rule.
    Recruit {
        /// The clan.
        clan: ClanId,
        /// All of it.
        recruitment: Recruitment,
    },
    /// A character asks to join.
    Apply {
        /// The clan.
        clan: ClanId,
        /// Who asks.
        character: CharacterId,
        /// The oldest open application, which goes in the same commit to make room on a full list
        /// (K357 (7), P9-426).
        replaces: Option<CharacterId>,
    },
    /// An application is refused or taken back.
    DropApplication {
        /// The clan.
        clan: ClanId,
        /// Who asked.
        character: CharacterId,
    },
    /// A character joins; all its applications go.
    Join {
        /// The clan.
        clan: ClanId,
        /// Who joins.
        character: CharacterId,
        /// The most members the clan may have now.
        member_limit: i64,
    },
    /// A member leaves by itself and gets nothing back.
    Leave {
        /// The clan.
        clan: ClanId,
        /// Who leaves; never the leader.
        member: CharacterId,
    },
    /// A member is removed and gets a part of its donations back.
    Kick {
        /// The clan.
        clan: ClanId,
        /// Who goes; never the leader.
        member: CharacterId,
        /// What it gets.
        refund: RefundRule,
    },
    /// A member becomes an assistant or stops being one.
    Assistant {
        /// The clan.
        clan: ClanId,
        /// Who.
        member: CharacterId,
        /// Whether it becomes one.
        appoint: bool,
        /// The most assistants a clan has.
        limit: i64,
    },
    /// Another member leads; the old leader takes its rank.
    Leader {
        /// The clan.
        clan: ClanId,
        /// Who leads now.
        from: CharacterId,
        /// Who leads then.
        to: CharacterId,
    },
    /// The clan ends: balances, materials and buildings are lost, the members are free. Refused while it
    /// has an ally.
    Disband {
        /// The clan.
        clan: ClanId,
        /// Its leader.
        leader: CharacterId,
    },
    /// A member gives gold or points to a balance; its side pays them.
    Donate {
        /// The clan.
        clan: ClanId,
        /// Who gives.
        member: CharacterId,
        /// What.
        currency: ClanCurrency,
        /// How much, above 0.
        amount: i64,
        /// The member's donated total of the currency before it.
        donated_before: i64,
    },
    /// A member gives building material to the Warehouse; its side gives the pieces.
    DonateMaterial {
        /// The clan.
        clan: ClanId,
        /// Who gives.
        member: CharacterId,
        /// What.
        item_id: i32,
        /// Pieces, above 0.
        amount: i32,
        /// The most kinds of material the Warehouse holds now.
        kind_limit: i64,
    },
    /// The clan buys material in the clan shop; it goes into the Warehouse.
    BuyMaterial {
        /// The clan.
        clan: ClanId,
        /// Who buys it.
        by: CharacterId,
        /// What.
        item_id: i32,
        /// Pieces, above 0.
        amount: i32,
        /// The pieces the Warehouse held before.
        held_before: i64,
        /// The price of all of them.
        price: Balances,
        /// The most kinds of material the Warehouse holds now.
        kind_limit: i64,
    },
    /// The leader or an assistant destroys a material of the Warehouse with all its pieces; nothing comes back
    /// (official, F 17974: a wrongly donated material is never returned, only destroyed; WP-2.9).
    DestroyMaterial {
        /// The clan.
        clan: ClanId,
        /// Who destroys it.
        by: CharacterId,
        /// What.
        item_id: i32,
        /// The pieces the Warehouse holds of it, all of which go; another number is a conflict.
        held: i64,
    },
    /// The clan buys a cape.
    Cape {
        /// The clan.
        clan: ClanId,
        /// Who buys it.
        by: CharacterId,
        /// The cape it has.
        from: Option<i16>,
        /// The new one.
        to: i16,
        /// The price.
        price: Balances,
    },
    /// The next level of a building is started.
    StartUpgrade {
        /// The clan.
        clan: ClanId,
        /// Who starts it.
        by: CharacterId,
        /// The building.
        building_id: i32,
        /// The level it has.
        from_level: i32,
        /// The price.
        price: Balances,
        /// The materials (item, pieces) out of the Warehouse, each item once.
        materials: Vec<(i32, i32)>,
        /// When it is finished.
        ends_at: Timestamp,
        /// Its whole time in seconds, kept on the row for the speed-up limit (P9-423).
        total_seconds: i32,
    },
    /// A speed-up of the Warehouse shortens a running construction.
    SpeedUp {
        /// The clan.
        clan: ClanId,
        /// Who uses it.
        by: CharacterId,
        /// `content.clan_building_type`.
        building_id: i32,
        /// The speed-up; one piece is used up.
        item_id: i32,
        /// When the construction would have ended.
        from: Timestamp,
        /// When it ends now.
        to: Timestamp,
        /// The seconds between the two.
        seconds: i32,
    },
    /// A started level is finished.
    FinishUpgrade {
        /// The clan.
        clan: ClanId,
        /// The building.
        building_id: i32,
        /// The level it had.
        from_level: i32,
        /// The clan's grade after it, when the building decides it.
        grade: Option<i16>,
    },
    /// The bonus of a finished building is activated.
    ActivateBonus {
        /// The clan.
        clan: ClanId,
        /// Who activates it.
        by: CharacterId,
        /// The building.
        building_id: i32,
        /// How often it was activated since the last repair.
        uses_before: i32,
        /// How often it may be before a repair.
        maximum_uses: i32,
        /// When it ends.
        ends_at: Timestamp,
        /// When it can be activated again.
        available_at: Timestamp,
    },
    /// A building whose bonus was used is repaired.
    Repair {
        /// The clan.
        clan: ClanId,
        /// Who repairs it.
        by: CharacterId,
        /// The building.
        building_id: i32,
        /// How often its bonus was activated since the last repair, above 0.
        uses_before: i32,
        /// The materials (item, pieces) out of the Warehouse, each item once.
        materials: Vec<(i32, i32)>,
    },
    /// The clan buys Clan Premium or makes it longer.
    Premium {
        /// The clan.
        clan: ClanId,
        /// Who buys it.
        by: CharacterId,
        /// The end it has.
        from: Option<Timestamp>,
        /// The new end.
        until: Timestamp,
        /// The price.
        price: Balances,
    },
    /// A member puts pieces of a stack into the Clan Bank; its side gives exactly those.
    BankDeposit {
        /// The clan.
        clan: ClanId,
        /// Who.
        member: CharacterId,
        /// The serial of the stack in the bag.
        source: i64,
        /// The pieces, the slot in the bank and the serial they have there: that of the bag for a whole stack
        /// that takes an empty slot, a new one for a part of it, the bank's own when they join a stack.
        item: BankItem,
        /// What the stack in that slot held; 0 for an empty slot.
        held: i32,
        /// When the bank is open, and what is left of the item.
        gate: BankGate,
    },
    /// The leader or an assistant takes pieces out of the Clan Bank; its side receives exactly those, a
    /// whole stack under its own serial.
    BankWithdraw {
        /// The clan.
        clan: ClanId,
        /// Who.
        by: CharacterId,
        /// The stack of the bank with its slot, and the pieces that leave.
        item: BankItem,
        /// What the stack held.
        held: i32,
    },
    /// A stack of the Clan Bank goes to another slot; what lies there takes its place.
    BankMove {
        /// The clan.
        clan: ClanId,
        /// Who.
        by: CharacterId,
        /// The whole stack.
        item: BankItem,
        /// Where it goes.
        to: i32,
        /// The serial of the stack that lies there.
        other: Option<i64>,
    },
    /// Coins go into the Clan Bank or out of it; the side of `by` pays or gets them.
    BankCoins {
        /// The clan.
        clan: ClanId,
        /// Who: any member for coins that go in, the leader or an assistant for coins that come out.
        by: CharacterId,
        /// Above 0 into the bank, below 0 out of it.
        delta: i64,
        /// The coins the bank held before.
        held_before: i64,
        /// The lowest grade of a clan that takes coins in; its Clan Premium has to run then.
        minimum_grade: i16,
    },
    /// Two clans of one nation without an ally become allies.
    FormAlliance {
        /// The clan that leads it.
        parent: ClanId,
        /// The other one.
        child: ClanId,
        /// A clan whose last alliance ended after this moment still waits.
        left_before: Timestamp,
    },
    /// An alliance ends; both clans wait before the next.
    EndAlliance {
        /// The clan that leads it.
        parent: ClanId,
        /// The other one.
        child: ClanId,
    },
}

/// The points a character pays, beside its items ([`ClanRecord::points`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointSide {
    /// Who pays.
    pub character: CharacterId,
    /// What it earned since its last write: added first, so the price can use it. After an unknown outcome
    /// it is not written again.
    pub carried: PointDelta,
    /// The price, each value 0 or below.
    pub change: PointChange,
    /// The economy log rows of the Rise Cash and the action points; battle points have none, the clan's
    /// diary names them.
    pub log: Vec<EconomyLogEntry>,
    /// The other side of those rows.
    pub counterpart: Option<LogCounterpart>,
}

/// A change of a clan with what a character gives for it, in one database transaction. Every task that
/// moves gold, items or points between a character and a clan uses it.
#[derive(Debug, Clone, PartialEq)]
pub struct ClanRecord {
    /// The bags and the gold of a character.
    pub character_side: Option<ItemTxnRecord>,
    /// Its points and its account's Rise Cash.
    pub points: Option<PointSide>,
    /// The change.
    pub change: ClanChange,
    /// Server time (injected clock).
    pub at: Timestamp,
}

impl ClanRecord {
    /// A change no character pays for.
    pub fn of(change: ClanChange, at: Timestamp) -> Self {
        Self {
            character_side: None,
            points: None,
            change,
            at,
        }
    }

    /// Whether its sides fit together: who pays is who the change names, and pays exactly what it names.
    pub(crate) fn is_valid(&self) -> bool {
        let side = self.character_side.as_ref();
        let sound = side.is_none_or(|s| moves_pieces_and_gold(s) && writes_what_it_logs(s))
            && self.points.as_ref().is_none_or(PointSide::is_sound);
        let gold = side.and_then(|s| s.gold).map_or(0, |g| g.delta.get());
        let of = |who: CharacterId| side.is_some_and(|s| s.character == who);
        let nobody = side.is_none() && self.points.is_none();
        sound
            && match &self.change {
                // The price of a founding is the caller's setting; it is gold and nothing else.
                ClanChange::Found(founding) => {
                    self.points.is_none()
                        && of(founding.leader)
                        && gold <= 0
                        && side.is_some_and(|s| s.ops.is_empty())
                }
                // The item pays, or the clan does; never both.
                ClanChange::Rename { by, price, .. } if *price == Balances::default() => {
                    self.points.is_none()
                        && of(*by)
                        && gold <= 0
                        && side.is_some_and(|s| takes_only(&s.ops))
                }
                ClanChange::Rename { price, .. } => nobody && price.is_price(),
                ClanChange::Nation(nation) => {
                    nobody
                        && nation.price.is_price()
                        && (!nation.free || nation.price == Balances::default())
                        && nation.from != nation.to
                        && !nation.races.is_empty()
                }
                &ClanChange::Donate {
                    member,
                    currency,
                    amount,
                    donated_before,
                    ..
                } => amount > 0 && donated_before >= 0 && self.pays(member, currency, amount),
                &ClanChange::DonateMaterial {
                    member,
                    item_id,
                    amount,
                    ..
                } => {
                    self.points.is_none()
                        && amount > 0
                        && gold == 0
                        && of(member)
                        && side.is_some_and(|s| {
                            takes_only(&s.ops) && logged_pieces(s, item_id) == Some(amount)
                        })
                }
                ClanChange::BankDeposit {
                    member,
                    source,
                    item,
                    held,
                    ..
                } => {
                    self.points.is_none()
                        && gold == 0
                        && of(*member)
                        && side.is_some_and(|side| {
                            item_bank::is_departure(side, *source, *item, *held)
                        })
                }
                ClanChange::BankWithdraw { by, item, held, .. } => {
                    self.points.is_none()
                        && gold == 0
                        && of(*by)
                        && side.is_some_and(|side| item_bank::is_arrival(side, *item, *held))
                }
                ClanChange::SpeedUp {
                    from, to, seconds, ..
                } => {
                    let shorter = from.as_microsecond().checked_sub(to.as_microsecond());
                    nobody && *seconds > 0 && shorter == i64::from(*seconds).checked_mul(1_000_000)
                }
                ClanChange::BankMove {
                    item, to, other, ..
                } => nobody && item.slot != *to && *to >= 0 && *other != Some(item.serial),
                ClanChange::BankCoins {
                    by,
                    delta,
                    held_before,
                    ..
                } => {
                    self.points.is_none()
                        && *delta != 0
                        && *held_before >= 0
                        && of(*by)
                        && side.is_some_and(|side| side.ops.is_empty())
                        && Some(gold) == delta.checked_neg()
                }
                ClanChange::Kick { refund, .. } => nobody && (0..=100).contains(&refund.percent),
                ClanChange::Cape { price, .. } | ClanChange::Premium { price, .. } => {
                    nobody && price.is_price()
                }
                ClanChange::BuyMaterial {
                    amount,
                    held_before,
                    price,
                    ..
                } => nobody && *amount > 0 && *held_before >= 0 && price.is_price(),
                ClanChange::DestroyMaterial { held, .. } => nobody && *held > 0,
                ClanChange::StartUpgrade {
                    price,
                    materials,
                    from_level,
                    total_seconds,
                    ..
                } => {
                    nobody
                        && price.is_price()
                        && *from_level >= 0
                        && *total_seconds >= 0
                        && each_once(materials)
                }
                ClanChange::Repair {
                    uses_before,
                    materials,
                    ..
                } => nobody && *uses_before > 0 && each_once(materials),
                ClanChange::FormAlliance { parent, child, .. }
                | ClanChange::EndAlliance { parent, child } => nobody && parent != child,
                ClanChange::Leader { from, to, .. } => nobody && from != to,
                _ => nobody,
            }
    }

    /// Whether `member` pays exactly `amount` of `currency` and nothing else.
    fn pays(&self, member: CharacterId, currency: ClanCurrency, amount: i64) -> bool {
        let Some(price) = amount.checked_neg() else {
            return false;
        };
        match (currency, &self.character_side, &self.points) {
            (ClanCurrency::Gold, Some(side), None) => {
                side.character == member
                    && side.ops.is_empty()
                    && side.gold.is_some_and(|gold| gold.delta.get() == price)
            }
            (_, None, Some(points)) => {
                let paid = &points.change;
                let named = match currency {
                    ClanCurrency::Gold | ClanCurrency::BankGold => return false,
                    ClanCurrency::BattlePoints => paid.loyalty,
                    ClanCurrency::Cash => paid.cash,
                    ClanCurrency::ActionPoints => i64::from(paid.action_points),
                };
                let others = [paid.loyalty, paid.cash, i64::from(paid.action_points)]
                    .into_iter()
                    .filter(|value| *value != 0)
                    .count();
                points.character == member && named == price && others == 1
            }
            _ => false,
        }
    }
}

impl PointSide {
    /// Whether it only pays, and its log rows name exactly the Rise Cash and the action points.
    fn is_sound(&self) -> bool {
        let paid = &self.change;
        let logged = |wanted: LoggedCurrency| {
            self.log.iter().try_fold(0i64, |sum, entry| match entry {
                EconomyLogEntry::Currency {
                    currency, delta, ..
                } if *currency == wanted => sum.checked_add(delta.get()),
                EconomyLogEntry::Currency { .. } => Some(sum),
                EconomyLogEntry::Item { .. } | EconomyLogEntry::Gold { .. } => None,
            })
        };
        paid.loyalty <= 0
            && paid.loyalty_monthly <= 0
            && paid.action_points <= 0
            && paid.cash <= 0
            && logged(LoggedCurrency::Cash) == Some(paid.cash)
            && logged(LoggedCurrency::ActionPoints) == Some(i64::from(paid.action_points))
    }
}

/// Whether every material is named once, with at least one piece.
fn each_once(materials: &[(i32, i32)]) -> bool {
    let once = |item: i32| materials.iter().filter(|(i, _)| *i == item).count() == 1;
    materials
        .iter()
        .all(|(item, pieces)| *pieces > 0 && once(*item))
}

/// Whether every op takes pieces, and there is one.
fn takes_only(ops: &[ItemOpRecord]) -> bool {
    // The owner does not matter here.
    !ops.is_empty()
        && ops
            .iter()
            .all(|op| pieces::taken(CharacterId(0), op).is_some())
}

/// The pieces of `item_id` the log rows of `side` take away; `None` when a row names another item or gives.
fn logged_pieces(side: &ItemTxnRecord, item_id: i32) -> Option<i32> {
    side.log.iter().try_fold(0i32, |sum, entry| match entry {
        EconomyLogEntry::Item {
            item_id: item,
            amount,
            ..
        } if *item == item_id && amount.get() < 0 => sum.checked_sub(amount.get()),
        _ => None,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn rule(percent: i64) -> RefundRule {
        RefundRule {
            percent,
            period: PointPeriod::new(date(2026, 12, 22), date(2026, 12, 1), date(2027, 1, 1))
                .unwrap(),
            reason: ReasonCode::new(29).unwrap(),
            counterpart: LogCounterpart { kind: 21, id: None },
        }
    }

    /// K411 (9) (official, F 17977 / F 17971): a kick needs the clan to hold at least what the member gave, in every
    /// currency; the coins of the Clan Bank are no donation and do not count.
    #[test]
    fn a_kick_needs_the_clan_to_hold_what_the_member_gave() {
        let gave = Balances {
            gold: 1_001,
            battle_points: 5_100,
            cash: 900,
            action_points: 101,
            bank_gold: 0,
        };
        assert!(RefundRule::covers(gave, gave));
        assert!(RefundRule::covers(Balances::default(), Balances::default()));
        let richer = Balances {
            gold: 2_000,
            bank_gold: 0,
            ..gave
        };
        assert!(RefundRule::covers(gave, richer));
        for short in [
            Balances {
                gold: 1_000,
                ..gave
            },
            Balances {
                battle_points: 5_099,
                ..gave
            },
            Balances { cash: 899, ..gave },
            Balances {
                action_points: 100,
                ..gave
            },
        ] {
            assert!(!RefundRule::covers(gave, short), "{short:?}");
        }
        let with_coins = Balances {
            bank_gold: 5,
            ..Balances::default()
        };
        assert!(RefundRule::covers(with_coins, Balances::default()));
    }

    /// P9-419, K227 (1): the share is computed also when the donated total times the percent does not fit 64 bits
    /// (the clan holds that much: K411 (9) refuses the kick otherwise).
    #[test]
    fn a_huge_donation_still_gets_its_share_back() {
        let donated = Balances {
            gold: i64::MAX,
            cash: i64::MAX / 2,
            ..Balances::default()
        };
        let held = Balances {
            gold: i64::MAX,
            cash: 10,
            ..Balances::default()
        };
        let back = rule(50).refund(donated, held).unwrap();
        assert_eq!(back.gold, i64::MAX / 2);
        // Never more than the clan holds.
        assert_eq!(back.cash, 10);
        let small = Balances {
            gold: 7,
            ..Balances::default()
        };
        assert_eq!(rule(50).refund(small, held).unwrap().gold, 3);
    }
}
