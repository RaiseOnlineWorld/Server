//! The character's side in the instance: what it checks, holds and applies.

use super::*;

const HERO: CharacterId = CharacterId(10);
const CLAN: ClanId = ClanId(1);

struct Table {
    stage: Stage,
    jobs: mpsc::Receiver<PersistJob>,
}

fn table(items: &[(u16, ItemInstance)]) -> Table {
    table_with(items, 64, Arc::new(NoTransfers))
}

fn table_with(
    items: &[(u16, ItemInstance)],
    queue: usize,
    transfers: Arc<dyn TransferPort>,
) -> Table {
    let (persist, jobs) = PersistHandle::unattached(number(queue));
    let clock = Arc::new(ManualClock::new(START_MS));
    let stage = Stage::new(persist, clock, HERO, items, transfers);
    Table { stage, jobs }
}

/// Some change of a clan: the instance does not look at it.
fn change() -> SocialChange {
    SocialChange::Clan(ClanChange::Notice {
        clan: CLAN,
        notice: "hello".to_owned(),
    })
}

fn gold(amount: i64) -> CharacterSide {
    CharacterSide::pays(
        amount,
        EconomyReason::Gold(EGoldLossType::Clan),
        Counterpart::Clan(Some(CLAN)),
    )
    .unwrap()
}

fn gives(give: Handing) -> CharacterSide {
    CharacterSide {
        gold_delta: 0,
        give,
        receive: Vec::new(),
        reason: EconomyReason::ItemRemoval(
            ro_protocol::enums::EItemDeleteOperationType::DeleteOperationNpcSelling,
        ),
        counterpart: Counterpart::Clan(Some(CLAN)),
    }
}

fn exactly(item: ItemInstance, count: u32) -> CharacterSide {
    gives(Handing::Exactly { item, count })
}

impl Table {
    /// Asks the player for `side`; the end of the payment.
    fn ask(&mut self, side: CharacterSide) -> mpsc::UnboundedReceiver<PaymentEnd> {
        self.ask_as(ADMISSION, side)
    }

    fn ask_as(
        &mut self,
        admission: AdmissionId,
        side: CharacterSide,
    ) -> mpsc::UnboundedReceiver<PaymentEnd> {
        let (ticket, end) = Ticket::alone();
        let payment = SocialPayment {
            side,
            change: change(),
            ticket,
        };
        self.stage
            .give(admission, SocialInput::Pay(Box::new(payment)));
        self.stage.tick();
        end
    }

    fn job(&mut self) -> SocialJob {
        match self.jobs.try_recv() {
            Ok(PersistJob::Social(job)) => job,
            other => panic!("expected a social job, got {other:?}"),
        }
    }
}

fn refused(reason: SocialRefusal) -> PaymentOutcome {
    PaymentOutcome::Refused(reason)
}

#[test]
fn a_payment_is_one_record_and_applied_after_its_commit() {
    let mut t = table(&[]);
    let mut end = t.ask(gold(300));
    assert_eq!(t.stage.state().0, 5_000, "nothing before the commit");
    assert!(t.stage.is_busy());
    let job = t.job();
    assert_eq!(job.character, HERO);
    let SocialRecord::Clan(record) = &job.record else {
        panic!("a clan record: {:?}", job.record);
    };
    let paid = record.character_side.as_ref().unwrap();
    assert_eq!(paid.gold.map(|gold| gold.delta.get()), Some(-300));
    assert!(matches!(record.change, ClanChange::Notice { .. }));
    assert_eq!(record.at, at());
    assert!(end.try_recv().is_err(), "the writer has not spoken");

    job.done.send(Ok(())).unwrap();
    t.stage.tick();
    assert_eq!(t.stage.state().0, 4_700);
    assert!(!t.stage.is_busy());
}

#[test]
fn a_payment_the_bag_does_not_cover_is_refused_at_once() {
    let bound = ItemInstance {
        flag: ItemFlag::ItemFlagBound,
        ..potions(2, 20)
    };
    let mut t = table(&[(0, potions(1, 5)), (1, bound)]);
    let before = t.stage.state();
    for (side, reason) in [
        (gold(5_001), SocialRefusal::NotEnoughGold),
        (
            gives(Handing::Kind {
                item: SWORD,
                count: 1,
            }),
            SocialRefusal::NotEnoughItems,
        ),
        (
            gives(Handing::Kind {
                item: POTION,
                count: 6,
            }),
            SocialRefusal::Untradeable,
        ),
        (
            gives(Handing::Of {
                serial: ItemSerial(2),
                count: 1,
            }),
            SocialRefusal::Untradeable,
        ),
        (
            gives(Handing::Of {
                serial: ItemSerial(1),
                count: 6,
            }),
            SocialRefusal::NotEnoughItems,
        ),
        // One piece was used since it was asked for; it is another item now; it is bound.
        (exactly(potions(1, 6), 2), SocialRefusal::Busy),
        (
            exactly(
                ItemInstance {
                    item: SWORD,
                    ..potions(1, 5)
                },
                1,
            ),
            SocialRefusal::Busy,
        ),
        (exactly(bound, 1), SocialRefusal::Untradeable),
        (exactly(potions(1, 5), 6), SocialRefusal::NotEnoughItems),
        (exactly(potions(9, 5), 1), SocialRefusal::NotEnoughItems),
        (
            gives(Handing::Kind {
                item: POTION,
                count: 0,
            }),
            SocialRefusal::Invalid,
        ),
    ] {
        let mut end = t.ask(side.clone());
        assert_eq!(ended(&mut end), refused(reason), "{side:?}");
    }
    assert!(t.jobs.try_recv().is_err(), "nothing was queued");
    assert_eq!(t.stage.state(), before);
    assert!(!t.stage.is_busy());
}

/// The lowest stacks first; a bound one stays, except where the pieces are used up.
#[test]
fn pieces_of_a_kind_leave_the_lowest_free_stacks() {
    let bound = ItemInstance {
        flag: ItemFlag::ItemFlagBound,
        ..potions(2, 20)
    };
    let items = [(0, potions(1, 5)), (1, bound), (2, potions(3, 10))];
    let mut t = table(&items);
    let _end = t.ask(gives(Handing::Kind {
        item: POTION,
        count: 8,
    }));
    t.job().done.send(Ok(())).unwrap();
    t.stage.tick();
    assert_eq!(t.stage.state().1, [(1, 2, 20), (2, 3, 7)]);

    let mut t = table(&items);
    let _end = t.ask(gives(Handing::UsedUp {
        item: POTION,
        count: 8,
    }));
    t.job().done.send(Ok(())).unwrap();
    t.stage.tick();
    assert_eq!(t.stage.state().1, [(1, 2, 17), (2, 3, 10)]);
}

#[test]
fn a_payment_for_another_admission_is_refused() {
    let mut t = table(&[]);
    let mut end = t.ask_as(AdmissionId::new(9), gold(300));
    assert_eq!(ended(&mut end), refused(SocialRefusal::NotPlaying));
    assert!(t.jobs.try_recv().is_err());
}

/// Two payments and room for one job: the second one ends as refused, and only its gold is free.
#[test]
fn a_full_persistence_queue_refuses_the_payment() {
    let mut t = table_with(&[], 1, Arc::new(NoTransfers));
    let mut first = t.ask(gold(3_000));
    let mut second = t.ask(gold(1_000));
    assert_eq!(ended(&mut second), refused(SocialRefusal::Busy));
    assert!(first.try_recv().is_err());
    // The first one still holds its gold.
    let mut third = t.ask(gold(2_001));
    assert_eq!(ended(&mut third), refused(SocialRefusal::NotEnoughGold));
    t.job().done.send(Ok(())).unwrap();
    t.stage.tick();
    assert_eq!(t.stage.state().0, 2_000);
}

/// An ordinary Exchange runs again with a new serial (K58). A payment does not: its record has another
/// half, which the instance does not know.
#[test]
fn a_payment_with_a_taken_serial_is_not_run_again() {
    let mut t = table(&[]);
    let _end = t.ask(CharacterSide {
        gold_delta: 0,
        give: Handing::Nothing,
        receive: vec![Receive::New(NewItem::plain(POTION, 3, 0))],
        reason: EconomyReason::ItemGain(EGiveItemType::AuctionHouse),
        counterpart: Counterpart::None,
    });
    let taken = ItemTxnFailure::SerialTaken(ItemSerial(5_000));
    t.job().done.send(Err(taken)).unwrap();
    t.stage.tick();
    assert!(t.jobs.try_recv().is_err(), "no second run");
    assert_eq!(t.stage.state(), (5_000, Vec::new()));
    assert!(!t.stage.is_busy());
}

/// `transfer_waits_for_the_clan_job`: the player leaves only after the payment ended, and pays nothing new
/// on the way out.
#[test]
fn a_leave_waits_for_the_payment() {
    let mut t = table(&[]);
    let _end = t.ask(gold(300));
    let leave = InstanceInput::PlayerLeave {
        character: HERO,
        admission: ADMISSION,
        reason: LeaveReason::Transfer,
    };
    t.stage.tx.try_send(leave).unwrap();
    t.stage.tick();
    assert_eq!(t.stage.instance.player_count(), 1);
    let mut late = t.ask(gold(1));
    assert_eq!(ended(&mut late), refused(SocialRefusal::ChangingZone));
    t.job().done.send(Ok(())).unwrap();
    t.stage.tick();
    t.stage.tick();
    assert_eq!(t.stage.instance.player_count(), 0);
}

fn tag(name: &str) -> SocialUpdate {
    SocialUpdate::Clan(Some(Arc::new(ClanTag {
        id: CLAN,
        name: name.to_owned(),
        authority: ro_db::clan::ClanAuthority::Member,
        grade: 1,
        cape: None,
        alliance: None,
        bonuses: Vec::new(),
    })))
}

#[test]
fn an_old_update_never_overwrites_a_newer_one() {
    let mut t = table(&[]);
    let (lost_tx, mut lost) = mpsc::unbounded_channel();
    for (version, update, name) in [
        (5, tag("new"), Some("new")),
        (4, tag("old"), Some("new")),
        (6, SocialUpdate::Clan(None), None),
        (5, tag("new"), None),
    ] {
        let receipt = Receipt::new(HERO, lost_tx.clone());
        let projection = Projection::new(version, update, receipt);
        t.stage.give(ADMISSION, SocialInput::Update(projection));
        t.stage.tick();
        let clan = t.stage.instance.clan_of(HERO);
        assert_eq!(clan.map(|clan| clan.name.as_str()), name, "{version}");
    }
    assert!(lost.try_recv().is_err(), "every update arrived");
}

/// A port whose queue is full at first.
#[derive(Debug, Default)]
struct Shy {
    is_open: AtomicBool,
    entered: std::sync::Mutex<Vec<Asker>>,
}

impl<C> Port<C> for Shy {
    fn send(&self, _by: Asker, _command: C) -> bool {
        false
    }

    fn entered(&self, by: Asker) -> bool {
        let is_open = self.is_open.load(Ordering::SeqCst);
        if is_open {
            self.entered.lock().unwrap().push(by);
        }
        is_open
    }
}

/// Takes no shown item.
#[derive(Debug)]
struct NoShows;

impl ShowPort for NoShows {
    fn show(&self, _shown: ShownItem) -> bool {
        false
    }
}

#[derive(Debug)]
struct Ports(ActorPorts);

impl TransferPort for Ports {
    fn serves(&self, _zone: ZoneId) -> bool {
        false
    }

    fn request(&self, _request: TransferRequest) {}

    fn social(&self) -> Option<&ActorPorts> {
        Some(&self.0)
    }
}

#[test]
fn an_entered_player_is_reported_until_the_service_hears_it() {
    let shy = Arc::new(Shy::default());
    let market = Arc::new(Shy::default());
    let ports = ActorPorts {
        clan: shy.clone(),
        shows: Arc::new(NoShows),
        market: market.clone(),
        merchants: tokio::sync::watch::channel(Default::default()).1,
        rules: ro_game::social::market::MarketRules::default(),
    };
    let mut t = table_with(&[], 8, Arc::new(Ports(ports)));
    t.stage.tick();
    t.stage.tick();
    assert!(shy.entered.lock().unwrap().is_empty());
    market.is_open.store(true, Ordering::SeqCst);
    shy.is_open.store(true, Ordering::SeqCst);
    t.stage.tick();
    t.stage.tick();
    let entered = shy.entered.lock().unwrap().clone();
    assert_eq!(
        entered,
        [Asker {
            character: HERO,
            admission: ADMISSION
        }],
        "once"
    );
    // Each service hears it by itself: a full queue of one keeps nothing from the other.
    assert_eq!(market.entered.lock().unwrap().len(), 1);
}
