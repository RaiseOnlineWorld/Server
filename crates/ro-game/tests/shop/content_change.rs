//! New content while a shop is open and while a purchase waits for its commit (Phase 8 Task 22,
//! `instance/content.rs`).

use super::*;
use ro_content::ContentHandle;

/// The shop's content with the potion at `price` and `weight`.
fn potion_at(price: i64, weight: i32) -> Content {
    content_of(
        defs()
            .into_iter()
            .map(|mut d| {
                if d.item.item_id == POTION {
                    d.buy_price = Gold(price);
                    d.item.weight = weight;
                }
                d
            })
            .collect(),
    )
}

/// A shop whose instance follows the returned handle.
async fn followed() -> (Shop, ContentHandle) {
    let mut s = shop().await;
    let handle = ContentHandle::new(content());
    s.h.instance.follow_content(handle.clone());
    s.h.tick();
    s.set(&[], Gold(1000));
    s.h.tcp.drain().await;
    (s, handle)
}

/// Nothing is reserved by an open window: a purchase costs what the row says when its request arrives.
#[tokio::test]
async fn an_open_shop_sells_at_the_new_price_from_the_next_tick() {
    let (mut s, handle) = followed().await;
    s.buy(&[(POTION, 1)]);
    let job = s.next_job();
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-200));
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    handle.replace(potion_at(300, 2)).unwrap();
    // The request comes with the first tick after the change, which already counts with it.
    s.buy(&[(POTION, 1)]);
    let job = s.next_job();
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-300));
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 500);
    assert_eq!(s.state(), [(0, POTION.0, 2)]);
}

/// A plan holds its figures: whatever the rows say meanwhile, it is carried out as it was committed, once.
#[tokio::test]
async fn a_queued_purchase_keeps_the_price_it_was_planned_with() {
    let (mut s, handle) = followed().await;
    let mark = s.mark();
    s.buy(&[(POTION, 3)]);
    let job = s.next_job();
    handle.replace(potion_at(900, 5)).unwrap();
    s.h.tick();
    s.h.tick();
    assert_eq!((s.gold(), s.state().len()), (1000, 0), "it still waits");
    s.no_job();
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-600));
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 400);
    assert_eq!(s.state(), [(0, POTION.0, 3)]);
    assert_eq!(s.gold_changes(mark), [(1, 600, 400)]);
    assert_eq!(s.player().weight.carried, 15, "the new weight counts");
    s.no_job();
}

/// Who carries an edited item is told its new weight in the tick of the change.
#[tokio::test]
async fn the_carried_weight_follows_an_edited_item() {
    let (mut s, handle) = followed().await;
    s.set(&[(0, stack(1, POTION, 10))], Gold(1000));
    assert_eq!(s.player().weight.carried, 20);
    handle.replace(potion_at(200, 7)).unwrap();
    s.h.tick();
    assert_eq!(s.player().weight.carried, 70);
    let told: Vec<_> =
        s.h.tcp
            .drain()
            .await
            .into_iter()
            .filter(|msg| matches!(msg, ro_protocol::TcpMessage::ItemWeightUpdate(_)))
            .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    s.h.tick();
    assert!(
        s.h.tcp
            .drain()
            .await
            .iter()
            .all(|msg| !matches!(msg, ro_protocol::TcpMessage::ItemWeightUpdate(_))),
        "once"
    );
}
