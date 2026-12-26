//! Packs that hold several uses in one piece (`Kind` 255; final review C-1) in the simulation: the uses
//! are counted beside the pieces; the web shop orders that give one, and an NPC repair, which must not
//! refill one.

use ro_content::{CashShopItem, CashShopLimits, CashShopProduct, CashShopProductId};
use ro_db::{IdentityChange, ServiceChange};
use ro_game::item::ItemInstance;
use ro_protocol::enums::{CashShopCategory, CashShopCurrency};
use ro_protocol::rpcs::mmo_player_controller_c as pc;

use super::*;

/// The packs' part of [`Stats`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackStats {
    /// Uses taken, and packs that lost their last one.
    pub used: usize,
    pub used_up: usize,
    /// Packs traded and put into the bank with fewer uses than the database knew.
    pub traded_used: usize,
    pub banked_used: usize,
    /// Uses that repaired what their owner wore, and those refused because nothing could be repaired or
    /// the pack was held.
    pub repairs: usize,
    pub repairs_refused: usize,
}

/// The item row of the pack.
pub(super) fn def() -> ItemDef {
    let mut def = super::fixture::item_def(PACK, 0, 1, 1);
    def.item.kind = 255;
    def.item.duration = 30;
    def
}

/// The product that gives one pack.
pub(super) fn product() -> CashShopProduct {
    CashShopProduct {
        id: CashShopProductId(PACK_PRODUCT),
        name: "Great HP Scroll".to_owned(),
        description: String::new(),
        price: 110,
        currency: CashShopCurrency::RiseCash,
        old_price: None,
        stock: None,
        limits: CashShopLimits::default(),
        is_on_sale: true,
        is_giftable: true,
        sort_order: 0,
        categories: vec![(CashShopCategory::General, 0)],
        images: Vec::new(),
        items: vec![CashShopItem {
            item: PACK,
            count: 1,
            use_count: Some(PRODUCT_USES),
            duration_hours: None,
            bound_hours: 0,
            is_tradable: true,
            is_sellable: true,
            is_bankable: true,
        }],
        premiums: Vec::new(),
    }
}

/// The uses `item` pays: a pack's duration, the pieces of everything else.
pub(super) fn uses(item: &ItemInstance) -> u64 {
    if item.item == PACK {
        u64::try_from(item.duration).unwrap()
    } else {
        u64::from(item.amount)
    }
}

/// The packs of `player` (its account's bank among them) and their uses, by serial.
pub(super) fn of_memory(player: &Player) -> Vec<(i64, i32)> {
    let mut packs: Vec<(i64, i32)> = player
        .inventory
        .all()
        .filter(|e| e.item.item == PACK)
        .map(|e| (e.item.serial.0, e.item.duration))
        .collect();
    packs.sort_unstable();
    packs
}

/// The packs of the stored `rows` and their uses, by serial.
pub(super) fn of_rows(rows: &[CharacterItem]) -> Vec<(i64, i32)> {
    let mut packs: Vec<(i64, i32)> = rows
        .iter()
        .filter(|i| i.item_id == PACK.0)
        .map(|i| (i.serial, i.duration))
        .collect();
    packs.sort_unstable();
    packs
}

/// Counts what the committed `record` did, the character's rows before it being `before`.
pub(super) fn note(stats: &mut Stats, record: &ItemTxnRecord, before: &[CharacterItem]) {
    let known: BTreeMap<i64, i32> = of_rows(before).into_iter().collect();
    let fewer = |serial: &i64, to: i32| known.get(serial).is_some_and(|uses| to < *uses);
    let is_bank = |record: &ItemTxnRecord| !logged(record, true).is_empty();
    for op in &record.ops {
        if let ItemOpRecord::SetDuration { serial, to, .. } = op
            && is_bank(record)
            && fewer(serial, *to)
        {
            stats.packs.banked_used += 1;
        }
    }
    let used_scroll = record.log.iter().any(|entry| {
        matches!(entry, ro_db::EconomyLogEntry::Item { item_id, amount, .. }
            if *item_id == EARRING_SCROLL.0 && amount.get() < 0)
    });
    stats.accessories += usize::from(used_scroll && upgrade_of(record).is_some());
    let renames = matches!(record.service.as_deref(), Some(ServiceChange::Name { .. }));
    stats.renamed += usize::from(renames);
    stats.orders += usize::from(record.shop_order.is_some());
    // Phase 8 Task 11: the character services and the registrations.
    let service = record.service.as_deref();
    stats.coupons += usize::from(matches!(service, Some(ServiceChange::Premium(_))));
    stats.nations += usize::from(matches!(
        service,
        Some(ServiceChange::Identity {
            change: IdentityChange::Nation { .. },
            ..
        })
    ));
    // A race keeps the class and its points; a job brings them back.
    stats.races += usize::from(matches!(
        service,
        Some(ServiceChange::Identity {
            change: IdentityChange::Character { points: None, .. },
            ..
        })
    ));
    stats.job_changes += usize::from(matches!(
        service,
        Some(ServiceChange::Identity {
            change: IdentityChange::Character {
                points: Some(_),
                ..
            },
            ..
        })
    ));
    stats.animals += usize::from(record.animal.is_some());
}

impl AntiDupeSim {
    /// Every pack the database stores, with the account it belongs to.
    pub fn stored_packs(&self) -> Vec<(AccountId, CharacterItem)> {
        let held = self.repo.all_held().into_iter();
        let held = held.map(|(character, items)| (self.account_of(character), items));
        let banked = self.accounts().into_iter();
        let banked = banked.map(|account| (account, self.repo.bank_items(account)));
        held.chain(banked)
            .flat_map(|(account, items)| items.into_iter().map(move |item| (account, item)))
            .filter(|(_, item)| item.item_id == PACK.0)
            .collect()
    }

    /// The uses of the packs: a stored pack never holds more than it did, one in memory never more than it
    /// did there nor than the database knows, and none is kept without a use.
    pub(super) fn check_uses(&mut self) {
        let stored: BTreeMap<i64, i32> = of_rows(&self.all_stored()).into_iter().collect();
        for (serial, uses) in &stored {
            assert!(*uses >= 1, "pack {serial} is stored with {uses} uses");
            if let Some(before) = self.stored_uses.insert(*serial, *uses) {
                assert!(
                    *uses <= before,
                    "stored pack {serial}: {before} became {uses}"
                );
            }
        }
        let held: Vec<(i64, i32)> = self
            .channels
            .iter()
            .flat_map(|c| c.instance.players())
            .flat_map(|(_, p)| of_memory(&p.player))
            .collect();
        for (serial, uses) in held {
            assert!(uses >= 1, "pack {serial} is held with {uses} uses");
            if let Some(row) = stored.get(&serial) {
                assert!(uses <= *row, "pack {serial}: {uses} held, {row} stored");
            }
            if let Some(before) = self.memory_uses.insert(serial, uses) {
                assert!(uses <= before, "held pack {serial}: {before} became {uses}");
            }
        }
    }

    /// A character enters with the stored `rows`: a crash or a K145 disconnect may give uses back that no
    /// save had written (K176), never take more than memory took.
    pub(super) fn packs_loaded(&mut self, rows: &[CharacterItem]) {
        for (serial, uses) in of_rows(rows) {
            if let Some(before) = self.memory_uses.insert(serial, uses) {
                assert!(
                    uses >= before,
                    "loaded pack {serial}: {before} became {uses}"
                );
            }
        }
    }

    /// The pack of `slot` used as a `Repair Hammer` (Phase 4 Task 37): the repair and the use go together,
    /// both or neither, and a second landing of the same tick takes nothing.
    pub fn hammer(&mut self, who: usize, slot: u16) {
        let Some((channel, player)) = self.placed(who) else {
            return;
        };
        let state = |sim: &Self| {
            sim.player(who).map(|p| {
                let packs = of_memory(p).iter().map(|(_, uses)| *uses).sum::<i32>();
                let worn = p.inventory.iter(Container::Equipment);
                let worn: Vec<i32> = worn.map(|(_, item)| item.duration).collect();
                (packs, worn)
            })
        };
        let before = state(self).unwrap();
        let landing = Effect::CastLanding(Box::new(ro_game::magic::Landing {
            caster: UnitRef::Player(player),
            magic: NO_MAGIC,
            at: self.clock.now(),
            mana_cost: 0,
            item: Some(ro_game::magic::landing::LandingItem {
                player,
                item: PACK,
                count: 1,
                slot: Some(inv(slot)),
                records_at: 0,
            }),
            buff_gate: None,
            revives_caster: false,
            effects: vec![Effect::RepairWorn {
                player,
                percent: 100,
            }],
            open_cast: None,
            release: false,
        }));
        self.channels[channel]
            .instance
            .apply(&mut vec![landing.clone(), landing]);
        let after = state(self).unwrap();
        if after.0 == before.0 {
            assert_eq!(after.1, before.1, "a repair without a use");
            self.stub.stats.packs.repairs_refused += 1;
        } else {
            assert_eq!(after.0, before.0 - 1, "one use for two landings");
            assert_ne!(after.1, before.1, "a use without a repair");
            self.stub.stats.packs.repairs += 1;
            self.stub.stats.packs.used += 1;
        }
        self.settle_requests();
    }

    /// An NPC's repair of the item at `at` of `who`, its gate passed; whether anything was planned.
    pub fn repair(&self, who: usize, at: SlotRef) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let instance = &self.channels[channel].instance;
        let limits = instance.txn_limits(player).unwrap();
        let held = &instance.player(player).unwrap().player;
        !ro_game::equipment::repair(held, player, at, &self.content, &limits, CAP).is_empty()
    }

    /// `ServerSendWebShop` of a waiting order of `who`'s account (made now when none waits), sent twice in
    /// one tick; every fourth time the first order of all, delivered or not, once more.
    pub fn send_order(&mut self, who: usize) {
        let Some((channel, player)) = self.placed(who) else {
            return;
        };
        let account = self.chars[who].account;
        let waiting = self
            .orders
            .iter()
            .find(|(order, of)| {
                *of == account && self.repo.shop_order_delivered_to(*order).is_none()
            })
            .map(|(order, _)| *order);
        let order = waiting.unwrap_or_else(|| {
            let order = i64::try_from(self.orders.len()).unwrap() + 1;
            self.repo.add_shop_order(order, account, PACK_PRODUCT);
            self.orders.push((order, account));
            order
        });
        let again = self.orders.iter().find(|(_, of)| *of == account);
        let again = again.filter(|_| order % 4 == 0).map(|(order, _)| *order);
        for order in again.into_iter().chain([order, order]) {
            let session = &self.player(who).unwrap().session;
            let waiting = ro_game::cash_shop::WaitingOrder {
                order,
                product: CashShopProductId(PACK_PRODUCT),
                reward: None,
            };
            let secret = shop_key()
                .secret(&waiting, account, session.session_key.as_str())
                .unwrap();
            let request = pc::ServerSendWebShopParams {
                id: Some(i32::try_from(order).unwrap()),
                web_shop: Some(ro_protocol::FString::new(&PACK_PRODUCT.to_string())),
                crc_web_shop: Some(ro_protocol::FString::new(&secret)),
            };
            self.channels[channel]
                .instance
                .web_shop_request(player, &request);
        }
        self.settle_requests();
    }
}
