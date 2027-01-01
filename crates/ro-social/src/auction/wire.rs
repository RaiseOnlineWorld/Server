//! The entries of the marketplace's lists: one per seller, with a JSON object as text in it, in the keys the
//! window reads (client bytecode, `docs/phase-6/re-market.md`).

use std::sync::{Arc, OnceLock};

use ro_protocol::enums::ERuinFlagType;
use ro_protocol::socketio::PazarMessage;
use ro_protocol::structs::{InventorySlotInfo, RuinSlotDetails};
use serde_json::{Value, json};

/// The most lines of one answer (ours): the window shows no more without a search.
pub(super) const LINES_MAX: usize = 200;

/// A list of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarketList {
    /// The merchants in the world, hired or with their players. The window only shows the way to them.
    Merchants,
    /// The sales of the marketplace.
    Sales,
    /// The buy orders of the marketplace.
    BuyOrders,
}

impl MarketList {
    /// The list of the number `PazarType`.
    pub(super) fn of(number: i32) -> Option<Self> {
        match number {
            PazarMessage::PAZAR_TYPE_MERCHANTS => Some(Self::Merchants),
            PazarMessage::PAZAR_TYPE_SALES => Some(Self::Sales),
            PazarMessage::PAZAR_TYPE_BUY_ORDERS => Some(Self::BuyOrders),
            _ => None,
        }
    }

    /// Its number.
    pub(super) fn number(self) -> i32 {
        match self {
            Self::Merchants => PazarMessage::PAZAR_TYPE_MERCHANTS,
            Self::Sales => PazarMessage::PAZAR_TYPE_SALES,
            Self::BuyOrders => PazarMessage::PAZAR_TYPE_BUY_ORDERS,
        }
    }
}

/// One line of a seller.
#[derive(Debug, Clone, PartialEq)]
pub struct MarketGood {
    /// The name of the item in lower case, for the search.
    name: String,
    /// Gold for one piece.
    price: i64,
    /// The item with the pieces that are left. Its serial number goes to everybody who looks and comes back
    /// with a purchase, so it is the order's and not the item's.
    item: InventorySlotInfo,
}

impl MarketGood {
    /// `item`, whose name is `name`, for `price` a piece.
    pub fn new(name: &str, price: i64, item: InventorySlotInfo) -> Self {
        Self {
            name: name.to_lowercase(),
            price,
            item,
        }
    }
}

/// Somebody with something in a list.
#[derive(Debug)]
pub struct MarketSeller {
    /// The character.
    pub character: i64,
    /// Its name.
    pub name: String,
    /// The number of the zone with the channel, as the client knows it.
    pub zone_number: i32,
    /// Where it stands, in cm.
    pub position: [i32; 3],
    /// Since when, in Unix seconds.
    pub since: i64,
    /// The lines.
    pub goods: Vec<MarketGood>,
    /// The entry with every line, once somebody asked for it.
    whole: OnceLock<Value>,
}

impl MarketSeller {
    /// A seller.
    pub fn new(
        character: i64,
        name: String,
        (zone_number, position): (i32, [i32; 3]),
        since: i64,
        goods: Vec<MarketGood>,
    ) -> Self {
        Self {
            character,
            name,
            zone_number,
            position,
            since,
            goods,
            whole: OnceLock::new(),
        }
    }

    fn entry<'g>(&self, goods: impl Iterator<Item = &'g MarketGood>) -> Value {
        let [x, y, z] = self.position;
        let info = json!({
            "fPlayerName": self.name,
            "ownerPlayerId": self.character,
            "spawnLocation": {"translation": {"x": x, "y": y, "z": z}},
            "pazarItemler": goods.map(line).collect::<Vec<_>>(),
        });
        json!({
            "PlayerID": self.character,
            "ZoneID": self.zone_number,
            "UnixTime": self.since,
            "MerchantInfo": info.to_string(),
        })
    }

    fn whole(&self) -> Value {
        let entry = self.whole.get_or_init(|| self.entry(self.goods.iter()));
        entry.clone()
    }
}

/// The enum words of the client are its own names; ours differ in the case alone (test below).
fn rune(slot: &RuinSlotDetails) -> Value {
    let flag = match slot.ruin_flag {
        ERuinFlagType::Expirated => "Expirated",
        // The window knows no other word.
        ERuinFlagType::None | ERuinFlagType::Reforgable => "None",
    };
    json!({
        "isSlotEmpty": slot.is_slot_empty,
        "isSlotOpen": slot.is_slot_open,
        "slotType": format!("{:?}", slot.slot_type).to_uppercase(),
        "slotValue": slot.slot_value,
        "limitedSlot": format!("{:?}", slot.limited_slot),
        "ruinFlag": flag,
        "ruinExpirationTime": slot.ruin_expiration_time,
    })
}

fn line(good: &MarketGood) -> Value {
    let item = &good.item;
    json!({
        "price": good.price.to_string(),
        "items": {
            "itemNum": item.item_num,
            "amount": item.amount,
            "slotNumber": item.slot_number,
            "duration": item.duration,
            "remainingRentalTime": item.remaining_rental_time,
            "expirationTime": item.expiration_time,
            "bFlag": item.b_flag,
            "serialNum": item.serial_num.to_string(),
            "ruin": {
                "slot1": rune(&item.ruin.slot1),
                "slot2": rune(&item.ruin.slot2),
                "slot3": rune(&item.ruin.slot3),
                "slot4": rune(&item.ruin.slot4),
            },
        },
    })
}

/// The entries of `sellers`, or of `owner` alone, as far as they fit.
pub(super) fn list(sellers: &[Arc<MarketSeller>], owner: Option<i64>) -> Vec<Value> {
    let mut room = LINES_MAX;
    let mut entries = Vec::new();
    for seller in sellers {
        if owner.is_some_and(|owner| owner != seller.character) || seller.goods.is_empty() {
            continue;
        }
        let Some(left) = room.checked_sub(seller.goods.len()) else {
            break;
        };
        room = left;
        entries.push(seller.whole());
    }
    entries
}

/// What a search looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Search {
    text: String,
    is_whole: bool,
}

impl Search {
    /// For items named `text`, or with `text` in the name.
    pub(super) fn new(text: &str, is_whole: bool) -> Self {
        Self {
            text: text.to_lowercase(),
            is_whole,
        }
    }

    fn finds(&self, good: &MarketGood) -> bool {
        if self.is_whole {
            good.name == self.text
        } else {
            good.name.contains(&self.text)
        }
    }
}

/// The entries of `sellers` with the lines `search` finds alone, as far as they fit.
pub(super) fn search(sellers: &[Arc<MarketSeller>], search: &Search) -> Vec<Value> {
    let mut room = LINES_MAX;
    let mut entries = Vec::new();
    for seller in sellers {
        let found: Vec<_> = seller
            .goods
            .iter()
            .filter(|good| search.finds(good))
            .take(room)
            .collect();
        if found.is_empty() {
            continue;
        }
        room = room.saturating_sub(found.len());
        entries.push(seller.entry(found.into_iter()));
        if room == 0 {
            break;
        }
    }
    entries
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "test code")]
mod tests {
    use super::*;
    use ro_protocol::enums::{ERuinLimitedSlotType, ERuinType};
    use ro_protocol::structs::ItemRuinSlot;

    fn slot(slot_type: ERuinType) -> RuinSlotDetails {
        RuinSlotDetails {
            is_slot_empty: false,
            is_slot_open: true,
            slot_type,
            slot_value: 4,
            limited_slot: ERuinLimitedSlotType::LeftEarring,
            ruin_flag: ERuinFlagType::Expirated,
            ruin_expiration_time: 9,
        }
    }

    fn good(name: &str, listing: i64) -> MarketGood {
        let item = InventorySlotInfo {
            item_num: 41,
            amount: 6,
            slot_number: 0,
            duration: 100,
            remaining_rental_time: 0,
            expiration_time: 0,
            ruin: ItemRuinSlot {
                slot1: slot(ERuinType::Hpbonus),
                slot2: slot(ERuinType::Lock),
                slot3: slot(ERuinType::Lock),
                slot4: slot(ERuinType::Lock),
            },
            serial_num: listing,
            b_flag: 1,
        };
        MarketGood::new(name, 3, item)
    }

    fn seller(character: i64, goods: Vec<MarketGood>) -> Arc<MarketSeller> {
        let place = (7001, [10, -20, 30]);
        Arc::new(MarketSeller::new(
            character,
            "Seller".to_owned(),
            place,
            1_000,
            goods,
        ))
    }

    fn info(entry: &Value) -> Value {
        serde_json::from_str(entry["MerchantInfo"].as_str().unwrap()).unwrap()
    }

    fn names(entry: &Value) -> Vec<&str> {
        let mut names: Vec<_> = entry
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        names
    }

    /// Every key there is: no account, no session, no address, and the number of the order in place of the
    /// item's.
    #[test]
    fn hidden_data_is_not_in_the_reply() {
        let entries = list(&[seller(77, vec![good("Elixir", 1 << 60)])], None);
        assert_eq!(
            names(&entries[0]),
            ["MerchantInfo", "PlayerID", "UnixTime", "ZoneID"]
        );
        let info = info(&entries[0]);
        assert_eq!(
            names(&info),
            [
                "fPlayerName",
                "ownerPlayerId",
                "pazarItemler",
                "spawnLocation"
            ]
        );
        let line = &info["pazarItemler"][0];
        assert_eq!(names(line), ["items", "price"]);
        assert_eq!(line["price"], "3");
        let item = &line["items"];
        assert_eq!(
            names(item),
            [
                "amount",
                "bFlag",
                "duration",
                "expirationTime",
                "itemNum",
                "remainingRentalTime",
                "ruin",
                "serialNum",
                "slotNumber"
            ]
        );
        // As text: a number of JSON would lose its last digits in the client.
        assert_eq!(item["serialNum"], (1i64 << 60).to_string());
        assert_eq!(
            item["ruin"]["slot1"],
            json!({
                "isSlotEmpty": false,
                "isSlotOpen": true,
                "slotType": "HPBONUS",
                "slotValue": 4,
                "limitedSlot": "LeftEarring",
                "ruinFlag": "Expirated",
                "ruinExpirationTime": 9,
            })
        );
    }

    /// The JSON type of every value is the official server's (the auction socket logs of 2026-12-06 and 2026-12-10,
    /// four files with entries): `itemNum` and the other counts are numbers, not numeric texts as the BP read of
    /// 2026-12-31 supposes (`docs/phase-11/sweep-r1-r8-client-expected-shapes.md` R1, caveat); the price and the
    /// serial number are texts.
    #[test]
    fn the_json_types_are_the_official_servers() {
        let entries = list(&[seller(77, vec![good("Elixir", 5)])], None);
        let entry = &entries[0];
        for key in ["PlayerID", "ZoneID", "UnixTime"] {
            assert!(entry[key].is_i64(), "{key}");
        }
        assert!(entry["MerchantInfo"].is_string());
        let info = info(entry);
        assert!(info["ownerPlayerId"].is_i64());
        assert!(info["fPlayerName"].is_string());
        for axis in ["x", "y", "z"] {
            assert!(
                info["spawnLocation"]["translation"][axis].is_i64(),
                "{axis}"
            );
        }
        let line = &info["pazarItemler"][0];
        assert!(line["price"].is_string());
        let item = &line["items"];
        for key in [
            "itemNum",
            "amount",
            "slotNumber",
            "duration",
            "remainingRentalTime",
            "expirationTime",
            "bFlag",
        ] {
            assert!(item[key].is_i64(), "{key}");
        }
        assert!(item["serialNum"].is_string());
        let rune = &item["ruin"]["slot4"];
        for key in ["slotValue", "ruinExpirationTime"] {
            assert!(rune[key].is_i64(), "{key}");
        }
        for key in ["isSlotEmpty", "isSlotOpen"] {
            assert!(rune[key].is_boolean(), "{key}");
        }
        for key in ["slotType", "limitedSlot", "ruinFlag"] {
            assert!(rune[key].is_string(), "{key}");
        }
    }

    /// The client compares with its own names of `ERuinType`, which are these in capitals.
    #[test]
    fn the_words_of_a_rune_are_the_clients() {
        let word = |kind: ERuinType| rune(&slot(kind))["slotType"].clone();
        for (number, name) in [
            (0_u8, "LOCK"),
            (1, "UNLOCK"),
            (9, "MPSTAT"),
            (22, "ATTACKBONUSBYPRIEST"),
            (39, "BOOSTCRITICALDAMAGE"),
            (43, "RUINTYPEMAX"),
        ] {
            assert_eq!(word(ERuinType::try_from(number).unwrap()), name);
        }
    }

    #[test]
    fn a_search_finds_lines_and_not_sellers() {
        let sellers = [
            seller(1, vec![good("Great Elixir", 1), good("Sword", 2)]),
            seller(2, vec![good("Sword", 3)]),
            seller(3, vec![good("elixir", 4)]),
        ];
        let found = |text, is_whole| -> Vec<(i64, usize)> {
            let entries = search(&sellers, &Search::new(text, is_whole));
            let read = |entry: &Value| {
                let lines = info(entry)["pazarItemler"].as_array().unwrap().len();
                (entry["PlayerID"].as_i64().unwrap(), lines)
            };
            entries.iter().map(read).collect()
        };
        assert_eq!(found("ELIXIR", false), [(1, 1), (3, 1)]);
        assert_eq!(found("Elixir", true), [(3, 1)]);
        assert!(found("shield", false).is_empty());
        assert_eq!(list(&sellers, Some(2)).len(), 1);
        assert!(list(&sellers, Some(9)).is_empty());
    }

    /// The newest that fit; the client is never sent more than it shows.
    #[test]
    fn ten_thousand_listings_reply_in_pages_or_within_budget() {
        let lines = || (0..8).map(|n| good("Elixir", n)).collect();
        let sellers: Vec<_> = (0..1_250).map(|n| seller(n, lines())).collect();
        let entries = list(&sellers, None);
        assert_eq!(entries.len(), LINES_MAX / 8);
        assert_eq!(entries[0]["PlayerID"], 0);
        let bytes: usize = entries.iter().map(|entry| entry.to_string().len()).sum();
        assert!(bytes < 300_000, "{bytes}");
        let found = search(&sellers, &Search::new("elixir", false));
        assert_eq!(found.len(), LINES_MAX / 8);
    }
}
