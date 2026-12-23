#![allow(clippy::unwrap_used, reason = "test code")]

use ro_content::{CashShopItem, CashShopLimits, CashShopProduct, CashShopProductId};
use ro_protocol::enums::{CashShopCategory, CashShopCurrency, ClassType, ECharacterGender};
use ro_util::ItemId;

use super::*;

fn product() -> CashShopProduct {
    CashShopProduct {
        id: CashShopProductId(54),
        name: "Kitty".to_owned(),
        description: String::new(),
        price: 500,
        currency: CashShopCurrency::RiseCash,
        old_price: None,
        stock: None,
        limits: CashShopLimits::default(),
        is_on_sale: true,
        is_giftable: true,
        sort_order: 0,
        categories: vec![(CashShopCategory::Costumes, 0)],
        images: Vec::new(),
        items: vec![CashShopItem {
            item: ItemId(900_000_001),
            count: 1,
            use_count: None,
            duration_hours: Some(720),
            bound_hours: 0,
            is_tradable: true,
            is_sellable: true,
            is_bankable: true,
        }],
        premiums: Vec::new(),
    }
}

/// The content of [`product`]: its item and the premium kinds.
fn content() -> Content {
    ro_content::test_support::ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .item(ro_content::Item {
            item_id: ItemId(900_000_001),
            extension_number: 0,
            name: String::new(),
            kind: 97,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 0,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 0,
            countable: 1,
        })
        .item_base(ro_content::ItemBase {
            item_base_id: ItemId(900_000_000),
            extension_number: 0,
        })
        .with_premiums()
        .build()
        .unwrap()
}

fn buyer() -> Buyer {
    Buyer {
        nation: Nation::Karus,
        class: Some(ClassType::ClassMage),
        gender: Some(ECharacterGender::Male),
        level: 60,
    }
}

#[test]
fn a_product_on_sale_with_stock_passes_the_sale_checks() {
    assert_eq!(check_sale(&product(), &content()), Ok(()));
    let limited = CashShopProduct {
        stock: Some(1),
        ..product()
    };
    assert_eq!(check_sale(&limited, &content()), Ok(()));
}

#[test]
fn the_sale_checks_refuse_in_their_order() {
    let off = CashShopProduct {
        is_on_sale: false,
        stock: Some(0),
        ..product()
    };
    assert_eq!(
        check_sale(&off, &content()),
        Err(PurchaseRefusal::NotOnSale)
    );
    let sold_out = CashShopProduct {
        stock: Some(0),
        ..product()
    };
    assert_eq!(
        check_sale(&sold_out, &content()),
        Err(PurchaseRefusal::SoldOut)
    );
    let empty = CashShopProduct {
        items: Vec::new(),
        ..product()
    };
    assert_eq!(
        check_sale(&empty, &content()),
        Err(PurchaseRefusal::NothingToDeliver)
    );
    // A product of premiums only is delivered without an item (K199 (1)).
    let premium_only = CashShopProduct {
        items: Vec::new(),
        premiums: vec![ro_content::CashShopPremium {
            kind: ro_content::PremiumKind(1),
            hours: 720,
        }],
        ..product()
    };
    assert_eq!(check_sale(&premium_only, &content()), Ok(()));
    // A premium kind the content does not have is no premium to sell (re-review R1-M-5).
    let mut unknown = premium_only;
    unknown.premiums[0].kind = ro_content::PremiumKind(250);
    assert_eq!(
        check_sale(&unknown, &content()),
        Err(PurchaseRefusal::BadProduct)
    );
}

#[test]
fn a_buyer_of_the_named_nation_class_gender_and_level_passes() {
    let limited = CashShopProduct {
        limits: CashShopLimits {
            nation: Some(Nation::Karus),
            class: Some(ClassType::ClassMage),
            gender: Some(ECharacterGender::Male),
            required_level: Some(60),
        },
        ..product()
    };
    assert_eq!(check_buyer(&buyer(), &limited), Ok(()));
    assert_eq!(check_buyer(&buyer(), &product()), Ok(()));
}

#[test]
fn each_limit_refuses_a_buyer_outside_it() {
    let with = |limits: CashShopLimits| CashShopProduct {
        limits,
        ..product()
    };
    let none = CashShopLimits::default();
    let cases = [
        (
            CashShopLimits {
                nation: Some(Nation::Elmorad),
                ..none
            },
            PurchaseRefusal::Nation,
        ),
        (
            CashShopLimits {
                class: Some(ClassType::ClassPriest),
                ..none
            },
            PurchaseRefusal::Class,
        ),
        (
            CashShopLimits {
                gender: Some(ECharacterGender::Female),
                ..none
            },
            PurchaseRefusal::Gender,
        ),
        (
            CashShopLimits {
                required_level: Some(61),
                ..none
            },
            PurchaseRefusal::Level,
        ),
    ];
    // Vacuum guard: every limit is tried.
    assert_eq!(cases.len(), 4);
    for (limits, refusal) in cases {
        assert_eq!(check_buyer(&buyer(), &with(limits)), Err(refusal));
    }
    // A buyer of no known class or gender does not pass a product that names one.
    let unknown = Buyer {
        class: None,
        gender: None,
        ..buyer()
    };
    let class_only = with(CashShopLimits {
        class: Some(ClassType::ClassMage),
        ..none
    });
    assert_eq!(
        check_buyer(&unknown, &class_only),
        Err(PurchaseRefusal::Class)
    );
}

#[test]
fn the_level_limit_is_inclusive() {
    let at = |level| Buyer { level, ..buyer() };
    let limited = CashShopProduct {
        limits: CashShopLimits {
            required_level: Some(60),
            ..CashShopLimits::default()
        },
        ..product()
    };
    assert_eq!(check_buyer(&at(60), &limited), Ok(()));
    assert_eq!(check_buyer(&at(59), &limited), Err(PurchaseRefusal::Level));
}

/// K212: the cart and a gift take products for Rise Cash only; a marked one is no gift.
#[test]
fn only_a_product_for_cash_goes_into_the_cart_or_is_given() {
    assert_eq!(check_cash_only(&product()), Ok(()));
    assert_eq!(check_giftable(&product()), Ok(()));
    let marked = CashShopProduct {
        is_giftable: false,
        ..product()
    };
    assert_eq!(check_cash_only(&marked), Ok(()));
    assert_eq!(check_giftable(&marked), Err(PurchaseRefusal::NotGiftable));
    for currency in [CashShopCurrency::ActionPoint, CashShopCurrency::Coin] {
        let other = CashShopProduct {
            currency,
            ..product()
        };
        assert_eq!(check_cash_only(&other), Err(PurchaseRefusal::WrongCurrency));
        assert_eq!(check_giftable(&other), Err(PurchaseRefusal::NotGiftable));
    }
}
