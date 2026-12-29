//! The market as the marketplace's window reads it (Phase 6 Task 17): what its owner in `ro-game` publishes,
//! turned into the lists of the auction socket in `ro-social`, and the setting of the items nobody may order.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use ro_content::{Content, ContentHandle};
use ro_game::server_zone::ServerZone;
use ro_game::social::market::{Merchant, MerchantKey, MerchantKind, Merchants};
use ro_game::stall::marketplace::window_lines;
use ro_game::world::{ChannelKey, ChannelNo};
use ro_social::{MarketGood, MarketList, MarketSeller, MarketService};
use ro_util::ItemId;
use tokio::sync::watch;

use crate::logging::subsystem;

/// Why the list of items nobody may order is not read.
#[derive(Debug, thiserror::Error)]
pub enum NotOrderedError {
    /// The file.
    #[error("cannot be read: {0}")]
    Io(#[from] std::io::Error),
    /// A line that is neither an item nor a range.
    #[error("line {line} is no item and no range of items")]
    Line {
        /// Its number, from 1.
        line: usize,
    },
}

/// The most items of one range: a slip of a digit is no list of half the game.
const RANGE_MAX: i32 = 1_000;

/// The items of `text`: one id or one range `first-last` a line, `#` starts a comment.
///
/// # Errors
/// [`NotOrderedError::Line`].
fn read_items(text: &str) -> Result<BTreeSet<ItemId>, NotOrderedError> {
    let mut items = BTreeSet::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let (first, last) = line.split_once('-').unwrap_or((line, line));
        let number = |text: &str| text.trim().parse::<i32>().ok().filter(|item| *item > 0);
        let range = number(first)
            .zip(number(last))
            .filter(|(first, last)| first <= last && last - first < RANGE_MAX);
        let Some((first, last)) = range else {
            let line = index.saturating_add(1);
            return Err(NotOrderedError::Line { line });
        };
        items.extend((first..=last).map(ItemId));
    }
    Ok(items)
}

/// The items nobody may order, out of the file `path` (`market_not_ordered_file`); an empty path: none.
///
/// # Errors
/// [`NotOrderedError`].
pub fn load_not_ordered(path: &Path) -> Result<BTreeSet<ItemId>, NotOrderedError> {
    if path.as_os_str().is_empty() {
        return Ok(BTreeSet::new());
    }
    read_items(&std::fs::read_to_string(path)?)
}

/// The setting at boot. A configured file that cannot be used stops the boot (P9-438): falling back to no
/// list would let a typo lift the official one silently.
///
/// # Errors
/// [`NotOrderedError`], logged here with the path.
pub(crate) fn not_ordered(path: &Path) -> Result<BTreeSet<ItemId>, NotOrderedError> {
    match load_not_ordered(path) {
        Ok(items) => {
            tracing::info!(target: subsystem::SOCIAL, items = items.len(), "items nobody may order");
            Ok(items)
        }
        Err(error) => {
            let shown = path.display();
            tracing::error!(target: subsystem::SOCIAL, path = %shown, %error, "market_not_ordered_file cannot be used");
            Err(error)
        }
    }
}

fn list_of(merchant: &Merchant) -> MarketList {
    match merchant.key.kind {
        MerchantKind::Hired | MerchantKind::Attended => MarketList::Merchants,
        MerchantKind::Orders if merchant.is_buying => MarketList::BuyOrders,
        MerchantKind::Orders => MarketList::Sales,
    }
}

/// `merchant` as the window shows it.
fn seller(merchant: &Merchant, content: &Content, zone: ServerZone) -> MarketSeller {
    let spot = &merchant.spot;
    let number = ChannelNo::new(spot.channel)
        .and_then(|channel| ChannelKey::new(spot.zone, channel).wire_zone_number())
        .unwrap_or(spot.zone);
    let goods = window_lines(merchant, &content.items, zone)
        .into_iter()
        .map(|line| {
            let item = content.items.get(ItemId(line.items.item_num));
            let name = item.map_or("", |def| def.item.name.as_str());
            MarketGood::new(name, line.price, line.items)
        });
    MarketSeller::new(
        merchant.key.owner.0,
        spot.name.clone(),
        (number.0, spot.position.to_array()),
        merchant.since.as_second(),
        goods.collect(),
    )
}

/// The lists as of the last look.
#[derive(Debug, Default)]
struct Built {
    of: Merchants,
    /// The content the sellers were built with: the names of the items.
    content: Option<Arc<Content>>,
    /// Every seller with what it was built from.
    sellers: BTreeMap<MerchantKey, (Arc<Merchant>, Arc<MarketSeller>)>,
    merchants: Arc<[Arc<MarketSeller>]>,
    sales: Arc<[Arc<MarketSeller>]>,
    buy_orders: Arc<[Arc<MarketSeller>]>,
}

impl Built {
    /// Follows `now`: only who changed is built again.
    fn follow(&mut self, now: Merchants, content: &Content, zone: ServerZone) {
        let mut before = std::mem::take(&mut self.sellers);
        for (key, merchant) in now.iter() {
            let entry = before
                .remove(key)
                .filter(|(then, _)| Arc::ptr_eq(then, merchant))
                .unwrap_or_else(|| {
                    let built = Arc::new(seller(merchant, content, zone));
                    (Arc::clone(merchant), built)
                });
            self.sellers.insert(*key, entry);
        }
        let of_list = |list: MarketList| -> Arc<[Arc<MarketSeller>]> {
            let mut sellers: Vec<_> = self
                .sellers
                .values()
                .filter(|(merchant, _)| list_of(merchant) == list)
                .map(|(_, seller)| Arc::clone(seller))
                .collect();
            sellers.sort_by_key(|seller| Reverse(seller.since));
            sellers.into()
        };
        let merchants = of_list(MarketList::Merchants);
        let sales = of_list(MarketList::Sales);
        let buy_orders = of_list(MarketList::BuyOrders);
        self.merchants = merchants;
        self.sales = sales;
        self.buy_orders = buy_orders;
        self.of = now;
    }
}

/// The market for the auction socket and for the window that orders goods.
#[derive(Debug)]
pub struct MarketWindow {
    merchants: watch::Receiver<Merchants>,
    /// The names of the items: those of the last reload (Phase 8 Task 22).
    content: ContentHandle,
    not_ordered: Arc<[i32]>,
    /// The server's local time, in which the goods name the end of a timed item.
    zone: ServerZone,
    built: Mutex<Built>,
}

impl MarketWindow {
    /// The window on `merchants`, where nobody may order `not_ordered`, in the server's local time `zone`.
    pub fn new(
        merchants: watch::Receiver<Merchants>,
        content: ContentHandle,
        not_ordered: &BTreeSet<ItemId>,
        zone: ServerZone,
    ) -> Self {
        Self {
            merchants,
            content,
            not_ordered: not_ordered.iter().map(|item| item.0).collect(),
            zone,
            built: Mutex::default(),
        }
    }
}

impl MarketService for MarketWindow {
    fn sellers(&self, list: MarketList) -> Arc<[Arc<MarketSeller>]> {
        let now = Arc::clone(&self.merchants.borrow());
        let mut built = self.built.lock().unwrap_or_else(PoisonError::into_inner);
        let reloaded = match built.content.as_ref() {
            None => Some(self.content.snapshot()),
            Some(held) => self.content.newer_than(held),
        };
        if let Some(content) = reloaded {
            // The names of the items may be others now: every seller is built again.
            built.sellers.clear();
            built.of = Merchants::default();
            built.content = Some(content);
        }
        if !Arc::ptr_eq(&built.of, &now) {
            let content = built
                .content
                .clone()
                .unwrap_or_else(|| self.content.snapshot());
            built.follow(now, &content, self.zone);
        }
        Arc::clone(match list {
            MarketList::Merchants => &built.merchants,
            MarketList::Sales => &built.sales,
            MarketList::BuyOrders => &built.buy_orders,
        })
    }

    fn not_ordered(&self) -> Arc<[i32]> {
        Arc::clone(&self.not_ordered)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "test code")]
mod tests {
    use super::*;
    use jiff::Timestamp;
    use ro_db::market::ListingId;
    use ro_game::item::ItemInstance;
    use ro_game::social::market::{MerchantLine, Spot};
    use ro_util::{CharacterId, ItemSerial, ZoneId};

    #[test]
    fn the_recorded_list_is_the_default() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let items = load_not_ordered(&root.join("config/market-not-ordered.txt")).unwrap();
        assert_eq!(items.len(), 1_204);
        assert!(items.contains(&ItemId(156_212_041)));
        assert!(load_not_ordered(Path::new("")).unwrap().is_empty());
        assert!(load_not_ordered(Path::new("no/such/file")).is_err());
    }

    /// P9-438: a configured file that cannot be used stops the boot, so a typo never lifts the official
    /// list; an empty setting means no list.
    #[test]
    fn a_broken_file_is_no_list_of_nothing() {
        assert!(not_ordered(Path::new("no/such/file")).is_err());
        assert!(matches!(
            not_ordered(Path::new("")).map(|items| items.len()),
            Ok(0)
        ));
    }

    #[test]
    fn a_list_is_items_and_ranges() {
        let items = read_items("# all\n7\n 10-12 # three\n\n").unwrap();
        let items: Vec<_> = items.into_iter().map(|item| item.0).collect();
        assert_eq!(items, [7, 10, 11, 12]);
        for bad in ["x", "0", "-5", "9-7", "1-", "1-1000000", "2147483648"] {
            let read = read_items(&format!("7\n{bad}"));
            assert!(
                matches!(read, Err(NotOrderedError::Line { line: 2 })),
                "{bad}"
            );
        }
    }

    fn merchant(owner: i64, kind: MerchantKind, is_buying: bool, since: i64) -> Arc<Merchant> {
        Arc::new(Merchant {
            key: MerchantKey {
                owner: CharacterId(owner),
                kind,
            },
            spot: Spot {
                zone: ZoneId(7000),
                channel: 2,
                position: glam::IVec3::new(1, 2, 3),
                yaw: 0.0,
                name: "Seller".to_owned(),
                race: 1,
            },
            is_buying,
            since: Timestamp::from_second(since).unwrap(),
            lines: vec![MerchantLine {
                listing: Some(ListingId(900)),
                item: ItemInstance::plain(ItemSerial(12), ItemId(41), 6, 0),
                price: 3,
            }],
        })
    }

    fn publish(all: &[Arc<Merchant>]) -> Merchants {
        Arc::new(all.iter().map(|m| (m.key, Arc::clone(m))).collect())
    }

    #[test]
    fn the_lists_follow_the_market_and_keep_what_did_not_change() {
        let old = merchant(1, MerchantKind::Orders, false, 10);
        let new = merchant(2, MerchantKind::Orders, false, 20);
        let all = [
            Arc::clone(&old),
            new,
            merchant(3, MerchantKind::Orders, true, 5),
            merchant(4, MerchantKind::Hired, false, 5),
            merchant(5, MerchantKind::Attended, false, 6),
        ];
        let (publisher, merchants) = watch::channel(publish(&all));
        let build = ro_util::ClientBuild::new("2026-12-04").unwrap();
        let content = ro_content::test_support::ContentBuilder::new(build);
        let content = ContentHandle::new(content.build().unwrap());
        let window = MarketWindow::new(merchants, content, &BTreeSet::new(), ServerZone::default());
        let of = |list| {
            let sellers = window.sellers(list);
            sellers.iter().map(|s| s.character).collect::<Vec<_>>()
        };
        assert_eq!(of(MarketList::Sales), [2, 1]);
        assert_eq!(of(MarketList::BuyOrders), [3]);
        assert_eq!(of(MarketList::Merchants), [5, 4]);
        let before = window.sellers(MarketList::Sales);
        // Channel 2 of the zone.
        assert_eq!((before[1].zone_number, before[1].since), (7001, 10));
        assert!(Arc::ptr_eq(&before, &window.sellers(MarketList::Sales)));

        publisher.send_replace(publish(&[old]));
        let after = window.sellers(MarketList::Sales);
        assert_eq!(after.len(), 1);
        assert!(Arc::ptr_eq(&after[0], &before[1]), "not built again");
        assert!(of(MarketList::Merchants).is_empty());
    }

    /// Phase 8 Task 22: after a reload every seller is built again from the new content (the names of the
    /// items); without one the lists stay as they were built.
    #[test]
    fn a_reload_of_the_content_builds_the_sellers_again() {
        let empty = || {
            let build = ro_util::ClientBuild::new("2026-12-04").unwrap();
            ro_content::test_support::ContentBuilder::new(build)
                .build()
                .unwrap()
        };
        let seller = merchant(1, MerchantKind::Orders, false, 10);
        let (_publisher, merchants) = watch::channel(publish(&[seller]));
        let handle = ContentHandle::new(empty());
        let window = MarketWindow::new(
            merchants,
            handle.clone(),
            &BTreeSet::new(),
            ServerZone::default(),
        );
        let before = window.sellers(MarketList::Sales);
        let again = window.sellers(MarketList::Sales);
        assert!(Arc::ptr_eq(&before[0], &again[0]), "no reload: kept");
        handle.replace(empty()).unwrap();
        let after = window.sellers(MarketList::Sales);
        let characters: Vec<i64> = after.iter().map(|s| s.character).collect();
        assert_eq!(characters, [1]);
        assert!(!Arc::ptr_eq(&before[0], &after[0]), "built again");
        let kept = window.sellers(MarketList::Sales);
        assert!(Arc::ptr_eq(&after[0], &kept[0]), "once per reload");
    }
}
