//! K351: the numbers of the clans and of the market are `content.mechanic_setting` keys (migration
//! `content/0900`), read at start into `ClanRules` and `MarketRules`; their defaults are the values the code
//! held until then.

use jiff::SignedDuration;
use ro_content::test_support::ContentBuilder;
use ro_content::{ClanCostVersion, MechanicKey, MechanicSettings};
use ro_db::market::ListingKind;
use ro_game::premium::Premiums;
use ro_game::social::clan::ClanRules;
use ro_game::social::market::MarketRules;
use ro_util::{ClientBuild, ZoneId};

fn mechanics(changes: &[(MechanicKey, &str)]) -> MechanicSettings {
    let mut builder = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap());
    for (key, value) in changes {
        builder = builder.mechanic(*key, value);
    }
    builder.build().unwrap().mechanics
}

#[test]
fn the_seeded_settings_give_the_rules_the_code_had() {
    let seeded = mechanics(&[]);
    assert_eq!(ClanRules::from_mechanics(&seeded), ClanRules::default());
    assert_eq!(MarketRules::from_mechanics(&seeded), MarketRules::default());
}

#[test]
fn the_clan_rules_follow_their_settings() {
    let rules = ClanRules::from_mechanics(&mechanics(&[
        (MechanicKey::ClanBuildingCostVersion, "2"),
        (MechanicKey::ClanPremiumCash, "12000"),
        (MechanicKey::ClanPremiumHours, "48"),
        (MechanicKey::ClanPremiumExperiencePercent, "25"),
        (MechanicKey::ClanPremiumGoldPercent, "7"),
        (MechanicKey::ClanPremiumBattlePoints, "9"),
        (MechanicKey::ClanRefundPercent, "40"),
        (MechanicKey::ClanBankGrade, "2"),
        (MechanicKey::ClanBankSlots, "128"),
    ]));
    assert_eq!(rules.cost_version, ClanCostVersion::Galantis);
    assert_eq!(rules.premium.cash, 12_000);
    assert_eq!(rules.premium.time, SignedDuration::from_hours(48));
    assert_eq!(rules.premium.experience_percent, 25);
    assert_eq!(rules.premium.gold_percent, 7);
    assert_eq!(rules.premium.battle_points, 9);
    assert_eq!(rules.refund_percent, 40);
    assert_eq!(rules.bank.grade, 2);
    assert_eq!(rules.bank.slots, 128);
    // What K351 does not name stays as it was.
    let default = ClanRules::default();
    assert_eq!(rules.create_cost, default.create_cost);
    assert_eq!(rules.bank.session, default.bank.session);
}

#[test]
fn the_market_rules_follow_their_settings() {
    let rules = MarketRules::from_mechanics(&mechanics(&[
        (MechanicKey::MarketTaxPercent, "4"),
        (MechanicKey::MarketMerchantTaxPercent, "1"),
        (MechanicKey::MarketTotalMax, "1000000"),
        (MechanicKey::MarketSellerLevelMin, "35"),
        (MechanicKey::MarketOrderHours, "12"),
        (MechanicKey::MarketOrderLongHours, "36"),
        (MechanicKey::MarketZone, "7100"),
        (MechanicKey::MarketClosedChannel, "3"),
        (MechanicKey::MarketSalesLimitNone, "5"),
        (MechanicKey::MarketBuyLimitNone, "2"),
    ]));
    assert_eq!((rules.percent(false), rules.percent(true)), (4, 1));
    assert_eq!(rules.total_max, 1_000_000);
    assert_eq!(rules.seller_level_min, 35);
    assert!(rules.trades_here(ZoneId(7100), 1));
    assert!(!rules.trades_here(ZoneId(7100), 3));
    assert!(!rules.trades_here(ZoneId(7000), 1));
    // A player without a premium: the limits and the hours of the settings.
    let none = Premiums::default();
    let sale = rules.order_terms(&none, ListingKind::Sale, 0);
    assert_eq!(sale.open_limit, 5);
    assert_eq!(sale.lasts, SignedDuration::from_hours(12));
    assert_eq!(
        rules
            .order_terms(&none, ListingKind::BuyOrder, 0)
            .open_limit,
        2
    );
}

#[test]
fn the_default_market_trades_in_dorion_but_not_on_channel_10() {
    let rules = MarketRules::default();
    assert!(rules.trades_here(ZoneId(7000), 1));
    assert!(!rules.trades_here(ZoneId(7000), 10));
    assert!(!rules.trades_here(ZoneId(3000), 1));
    assert_eq!(rules.seller_level_min, 40);
}

/// P9-442: the month of the action points is built on the game day and the server's zone, and its first day
/// is the setting `SeasonResetDayOfMonth`.
#[test]
fn the_month_of_points_follows_the_game_day_the_zone_and_its_setting() {
    use jiff::civil::date;
    use ro_game::player::points::PointCalendar;
    use ro_game::server_zone::ServerZone;
    let seeded = mechanics(&[]);
    let turkish = PointCalendar::from_mechanics(&seeded, ServerZone::default());
    assert_eq!(turkish, PointCalendar::default());
    // An hour after the daily reset of 31 January (19:00 UTC, 22:00 Turkish time): still January's month.
    let at: jiff::Timestamp = "2026-01-31T20:00:00Z".parse().unwrap();
    let january = turkish.period(at).unwrap();
    assert_eq!(
        (january.day, january.starts),
        (date(2026, 1, 31), date(2026, 1, 1))
    );
    // Five hours ahead of UTC the same game day starts on 1 February, local time: February's month.
    let east = PointCalendar::from_mechanics(&seeded, ServerZone::from_hours(5).unwrap());
    let february = east.period(at).unwrap();
    assert_eq!(
        (february.day, february.starts),
        (date(2026, 2, 1), date(2026, 2, 1))
    );
    // A month that starts on the 15th.
    let mid = mechanics(&[(MechanicKey::SeasonResetDayOfMonth, "15")]);
    let mid = PointCalendar::from_mechanics(&mid, ServerZone::default());
    let period = mid.period(at).unwrap();
    assert_eq!(
        (period.starts, period.ends),
        (date(2026, 1, 15), date(2026, 2, 15))
    );
}
