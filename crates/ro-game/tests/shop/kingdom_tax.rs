//! The kingdom's tax through an instance (WP-2.2, K412 (7); review lens-tests-3): the instance reads its nation's tax
//! from the board the ranking service sends, the NPC purchase pays it on top of the price, and once the purchase
//! commits the instance reports it, so that the treasury fills.

use ro_db::{EconomyLogEntry, ReasonCode};
use ro_game::event::message::EventInput;
use ro_game::world::ranking::RankingPeriodId;
use ro_game::world::ranking::kingdom::{KingdomBoard, KingdomView, TaxRate};
use ro_game::world::ranking::message::{RankingInput, RankingReport, RankingReporter};
use ro_protocol::enums::ServerEconomyReason;
use tokio::sync::mpsc;

use super::*;

/// The king's tax of Lunaskar (the viewer's Karus), percent.
const TAX_PERCENT: u8 = 3;
/// Three potions at 200 gold.
const PRICE: i64 = 600;
/// 3 % of it.
const TAX: i64 = 18;

/// The viewer's instance hears the ranking service, and the board with Lunaskar's tax.
fn told_the_tax(s: &mut Shop) -> mpsc::UnboundedReceiver<RankingReport> {
    let (reports, heard) = RankingReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Ranking(
        RankingInput::Connect {
            reports,
            season: RankingPeriodId(1),
        },
    )));
    let board = KingdomBoard {
        lunaskar: KingdomView {
            tax: TaxRate::new(TAX_PERCENT).unwrap(),
            events: Vec::new(),
        },
        protean: KingdomView::default(),
    };
    s.h.input(InstanceInput::Event(EventInput::Ranking(
        RankingInput::Kingdoms(Arc::new(board)),
    )));
    heard
}

/// The kingdom taxes the instance reported.
fn taxes(heard: &mut mpsc::UnboundedReceiver<RankingReport>) -> Vec<(ro_content::Nation, i64)> {
    std::iter::from_fn(|| heard.try_recv().ok())
        .filter_map(|report| match report {
            RankingReport::KingdomTax { nation, tax } => Some((nation, tax.0)),
            _ => None,
        })
        .collect()
}

/// In Hagard Castle the Karus buyer pays Lunaskar's 3 % on top of the price; the gold row of the tax is booked apart
/// as `KingdomTax`; after the commit exactly one report of it reaches the ranking service.
#[tokio::test]
async fn a_purchase_in_hagard_pays_the_kings_tax_and_reports_it() {
    let mut s = shop_in(zone_join::HAGARD).await;
    assert_eq!(s.player().nation, ro_content::Nation::Karus);
    let mut heard = told_the_tax(&mut s);
    s.buy(&[(POTION, 3)]);
    let job = s.next_job();
    assert_eq!(
        job.record.gold.map(|g| g.delta.get()),
        Some(-(PRICE + TAX)),
        "the price and the tax"
    );
    let tax_row = EconomyLogEntry::Gold {
        delta: std::num::NonZeroI64::new(-TAX).unwrap(),
        reason: ReasonCode::new(u16::from(ServerEconomyReason::KingdomTax)).unwrap(),
    };
    assert!(
        job.record.log.contains(&tax_row),
        "the tax's own row: {:?}",
        job.record.log
    );
    assert_eq!(taxes(&mut heard), [], "nothing before the commit");
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 1000 - PRICE - TAX);
    assert_eq!(s.state(), [(0, POTION.0, 3)]);
    assert_eq!(taxes(&mut heard), [(ro_content::Nation::Karus, TAX)]);
}

/// Vacuum guards: a purchase the database refused reports nothing, and in Dorion (no kingdom's zone) the same board
/// taxes nothing.
#[tokio::test]
async fn a_refused_purchase_or_an_untaxed_zone_reports_no_tax() {
    let mut s = shop_in(zone_join::HAGARD).await;
    let mut heard = told_the_tax(&mut s);
    s.buy(&[(POTION, 3)]);
    let job = s.next_job();
    assert_eq!(
        job.record.gold.map(|g| g.delta.get()),
        Some(-(PRICE + TAX)),
        "vacuum guard: taxed"
    );
    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 1000);
    assert_eq!(taxes(&mut heard), []);

    let mut s = shop().await;
    let mut heard = told_the_tax(&mut s);
    s.buy(&[(POTION, 3)]);
    let job = s.next_job();
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-PRICE));
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 1000 - PRICE);
    assert_eq!(taxes(&mut heard), []);
}
