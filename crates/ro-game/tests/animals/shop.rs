//! A mount or pet bought in the web shop goes into the P list when its order is sent (K204 (4),
//! Phase 4 Task 28 fix round 1): the delivery is T13's registration entry, written with the order's
//! delivered mark, without an item in the bag.

use ro_content::{CashShopItem, CashShopLimits, CashShopProduct, CashShopProductId};
use ro_game::cash_shop::{PurchaseRefusal, ShopWrite, WaitingOrder, plan_delivery};
use ro_protocol::enums::{CashShopCategory, CashShopCurrency};
use ro_util::{Gold, ItemId, ItemSerial};

use crate::setup::{EMOTE_ITEM, MOUNT_ITEM, MOUNT_TWIN, now};

pub const PRODUCT: i32 = 60;
const ORDER: i64 = 7;
const SERIAL: ItemSerial = ItemSerial(4_242);

pub fn mount_product(item: i32) -> CashShopProduct {
    CashShopProduct {
        id: CashShopProductId(PRODUCT),
        name: "a mount".to_owned(),
        description: String::new(),
        price: 500,
        currency: CashShopCurrency::RiseCash,
        old_price: None,
        stock: None,
        limits: CashShopLimits::default(),
        is_on_sale: true,
        is_giftable: true,
        sort_order: 0,
        categories: vec![(CashShopCategory::Mounts, 0)],
        images: Vec::new(),
        items: vec![CashShopItem {
            item: ItemId(item),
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

fn with_product(item: i32) -> crate::harness::Types {
    use ro_content::PlayerClass;
    let content = crate::setup::content().cash_shop_product(mount_product(item));
    let mut w = crate::world::World::new(content, 1);
    let p = w.add_player(crate::harness::CASTER, 300.0);
    let mut t = crate::harness::Types { w, p };
    t.dress(p, PlayerClass::Paladin);
    t
}

fn order() -> WaitingOrder {
    WaitingOrder {
        order: ORDER,
        product: CashShopProductId(PRODUCT),
        reward: None,
    }
}

#[test]
fn a_sent_mount_order_registers_the_mount_without_an_item() {
    let t = with_product(MOUNT_ITEM);
    let player = &t.w.instance.player(t.p).unwrap().player;
    let now = now(&t);
    let txn = plan_delivery(
        player,
        order(),
        &t.w.content,
        Gold(2_100_000_000),
        now,
        Some(SERIAL),
    )
    .unwrap();
    assert!(txn.ops().is_empty(), "no item in the bag: {:?}", txn.ops());
    let entry = txn.animal().expect("a P list entry");
    assert_eq!((entry.serial, entry.item), (SERIAL, ItemId(MOUNT_ITEM)));
    assert_eq!(
        entry.expires_at,
        Some(now + jiff::SignedDuration::from_hours(720))
    );
    let Some(ShopWrite::Deliver(delivery)) = txn.shop_order() else {
        panic!("the order is delivered with it");
    };
    assert_eq!(
        (delivery.order, delivery.product),
        (ORDER, CashShopProductId(PRODUCT))
    );
}

/// K241: the 22 emotes of the shop are given for 720 hours each and go to the list like a mount.
#[test]
fn a_sent_emote_order_registers_the_emote_without_an_item() {
    let t = with_product(EMOTE_ITEM);
    let player = &t.w.instance.player(t.p).unwrap().player;
    let now = now(&t);
    let txn = plan_delivery(
        player,
        order(),
        &t.w.content,
        Gold(2_100_000_000),
        now,
        Some(SERIAL),
    )
    .unwrap();
    assert!(txn.ops().is_empty(), "no item in the bag: {:?}", txn.ops());
    let entry = txn.animal().expect("a list entry");
    assert_eq!((entry.serial, entry.item), (SERIAL, ItemId(EMOTE_ITEM)));
    assert_eq!(
        entry.expires_at,
        Some(now + jiff::SignedDuration::from_hours(720))
    );
}

#[test]
fn a_mount_the_character_has_is_not_delivered_twice() {
    let mut t = with_product(MOUNT_TWIN);
    // The caster registers its own MOUNT_ITEM first: MOUNT_TWIN summons the same skill.
    crate::setup::give(&mut t, 0, crate::setup::one(900, MOUNT_ITEM));
    crate::setup::register(&mut t, 0);
    let player = &t.w.instance.player(t.p).unwrap().player;
    let refused = plan_delivery(
        player,
        order(),
        &t.w.content,
        Gold(2_100_000_000),
        now(&t),
        Some(SERIAL),
    );
    assert_eq!(refused.err(), Some(PurchaseRefusal::AnimalOwned));
    // Without a drawn serial nothing is planned either.
    let t = with_product(MOUNT_ITEM);
    let player = &t.w.instance.player(t.p).unwrap().player;
    assert!(
        plan_delivery(
            player,
            order(),
            &t.w.content,
            Gold(2_100_000_000),
            now(&t),
            None
        )
        .is_err()
    );
}

/// Re-review R1-M-5: a product whose mount row cannot be delivered is refused at the purchase, not at
/// the send after the payment.
#[test]
fn a_product_whose_animal_row_cannot_be_delivered_is_not_sold() {
    use ro_game::cash_shop::plan_purchase;
    type Edit = fn(&mut CashShopProduct);
    let sold = |edit: Edit| {
        let mut product = mount_product(MOUNT_ITEM);
        product.currency = CashShopCurrency::ActionPoint;
        edit(&mut product);
        let content = crate::setup::content().cash_shop_product(product);
        let mut w = crate::world::World::new(content, 1);
        let p = w.add_player(crate::harness::CASTER, 300.0);
        w.instance.player_mut(p).unwrap().action_points = 1_000;
        let player = &w.instance.player(p).unwrap().player;
        plan_purchase(player, CashShopProductId(PRODUCT), &w.content).map(|_| ())
    };
    assert_eq!(sold(|_| ()), Ok(()), "vacuum guard: the good row is sold");
    let bad: [(&str, Edit); 3] = [
        ("two of a mount", |p| p.items[0].count = 2),
        ("two mounts", |p| p.items.push(p.items[0])),
        ("an item the content does not have", |p| {
            p.items[0].item = ItemId(1)
        }),
    ];
    for (name, edit) in bad {
        assert_eq!(sold(edit), Err(PurchaseRefusal::BadProduct), "{name}");
    }
}
