//! The clan repository (Phase 6 Task 3; spec 11.4): a clan's change and the character side that pays for
//! it are one database transaction, points move as differences, and nothing is applied twice. The same
//! steps run on Postgres and in memory, which must agree; the races need Postgres. `RO_TEST_DB_URL` is
//! mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod social_support;

use std::num::NonZeroI64;
use std::time::Duration;

use jiff::civil::date;
use ro_db::Place;
use ro_db::clan::{
    Balances, BankGate, BankItem, ClanAuthority, ClanBuildingRow, ClanChange, ClanCurrency,
    ClanLogEvent, ClanMaterialRow, ClanNation, ClanRecord, ClanState, Founding, PointSide,
    Recruitment, RefundRule,
};
use ro_db::market::{ClaimContent, ClaimReason};
use ro_db::{
    AccountRepo, CharacterRepo, CharacterRow, ClanRepo, EconomyLogEntry, IdentityChange,
    ItemOpRecord, ItemRepo, ItemRepoError, ItemTxnRecord, LogCounterpart, LoggedCurrency,
    MarketRepo, NationMapExit, NewItemRow, PgCharacterDeletion, PgClanRepo, PgEconomyLog,
    PgItemRepo, PointChange, PointDelta, PointPeriod, RaceMapping, ServiceChange, SocialRepoError,
    StoredIdentity, TxnFault,
};
use ro_util::{CharacterId, ClanId};
use social_support::*;

/// `EconomyCounterpartKind::Clan`.
const CLAN: u8 = 21;

fn december() -> PointPeriod {
    PointPeriod::new(date(2026, 12, 22), date(2026, 12, 1), date(2027, 1, 1)).unwrap()
}

fn founding(leader: CharacterId, name: &str) -> ClanRecord {
    ClanRecord {
        character_side: Some(side(leader, vec![], POTION, -1_000_000)),
        ..ClanRecord::of(
            ClanChange::Found(Founding {
                name: name.to_owned(),
                leader,
                type_flag: 1,
                grade: 1,
                symbol: 3,
                recruitment: Recruitment {
                    description: "we".to_owned(),
                    application_type: 1,
                    minimum_level: 10,
                    minimum_points: 5,
                },
            }),
            at(1),
        )
    }
}

fn change(change: ClanChange) -> ClanRecord {
    ClanRecord::of(change, at(2))
}

fn join(clan: ClanId, character: CharacterId) -> ClanRecord {
    change(ClanChange::Join {
        clan,
        character,
        member_limit: 3,
    })
}

fn kick(clan: ClanId, member: CharacterId) -> ClanRecord {
    change(ClanChange::Kick {
        clan,
        member,
        refund: RefundRule {
            percent: 50,
            period: december(),
            reason: reason(29),
            counterpart: LogCounterpart {
                kind: CLAN,
                id: Some(i64::from(clan.0)),
            },
        },
    })
}

/// A donation of `amount` of `currency` by `member`, who gave `before` of it already and earned `earned`
/// battle points since the last save.
fn donate(
    clan: ClanId,
    member: CharacterId,
    currency: ClanCurrency,
    amount: i64,
    before: i64,
    earned: i64,
) -> ClanRecord {
    let mut record = change(ClanChange::Donate {
        clan,
        member,
        currency,
        amount,
        donated_before: before,
    });
    let mut paid = PointChange::default();
    let mut log = Vec::new();
    let mut logged = |currency| {
        log.push(EconomyLogEntry::Currency {
            currency,
            delta: NonZeroI64::new(-amount).unwrap(),
            reason: reason(18),
        });
    };
    match currency {
        ClanCurrency::Gold => {
            record.character_side = Some(side(member, vec![], POTION, -amount));
            return record;
        }
        ClanCurrency::BattlePoints => paid.loyalty = -amount,
        ClanCurrency::Cash => {
            paid.cash = -amount;
            logged(LoggedCurrency::Cash);
        }
        ClanCurrency::ActionPoints => {
            paid.action_points = i32::try_from(-amount).unwrap();
            logged(LoggedCurrency::ActionPoints);
        }
        ClanCurrency::BankGold => panic!("nobody donates the coins of the bank"),
    }
    record.points = Some(PointSide {
        character: member,
        carried: PointDelta {
            battle_points: earned,
            ..PointDelta::none(december())
        },
        change: paid,
        log,
        counterpart: None,
    });
    record
}

async fn found(clans: &impl ClanRepo, leader: CharacterId, name: &str) -> ClanId {
    let committed = clans.commit(&founding(leader, name)).await.unwrap();
    committed.founded.unwrap()
}

async fn state(clans: &impl ClanRepo, id: ClanId) -> ClanState {
    clans.read(id).await.unwrap().unwrap()
}

/// The sum of the diary's rows of each currency, whatever became of the clan.
async fn diary(clans: &impl ClanRepo, id: ClanId) -> Balances {
    let mut sum = Balances::default();
    for row in clans.log(id, None, 1_000).await.unwrap() {
        if let (Some(currency), Some(delta)) = (row.currency, row.delta) {
            sum = sum.with(currency, sum.get(currency) + delta);
        }
    }
    sum
}

/// (gold, loyalty, loyalty of the season, action points) as stored.
async fn purse(characters: &impl CharacterRepo, who: CharacterId) -> (i64, i64, i64, i32) {
    let row = characters.load(who).await.unwrap().unwrap();
    (
        row.gold,
        row.loyalty,
        row.loyalty_monthly,
        row.action_points,
    )
}

/// Founding, joining, ranks, leaving and disbanding.
async fn membership_steps(clans: &impl ClanRepo, characters: &impl CharacterRepo, cast: &Cast) {
    let (a, b, c) = (cast.a.id, cast.b.id, cast.c.id);
    let first = found(clans, a, "Wolves").await;
    assert_eq!(purse(characters, a).await.0, GOLD - 1_000_000);
    let loaded = state(clans, first).await;
    assert_eq!(
        (&*loaded.clan.name, loaded.clan.nation, loaded.clan.leader),
        ("Wolves", KARUS, a)
    );
    assert_eq!(loaded.clan.recruitment.minimum_points, 5);
    assert_eq!(loaded.members.len(), 1);
    assert_eq!(
        (&*loaded.members[0].name, loaded.members[0].authority),
        ("SocialA", ClanAuthority::Leader)
    );
    // A name is taken in any case; a leader founds one clan. Nobody pays for a refusal.
    let taken = clans.commit(&founding(b, "wOLVES")).await;
    assert!(
        matches!(taken, Err(SocialRepoError::NameTaken)),
        "{taken:?}"
    );
    assert_eq!(purse(characters, b).await.0, GOLD);
    conflict(clans.commit(&founding(a, "Bears")).await);
    assert_eq!(purse(characters, a).await.0, GOLD - 1_000_000);

    // Applications: one per clan; joining any clan ends them all.
    let second = found(clans, c, "Bears").await;
    for clan in [first, second] {
        let ask = change(ClanChange::Apply {
            clan,
            character: b,
            replaces: None,
        });
        clans.commit(&ask).await.unwrap();
        conflict(clans.commit(&ask).await);
    }
    clans.commit(&join(first, b)).await.unwrap();
    assert!(state(clans, first).await.applications.is_empty());
    assert!(state(clans, second).await.applications.is_empty());
    conflict(clans.commit(&join(second, b)).await);
    let ask = ClanChange::Apply {
        clan: second,
        character: b,
        replaces: None,
    };
    conflict(clans.commit(&change(ask)).await);
    conflict(clans.commit(&join(first, cast.foreigner.id)).await);

    // Ranks.
    let assistant = |member, appoint, limit| {
        change(ClanChange::Assistant {
            clan: first,
            member,
            appoint,
            limit,
        })
    };
    conflict(clans.commit(&assistant(b, true, 0)).await);
    clans.commit(&assistant(b, true, 3)).await.unwrap();
    conflict(clans.commit(&assistant(b, true, 3)).await);
    conflict(clans.commit(&assistant(a, true, 3)).await);
    let lead = |from, to| {
        change(ClanChange::Leader {
            clan: first,
            from,
            to,
        })
    };
    clans.commit(&lead(a, b)).await.unwrap();
    conflict(clans.commit(&lead(a, b)).await);
    let ranks: Vec<_> = state(clans, first)
        .await
        .members
        .iter()
        .map(|m| (m.character, m.authority))
        .collect();
    assert_eq!(
        ranks,
        [(a, ClanAuthority::Assistant), (b, ClanAuthority::Leader)]
    );
    // The leader neither leaves nor is kicked.
    let leave = |member| {
        change(ClanChange::Leave {
            clan: first,
            member,
        })
    };
    conflict(clans.commit(&leave(b)).await);
    conflict(clans.commit(&kick(first, b)).await);
    clans.commit(&leave(a)).await.unwrap();
    conflict(clans.commit(&leave(a)).await);

    // The end: by the leader, once; the name is free then.
    let end = |leader| {
        change(ClanChange::Disband {
            clan: first,
            leader,
        })
    };
    conflict(clans.commit(&end(a)).await);
    clans.commit(&end(b)).await.unwrap();
    conflict(clans.commit(&end(b)).await);
    assert!(clans.read(first).await.unwrap().is_none());
    assert_eq!(clans.load_all().await.unwrap().len(), 1);
    found(clans, b, "Wolves").await;
    let events: Vec<_> = clans
        .log(first, None, 3)
        .await
        .unwrap()
        .iter()
        .map(|r| (r.event, r.character))
        .collect();
    assert_eq!(
        events,
        [
            (ClanLogEvent::Disbanded, Some(b)),
            (ClanLogEvent::Left, Some(a)),
            (ClanLogEvent::LeaderChanged, Some(b)),
        ]
    );
}

/// Donations of every currency, purchases and the refund of a removed member, refused while the clan holds less than
/// the member gave (K411 (9)).
async fn money_steps(
    clans: &impl ClanRepo,
    market: &impl MarketRepo,
    characters: &impl CharacterRepo,
    wallet: &impl Wallet,
    cast: &Cast,
) {
    use ClanCurrency::{ActionPoints, BattlePoints, Cash, Gold};
    let (leader, member) = (cast.b.id, cast.a.id);
    let clan = found(clans, leader, "Wolves").await;
    clans.commit(&join(clan, member)).await.unwrap();

    // Each donation takes from the member what it gives the clan, and is refused the second time.
    for (currency, amount) in [(Gold, 1_001), (Cash, 900), (ActionPoints, 101)] {
        let given = donate(clan, member, currency, amount, 0, 0);
        clans.commit(&given).await.unwrap();
        conflict(clans.commit(&given).await);
    }
    // Battle points earned a second ago count: 5,000 stored and 200 unsaved pay 5,100.
    let given = donate(clan, member, BattlePoints, 5_100, 0, 200);
    clans.commit(&given).await.unwrap();
    assert_eq!(
        purse(characters, member).await,
        (GOLD - 1_001, 100, LOYALTY, ACTION_POINTS - 101)
    );
    assert_eq!(wallet.cash_of(cast.a.account).await, 0);
    let held = Balances {
        gold: 1_001,
        battle_points: 5_100,
        cash: 900,
        action_points: 101,
        bank_gold: 0,
    };
    let loaded = state(clans, clan).await;
    assert_eq!(loaded.clan.balances, held);
    assert_eq!(loaded.members[0].donated, held);
    assert_eq!(diary(clans, clan).await, held);

    // What nobody has cannot be given, and nothing is counted.
    for (currency, amount, before) in [
        (Gold, GOLD, 1_001),
        (Cash, 1, 900),
        (ActionPoints, 200, 101),
        (BattlePoints, 101, 5_100),
        (Gold, 0, 1_001),
        (Gold, -5, 1_001),
    ] {
        // A side of 0 gold has no gold change at all.
        conflict(
            clans
                .commit(&donate_any(clan, member, currency, amount, before))
                .await,
        );
    }
    conflict(clans.commit(&donate(clan, cast.c.id, Gold, 5, 0, 0)).await);
    assert_eq!(state(clans, clan).await.clan.balances, held);
    assert_eq!(purse(characters, cast.c.id).await.0, GOLD);

    // A purchase: from the cape it has to another, never below 0, once.
    let cape = |from, to, gold| {
        change(ClanChange::Cape {
            clan,
            by: leader,
            from,
            to,
            price: Balances::of(Gold, gold),
        })
    };
    conflict(clans.commit(&cape(None, CAPE, 1_002)).await);
    clans.commit(&cape(None, CAPE, 701)).await.unwrap();
    conflict(clans.commit(&cape(None, CAPE, 1)).await);
    conflict(clans.commit(&cape(Some(CAPE), CAPE, 1)).await);
    assert_eq!(state(clans, clan).await.clan.balances.gold, 300);

    // A purchase into the Warehouse names what lies there: the same record twice is refused.
    let buy = |held_before, gold| {
        change(ClanChange::BuyMaterial {
            clan,
            by: leader,
            item_id: PLANK,
            amount: 2,
            held_before,
            price: Balances::of(Gold, gold),
            kind_limit: 4,
        })
    };
    let lying = |state: &ClanState| {
        let row = state.materials.iter().find(|m| m.item_id == PLANK);
        row.map_or(0, |row| row.amount)
    };
    let before = lying(&state(clans, clan).await);
    conflict(clans.commit(&buy(before, 301)).await);
    conflict(clans.commit(&buy(before + 1, 0)).await);
    clans.commit(&buy(before, 0)).await.unwrap();
    conflict(clans.commit(&buy(before, 0)).await);
    assert_eq!(lying(&state(clans, clan).await), before + 2);

    // K411 (9): no kick while the clan holds less than the member gave. It gave 1,001 gold and the clan has 300
    // left; nothing changes.
    refused_with(
        clans.commit(&kick(clan, member)).await,
        ro_db::clan::KICK_UNCOVERED,
    );
    assert_eq!(state(clans, clan).await.members.len(), 2);
    // The leader gives 701 gold: the clan holds 1,001 again.
    clans
        .commit(&donate(clan, leader, Gold, 701, 0, 0))
        .await
        .unwrap();
    // The kick: half of each donation, rounded down (K227 (1)).
    let committed = clans.commit(&kick(clan, member)).await.unwrap();
    let refund = committed.refund.unwrap();
    let paid = Balances {
        gold: 500,
        battle_points: 2_550,
        cash: 450,
        action_points: 50,
        bank_gold: 0,
    };
    assert_eq!(refund.paid, paid);
    assert_eq!(
        (refund.battle_points, refund.action_points),
        (2_650, ACTION_POINTS - 101 + 50)
    );
    // The points are there at once, the season is not raised, the gold waits in the box.
    assert_eq!(
        purse(characters, member).await,
        (GOLD - 1_001, 2_650, LOYALTY, ACTION_POINTS - 51)
    );
    assert_eq!(wallet.cash_of(cast.a.account).await, 450);
    let waiting = market.claims(member).await.unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].reason, ClaimReason::ClanRefund);
    assert_eq!(waiting[0].content, ClaimContent::Gold { gold: 500, tax: 0 });
    // Once.
    conflict(clans.commit(&kick(clan, member)).await);
    assert_eq!(market.claims(member).await.unwrap().len(), 1);
    let left = Balances {
        gold: 501,
        battle_points: 2_550,
        cash: 450,
        action_points: 51,
        bank_gold: 0,
    };
    assert_eq!(state(clans, clan).await.clan.balances, left);
    assert_eq!(diary(clans, clan).await, left);
    // The gold is spent, so that the disband below loses no gold (K273 (4)).
    clans
        .commit(&buy(lying(&state(clans, clan).await), 501))
        .await
        .unwrap();
    let left = Balances { gold: 0, ..left };
    assert_eq!(diary(clans, clan).await, left);
    // WP-2.9 (F 17974): a material goes with all its pieces, named as the record saw them; nothing comes back.
    let lying_now = lying(&state(clans, clan).await);
    assert!(lying_now > 0, "vacuum guard");
    let destroy = |held| {
        change(ClanChange::DestroyMaterial {
            clan,
            by: leader,
            item_id: PLANK,
            held,
        })
    };
    refused_with(
        clans.commit(&destroy(lying_now + 1)).await,
        "the clan's state is another by now",
    );
    clans.commit(&destroy(lying_now)).await.unwrap();
    assert_eq!(lying(&state(clans, clan).await), 0);
    refused_with(
        clans.commit(&destroy(lying_now)).await,
        "the Warehouse lacks the materials or the place",
    );
    assert_eq!(state(clans, clan).await.clan.balances, left);
    // A disband loses the rest, and the diary says so.
    let end = change(ClanChange::Disband { clan, leader });
    clans.commit(&end).await.unwrap();
    assert_eq!(diary(clans, clan).await, Balances::default());
    assert_eq!(purse(characters, leader).await.1, LOYALTY);
}

/// [`donate`] for amounts that are none too.
fn donate_any(
    clan: ClanId,
    member: CharacterId,
    currency: ClanCurrency,
    amount: i64,
    before: i64,
) -> ClanRecord {
    if amount > 0 {
        return donate(clan, member, currency, amount, before, 0);
    }
    let mut record = donate(clan, member, currency, 1, before, 0);
    record.character_side = Some(side(member, vec![], POTION, -amount));
    if let ClanChange::Donate { amount: given, .. } = &mut record.change {
        *given = amount;
    }
    record
}

/// Materials into the Warehouse, a building out of them, and Clan Premium.
async fn building_steps(
    clans: &impl ClanRepo,
    items: &impl ItemRepo,
    characters: &impl CharacterRepo,
    cast: &Cast,
) {
    let leader = cast.a.id;
    let clan = found(clans, leader, "Wolves").await;
    stock(
        items,
        leader,
        vec![
            create(bag(0), item(11, PLANK, 5)),
            create(bag(1), item(12, PLANK, 10)),
            create(bag(2), item(13, POTION, 3)),
        ],
    )
    .await;
    let give = |ops, item_id, amount, kind_limit| ClanRecord {
        character_side: Some(side(leader, ops, item_id, 0)),
        ..change(ClanChange::DonateMaterial {
            clan,
            member: leader,
            item_id,
            amount,
            kind_limit,
        })
    };
    // 12 planks out of two stacks, the lowest slot first.
    let ops = || vec![delete(bag(0), 11, 5), set(bag(1), 12, 10, 3)];
    conflict(clans.commit(&give(ops(), PLANK, 11, 1)).await);
    clans.commit(&give(ops(), PLANK, 12, 1)).await.unwrap();
    conflict(clans.commit(&give(ops(), PLANK, 12, 1)).await);
    // A second kind has no place; the potions stay in the bag.
    let potions = || vec![delete(bag(2), 13, 3)];
    conflict(clans.commit(&give(potions(), POTION, 3, 1)).await);
    assert_eq!(
        entry(characters, leader).await.1,
        [(12, INVENTORY, 1, 3), (13, INVENTORY, 2, 3)]
    );
    let planks = |amount| {
        vec![ClanMaterialRow {
            item_id: PLANK,
            amount,
        }]
    };
    assert_eq!(state(clans, clan).await.materials, planks(12));

    clans
        .commit(&donate(clan, leader, ClanCurrency::Gold, 1_000, 0, 0))
        .await
        .unwrap();
    let start = |from_level, wood, gold| {
        change(ClanChange::StartUpgrade {
            clan,
            by: leader,
            building_id: HALL,
            from_level,
            price: Balances::of(ClanCurrency::Gold, gold),
            materials: vec![(PLANK, wood)],
            ends_at: at(8),
            total_seconds: 8,
        })
    };
    // Too little wood or gold: neither goes.
    conflict(clans.commit(&start(0, 13, 100)).await);
    conflict(clans.commit(&start(0, 4, 1_001)).await);
    clans.commit(&start(0, 4, 100)).await.unwrap();
    // Two upgrades pay once.
    conflict(clans.commit(&start(0, 4, 100)).await);
    let loaded = state(clans, clan).await;
    assert_eq!(loaded.materials, planks(8));
    assert_eq!(loaded.clan.balances.gold, 900);
    let hall = |level, upgrade_ends_at: Option<jiff::Timestamp>| ClanBuildingRow {
        building_id: HALL,
        level,
        upgrade_ends_at,
        sped_up_seconds: 0,
        // P9-423: kept while it is built, gone with its end.
        upgrade_total_seconds: upgrade_ends_at.map(|_| 8),
        bonus_uses: 0,
        bonus_ends_at: None,
        bonus_available_at: None,
    };
    assert_eq!(loaded.buildings, [hall(0, Some(at(8)))]);
    let mut done = change(ClanChange::FinishUpgrade {
        clan,
        building_id: HALL,
        from_level: 0,
        grade: Some(2),
    });
    done.at = at(7);
    conflict(clans.commit(&done).await);
    done.at = at(8);
    clans.commit(&done).await.unwrap();
    conflict(clans.commit(&done).await);
    let loaded = state(clans, clan).await;
    assert_eq!(loaded.buildings, [hall(1, None)]);
    assert_eq!(loaded.clan.grade, 2);
    // The bonus: twice before a repair, never while it waits, and a repair takes 3 planks once.
    let activate = |uses_before, second| {
        let mut record = change(ClanChange::ActivateBonus {
            clan,
            by: leader,
            building_id: HALL,
            uses_before,
            maximum_uses: 2,
            ends_at: at(second + 3),
            available_at: at(second + 24),
        });
        record.at = at(second);
        record
    };
    clans.commit(&activate(0, 10)).await.unwrap();
    conflict(clans.commit(&activate(0, 40)).await);
    conflict(clans.commit(&activate(1, 33)).await);
    clans.commit(&activate(1, 34)).await.unwrap();
    conflict(clans.commit(&activate(2, 99)).await);
    let built = state(clans, clan).await.buildings[0];
    assert_eq!(
        (
            built.bonus_uses,
            built.bonus_ends_at,
            built.bonus_available_at
        ),
        (2, Some(at(37)), Some(at(58)))
    );
    let repair = |uses_before, wood| {
        change(ClanChange::Repair {
            clan,
            by: leader,
            building_id: HALL,
            uses_before,
            materials: vec![(PLANK, wood)],
        })
    };
    conflict(clans.commit(&repair(2, 9)).await);
    clans.commit(&repair(2, 3)).await.unwrap();
    conflict(clans.commit(&repair(2, 3)).await);
    assert_eq!(state(clans, clan).await.materials, planks(5));
    assert_eq!(state(clans, clan).await.buildings[0].bonus_uses, 0);
    // The next level takes the last planks; the kind goes with them.
    clans.commit(&start(1, 5, 0)).await.unwrap();
    assert!(state(clans, clan).await.materials.is_empty());
    speed_up_steps(clans, clan, leader).await;

    let premium = |from, until| {
        change(ClanChange::Premium {
            clan,
            by: leader,
            from,
            until,
            price: Balances::of(ClanCurrency::Gold, 300),
        })
    };
    clans.commit(&premium(None, at(100))).await.unwrap();
    conflict(clans.commit(&premium(None, at(100))).await);
    clans
        .commit(&premium(Some(at(100)), at(200)))
        .await
        .unwrap();
    let loaded = state(clans, clan).await;
    assert_eq!(loaded.clan.premium_ends_at, Some(at(200)));
    assert_eq!(loaded.clan.balances.gold, 300);
    // K273 (4), P9-418: no gold is lost with a clan; the last 300 buy one more period first.
    conflict(
        clans
            .commit(&change(ClanChange::Disband { clan, leader }))
            .await,
    );
    clans
        .commit(&premium(Some(at(200)), at(300)))
        .await
        .unwrap();
    // The materials and buildings end with the clan.
    clans
        .commit(&change(ClanChange::Disband { clan, leader }))
        .await
        .unwrap();
}

/// The hall is being built until second 8. A piece takes 3 seconds off, once, and the next level starts anew.
/// Which item is a speed-up is not the repository's to know, so a plank serves.
async fn speed_up_steps(clans: &impl ClanRepo, clan: ClanId, leader: CharacterId) {
    let buy = change(ClanChange::BuyMaterial {
        clan,
        by: leader,
        item_id: PLANK,
        amount: 2,
        held_before: 0,
        price: Balances::default(),
        kind_limit: 4,
    });
    clans.commit(&buy).await.unwrap();
    let shorten = |from, to, seconds| {
        change(ClanChange::SpeedUp {
            clan,
            by: leader,
            building_id: HALL,
            item_id: PLANK,
            from: at(from),
            to: at(to),
            seconds,
        })
    };
    // The seconds are those between the two ends, and the end is the one that stands.
    conflict(clans.commit(&shorten(8, 5, 4)).await);
    conflict(clans.commit(&shorten(8, 8, 0)).await);
    conflict(clans.commit(&shorten(7, 4, 3)).await);
    let first = shorten(8, 5, 3);
    clans.commit(&first).await.unwrap();
    conflict(clans.commit(&first).await);
    let loaded = state(clans, clan).await;
    let hall = loaded.buildings[0];
    assert_eq!(
        (hall.upgrade_ends_at, hall.sped_up_seconds),
        (Some(at(5)), 3)
    );
    assert_eq!(
        loaded.materials[0].amount, 1,
        "a refused one takes no piece"
    );
    clans.commit(&shorten(5, 4, 1)).await.unwrap();
    let loaded = state(clans, clan).await;
    assert_eq!(loaded.buildings[0].sped_up_seconds, 4, "they add up");
    assert!(loaded.materials.is_empty());
    conflict(clans.commit(&shorten(4, 3, 1)).await);
    let mut done = change(ClanChange::FinishUpgrade {
        clan,
        building_id: HALL,
        from_level: 1,
        grade: None,
    });
    done.at = at(4);
    clans.commit(&done).await.unwrap();
    let hall = state(clans, clan).await.buildings[0];
    let expected = (2, None, 0);
    assert_eq!(
        (hall.level, hall.upgrade_ends_at, hall.sped_up_seconds),
        expected
    );
}

/// Two clans of one nation, one ally each, a wait after the end.
async fn alliance_steps(clans: &impl ClanRepo, cast: &Cast) {
    let wolves = found(clans, cast.a.id, "Wolves").await;
    let bears = found(clans, cast.b.id, "Bears").await;
    let hawks = found(clans, cast.c.id, "Hawks").await;
    let others = found(clans, cast.foreigner.id, "Others").await;
    let ally = |parent, child, left_before| {
        change(ClanChange::FormAlliance {
            parent,
            child,
            left_before,
        })
    };
    conflict(clans.commit(&ally(wolves, others, at(0))).await);
    conflict(clans.commit(&ally(wolves, wolves, at(0))).await);
    clans.commit(&ally(wolves, bears, at(0))).await.unwrap();
    // A second ally, in every direction: no chain and no circle.
    for (parent, child) in [
        (wolves, hawks),
        (hawks, wolves),
        (bears, hawks),
        (hawks, bears),
        (bears, wolves),
    ] {
        conflict(clans.commit(&ally(parent, child, at(0))).await);
    }
    // No disband with an ally, from either side.
    for (clan, leader) in [(wolves, cast.a.id), (bears, cast.b.id)] {
        let end = change(ClanChange::Disband { clan, leader });
        conflict(clans.commit(&end).await);
    }
    let end = |parent, child| change(ClanChange::EndAlliance { parent, child });
    conflict(clans.commit(&end(bears, wolves)).await);
    clans.commit(&end(wolves, bears)).await.unwrap();
    conflict(clans.commit(&end(wolves, bears)).await);
    // It ended at second 2: a clan that must have left before second 1 still waits.
    conflict(clans.commit(&ally(hawks, bears, at(1))).await);
    clans.commit(&ally(hawks, bears, at(2))).await.unwrap();
    assert_eq!(state(clans, bears).await.clan.alliance_parent, Some(hawks));
}

#[tokio::test]
async fn clan_name_is_unique_without_case_and_a_character_has_one_clan() {
    let world = pg().await;
    membership_steps(&world.clans, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn membership_in_memory_follows_the_same_steps() {
    let world = mem().await;
    membership_steps(&world.clans, &*world.characters, &world.cast).await;
}

#[tokio::test]
async fn money_moves_once_and_a_kick_pays_what_the_clan_has() {
    let world = pg().await;
    let (market, characters) = (&world.market, &world.characters);
    money_steps(&world.clans, market, characters, &world.cash, &world.cast).await;
    // Every Rise Cash and action point that moved has its row in the economy log.
    let log = PgEconomyLog::new(world.db.pool().clone());
    let rows = log.rows_of(world.cast.a.id).await.unwrap();
    let moved = |kind| -> Vec<i64> {
        rows.iter()
            .filter(|r| r.kind == kind)
            .filter_map(|r| r.currency_delta)
            .collect()
    };
    assert_eq!(moved(3), [-900, 450]);
    assert_eq!(moved(4), [-101, 50]);
}

#[tokio::test]
async fn money_in_memory_follows_the_same_steps() {
    let world = mem().await;
    let (market, characters) = (&*world.market, &*world.characters);
    money_steps(
        &world.clans,
        market,
        characters,
        &*world.accounts,
        &world.cast,
    )
    .await;
}

#[tokio::test]
async fn an_upgrade_takes_gold_and_materials_together() {
    let world = pg().await;
    building_steps(&world.clans, &world.items, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn an_upgrade_in_memory_follows_the_same_steps() {
    let world = mem().await;
    let characters = &*world.characters;
    building_steps(&world.clans, characters, characters, &world.cast).await;
}

fn into_bank(clan: ClanId, member: CharacterId, item: BankItem, from: i32) -> ClanRecord {
    let ops = vec![delete(bag(from), item.serial, item.amount)];
    ClanRecord {
        character_side: Some(side(member, ops, item.item_id, 0)),
        ..change(ClanChange::BankDeposit {
            clan,
            member,
            source: item.serial,
            item,
            held: 0,
            gate: BankGate {
                minimum_grade: 1,
                duration: 3,
            },
        })
    }
}

/// `duration`: what the bank says is left of the item.
fn out_of_bank(
    clan: ClanId,
    by: CharacterId,
    held: BankItem,
    to: i32,
    duration: i32,
) -> ClanRecord {
    let arriving = NewItemRow {
        duration,
        ..item(held.serial, held.item_id, held.amount)
    };
    let ops = vec![create(bag(to), arriving)];
    ClanRecord {
        character_side: Some(side(by, ops, held.item_id, 0)),
        ..change(ClanChange::BankWithdraw {
            clan,
            by,
            item: held,
            held: held.amount,
        })
    }
}

/// Into the Clan Bank and out of it. The stored stack has 7 left of its duration; the server's memory knows
/// of 3: what comes back is the used one.
async fn bank_steps(
    clans: &impl ClanRepo,
    items: &impl ItemRepo,
    characters: &impl CharacterRepo,
    cast: &Cast,
) {
    let (leader, member) = (cast.a.id, cast.b.id);
    let clan = found(clans, leader, "Wolves").await;
    clans.commit(&join(clan, member)).await.unwrap();
    stock(items, member, vec![create(bag(4), item(21, POTION, 3))]).await;
    let potions = BankItem {
        serial: 21,
        item_id: POTION,
        amount: 3,
        slot: 0,
    };
    let given = into_bank(clan, member, potions, 4);
    // Without a premium the bank is closed and the bag stays as it was.
    conflict(clans.commit(&given).await);
    assert_eq!(entry(characters, member).await.1, [(21, INVENTORY, 4, 3)]);
    let premium = change(ClanChange::Premium {
        clan,
        by: leader,
        from: None,
        until: at(100),
        price: Balances::default(),
    });
    clans.commit(&premium).await.unwrap();
    let too_low = ClanRecord {
        change: ClanChange::BankDeposit {
            clan,
            member,
            source: potions.serial,
            item: potions,
            held: 0,
            gate: BankGate {
                minimum_grade: 3,
                duration: 3,
            },
        },
        ..given.clone()
    };
    conflict(clans.commit(&too_low).await);
    // The record names another item than its side gives.
    let other = BankItem {
        serial: 22,
        ..potions
    };
    let lie = ClanRecord {
        change: ClanChange::BankDeposit {
            clan,
            member,
            source: other.serial,
            item: other,
            held: 0,
            gate: BankGate {
                minimum_grade: 1,
                duration: 3,
            },
        },
        ..given.clone()
    };
    conflict(clans.commit(&lie).await);
    clans.commit(&given).await.unwrap();
    conflict(clans.commit(&given).await);
    assert_eq!(entry(characters, member).await.1, []);
    let bank = state(clans, clan).await.bank;
    let seen: Vec<_> = bank
        .iter()
        .map(|i| (i.serial, i.container, i.slot_number, i.amount, i.duration))
        .collect();
    assert_eq!(seen, [(21, 103, 0, 3, 3)], "used, not as the last save was");

    // A member may not take it out, and the clan cannot end around it.
    conflict(
        clans
            .commit(&out_of_bank(clan, member, potions, 4, 3))
            .await,
    );
    conflict(
        clans
            .commit(&change(ClanChange::Disband { clan, leader }))
            .await,
    );
    let taken = out_of_bank(clan, leader, potions, 6, 3);
    clans.commit(&taken).await.unwrap();
    conflict(clans.commit(&taken).await);
    let held = characters.load_entry(leader).await.unwrap().unwrap().items;
    let held: Vec<_> = held
        .iter()
        .map(|i| (i.serial, i.amount, i.duration))
        .collect();
    assert_eq!(held, [(21, 3, 3)], "the uses that were gone stay gone");
    assert!(state(clans, clan).await.bank.is_empty());
    let diary = clans.log(clan, None, 100).await.unwrap();
    let moved: Vec<_> = diary
        .iter()
        .filter(|row| row.item_id == Some(POTION))
        .map(|row| (row.event, row.character, row.delta, row.balance_after))
        .collect();
    // The newest first.
    let expected = [
        (ClanLogEvent::ItemWithdrawn, Some(leader), Some(-3), Some(0)),
        (ClanLogEvent::ItemDeposited, Some(member), Some(3), Some(3)),
    ];
    assert_eq!(moved, expected);
    clans
        .commit(&change(ClanChange::Disband { clan, leader }))
        .await
        .unwrap();
}

#[tokio::test]
async fn the_clan_bank_moves_whole_stacks_once() {
    let world = pg().await;
    bank_steps(&world.clans, &world.items, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn the_clan_bank_in_memory_follows_the_same_steps() {
    let world = mem().await;
    let characters = &*world.characters;
    bank_steps(&world.clans, characters, characters, &world.cast).await;
}

/// Parts of a stack in and out, a stack that grows in the bank, a move inside it, and the coins. Every record
/// written twice, or with a wrong number, changes nothing.
async fn bank_part_steps(
    clans: &impl ClanRepo,
    items: &impl ItemRepo,
    characters: &impl CharacterRepo,
    cast: &Cast,
) {
    let (leader, member) = (cast.a.id, cast.b.id);
    let clan = found(clans, leader, "Wolves").await;
    clans.commit(&join(clan, member)).await.unwrap();
    let premium = change(ClanChange::Premium {
        clan,
        by: leader,
        from: None,
        until: at(100),
        price: Balances::default(),
    });
    clans.commit(&premium).await.unwrap();
    stock(items, member, vec![create(bag(4), item(21, POTION, 10))]).await;
    let gate = BankGate {
        minimum_grade: 1,
        duration: 0,
    };
    // `amount` potions out of the stack 21, which holds `from`, into the stack `serial` of the bank.
    let give = |serial, amount, from: i32, slot, held| {
        let op = if amount == from {
            delete(bag(4), 21, from)
        } else {
            ItemOpRecord::SetAmount {
                at: bag(4),
                serial: 21,
                from,
                to: from - amount,
            }
        };
        ClanRecord {
            character_side: Some(side(member, vec![op], POTION, 0)),
            ..change(ClanChange::BankDeposit {
                clan,
                member,
                source: 21,
                item: BankItem {
                    serial,
                    item_id: POTION,
                    amount,
                    slot,
                },
                held,
                gate,
            })
        }
    };
    let bank = || async {
        let bank = state(clans, clan).await.bank;
        let seen = bank.iter().map(|i| (i.serial, i.slot_number, i.amount));
        seen.collect::<Vec<_>>()
    };
    // A part keeps no serial of the bag, a whole stack no other one.
    conflict(clans.commit(&give(21, 4, 10, 7, 0)).await);
    conflict(clans.commit(&give(70, 10, 10, 7, 0)).await);
    let first = give(70, 4, 10, 7, 0);
    clans.commit(&first).await.unwrap();
    conflict(clans.commit(&first).await);
    assert_eq!(bank().await, [(70, 7, 4)]);
    assert_eq!(entry(characters, member).await.1, [(21, INVENTORY, 4, 6)]);
    // Two more join it; the number that lay there must be right.
    conflict(clans.commit(&give(70, 2, 6, 7, 3)).await);
    let second = give(70, 2, 6, 7, 4);
    clans.commit(&second).await.unwrap();
    conflict(clans.commit(&second).await);
    // The rest joins too, and its serial is gone.
    clans.commit(&give(70, 4, 4, 7, 6)).await.unwrap();
    assert_eq!(bank().await, [(70, 7, 10)]);
    assert_eq!(entry(characters, member).await.1, []);

    let moved = |by, to, other| {
        change(ClanChange::BankMove {
            clan,
            by,
            item: BankItem {
                serial: 70,
                item_id: POTION,
                amount: 10,
                slot: 7,
            },
            to,
            other,
        })
    };
    stock(items, member, vec![create(bag(4), item(21, POTION, 1))]).await;
    clans.commit(&give(21, 1, 1, 0, 0)).await.unwrap();
    // P9-418: only the leader and the assistants move a stack inside the bank (memory's MoveItemDenied).
    conflict(clans.commit(&moved(member, 0, Some(21))).await);
    conflict(clans.commit(&moved(leader, 0, None)).await);
    clans.commit(&moved(leader, 0, Some(21))).await.unwrap();
    conflict(clans.commit(&moved(leader, 0, Some(21))).await);
    assert_eq!(bank().await, [(70, 0, 10), (21, 7, 1)]);

    // Three out: one onto a stack of the bag, two as a stack of their own.
    stock(items, leader, vec![create(bag(1), item(30, POTION, 5))]).await;
    let take = |by, held| {
        let ops = vec![
            ItemOpRecord::SetAmount {
                at: bag(1),
                serial: 30,
                from: 5,
                to: 6,
            },
            create(bag(2), item(31, POTION, 2)),
        ];
        ClanRecord {
            character_side: Some(side(by, ops, POTION, 0)),
            ..change(ClanChange::BankWithdraw {
                clan,
                by,
                item: BankItem {
                    serial: 70,
                    item_id: POTION,
                    amount: 3,
                    slot: 0,
                },
                held,
            })
        }
    };
    conflict(clans.commit(&take(member, 10)).await);
    conflict(clans.commit(&take(leader, 9)).await);
    clans.commit(&take(leader, 10)).await.unwrap();
    conflict(clans.commit(&take(leader, 10)).await);
    assert_eq!(bank().await, [(70, 0, 7), (21, 7, 1)]);
    let held = entry(characters, leader).await.1;
    assert_eq!(held, [(30, INVENTORY, 1, 6), (31, INVENTORY, 2, 2)]);

    let coins = |by, delta: i64, held_before| ClanRecord {
        character_side: Some(side(by, vec![], POTION, -delta)),
        ..change(ClanChange::BankCoins {
            clan,
            by,
            delta,
            held_before,
            minimum_grade: 1,
        })
    };
    let before = (
        purse(characters, member).await.0,
        purse(characters, leader).await.0,
    );
    clans.commit(&coins(member, 100, 0)).await.unwrap();
    conflict(clans.commit(&coins(member, 100, 0)).await);
    conflict(clans.commit(&coins(member, -40, 100)).await);
    conflict(clans.commit(&coins(leader, -101, 100)).await);
    clans.commit(&coins(leader, -40, 100)).await.unwrap();
    let after = (
        purse(characters, member).await.0,
        purse(characters, leader).await.0,
    );
    assert_eq!(after, (before.0 - 100, before.1 + 40));
    let now = state(clans, clan).await;
    assert_eq!(now.clan.balances, Balances::of(ClanCurrency::BankGold, 60));
    assert_eq!(diary(clans, clan).await, now.clan.balances);
    // They are no donation: nobody gets half of them back.
    assert!(now.members.iter().all(|m| m.donated == Balances::default()));
}

#[tokio::test]
async fn the_clan_bank_moves_parts_and_coins() {
    let world = pg().await;
    bank_part_steps(&world.clans, &world.items, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn parts_and_coins_in_memory_follow_the_same_steps() {
    let world = mem().await;
    let characters = &*world.characters;
    bank_part_steps(&world.clans, characters, characters, &world.cast).await;
}

/// The leader and an assistant want the same stack; the clan ends at the same time or stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_withdrawals_give_one_item() {
    let world = pg().await;
    let (leader, member) = (world.cast.a.id, world.cast.b.id);
    let clan = found(&world.clans, leader, "Wolves").await;
    for record in [
        join(clan, member),
        change(ClanChange::Assistant {
            clan,
            member,
            appoint: true,
            limit: 3,
        }),
        change(ClanChange::Premium {
            clan,
            by: leader,
            from: None,
            until: at(100),
            price: Balances::default(),
        }),
    ] {
        world.clans.commit(&record).await.unwrap();
    }
    stock(
        &world.items,
        member,
        vec![create(bag(4), item(21, POTION, 3))],
    )
    .await;
    let potions = BankItem {
        serial: 21,
        item_id: POTION,
        amount: 3,
        slot: 0,
    };
    let given = into_bank(clan, member, potions, 4);
    world.clans.commit(&given).await.unwrap();
    let records = vec![
        out_of_bank(clan, leader, potions, 0, 3),
        out_of_bank(clan, member, potions, 0, 3),
        change(ClanChange::Disband { clan, leader }),
    ];
    let committed = race(&world, records).await;
    let mut held = entry(&world.characters, leader).await.1;
    held.extend(entry(&world.characters, member).await.1);
    assert_eq!(held, [(21, INVENTORY, 0, 3)], "one of them has it");
    let has_ended = world.clans.read(clan).await.unwrap().is_none();
    assert_eq!(committed, 1 + usize::from(has_ended));
}

#[tokio::test]
async fn a_clan_has_one_ally_and_waits_after_it() {
    let world = pg().await;
    alliance_steps(&world.clans, &world.cast).await;
}

#[tokio::test]
async fn an_alliance_in_memory_follows_the_same_steps() {
    let world = mem().await;
    alliance_steps(&world.clans, &world.cast).await;
}

/// Runs `records` at the same time on connections of their own; how many were committed, the others being
/// refused by a check.
async fn race(world: &Pg, records: Vec<ClanRecord>) -> usize {
    let mut tasks = Vec::new();
    for record in records {
        let repo = PgClanRepo::new(world.db.pool().clone());
        tasks.push(tokio::spawn(async move { repo.commit(&record).await }));
    }
    let mut committed = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(_) => committed += 1,
            refused => conflict(refused),
        }
    }
    committed
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_donation_racing_a_disband_lands_on_one_side() {
    let world = pg().await;
    let (leader, member) = (world.cast.a.id, world.cast.b.id);
    let clan = found(&world.clans, leader, "Wolves").await;
    world.clans.commit(&join(clan, member)).await.unwrap();
    let given = donate(clan, member, ClanCurrency::Gold, 500, 0, 0);
    let end = change(ClanChange::Disband { clan, leader });
    let committed = race(&world, vec![given, end]).await;
    let gold = purse(&world.characters, member).await.0;
    let gifts = world.clans.log(clan, None, 100).await.unwrap();
    let gifts = gifts.iter().filter(|r| r.event == ClanLogEvent::Donated);
    // K273 (4), P9-418: no gold is lost with a clan, so exactly one commits. The donation first: the clan
    // keeps it and is not disbanded. The disband first: the gold stays with the member.
    assert_eq!(committed, 1);
    let read = world.clans.read(clan).await.unwrap();
    if gifts.count() == 1 {
        assert_eq!(gold, GOLD - 500);
        assert_eq!(read.map(|state| state.clan.balances.gold), Some(500));
    } else {
        assert_eq!(gold, GOLD);
        assert!(read.is_none());
        assert_eq!(diary(&world.clans, clan).await, Balances::default());
    }
}

/// P9-418, K273 (4): the repositories refuse to disband a clan whose treasury holds gold, as memory does.
async fn gold_keeps_a_clan_steps(clans: &impl ClanRepo, leader: CharacterId) {
    let clan = found(clans, leader, "Wolves").await;
    let gift = donate(clan, leader, ClanCurrency::Gold, 100, 0, 0);
    clans.commit(&gift).await.unwrap();
    let end = change(ClanChange::Disband { clan, leader });
    assert!(clans.commit(&end).await.is_err());
    assert_eq!(state(clans, clan).await.clan.balances.gold, 100);
}

#[tokio::test]
async fn a_clan_with_gold_is_not_disbanded() {
    let world = pg().await;
    gold_keeps_a_clan_steps(&world.clans, world.cast.a.id).await;
}

#[tokio::test]
async fn a_clan_with_gold_is_not_disbanded_in_memory() {
    let world = mem().await;
    gold_keeps_a_clan_steps(&world.clans, world.cast.a.id).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_spending_never_overdraws() {
    let world = pg().await;
    let leader = world.cast.a.id;
    let clan = found(&world.clans, leader, "Wolves").await;
    let gift = donate(clan, leader, ClanCurrency::Gold, 100, 0, 0);
    world.clans.commit(&gift).await.unwrap();
    let price = Balances::of(ClanCurrency::Gold, 60);
    let cape = |to| {
        change(ClanChange::Cape {
            clan,
            by: leader,
            from: None,
            to,
            price,
        })
    };
    let premium = change(ClanChange::Premium {
        clan,
        by: leader,
        from: None,
        until: at(100),
        price,
    });
    let committed = race(&world, vec![cape(CAPE), cape(OTHER_CAPE), premium]).await;
    assert_eq!(committed, 1);
    assert_eq!(state(&world.clans, clan).await.clan.balances.gold, 40);
}

/// Two characters for the last place.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_last_place_is_given_once() {
    let world = pg().await;
    let clan = found(&world.clans, world.cast.a.id, "Wolves").await;
    let last = |character| {
        change(ClanChange::Join {
            clan,
            character,
            member_limit: 2,
        })
    };
    let both = vec![last(world.cast.b.id), last(world.cast.c.id)];
    assert_eq!(race(&world, both).await, 1);
    assert_eq!(state(&world.clans, clan).await.members.len(), 2);
}

/// The month of the action points: a refund in a new month replaces last month's points.
#[tokio::test]
async fn last_months_action_points_never_come_back() {
    let world = pg().await;
    let (leader, member) = (world.cast.b.id, world.cast.a.id);
    let clan = found(&world.clans, leader, "Wolves").await;
    world.clans.commit(&join(clan, member)).await.unwrap();
    // A character without a day keeps its points; the donation writes the day.
    let gift = donate(clan, member, ClanCurrency::ActionPoints, 100, 0, 0);
    world.clans.commit(&gift).await.unwrap();
    let day = || async {
        let sql =
            "SELECT action_points_reset_day::text FROM game.character WHERE character_id = $1";
        let day: Option<String> = sqlx::query_scalar(sql)
            .bind(member.0)
            .fetch_one(world.db.pool())
            .await
            .unwrap();
        day
    };
    assert_eq!(day().await.as_deref(), Some("2026-12-22"));
    let mut out = kick(clan, member);
    if let ClanChange::Kick { refund, .. } = &mut out.change {
        let (starts, ends) = (date(2027, 1, 1), date(2027, 2, 1));
        refund.period = PointPeriod::new(date(2027, 1, 3), starts, ends).unwrap();
    }
    world.clans.commit(&out).await.unwrap();
    assert_eq!(purse(&world.characters, member).await.3, 50);
    assert_eq!(day().await.as_deref(), Some("2027-01-03"));
}

/// The read after a lost answer: the record may still run in the database, so the read waits for its locks
/// and shows how it ended, for the clan and for the clan of a character.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_read_waits_for_a_record_that_still_runs() {
    let world = pg().await;
    let leader = world.cast.a.id;
    let clan = found(&world.clans, leader, "Wolves").await;
    let mut running = world.db.pool().begin().await.unwrap();
    // What a donation holds before its commit: the character's row, then the clan's.
    sqlx::query("UPDATE game.character SET gold = gold - 1 WHERE character_id = $1")
        .bind(leader.0)
        .execute(&mut *running)
        .await
        .unwrap();
    sqlx::query("UPDATE game.clan SET gold = gold + 1 WHERE clan_id = $1")
        .bind(clan.0)
        .execute(&mut *running)
        .await
        .unwrap();
    let clans = world.clans.clone();
    let by_clan = tokio::spawn(async move { clans.read(clan).await });
    let clans = world.clans.clone();
    let by_member = tokio::spawn(async move { clans.clan_of(leader).await });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!by_clan.is_finished() && !by_member.is_finished());
    running.commit().await.unwrap();
    for read in [by_clan, by_member] {
        let state = read.await.unwrap().unwrap().unwrap();
        assert_eq!((state.clan.id, state.clan.balances.gold), (clan, 1));
    }
    let nobody = world.clans.clan_of(world.cast.b.id).await.unwrap();
    assert!(nobody.is_none());
}

#[tokio::test]
async fn an_unknown_outcome_is_read_back() {
    let world = mem().await;
    let leader = world.cast.a.id;
    let clan = found(&world.clans, leader, "Wolves").await;
    let gift = donate(clan, leader, ClanCurrency::Gold, 100, 0, 0);
    world.characters.inject_txn_fault(TxnFault::Refuse);
    conflict(world.clans.commit(&gift).await);
    assert_eq!(state(&world.clans, clan).await.clan.balances.gold, 0);
    world.characters.inject_txn_fault(TxnFault::LoseAnswer);
    let lost = world.clans.commit(&gift).await;
    assert!(matches!(lost, Err(SocialRepoError::OutcomeUnknown(_))));
    assert_eq!(state(&world.clans, clan).await.clan.balances.gold, 100);
    // Whoever tries it again all the same pays nothing twice.
    conflict(world.clans.commit(&gift).await);
    assert_eq!(state(&world.clans, clan).await.clan.balances.gold, 100);
}

#[tokio::test]
async fn leader_cannot_be_deleted() {
    let world = pg().await;
    let (leader, member) = (world.cast.a.id, world.cast.b.id);
    let clan = found(&world.clans, leader, "Wolves").await;
    world.clans.commit(&join(clan, member)).await.unwrap();
    let deletion = PgCharacterDeletion::new(world.db.pool().clone());
    conflict(deletion.delete(leader, at(20)).await);
    assert!(world.characters.load(leader).await.unwrap().is_some());
    // A member goes, and its place is free.
    deletion.delete(member, at(20)).await.unwrap();
    assert_eq!(state(&world.clans, clan).await.members.len(), 1);
}

/// A join that commits while a nation change waits for the character is counted: a clan holds one nation.
#[tokio::test]
async fn a_nation_change_counts_the_join_it_waited_for() {
    let world = pg().await;
    let clan = found(&world.clans, world.cast.a.id, "Waiters").await;
    let who = &world.cast.b;
    // The join, not committed yet: as in its record, the character's row first.
    let mut joining = world.db.pool().begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *joining)
        .await
        .unwrap();
    sqlx::query("SELECT 1 FROM game.character WHERE character_id = $1 FOR NO KEY UPDATE")
        .bind(who.id.0)
        .execute(&mut *joining)
        .await
        .unwrap();
    sqlx::query("INSERT INTO game.clan_member (clan_id, character_id, authority, joined_at) VALUES ($1, $2, $3, now())")
        .bind(clan.0)
        .bind(who.id.0)
        .bind(ClanAuthority::Member.code())
        .execute(&mut *joining)
        .await
        .unwrap();
    let change = ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(ServiceChange::Identity {
            from: StoredIdentity {
                nation: who.nation,
                race: who.race,
                class: who.class,
            },
            change: IdentityChange::Nation {
                account: who.account,
                nation: world.cast.foreigner.nation,
                races: vec![RaceMapping {
                    from: who.race,
                    race: world.cast.foreigner.race,
                    class: world.cast.foreigner.class,
                }],
                trees: Vec::new(),
            },
        })),
        awake: None,
        animal: None,
        carried: Vec::new(),
        character: who.id,
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: at(100),
        shop_order: None,
        skill_unlock: None,
        quest: None,
        recovery: None,
        broken_pool: None,
        reward: None,
        sign_in: None,
        bingo: None,
    };
    let items = PgItemRepo::new(world.db.pool().clone());
    let waits = tokio::spawn(async move { items.apply_txn(&change).await });
    let blocked = async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid))",
            )
            .bind(pid)
            .fetch_one(world.db.pool())
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            assert!(
                !waits.is_finished(),
                "the change does not wait for the join"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), blocked)
        .await
        .expect("the change waits for the join");
    joining.commit().await.unwrap();
    let refused = waits.await.unwrap();
    assert!(
        matches!(
            refused,
            Err(ItemRepoError::Conflict(
                "a character of the account is in a clan"
            ))
        ),
        "{refused:?}"
    );
    let stored = world.characters.load(who.id).await.unwrap().unwrap();
    assert_eq!(stored.nation, who.nation);
}

/// A GM's nation change of `who`'s account to the foreigner's nation.
fn to_the_other_nation(who: &CharacterRow, foreigner: &CharacterRow) -> IdentityChange {
    IdentityChange::Nation {
        account: who.account,
        nation: foreigner.nation,
        races: vec![RaceMapping {
            from: who.race,
            race: foreigner.race,
            class: foreigner.class,
        }],
        trees: Vec::new(),
    }
}

/// The `Left` rows of the clan's diary, by whom.
async fn left_rows(clans: &impl ClanRepo, clan: ClanId) -> Vec<Option<CharacterId>> {
    let diary = clans.log(clan, None, 1_000).await.unwrap();
    let left = diary.iter().filter(|row| row.event == ClanLogEvent::Left);
    left.map(|row| row.character).collect()
}

/// K306 (4), which supersedes K257 (2): a GM's nation change of a clan member removes it from its clan in the
/// same transaction, as a leave does (a clan holds one nation). As who leaves by itself (F 17977), it gets
/// nothing of its donations back: they stay with the clan (guessed, `docs/phase-3/guessed-values.md`).
#[tokio::test]
async fn a_gm_nation_change_removes_a_clan_member() {
    let world = pg().await;
    let (leader, member, foreigner) = (&world.cast.a, &world.cast.b, &world.cast.foreigner);
    let clan = found(&world.clans, leader.id, "Movers").await;
    world.clans.commit(&join(clan, member.id)).await.unwrap();
    let gift = donate(clan, member.id, ClanCurrency::Gold, 100, 0, 0);
    world.clans.commit(&gift).await.unwrap();
    let before = state(&world.clans, clan).await;
    assert_eq!(
        before
            .members
            .iter()
            .map(|m| m.character)
            .collect::<Vec<_>>(),
        [leader.id, member.id],
        "vacuum guard: the member is in the clan"
    );
    assert_eq!(before.clan.balances.gold, 100, "vacuum guard: it gave gold");
    assert!(left_rows(&world.clans, clan).await.is_empty());
    let gold = purse(&world.characters, member.id).await.0;
    assert_eq!(gold, GOLD - 100);

    let changed = world
        .characters
        .change_identity(&to_the_other_nation(member, foreigner))
        .await
        .unwrap();
    let written: Vec<_> = changed
        .iter()
        .map(|c| (c.character, c.nation, c.race, c.class, c.left_clan))
        .collect();
    assert_eq!(
        written,
        [(
            member.id,
            foreigner.nation,
            foreigner.race,
            foreigner.class,
            Some(clan)
        )]
    );
    let stored = world.characters.load(member.id).await.unwrap().unwrap();
    assert_eq!(stored.nation, foreigner.nation);
    let after = state(&world.clans, clan).await;
    assert_eq!(
        after
            .members
            .iter()
            .map(|m| m.character)
            .collect::<Vec<_>>(),
        [leader.id]
    );
    assert_eq!(after.clan.leader, leader.id);
    assert!(world.clans.clan_of(member.id).await.unwrap().is_none());
    assert_eq!(left_rows(&world.clans, clan).await, [Some(member.id)]);
    // Nothing comes back: the gold stays with the clan, the member's purse is as it was.
    assert_eq!(after.clan.balances.gold, 100);
    assert_eq!(purse(&world.characters, member.id).await.0, gold);
}

/// K306 (4): a clan's leader hands the leadership over first; until then a GM's nation change of its account is
/// refused, names it, and changes nothing. Handed over, the former leader is a member the change removes.
#[tokio::test]
async fn a_gm_nation_change_of_a_clan_leader_is_refused() {
    let world = pg().await;
    let (leader, member, foreigner) = (&world.cast.a, &world.cast.b, &world.cast.foreigner);
    let clan = found(&world.clans, leader.id, "Staying").await;
    world.clans.commit(&join(clan, member.id)).await.unwrap();
    let to_the_other = to_the_other_nation(leader, foreigner);
    let refused = world.characters.change_identity(&to_the_other).await;
    assert!(
        matches!(refused, Err(ro_db::IdentityError::LeadsAClan(who)) if who == leader.id),
        "{refused:?}"
    );
    let error = refused.unwrap_err().to_string();
    assert!(error.contains("leads a clan"), "{error}");
    let stored = world.characters.load(leader.id).await.unwrap().unwrap();
    assert_eq!(stored.nation, leader.nation);
    let kept = state(&world.clans, clan).await;
    assert_eq!(
        kept.members.iter().map(|m| m.character).collect::<Vec<_>>(),
        [leader.id, member.id]
    );
    assert_eq!(kept.clan.leader, leader.id);
    assert!(left_rows(&world.clans, clan).await.is_empty());

    let hand_over = change(ClanChange::Leader {
        clan,
        from: leader.id,
        to: member.id,
    });
    world.clans.commit(&hand_over).await.unwrap();
    let changed = world
        .characters
        .change_identity(&to_the_other)
        .await
        .unwrap();
    let written: Vec<_> = changed
        .iter()
        .map(|c| (c.character, c.nation, c.left_clan))
        .collect();
    assert_eq!(written, [(leader.id, foreigner.nation, Some(clan))]);
    let after = state(&world.clans, clan).await;
    assert_eq!(
        after
            .members
            .iter()
            .map(|m| m.character)
            .collect::<Vec<_>>(),
        [member.id]
    );
    assert_eq!(after.clan.leader, member.id);
    assert_eq!(left_rows(&world.clans, clan).await, [Some(leader.id)]);
}

/// The record of the whole clan's move to the foreigner's nation for `price` Rise Cash (K391 (2)).
fn clan_nation(clan: ClanId, cast: &Cast, price: i64) -> ClanRecord {
    change(ClanChange::Nation(ClanNation {
        clan,
        by: cast.a.id,
        from: cast.a.nation,
        to: cast.foreigner.nation,
        races: vec![RaceMapping {
            from: cast.a.race,
            race: cast.foreigner.race,
            class: cast.foreigner.class,
        }],
        trees: Vec::new(),
        price: Balances {
            cash: price,
            ..Balances::default()
        },
        free: price == 0,
        logins_paused_until: at(600),
        exit: old_maps_exit(),
    }))
}

/// The exit of the test's clan nation changes (K423 (6)): the characters of the test stand in `ZONE`, which plays the
/// map of the nation left; they go to another point of it, so a moved one is told from one that stayed.
fn old_maps_exit() -> NationMapExit {
    NationMapExit {
        zones: vec![ZONE],
        zone: ZONE,
        position: [10, -20, 30],
    }
}

/// Asserts that `result` is the conflict `reason`.
fn refused_with<T: std::fmt::Debug>(result: Result<T, SocialRepoError>, reason: &str) {
    assert!(
        matches!(&result, Err(SocialRepoError::Conflict(what)) if *what == reason),
        "expected {reason:?}, got {result:?}"
    );
}

/// K391 (2), the official forum guide: the whole clan moves to the other nation with every account of its members,
/// alts included, or nothing moves. Refused while a character of a member account wears anything or is in another
/// clan, and when the clan's Rise Cash does not cover the price; then the member accounts cannot log in for a while.
async fn clan_nation_steps(
    clans: &impl ClanRepo,
    items: &impl ItemRepo,
    characters: &impl CharacterRepo,
    accounts: &impl AccountRepo,
    cast: &Cast,
) -> ClanId {
    let (leader, member) = (cast.a.id, cast.b.id);
    let clan = found(clans, leader, "Movers").await;
    clans.commit(&join(clan, member)).await.unwrap();
    clans
        .commit(&donate(clan, leader, ClanCurrency::Cash, 500, 0, 0))
        .await
        .unwrap();
    // The member's alt leads a clan of its own.
    let alt = characters
        .create(&new_character(cast.b.account, "SocialB2", KARUS))
        .await
        .unwrap()
        .id;
    let other = found(clans, alt, "Others").await;
    let worn = Place {
        container: 3,
        slot_number: 0,
    };
    stock(items, member, vec![create(worn, item(41, SWORD, 1))]).await;
    let unchanged = |stored: &CharacterRow| {
        assert_eq!(stored.nation, KARUS, "{}", stored.name);
        assert_eq!(stored.race, cast.a.race, "{}", stored.name);
    };
    refused_with(
        clans.commit(&clan_nation(clan, cast, 300)).await,
        ro_db::clan::NATION_WORN,
    );
    stock(items, member, vec![delete(worn, 41, 1)]).await;
    refused_with(
        clans.commit(&clan_nation(clan, cast, 300)).await,
        ro_db::clan::NATION_OTHER_CLAN,
    );
    clans
        .commit(&change(ClanChange::Disband {
            clan: other,
            leader: alt,
        }))
        .await
        .unwrap();
    // The price is checked after the members: 600 is more than the clan holds.
    conflict(clans.commit(&clan_nation(clan, cast, 600)).await);
    for who in [leader, member, alt] {
        unchanged(&characters.load(who).await.unwrap().unwrap());
    }
    let before = state(clans, clan).await;
    assert_eq!(
        (before.clan.nation, before.clan.balances.cash),
        (KARUS, 500)
    );
    let place = |stored: &CharacterRow| (stored.zone_id, stored.position.to_array());
    let stood = (ZONE, [1, 2, 3]);
    for who in [leader, member, alt, cast.c.id] {
        let stored = characters.load(who).await.unwrap().unwrap();
        assert_eq!(place(&stored), stood, "vacuum guard: {}", stored.name);
    }

    clans.commit(&clan_nation(clan, cast, 300)).await.unwrap();
    let after = state(clans, clan).await;
    assert_eq!(
        (after.clan.nation, after.clan.balances.cash),
        (ELMORAD, 200)
    );
    assert_eq!(after.members.len(), 2, "nobody leaves the clan");
    for who in [leader, member, alt] {
        let stored = characters.load(who).await.unwrap().unwrap();
        let identity = (stored.nation, stored.race, stored.class);
        let foreigner = &cast.foreigner;
        assert_eq!(
            identity,
            (foreigner.nation, foreigner.race, foreigner.class),
            "{}",
            stored.name
        );
    }
    unchanged(&characters.load(cast.c.id).await.unwrap().unwrap());
    // K423 (6): every character of a member account on a map of the nation left goes to the exit, the alt too; a
    // character of another account stays.
    let exit = (ZONE, [10, -20, 30]);
    for who in [leader, member, alt] {
        let stored = characters.load(who).await.unwrap().unwrap();
        assert_eq!(place(&stored), exit, "{}", stored.name);
        assert_eq!(stored.channel, None, "{}", stored.name);
    }
    let outsider = characters.load(cast.c.id).await.unwrap().unwrap();
    assert_eq!(place(&outsider), stood, "another account's stays");
    for (login, paused) in [
        ("SocialA", Some(at(600))),
        ("SocialB", Some(at(600))),
        ("SocialC", None),
    ] {
        let account = accounts.find_by_login(login).await.unwrap().unwrap();
        assert_eq!(account.login_paused_until, paused, "{login}");
        assert_eq!(
            account.is_login_paused(at(599)),
            paused.is_some(),
            "{login}"
        );
        assert!(!account.is_login_paused(at(600)), "{login}");
    }
    let diary = clans.log(clan, None, 1_000).await.unwrap();
    let moved = diary
        .iter()
        .filter(|row| row.event == ClanLogEvent::NationChanged)
        .map(|row| (row.character, row.delta));
    assert_eq!(moved.collect::<Vec<_>>(), [(Some(leader), Some(-300))]);
    assert_eq!(diary_sum_cash(clans, clan).await, 200);
    // A second move of the same record finds the clan of the other nation.
    conflict(clans.commit(&clan_nation(clan, cast, 300)).await);

    // PN 17.0.0 (observed): Clan Premium gives one free change; the next ones are paid.
    let back = |free: bool| {
        change(ClanChange::Nation(ClanNation {
            clan,
            by: leader,
            from: cast.foreigner.nation,
            to: cast.a.nation,
            races: vec![RaceMapping {
                from: cast.foreigner.race,
                race: cast.a.race,
                class: cast.a.class,
            }],
            trees: Vec::new(),
            price: Balances::default(),
            free,
            logins_paused_until: at(700),
            // Nobody stands on a map of the nation left now.
            exit: NationMapExit {
                zones: Vec::new(),
                ..old_maps_exit()
            },
        }))
    };
    // Without a premium there is no free change.
    conflict(clans.commit(&back(true)).await);
    let premium = change(ClanChange::Premium {
        clan,
        by: leader,
        from: None,
        until: at(10_000),
        price: Balances::default(),
    });
    clans.commit(&premium).await.unwrap();
    clans.commit(&back(true)).await.unwrap();
    let home = state(clans, clan).await;
    assert_eq!((home.clan.nation, home.clan.balances.cash), (KARUS, 200));
    assert!(home.clan.is_premium_nation_change_used);
    let stored = characters.load(member).await.unwrap().unwrap();
    assert_eq!((stored.nation, stored.race), (KARUS, cast.a.race));
    // The free change is used: another one is not free.
    conflict(clans.commit(&clan_nation(clan, cast, 0)).await);
    clan
}

async fn diary_sum_cash(clans: &impl ClanRepo, clan: ClanId) -> i64 {
    diary(clans, clan).await.cash
}

// covers: socketio:clan.c2s.nation_change
#[tokio::test]
async fn a_clan_moves_to_the_other_nation_with_every_member_account() {
    let world = pg().await;
    let accounts = ro_db::PgAccountRepo::new(world.db.pool().clone());
    let clan = clan_nation_steps(
        &world.clans,
        &world.items,
        &world.characters,
        &accounts,
        &world.cast,
    )
    .await;
    // K412 (5), R-ARCH-8 (review r2-persistence-5): the clan and every member account are stamped with the time of
    // the change's record (`at(2)`, the injected clock's), the one the election and season rules read it against.
    let kingdoms = ro_db::KingdomRepo::new(world.db.pool().clone());
    assert_eq!(kingdoms.clan_changed_at(clan.0).await.unwrap(), Some(at(2)));
    for (login, stamped) in [
        ("SocialA", Some(at(2))),
        ("SocialB", Some(at(2))),
        // vacuum guard: an account outside the clan is never stamped
        ("SocialC", None),
    ] {
        let account = accounts.find_by_login(login).await.unwrap().unwrap().id;
        assert_eq!(
            kingdoms.account_changed_at(account.0).await.unwrap(),
            stamped,
            "{login}"
        );
    }
}

#[tokio::test]
async fn a_clan_nation_change_in_memory_follows_the_same_steps() {
    let world = mem().await;
    let characters = &*world.characters;
    clan_nation_steps(
        &world.clans,
        characters,
        characters,
        &*world.accounts,
        &world.cast,
    )
    .await;
}

/// K392: a bought name waits; it is taken from then on, and it shows only once its time has come.
async fn rename_steps(clans: &impl ClanRepo, cast: &Cast) {
    let (leader, other) = (cast.a.id, cast.c.id);
    let clan = found(clans, leader, "Wolves").await;
    clans
        .commit(&donate(clan, leader, ClanCurrency::Cash, 500, 0, 0))
        .await
        .unwrap();
    let rename = |to: &str, cash: i64| {
        change(ClanChange::Rename {
            clan,
            from: "Wolves".to_owned(),
            to: to.to_owned(),
            by: leader,
            price: Balances {
                cash,
                ..Balances::default()
            },
            shows_at: at(900),
        })
    };
    conflict(clans.commit(&rename("Foxes", 501)).await);
    clans.commit(&rename("Foxes", 300)).await.unwrap();
    let waiting = state(clans, clan).await;
    assert_eq!(waiting.clan.name, "Wolves");
    assert_eq!(waiting.clan.pending_name.as_deref(), Some("Foxes"));
    assert_eq!(waiting.clan.pending_name_at, Some(at(900)));
    assert_eq!(waiting.clan.balances.cash, 200);
    // One waiting name at a time, and nobody founds a clan of it.
    conflict(clans.commit(&rename("Bears", 10)).await);
    let taken = clans.commit(&founding(other, "FOXES")).await;
    assert!(
        matches!(taken, Err(SocialRepoError::NameTaken)),
        "{taken:?}"
    );
    let show = |at_s: i64| {
        ClanRecord::of(
            ClanChange::ShowName {
                clan,
                from: "Wolves".to_owned(),
                to: "Foxes".to_owned(),
            },
            at(at_s),
        )
    };
    conflict(clans.commit(&show(899)).await);
    clans.commit(&show(900)).await.unwrap();
    let shown = state(clans, clan).await;
    assert_eq!(shown.clan.name, "Foxes");
    assert_eq!(shown.clan.pending_name, None);
    assert_eq!(shown.clan.name_changed_at, Some(at(900)));
    let diary = clans.log(clan, None, 1_000).await.unwrap();
    let events: Vec<ClanLogEvent> = diary
        .iter()
        .rev()
        .map(|row| row.event)
        .filter(|event| matches!(event, ClanLogEvent::Renamed | ClanLogEvent::NameShown))
        .collect();
    assert_eq!(events, [ClanLogEvent::Renamed, ClanLogEvent::NameShown]);
    // The old name is free again.
    found(clans, other, "Wolves").await;
}

#[tokio::test]
async fn a_bought_clan_name_waits_and_shows() {
    let world = pg().await;
    rename_steps(&world.clans, &world.cast).await;
}

#[tokio::test]
async fn a_bought_clan_name_in_memory_follows_the_same_steps() {
    let world = mem().await;
    rename_steps(&world.clans, &world.cast).await;
}

/// K424 (1), review r2-persistence-2: before Phase 11 every clan founded in game stored the join rule 0, which had no
/// meaning then and means Join now (an applicant joins at once). Game migration 1046 turns those clans into Request,
/// the client's default; a clan that holds Request or Decline keeps it.
#[tokio::test]
async fn clans_of_the_old_join_rule_become_request_clans() {
    let world = pg().await;
    let pool = world.db.pool().clone();
    let cast = &world.cast;
    let old = found(&world.clans, cast.a.id, "Oldies").await;
    let closed = found(&world.clans, cast.b.id, "Closed").await;
    let asking = found(&world.clans, cast.c.id, "Asking").await;
    for (clan, rule) in [(old, 0_i16), (closed, 2), (asking, 1)] {
        sqlx::query("UPDATE game.clan SET application_type = $2 WHERE clan_id = $1")
            .bind(clan.0)
            .bind(rule)
            .execute(&pool)
            .await
            .unwrap();
    }
    let rules = || {
        let pool = pool.clone();
        async move {
            let mut rules = Vec::new();
            for clan in [old, closed, asking] {
                let rule: i16 =
                    sqlx::query_scalar("SELECT application_type FROM game.clan WHERE clan_id = $1")
                        .bind(clan.0)
                        .fetch_one(&pool)
                        .await
                        .unwrap();
                rules.push(rule);
            }
            rules
        }
    };
    assert_eq!(rules().await, [0, 2, 1], "vacuum guard: the rules before");
    sqlx::raw_sql(include_str!(
        "../../../migrations/game/1046_clan_join_rule_request.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(rules().await, [1, 2, 1]);
}
