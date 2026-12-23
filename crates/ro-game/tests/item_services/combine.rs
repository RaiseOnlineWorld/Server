//! `ServerChangeItem_v2`: the items of a recipe become another one, by chance.

use ro_game::item::{ItemInstance, SlotRef};
use ro_protocol::enums::ItemFlag;
use ro_protocol::rpcs::modular_player_character_c as pawn;

use crate::{
    ANKLET, CERTAIN, CERTAIN_THREE, NEVER, NEVER_KEPT, ORB, PURE_ANKLET, Services, flagged, held,
    inv, rows, services,
};

fn request(recipe: i32, slots: &[i32]) -> pawn::ServerChangeItemV2Params {
    pawn::ServerChangeItemV2Params {
        item_slot_list: Some(slots.to_vec()),
        changer_index: Some(recipe),
        bonus_item_slot: Some(-1),
        is_bonus: false,
    }
}

fn bound_anklet() -> ItemInstance {
    ItemInstance {
        duration: 3,
        ..flagged(held(1, ANKLET, 1), ItemFlag::ItemFlagBound)
    }
}

/// A certain recipe: the pieces are used up, the new item gets its kind's duration and the binding.
// covers: rpc:ModularPlayerCharacter_C.ServerChangeItem_v2
#[tokio::test]
async fn the_items_of_a_recipe_become_the_new_one() {
    let mut s = services().await;
    s.set_items(&[(inv(2), bound_anklet()), (inv(5), held(2, ORB, 3))]);
    let mark = s.mark();
    s.pawn_rpc(&request(CERTAIN, &[2, 5]));
    assert_eq!(s.item(inv(2)), Some(bound_anklet()), "before the commit");
    let record = s.answer(Ok(()));
    // EGiveItemType::ChangeItemModule 25, DeleteOperationItemExchange 13; no gold.
    assert_eq!(
        rows(&record),
        (
            vec![(ANKLET.0, -1, 13), (ORB.0, -1, 13), (PURE_ANKLET.0, 1, 25)],
            vec![]
        )
    );
    let items: Vec<(SlotRef, i32, u32)> = s
        .items()
        .iter()
        .map(|(at, item)| (*at, item.item.0, item.amount))
        .collect();
    assert_eq!(items, [(inv(0), PURE_ANKLET.0, 1), (inv(5), ORB.0, 2)]);
    let new = s.item(inv(0)).unwrap();
    assert_eq!((new.duration, new.flag), (500, ItemFlag::ItemFlagBound));
    let (slots, gold) = s.told(mark);
    assert_eq!(slots, [(0, PURE_ANKLET.0, 5), (5, ORB.0, 0)]);
    assert_eq!(gold, 0);
    let emptied = s.pawn_calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark);
    assert_eq!(emptied.len(), 1, "the emptied slot 2 is told on its own");
    let lines = s.lines().await;
    assert!(matches!(&lines[..], [(text, true)] if text.contains("combined")));
}

/// A failure uses everything up, but the item the recipe keeps is not touched.
#[tokio::test]
async fn a_failure_uses_the_pieces_up_and_keeps_the_named_item() {
    let mut s = services().await;
    s.set_items(&[(inv(2), bound_anklet()), (inv(5), held(2, ORB, 1))]);
    s.pawn_rpc(&request(NEVER_KEPT, &[2, 5]));
    let record = s.answer(Ok(()));
    assert_eq!(rows(&record), (vec![(ORB.0, -1, 13)], vec![]));
    assert_eq!(s.items(), [(inv(2), bound_anklet())], "the same object");
    let lines = s.lines().await;
    assert!(matches!(&lines[..], [(text, false)] if text.contains("failed")));

    let mut items: Vec<_> = (0..3)
        .map(|i| (inv(i), held(i64::from(i) + 1, ANKLET, 1)))
        .collect();
    items.push((inv(3), held(9, ORB, 2)));
    s.set_items(&items);
    s.rest();
    s.pawn_rpc(&request(NEVER, &[0, 1, 2, 3]));
    let record = s.answer(Ok(()));
    assert_eq!(rows(&record).0.len(), 4);
    assert_eq!(s.items(), [(inv(3), held(9, ORB, 1))]);
}

/// What the window would not send, and what the server does not take. Nothing is rolled or used.
#[tokio::test]
async fn anything_but_the_recipes_own_items_is_refused() {
    let plain = held(1, ANKLET, 1);
    let protected = flagged(plain, ItemFlag::ItemFlagSealedBound);
    let rented = flagged(plain, ItemFlag::ItemFlagRented);
    let mut hired = plain;
    hired.remaining_rental_time = 5;
    let mut timed = plain;
    timed.expires_at = Some(jiff::Timestamp::MAX);
    let forbidden = |flag| flagged(plain, flag);
    let mut marked = plain;
    marked.is_test_shop_item = true;
    let bonus = pawn::ServerChangeItemV2Params {
        is_bonus: true,
        ..request(CERTAIN, &[0, 1])
    };
    let good = || request(CERTAIN, &[0, 1]);
    for (what, anklet, asked, word) in [
        ("no such recipe", plain, request(77, &[0, 1]), "mismatched"),
        (
            "a piece missing",
            plain,
            request(CERTAIN, &[0]),
            "mismatched",
        ),
        (
            "a piece more",
            plain,
            request(CERTAIN, &[0, 1, 1]),
            "mismatched",
        ),
        (
            "the wrong item",
            plain,
            request(CERTAIN, &[0, 2]),
            "mismatched",
        ),
        (
            "one slot twice",
            plain,
            request(CERTAIN, &[0, 0]),
            "mismatched",
        ),
        (
            "more pieces than the slot holds",
            plain,
            request(NEVER, &[0, 0, 0, 1]),
            "mismatched",
        ),
        (
            "a slot outside",
            plain,
            request(CERTAIN, &[0, 32]),
            "mismatched",
        ),
        (
            "a negative slot",
            plain,
            request(CERTAIN, &[-1, 1]),
            "mismatched",
        ),
        (
            "an empty slot",
            plain,
            request(CERTAIN, &[0, 9]),
            "mismatched",
        ),
        ("no items", plain, request(CERTAIN, &[]), "mismatched"),
        ("a bonus", plain, bonus, "mismatched"),
        ("protected", protected, good(), "protected"),
        ("rented", rented, good(), "cannot be combined"),
        ("with rental time", hired, good(), "cannot be combined"),
        ("timed", timed, good(), "cannot be combined"),
        ("test shop", marked, good(), "cannot be combined"),
        (
            "duplicate",
            forbidden(ItemFlag::ItemFlagDuplicate),
            good(),
            "cannot be combined",
        ),
        (
            "sealed",
            forbidden(ItemFlag::ItemFlagSealed),
            good(),
            "cannot be combined",
        ),
        (
            "locked",
            forbidden(ItemFlag::ItemFlagLockall),
            good(),
            "cannot be combined",
        ),
        (
            "in another process",
            forbidden(ItemFlag::ItemFlagWaitingprocess),
            good(),
            "cannot be combined",
        ),
    ] {
        let mut s: Services = services().await;
        let items = [
            (inv(0), anklet),
            (inv(1), held(2, ORB, 5)),
            (inv(2), held(3, crate::RED, 1)),
        ];
        s.set_items(&items);
        s.pawn_rpc(&asked);
        s.no_job();
        assert_eq!(s.items(), items, "{what}");
        let lines = s.lines().await;
        assert!(
            matches!(&lines[..], [(text, false)] if text.contains(word)),
            "{what}: {lines:?}"
        );
    }
}

/// K197 (2) in the combine: the strictest binding of everything that is used up passes to the new item,
/// in whatever order the client names the slots, a stack included.
#[tokio::test]
async fn the_strictest_binding_of_everything_used_passes_on() {
    use ItemFlag as F;
    let none = F::ItemFlagNone;
    let cases = [
        // The flags of three anklets and the orb, and what the new item gets.
        ([none, none, none, none], none),
        (
            [
                F::ItemFlagNotRuneable,
                F::ItemFlagSoulbound,
                F::ItemFlagSoulbound,
                none,
            ],
            F::ItemFlagSoulbound,
        ),
        (
            [F::ItemFlagSoulboundlock, F::ItemFlagSoulbound, none, none],
            F::ItemFlagSoulbound,
        ),
        (
            [F::ItemFlagNotTrademerchant, F::ItemFlagBound, none, none],
            F::ItemFlagBound,
        ),
        (
            [F::ItemFlagNotRuneable, F::ItemFlagNotTrade, none, none],
            F::ItemFlagNotTrade,
        ),
        // The stack alone is bound.
        (
            [none, none, none, F::ItemFlagSoulbound],
            F::ItemFlagSoulbound,
        ),
        (
            [F::ItemFlagNotRuneable, none, none, F::ItemFlagSoulbound],
            F::ItemFlagSoulbound,
        ),
    ];
    let mut combined = 0;
    for (flags, expected) in cases {
        let items: Vec<_> = [(ANKLET, 1), (ANKLET, 1), (ANKLET, 1), (ORB, 2)]
            .into_iter()
            .zip(flags)
            .zip(1u16..)
            .map(|(((item, amount), flag), n)| {
                (inv(n), flagged(held(i64::from(n), item, amount), flag))
            })
            .collect();
        for slots in [
            [1, 2, 3, 4],
            [1, 3, 2, 4],
            [2, 1, 3, 4],
            [2, 3, 1, 4],
            [3, 1, 2, 4],
            [3, 2, 1, 4],
            [4, 3, 2, 1],
        ] {
            let mut s = services().await;
            s.set_items(&items);
            s.pawn_rpc(&request(CERTAIN_THREE, &slots));
            s.answer(Ok(()));
            let new = s.item(inv(0)).unwrap();
            assert_eq!(
                (new.item, new.flag),
                (PURE_ANKLET, expected),
                "{flags:?} in the order {slots:?}"
            );
            combined += 1;
        }
    }
    assert_eq!(combined, 49, "vacuum guard");
}

/// The roll cannot be read before the commit: whatever the outcome, the same slots are locked and the
/// same weight is reserved.
#[tokio::test]
async fn the_locks_do_not_tell_the_outcome() {
    let mut seen = Vec::new();
    for recipe in [CERTAIN, NEVER_KEPT] {
        let mut s = services().await;
        s.set_items(&[(inv(2), bound_anklet()), (inv(5), held(2, ORB, 3))]);
        s.pawn_rpc(&request(recipe, &[2, 5]));
        let inventory = &s.player().inventory;
        let locked: Vec<u16> = (0..28).filter(|i| inventory.is_locked(inv(*i))).collect();
        seen.push((locked, inventory.reserve()));
        // The kept item is free again when the failure is told.
        s.answer(Ok(()));
        let free = (0..28).all(|i| !s.player().inventory.is_locked(inv(i)));
        assert!(free, "recipe {recipe}");
    }
    assert_eq!(seen[0], seen[1], "the success and the failure");
    assert_eq!(seen[0].0, [0, 2, 5], "vacuum guard: the slots are locked");
    assert!(
        seen[0].1.weight_in > 0,
        "vacuum guard: a weight is reserved"
    );
}
