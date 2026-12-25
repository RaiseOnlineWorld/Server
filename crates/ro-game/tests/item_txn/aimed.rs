//! A received item the client aimed at a slot of its bag: `TargetSlot` of a Clan Bank withdrawal (Phase 6
//! Task 12c). It goes there when the slot is free, or onto the stack there when that takes it whole; anywhere
//! else it finds a place as an item without a slot does, and an aim that does not fit is no refusal.

use ro_protocol::enums::ServerEconomyReason;

use super::*;

/// `receive` out of a Clan Bank.
fn withdrawn(receive: Receive) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: vec![receive],
        give: Vec::new(),
        gold_delta: 0,
        reason: EconomyReason::Server(ServerEconomyReason::ClanBankWithdrawal),
        counterpart: Counterpart::Clan(None),
    })
}

fn received(bag: &mut Inventory, content: &Content, receive: Receive) {
    let txn = planned(bag, 0, content, withdrawn(receive));
    bag.apply(&txn, &content.items).unwrap();
}

fn at(bag: &Inventory, index: u16) -> Option<(i64, u32)> {
    bag.get(inv(index)).map(|item| (item.serial.0, item.amount))
}

#[test]
fn an_aimed_item_takes_the_free_slot_it_names() {
    let content = content();
    let mut bag = inventory(&[(0, potions(1, 30))], &content);
    // A part does not join the stack of its kind: it becomes a stack of its own where the client wants it.
    received(&mut bag, &content, Receive::NewAt(new_potions(5), inv(7)));
    assert_eq!(at(&bag, 0), Some((1, 30)));
    assert_eq!(at(&bag, 7), Some((FIRST_DRAFT, 5)));
    // A whole item keeps its serial.
    received(&mut bag, &content, Receive::ExistingAt(sword(9), inv(4)));
    assert_eq!(at(&bag, 4), Some((9, 1)));
    assert_eq!(at(&bag, 1), None, "vacuum guard: not the first free slot");
}

#[test]
fn an_aimed_part_joins_the_stack_in_its_slot() {
    let content = content();
    let mut bag = inventory(&[(0, potions(1, 30)), (3, potions(2, 20))], &content);
    received(&mut bag, &content, Receive::NewAt(new_potions(5), inv(3)));
    assert_eq!((at(&bag, 0), at(&bag, 3)), (Some((1, 30)), Some((2, 25))));
    // An item that keeps its serial never joins a stack: the first free slot takes it.
    received(
        &mut bag,
        &content,
        Receive::ExistingAt(potions(8, 5), inv(3)),
    );
    assert_eq!(at(&bag, 3), Some((2, 25)));
    assert_eq!(at(&bag, 1), Some((8, 5)));
}

#[test]
fn an_aim_that_does_not_fit_is_no_refusal() {
    let content = content();
    let mut bag = inventory(&[(0, potions(1, 30)), (1, sword(3))], &content);
    // Another item lies there: a single item takes the first free slot, pieces join their like.
    received(&mut bag, &content, Receive::NewAt(new_sword(), inv(1)));
    assert_eq!(at(&bag, 2), Some((FIRST_DRAFT, 1)));
    received(&mut bag, &content, Receive::NewAt(new_potions(5), inv(1)));
    assert_eq!(at(&bag, 0), Some((1, 35)));
    // A slot outside the bag is no aim.
    let bank = SlotRef::new(Container::Bank, 0).unwrap();
    received(&mut bag, &content, Receive::ExistingAt(sword(9), bank));
    assert_eq!(bag.get(bank), None);
    assert_eq!(at(&bag, 3), Some((9, 1)));
}
