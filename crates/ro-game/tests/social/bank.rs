//! The Clan Bank with one member at a time (Phase 6 Task 12c): who may use it, how a session ends, slots and
//! parts of stacks, and the coins. Memory is compared with the repository after every step.

use super::building::{open_bank, whole};
use super::whole::Whole;
use super::*;
use jiff::SignedDuration;
use ro_game::social::clan::bank_desk::{BankDesk, BankRequest, BankTopic, BankWord, Hands, Reply};
use ro_game::social::clan::wire::ClanCall;
use ro_game::social::clan::{BankRules, NewsKind};
use ro_protocol::enums::{
    EBankaServer as Operation, EClanBankaCloseReason as CloseReason, EClanBankaLogOpType as LogOp,
    EClanBankaPortalResult as Code,
};

/// A bank of three slots for a clan of any grade.
fn three_slots(rules: ClanRules) -> ClanRules {
    let rules = open_bank(rules);
    ClanRules {
        bank: BankRules {
            slots: 3,
            ..rules.bank
        },
        ..rules
    }
}

/// The session of the default rules.
const SESSION_S: i64 = 120;

impl Whole {
    /// The leader holds `items`, the clan has its premium, and the leader is at the bank.
    async fn banking(items: &[(u16, ItemInstance)]) -> Self {
        let mut w = Self::led(three_slots, items).await;
        w.done(ClanCommand::BuyPremium).await;
        w.at_bank(w.f.leader).await;
        w
    }

    /// (slot, pieces) of the bank, by slot.
    async fn banked(&self) -> Vec<(i32, i32)> {
        let clan = self.clan().await;
        let bank = clan.bank.iter();
        bank.map(|held| (held.slot_number, held.amount)).collect()
    }
}

fn put(item: ItemInstance, count: u32, slot: i32) -> ClanCommand {
    ClanCommand::BankDeposit {
        item: Box::new(item),
        count,
        slot: Some(slot),
    }
}

/// `two_members_never_use_the_bank_at_once`: the second one is told who has it, and gets it when the first
/// one closes it.
#[tokio::test(start_paused = true)]
async fn the_bank_has_one_user_at_a_time() {
    let mut w = Whole::banking(&[]).await;
    let (leader, member) = (w.f.leader, w.f.member);
    let second = w.asks(member, ClanCommand::BankOpen).await;
    let in_use = ClanAnswer::BankInUse {
        by: leader,
        name: "leader_hero".to_owned(),
    };
    assert_eq!(second, Ok(in_use));
    let coins = w.asks(member, ClanCommand::BankCoins(1)).await;
    assert_eq!(coins, Err(SocialRefusal::BankNotOpen));
    // Who closes a bank it does not have open closes nothing.
    let answer = w.asks(member, ClanCommand::BankClose).await;
    assert_eq!(answer, Ok(ClanAnswer::Done));
    w.done(ClanCommand::BankCoins(1)).await;
    w.done(ClanCommand::BankClose).await;
    let closed = w.refused(ClanCommand::BankCoins(1)).await;
    assert_eq!(closed, SocialRefusal::BankNotOpen);
    let Ok(ClanAnswer::Bank {
        clan,
        can_withdraw,
        has_premium,
        remaining,
    }) = w.asks(member, ClanCommand::BankOpen).await
    else {
        panic!("the bank is free");
    };
    assert_eq!(clan.clan.balances.bank_gold, 1);
    assert_eq!((can_withdraw, has_premium), (false, true));
    assert_eq!(remaining, SignedDuration::from_secs(SESSION_S));
}

/// Leaving the zone, the clan or the time behind frees the bank.
#[tokio::test(start_paused = true)]
async fn a_session_ends_with_its_holder() {
    let mut w = Whole::banking(&[]).await;
    let (leader, member, scout) = (w.f.leader, w.f.member, w.f.scout);
    let free =
        |answer: Result<ClanAnswer, SocialRefusal>| matches!(answer, Ok(ClanAnswer::Bank { .. }));

    w.done(ClanCommand::Gone).await;
    assert!(free(w.asks(member, ClanCommand::BankOpen).await), "logout");
    let kick = ClanCommand::Kick(MemberRef::Id(member));
    w.done(kick).await;
    assert!(free(w.asks(scout, ClanCommand::BankOpen).await), "kick");
    let answer = w.asks(scout, ClanCommand::Leave).await;
    assert_eq!(answer, Ok(ClanAnswer::Done));
    assert!(free(w.asks(leader, ClanCommand::BankOpen).await), "leave");
}

/// The time counts from the opening. It frees the bank whether the sweep ran or not, and its holder is told
/// once.
#[tokio::test(start_paused = true)]
async fn a_session_ends_with_its_time() {
    let mut w = Whole::banking(&[]).await;
    let member = w.f.member;
    let seconds = |s: i64| Duration::from_secs(u64::try_from(s).unwrap());
    w.f.clock.advance(seconds(SESSION_S - 1));
    w.done(ClanCommand::BankCoins(1)).await;
    w.f.clock.advance(seconds(1));
    let late = w.refused(ClanCommand::BankCoins(1)).await;
    assert_eq!(late, SocialRefusal::BankNotOpen, "use does not renew it");
    let answer = w.asks(member, ClanCommand::BankOpen).await;
    assert!(matches!(answer, Ok(ClanAnswer::Bank { .. })), "{answer:?}");

    while w.f.news.try_recv().is_ok() {}
    w.later(SESSION_S - 1).await;
    assert!(w.f.news.try_recv().is_err(), "still open");
    w.later(1).await;
    let news = w.f.news.try_recv().unwrap();
    assert!(news.to == member && matches!(news.kind, NewsKind::BankClosed));
    w.later(1).await;
    assert!(w.f.news.try_recv().is_err(), "told once");
}

/// A part becomes a stack of its own, pieces join their like, a stack changes places, and a part comes out.
#[tokio::test(start_paused = true)]
async fn pieces_go_to_the_slot_that_is_named() {
    let sword = ItemInstance::plain(ItemSerial(91), SWORD, 1, 7);
    let mut w = Whole::banking(&[(0, potions(90, 10)), (1, sword)]).await;
    w.done(put(potions(90, 10), 4, 2)).await;
    assert_eq!(w.banked().await, [(2, 4)]);
    assert_eq!(w.held(0).unwrap().amount, 6);
    // Without a slot they join; a full stack of the bag that joins is gone.
    w.done(whole(potions(90, 6))).await;
    assert_eq!(w.banked().await, [(2, 10)]);
    assert_eq!(w.held(0), None);
    for (command, reason) in [
        (put(sword, 1, 2), SocialRefusal::BankSlotTaken),
        (put(sword, 1, 3), SocialRefusal::Invalid),
        (put(sword, 1, -1), SocialRefusal::Invalid),
        (put(sword, 0, 0), SocialRefusal::Invalid),
        (put(sword, 2, 0), SocialRefusal::NotEnoughItems),
    ] {
        let what = format!("{command:?}");
        assert_eq!(w.refused(command).await, reason, "{what}");
    }
    w.done(put(sword, 1, 0)).await;
    let bank = w.clan().await.bank.clone();
    let stack = ItemSerial(bank[1].serial);
    assert_ne!(stack, ItemSerial(90), "a part has a number of its own");
    let to = |to| ClanCommand::BankMove {
        slot: 2,
        serial: stack,
        to,
    };
    w.done(to(0)).await;
    assert_eq!(w.banked().await, [(0, 10), (2, 1)]);
    let old_view = w.refused(to(1)).await;
    assert_eq!(old_view, SocialRefusal::NoBankItem);

    let take = |count| ClanCommand::BankWithdraw {
        slot: 0,
        serial: stack,
        count,
        into: None,
    };
    assert_eq!(w.refused(take(11)).await, SocialRefusal::NotEnoughItems);
    assert_eq!(w.refused(take(0)).await, SocialRefusal::Invalid);
    w.done(take(3)).await;
    assert_eq!(w.banked().await, [(0, 7), (2, 1)]);
    let held = w.held(0).unwrap();
    assert_eq!((held.item, held.amount), (POTION, 3));
    assert_ne!(held.serial, stack);
    w.done(take(7)).await;
    assert_eq!(w.banked().await, [(2, 1)]);
}

/// What comes out goes into the bag slot the client names (`TargetSlot`) when that slot is free or holds its
/// like with room for all of it; else it finds a place as without a slot.
#[tokio::test(start_paused = true)]
async fn a_withdrawal_goes_into_the_slot_that_is_named() {
    let mut w = Whole::banking(&[(0, potions(90, 10)), (3, potions(93, 2))]).await;
    w.done(put(potions(90, 10), 10, 0)).await;
    let stack = ItemSerial(w.clan().await.bank[0].serial);
    let take = |count, into| ClanCommand::BankWithdraw {
        slot: 0,
        serial: stack,
        count,
        into: Some(slot(into)),
    };
    w.done(take(4, 6)).await;
    assert_eq!(w.held(6).map(|held| held.amount), Some(4), "a free slot");
    assert_eq!(w.held(3).map(|held| held.amount), Some(2));
    w.done(take(3, 3)).await;
    assert_eq!(w.held(3).map(|held| held.amount), Some(5), "its like");
    // The rest leaves whole under its own serial, which joins no stack: the first free slot.
    w.done(take(3, 3)).await;
    assert!(w.banked().await.is_empty());
    let held = w.held(0).unwrap();
    assert_eq!((held.serial, held.amount), (stack, 3));
    assert_eq!(w.held(3).map(|held| held.amount), Some(5));
}

/// `coins_of_the_bank_are_no_donation`, `a_member_cannot_take_coins`, `a_disband_with_coins_is_refused`.
#[tokio::test(start_paused = true)]
async fn the_coins_of_the_bank_are_not_the_treasury() {
    let mut w = Whole::banking(&[]).await;
    assert_eq!(
        w.refused(ClanCommand::BankCoins(0)).await,
        SocialRefusal::Invalid
    );
    let much = w.refused(ClanCommand::BankCoins(2_100_000_001)).await;
    assert_eq!(much, SocialRefusal::BankFull);
    let too_poor = w.refused(ClanCommand::BankCoins(START_GOLD + 1)).await;
    assert_eq!(too_poor, SocialRefusal::NotEnoughGold);
    w.done(ClanCommand::BankCoins(300)).await;
    assert_eq!(w.stage.state().0, START_GOLD - 300);
    let clan = w.clan().await;
    assert_eq!(
        (clan.clan.balances.gold, clan.clan.balances.bank_gold),
        (0, 300)
    );
    assert!(clan.members.iter().all(|m| m.donated.bank_gold == 0));
    let end = w.refused(ClanCommand::Disband).await;
    assert_eq!(end, SocialRefusal::BankNotEmpty);
    let empty = w.refused(ClanCommand::BankCoins(-301)).await;
    assert_eq!(empty, SocialRefusal::BankTooPoor);
    w.done(ClanCommand::BankCoins(-300)).await;
    assert_eq!(w.stage.state().0, START_GOLD);

    w.done(ClanCommand::BankCoins(5)).await;
    w.done(ClanCommand::BankClose).await;
    w.at_bank(w.f.member).await;
    let by_member = w.asks(w.f.member, ClanCommand::BankCoins(-5)).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
}

/// Moving a stack inside the bank is the leader's and the assistants', as the official log has a number for a
/// denied move; a second opening does not renew the time.
#[tokio::test(start_paused = true)]
async fn a_member_only_puts_things_in() {
    let sword = ItemInstance::plain(ItemSerial(91), SWORD, 1, 7);
    let mut w = Whole::banking(&[(1, sword)]).await;
    w.done(put(sword, 1, 0)).await;
    w.f.clock.advance(Duration::from_secs(20));
    let again = w.asks(w.f.leader, ClanCommand::BankOpen).await;
    let Ok(ClanAnswer::Bank { remaining, .. }) = again else {
        panic!("still its own: {again:?}");
    };
    assert_eq!(remaining, SignedDuration::from_secs(SESSION_S - 20));
    w.done(ClanCommand::BankClose).await;
    w.at_bank(w.f.member).await;
    let move_it = ClanCommand::BankMove {
        slot: 0,
        serial: ItemSerial(91),
        to: 1,
    };
    let denied = w.asks(w.f.member, move_it).await;
    assert_eq!(denied, Err(SocialRefusal::NotAllowed));
}

/// `EClanBankaCloseReason`: the holder is told why, once, whatever ended its session.
#[tokio::test(start_paused = true)]
async fn the_holder_hears_why_its_session_ended() {
    let closed = |events: Vec<(CharacterId, ClanEvent)>| -> Vec<(CharacterId, CloseReason)> {
        let told = events.into_iter().filter_map(|(to, event)| match event {
            ClanEvent::BankClosed(reason) => Some((to, reason)),
            _ => None,
        });
        told.collect()
    };
    // Kicked: the holder, not the one who kicks.
    let mut w = Whole::banking(&[]).await;
    let (leader, member) = (w.f.leader, w.f.member);
    w.done(ClanCommand::BankClose).await;
    w.at_bank(member).await;
    w.f.events();
    let kick = ClanCommand::Kick(MemberRef::Id(member));
    let kicked = w.f.ask(leader, kick);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(closed(w.f.events()), [(member, CloseReason::LeftClan)]);
    kicked.await.unwrap().unwrap();

    // The time.
    w.at_bank(leader).await;
    w.f.events();
    w.f.clock
        .advance(Duration::from_secs(SESSION_S.unsigned_abs()));
    for expected in [Some((leader, CloseReason::SessionExpired)), None] {
        let sweep = w.f.ask(CharacterId(0), ClanCommand::EndBankSessions);
        sweep.await.unwrap().unwrap();
        assert_eq!(closed(w.f.events()), Vec::from_iter(expected), "told once");
    }

    // The premium: the coins that lie there can still be taken out, in a new session.
    w.at_bank(leader).await;
    w.done(ClanCommand::BankCoins(5)).await;
    w.done(ClanCommand::BankClose).await;
    let ends = w.clan().await.clan.premium_ends_at.unwrap();
    let left = ends
        .duration_since(Timestamp::from_millisecond(w.f.clock.unix_millis()).unwrap())
        .as_secs();
    w.f.clock
        .advance(Duration::from_secs((left - 10).unsigned_abs()));
    w.at_bank(leader).await;
    w.f.events();
    w.f.clock.advance(Duration::from_secs(10));
    let sweep = w.f.ask(CharacterId(0), ClanCommand::EndBankSessions);
    sweep.await.unwrap().unwrap();
    assert_eq!(
        closed(w.f.events()),
        [(leader, CloseReason::PremiumExpired)]
    );
    w.at_bank(leader).await;
    let sweep = w.f.ask(CharacterId(0), ClanCommand::EndBankSessions);
    sweep.await.unwrap().unwrap();
    assert!(closed(w.f.events()).is_empty(), "opened without a premium");
    assert_eq!(
        w.refused(ClanCommand::BankCoins(1)).await,
        SocialRefusal::BankClosed
    );
    w.done(ClanCommand::BankCoins(-5)).await;
}

/// The window of the leader's client, between its calls and the owner, with the player's real bag.
struct Window {
    w: Whole,
    desk: BankDesk,
}

impl Window {
    async fn new(items: &[(u16, ItemInstance)]) -> Self {
        let mut w = Whole::led(three_slots, items).await;
        w.done(ClanCommand::BuyPremium).await;
        Self {
            w,
            desk: BankDesk::default(),
        }
    }

    fn hands<T>(
        &mut self,
        act: impl FnOnce(&mut BankDesk, Hands<'_>, std::time::Instant) -> T,
    ) -> T {
        let items = content().items;
        let player = &self
            .w
            .stage
            .instance
            .player(self.w.stage.hero)
            .unwrap()
            .player;
        let hands = Hands {
            inventory: &player.inventory,
            gold: player.gold,
            items: &items,
            zone: player.server_zone,
            blocked: false,
        };
        act(&mut self.desk, hands, self.w.f.clock.now())
    }

    /// Every call that answers `request`, and the numbers for the log.
    async fn client(&mut self, request: BankRequest) -> (Vec<ClanCall>, Vec<LogOp>) {
        let mut reply = self.hands(|desk, hands, now| desk.request(request, hands, true, now));
        let mut calls = Vec::new();
        let mut log = Vec::new();
        loop {
            let Reply {
                calls: more,
                ask,
                log: op,
                ..
            } = reply;
            calls.extend(more);
            log.extend(op);
            let Some(command) = ask else {
                return (calls, log);
            };
            let by = Asker {
                character: self.w.f.leader,
                admission: ADMISSION,
            };
            assert!(Port::send(&self.w.f.handle, by, command));
            let Some(word) = self.word().await else {
                return (calls, log);
            };
            reply = self.hands(|desk, hands, _| desk.word(word, hands));
        }
    }

    /// Lets everything happen and keeps what the owner has for the window.
    async fn word(&mut self) -> Option<BankWord> {
        let mut word = None;
        for _ in 0..8 {
            tokio::time::sleep(SETTLED).await;
            while let Ok(sent) = self.w.f.wire.try_recv() {
                match sent.input {
                    SocialInput::Bank(answer) => {
                        assert_eq!(sent.admission, Some(ADMISSION));
                        assert_eq!(word.replace(answer), None, "one answer");
                    }
                    input if sent.to == self.w.stage.who => {
                        self.w
                            .stage
                            .give(sent.admission.unwrap_or(ADMISSION), input);
                    }
                    input => input.absent(),
                }
            }
            self.w.stage.tick();
        }
        word
    }
}

fn result_of(calls: &[ClanCall]) -> Option<Code> {
    calls.iter().find_map(|call| match call {
        ClanCall::BankResult(p) => p.result,
        _ => None,
    })
}

/// The calls of client 17.0.0 through the desk, the owner, the player's bag and the writer, and back.
// covers: rpc:ModularPlayerCharacter_C.Server_ClanBankaOpen rpc:ModularPlayerCharacter_C.Server_ClanBankaClose
// covers: rpc:ModularPlayerCharacter_C.Server_ClanBankaIslem rpc:ModularPlayerCharacter_C.Server_ClanBankaGoldIslem
// covers: rpc:ModularPlayerCharacter_C.Client_SendClanBankaList rpc:ModularPlayerCharacter_C.Client_SendClanBankaIslem
// covers: rpc:ModularPlayerCharacter_C.Client_SendClanBankaGoldIslem rpc:ModularPlayerCharacter_C.Client_ClanBankaIslemResult
// covers: rpc:ModularPlayerCharacter_C.Client_ClanBankaInUse rpc:ModularPlayerCharacter_C.Client_ClanBankaClosedByServer
// covers: rpc:ModularPlayerCharacter_C.Client_ClanBankaChanged
#[tokio::test(start_paused = true)]
async fn a_client_uses_the_bank() {
    let mut c = Window::new(&[(0, potions(90, 10))]).await;
    let (calls, _) = c.client(BankRequest::Open).await;
    assert!(matches!(calls[..], [ClanCall::BankList(_)]), "{calls:?}");
    let part = BankRequest::Move {
        operation: Operation::InventoryToBanka,
        bank_slot: 2,
        target_slot: 0,
        amount: 4,
    };
    let (calls, log) = c.client(part).await;
    let ClanCall::BankMoved(moved) = &calls[0] else {
        panic!("{calls:?}");
    };
    let (bank, bag) = (
        moved.bank_item.as_ref().unwrap(),
        moved.target_item.as_ref().unwrap(),
    );
    assert_eq!((bank.slot_number, bank.amount), (2, 4));
    assert_eq!((bag.slot_number, bag.amount), (0, 6));
    assert_eq!(result_of(&calls), Some(Code::Success));
    assert_eq!(log, [LogOp::PutItemStack]);
    assert_eq!(c.w.banked().await, [(2, 4)]);

    let coins = BankRequest::Coins {
        kind: 2,
        amount: 300,
    };
    let (calls, log) = c.client(coins).await;
    let [ClanCall::BankCoins(told)] = &calls[..] else {
        panic!("{calls:?}");
    };
    assert_eq!(
        (told.b_type, told.new_clan_banka_gold, told.new_inv_gold),
        (Some(2), Some(300), Some(START_GOLD - 300))
    );
    assert_eq!(log, [LogOp::PutGold]);

    let out = BankRequest::Move {
        operation: Operation::BankaToInventory,
        bank_slot: 2,
        target_slot: 5,
        amount: 4,
    };
    let (calls, log) = c.client(out).await;
    assert_eq!(result_of(&calls), Some(Code::Success), "{calls:?}");
    assert_eq!(log, [LogOp::TakeItemStack]);
    let ClanCall::BankMoved(moved) = &calls[0] else {
        panic!("{calls:?}");
    };
    let bag = moved.target_item.as_ref().unwrap();
    assert_eq!(moved.target_slot, Some(5), "the slot the client named");
    assert_eq!((bag.slot_number, bag.amount), (5, 4));
    assert!(c.w.banked().await.is_empty());
    let much = BankRequest::Move {
        operation: Operation::InventoryToBanka,
        bank_slot: 0,
        target_slot: 0,
        amount: 1_000,
    };
    let (calls, _) = c.client(much).await;
    assert_eq!(result_of(&calls), Some(Code::NotEnoughItem));

    let (calls, _) = c.client(BankRequest::Close).await;
    assert!(calls.is_empty());
    // Now a member has it.
    c.w.at_bank(c.w.f.member).await;
    let (calls, _) = c.client(BankRequest::Open).await;
    assert!(matches!(calls[..], [ClanCall::BankInUse(_)]), "{calls:?}");
}

/// A request that has nothing to do with the bank is refused as before.
#[tokio::test(start_paused = true)]
async fn only_the_bank_has_answers_of_its_own() {
    let mut c = Window::new(&[]).await;
    let by = Asker {
        character: c.w.f.leader,
        admission: ADMISSION,
    };
    assert!(Port::send(&c.w.f.handle, by, ClanCommand::Leave));
    assert!(Port::send(&c.w.f.handle, by, ClanCommand::BankCoins(1)));
    tokio::time::sleep(SETTLED).await;
    let mut told = Vec::new();
    while let Ok(sent) = c.w.f.wire.try_recv() {
        match sent.input {
            SocialInput::Refused(reason) => told.push(format!("{reason:?}")),
            SocialInput::Bank(BankWord::Refused(topic, reason)) => {
                assert_eq!(topic, BankTopic::Operation);
                told.push(format!("bank {reason:?}"));
            }
            other => other.absent(),
        }
    }
    assert_eq!(told, ["LeaderStays", "bank BankNotOpen"]);
}
