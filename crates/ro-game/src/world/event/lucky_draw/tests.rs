use ro_content::lucky_draw::LuckyDrawId;
use ro_util::ItemId;

use super::*;
use crate::fair_draw::SEED_BYTES;

const KILL_COIN: ItemId = ItemId(508_210_007);
const CHEST: ItemId = ItemId(385_166_000);

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + second).unwrap()
}

fn number(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap()
}

fn player(id: i64) -> CharacterId {
    CharacterId(id)
}

/// 500,000 gold and 50 pieces a ticket (the captured draw), 5 tickets a player, 3 players, 3 prizes of
/// which the first holds gold too.
fn draw() -> LuckyDraw {
    let chest = PrizeLine {
        item: CHEST,
        count: number(1),
    };
    let gold = PrizeLine {
        item: COIN_ITEM,
        count: number(1_000),
    };
    LuckyDraw {
        id: LuckyDrawId(1),
        title: "Lucky Draw".to_owned(),
        schedule_number: Some(1),
        ticket_cooldown_seconds: 10,
        minimum_participants: 2,
        maximum_participants: 3,
        maximum_tickets_per_player: 5,
        duration_minutes: 60,
        is_enabled: true,
        price: TicketPrice {
            gold: 500_000,
            items: BTreeMap::from([(KILL_COIN, 50)]),
        },
        prizes: vec![vec![chest, gold], vec![chest], vec![chest]],
    }
}

fn round() -> LuckyRound {
    LuckyRound::open(Arc::new(draw()), at(3_600), &[])
}

fn stored(character: i64, tickets: u32) -> StoredTicket {
    StoredTicket {
        character: player(character),
        tickets: number(tickets),
        paid: draw().price.times(number(tickets)).unwrap(),
    }
}

/// Buys and pays; the row holds what the player had and the new tickets.
fn buy(round: &mut LuckyRound, character: i64, tickets: u32, second: i64) {
    let seat = round
        .hold(player(character), number(tickets), false, at(second))
        .unwrap();
    let total = round.tickets_of(player(character)) + seat.bought.get() + seat.free;
    round.confirm(seat.id, player(character), number(total));
}

/// The bytes 0 to 31, or 32 times one byte; the expected winners were calculated in Python.
fn counting_seed() -> DrawSeed {
    let mut bytes = [0; SEED_BYTES];
    for (byte, value) in bytes.iter_mut().zip(0_u8..) {
        *byte = value;
    }
    DrawSeed::from_bytes(bytes)
}

#[test]
fn a_seat_names_the_price_of_its_tickets() {
    let mut round = round();
    let seat = round.hold(player(1), number(3), false, at(0)).unwrap();
    assert_eq!(seat.price.gold, 1_500_000);
    assert_eq!(seat.price.items, BTreeMap::from([(KILL_COIN, 150)]));
    assert_eq!((seat.free, seat.until), (0, at(10)));
    assert_eq!(round.participants(), 0, "a held seat is no ticket yet");
}

#[test]
fn second_ticket_within_ten_seconds_is_refused() {
    let mut round = round();
    buy(&mut round, 1, 1, 0);
    assert_eq!(
        round.hold(player(1), number(1), false, at(9)),
        Err(JoinRefusal::Cooldown)
    );
    assert!(round.hold(player(1), number(1), false, at(10)).is_ok());
}

#[test]
fn a_second_request_while_the_first_is_paid_is_refused() {
    let mut round = round();
    round.hold(player(1), number(1), false, at(0)).unwrap();
    assert_eq!(
        round.hold(player(1), number(1), false, at(60)),
        Err(JoinRefusal::Pending)
    );
}

#[test]
fn ticket_limit_gives_5() {
    let mut round = round();
    buy(&mut round, 1, 4, 0);
    assert_eq!(
        round.hold(player(1), number(2), false, at(20)),
        Err(JoinRefusal::TicketLimit)
    );
    assert_eq!(u8::from(JoinRefusal::TicketLimit.code()), 5);
    buy(&mut round, 1, 1, 20);
    assert_eq!(round.tickets_of(player(1)), 5);
    assert_eq!(
        round.hold(player(1), number(u32::MAX), false, at(40)),
        Err(JoinRefusal::TicketLimit)
    );
}

#[test]
fn full_round_gives_6() {
    let mut round = round();
    buy(&mut round, 1, 1, 0);
    buy(&mut round, 2, 1, 0);
    let seat = round.hold(player(3), number(1), false, at(0)).unwrap();
    assert_eq!(
        round.hold(player(4), number(1), false, at(0)),
        Err(JoinRefusal::Full),
        "a held seat is taken"
    );
    assert_eq!(u8::from(JoinRefusal::Full.code()), 6);
    assert!(
        round.hold(player(1), number(1), false, at(20)).is_ok(),
        "who is in may buy more"
    );
    round.release(seat.id);
    assert!(round.hold(player(4), number(1), false, at(0)).is_ok());
}

#[test]
fn the_ticket_rule_gives_one_free_ticket() {
    let mut round = round();
    let seat = round.hold(player(1), number(2), true, at(0)).unwrap();
    assert_eq!((seat.bought.get(), seat.free), (2, 1));
    assert_eq!(seat.price.gold, 1_000_000, "the free ticket has no price");
    round.confirm(seat.id, player(1), number(3));
    let last = round.hold(player(1), number(2), true, at(20)).unwrap();
    assert_eq!(last.free, 0, "the limit of 5 holds for free tickets too");
}

#[test]
fn a_refused_payment_frees_the_seat_but_not_the_wait() {
    let mut round = round();
    let seat = round.hold(player(1), number(1), false, at(0)).unwrap();
    round.release(seat.id);
    assert_eq!(round.participants(), 0);
    assert_eq!(
        round.hold(player(1), number(1), false, at(5)),
        Err(JoinRefusal::Cooldown)
    );
}

#[test]
fn an_unanswered_payment_is_settled_by_the_database() {
    let mut round = round();
    let lost = round.hold(player(1), number(2), false, at(0)).unwrap();
    let refused = round.hold(player(2), number(1), false, at(0)).unwrap();
    assert!(round.overdue(at(9)).is_empty());
    assert_eq!(
        round.overdue(at(10)),
        [(lost.id, player(1)), (refused.id, player(2))]
    );
    round.settle(lost.id, Some(number(2)));
    round.settle(refused.id, None);
    assert!(round.overdue(at(60)).is_empty());
    assert_eq!(
        (round.tickets_of(player(1)), round.tickets_of(player(2))),
        (2, 0)
    );
}

/// The report of a commit may come after the seat was given up, twice, or in the wrong order.
#[test]
fn a_late_or_repeated_report_counts_once() {
    let mut round = round();
    let seat = round.hold(player(1), number(2), false, at(0)).unwrap();
    round.settle(seat.id, None);
    round.confirm(seat.id, player(1), number(4));
    round.confirm(seat.id, player(1), number(2));
    round.confirm(seat.id, player(1), number(4));
    assert_eq!(round.tickets_of(player(1)), 4);
    assert_eq!((round.participants(), round.total_tickets()), (1, 4));
}

#[test]
fn no_ticket_is_sold_at_or_after_the_end() {
    let mut round = round();
    assert!(!round.close(at(3_599), false));
    assert_eq!(
        round.hold(player(1), number(1), false, at(3_600)),
        Err(JoinRefusal::NotOpen)
    );
    assert!(round.close(at(3_600), false));
    assert!(!round.close(at(3_601), false), "it closes once");
    assert_eq!(round.phase(), RoundPhase::Closed);
}

#[test]
fn a_stopped_round_sells_nothing_more() {
    let mut round = round();
    assert!(round.close(at(1), true));
    assert_eq!(
        round.hold(player(1), number(1), false, at(2)),
        Err(JoinRefusal::NotOpen)
    );
    round.finish();
    assert!(!round.close(at(3), true));
    assert_eq!(round.phase(), RoundPhase::Finished);
}

#[test]
fn lucky_round_goes_on_after_a_restart() {
    let rows = [stored(1, 4), stored(2, 1)];
    let mut round = LuckyRound::open(Arc::new(draw()), at(3_600), &rows);
    assert_eq!((round.participants(), round.total_tickets()), (2, 5));
    assert_eq!(
        round.hold(player(1), number(2), false, at(0)),
        Err(JoinRefusal::TicketLimit)
    );
}

#[test]
fn round_past_its_time_is_closed_at_boot() {
    let mut round = LuckyRound::open(Arc::new(draw()), at(-60), &[stored(1, 1)]);
    assert_eq!(
        round.hold(player(2), number(1), false, at(0)),
        Err(JoinRefusal::NotOpen)
    );
    assert!(round.close(at(0), false));
}

#[test]
fn top_lists_the_most_tickets_first() {
    let rows = [stored(1, 1), stored(2, 5), stored(3, 5)];
    let round = LuckyRound::open(Arc::new(draw()), at(3_600), &rows);
    assert_eq!(round.top(2), [(player(2), 5), (player(3), 5)]);
}

#[test]
fn a_stored_draw_can_be_calculated_again() {
    let tickets = [
        stored(4, 5),
        stored(2, 10),
        stored(1, 1),
        stored(5, 3),
        stored(3, 1),
    ];
    let ids = |seed| -> Vec<i64> { winners(seed, &tickets, 3).iter().map(|c| c.0).collect() };
    assert_eq!(ids(counting_seed()), [2, 2, 1]);
    assert_eq!(ids(DrawSeed::from_bytes([7; SEED_BYTES])), [2, 2, 4]);
    // A round drawn by method 1 is calculated by its own rule: a winner left with all tickets.
    let method = |method, seed| -> Option<Vec<i64>> {
        winners_of_method(method, seed, &tickets, 3).map(|won| won.iter().map(|c| c.0).collect())
    };
    assert_eq!(method(1, counting_seed()), Some(vec![2, 1, 3]));
    assert_eq!(
        method(1, DrawSeed::from_bytes([7; SEED_BYTES])),
        Some(vec![2, 4, 3])
    );
    assert_eq!(
        method(LUCKY_DRAW_METHOD, counting_seed()),
        Some(vec![2, 2, 1])
    );
    assert_eq!(method(3, counting_seed()), None);
    let mut other_order = tickets.clone();
    other_order.reverse();
    assert_eq!(
        winners(counting_seed(), &tickets, 3),
        winners(counting_seed(), &other_order, 3)
    );
}

/// Official (`/events/lucky-draw`, 10 Nov 2022): a player with several tickets may win several prizes; each ticket
/// wins once, so prizes beyond the tickets stay.
#[test]
fn a_player_with_several_tickets_may_win_several_prizes() {
    let tickets = [stored(1, 1), stored(2, 10), stored(3, 1)];
    let won = winners(counting_seed(), &tickets, 5);
    assert_eq!(won, [player(2); 5]);
    let few = [stored(1, 1), stored(2, 2)];
    let won = winners(counting_seed(), &few, 5);
    assert_eq!(won, [player(2), player(1), player(2)], "one prize a ticket");
}

/// 13,000 draws of one prize among 1, 10 and 2 tickets, seeds 0 to 12,999 (big-endian in the last bytes):
/// exact counts of the Python calculation, close to 1,000, 10,000 and 2,000.
#[test]
fn many_tickets_raise_the_chance_in_proportion() {
    let tickets = [stored(1, 1), stored(2, 10), stored(3, 2)];
    let mut counts = BTreeMap::new();
    for draw in 0..13_000_u64 {
        let mut bytes = [0; SEED_BYTES];
        bytes[SEED_BYTES - 8..].copy_from_slice(&draw.to_be_bytes());
        let won = winners(DrawSeed::from_bytes(bytes), &tickets, 1);
        *counts.entry(won[0].0).or_insert(0) += 1;
    }
    assert_eq!(counts, BTreeMap::from([(1, 1_033), (2, 9_927), (3, 2_040)]));
}

#[test]
fn each_prize_goes_to_one_winner_and_gold_is_gold() {
    let tickets = [stored(1, 1), stored(2, 10)];
    let RoundResult::Drawn { seed, winners } = decide(&draw(), &tickets, counting_seed(), false)
    else {
        panic!("two players are enough");
    };
    assert_eq!(seed, counting_seed());
    let players: Vec<i64> = winners.iter().map(|w| w.character.0).collect();
    assert_eq!(players, [2, 1, 2], "the player of 10 tickets wins twice");
    assert_eq!(
        winners
            .iter()
            .map(|w| (w.group_number, w.payout.gold, w.payout.items.clone()))
            .collect::<Vec<_>>(),
        [
            (1, 1_000, vec![(CHEST, 1)]),
            (2, 0, vec![(CHEST, 1)]),
            (3, 0, vec![(CHEST, 1)])
        ]
    );
    // One payout a player, in the order of its first prize: the pending store keys a round's lines by player.
    assert_eq!(
        payouts_by_player(&winners),
        [
            (
                player(2),
                Payout {
                    gold: 1_000,
                    items: vec![(CHEST, 1), (CHEST, 1)]
                }
            ),
            (
                player(1),
                Payout {
                    gold: 0,
                    items: vec![(CHEST, 1)]
                }
            )
        ]
    );
}

#[test]
fn too_few_players_get_back_what_they_paid() {
    let mut dearer = draw();
    dearer.price.gold = 900_000;
    let result = decide(&dearer, &[stored(1, 3)], counting_seed(), false);
    assert_eq!(
        result,
        RoundResult::Cancelled {
            reason: CancelReason::TooFewPlayers,
            refunds: vec![(
                player(1),
                Payout {
                    gold: 1_500_000,
                    items: vec![(KILL_COIN, 150)]
                }
            )]
        },
        "the paid price, not today's"
    );
}

#[test]
fn a_round_without_a_ticket_ends_without_a_refund() {
    assert_eq!(
        decide(&draw(), &[], counting_seed(), false),
        RoundResult::Cancelled {
            reason: CancelReason::TooFewPlayers,
            refunds: Vec::new()
        }
    );
}

#[test]
fn a_stopped_round_pays_everybody_back() {
    let tickets = [stored(1, 1), stored(2, 1), stored(3, 1)];
    let RoundResult::Cancelled { reason, refunds } =
        decide(&draw(), &tickets, counting_seed(), true)
    else {
        panic!("a stopped round is not drawn");
    };
    assert_eq!(reason, CancelReason::Stopped);
    let gold: Vec<(i64, i64)> = refunds.iter().map(|(c, p)| (c.0, p.gold)).collect();
    assert_eq!(gold, [(1, 500_000), (2, 500_000), (3, 500_000)]);
}
