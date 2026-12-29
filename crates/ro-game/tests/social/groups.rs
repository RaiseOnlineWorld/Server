//! Who hears a line of a clan or an alliance, as the clans' owner answers it now, and the items shown to a
//! group (Phase 6 Task 5).

use ro_game::social::{Asking, Group, GroupScope, GroupSource, spawn_item_shows};
use ro_protocol::tcp::{
    ChatItemLink, ChatItemLinkRuneSlot1, ChatItemLinkRuneSlot2, ChatItemLinkRuneSlot3,
    ChatItemLinkRuneSlot4,
};

use super::*;

async fn hearers(clans: &ClanHandle, by: CharacterId, with_ally: bool) -> Option<Group> {
    match clans.ask(by, ClanCommand::Hearers { with_ally }).await {
        Ok(ClanAnswer::Hearers(group)) => group,
        other => panic!("no hearers: {other:?}"),
    }
}

/// A member that leaves is a hearer until its leaving is committed, and from then on neither hears nor
/// speaks. The question is answered while the commit runs.
#[tokio::test(start_paused = true)]
async fn a_member_hears_until_its_leaving_is_committed_and_not_after() {
    let f = Fixture::new().await;
    let all = Group {
        id: f.clan.0,
        members: vec![f.leader, f.member, f.scout],
    };
    assert_eq!(hearers(&f.handle, f.leader, false).await, Some(all.clone()));
    assert_eq!(hearers(&f.handle, f.stranger, false).await, None);

    f.writes.forget_permits(Semaphore::MAX_PERMITS);
    let leaving = f.ask(f.member, ClanCommand::Leave);
    tokio::time::sleep(SETTLED).await;
    assert_eq!(hearers(&f.handle, f.leader, false).await, Some(all));
    f.writes.add_permits(1);
    assert_eq!(leaving.await.unwrap(), Ok(ClanAnswer::Done));
    let rest = Group {
        id: f.clan.0,
        members: vec![f.leader, f.scout],
    };
    assert_eq!(hearers(&f.handle, f.leader, false).await, Some(rest));
    assert_eq!(hearers(&f.handle, f.member, false).await, None);
}

/// Both clans of an alliance hear each other, and only in the alliance chat; its id is that of the clan
/// that leads it. A clan without an ally has no such chat.
#[tokio::test(start_paused = true)]
async fn an_alliance_is_both_clans() {
    let f = Fixture::new().await;
    assert_eq!(hearers(&f.handle, f.leader, true).await, None);
    let founding = Founding {
        name: "Foxes".to_owned(),
        leader: f.stranger,
        type_flag: 0,
        grade: 0,
        symbol: 4,
        recruitment: Recruitment::default(),
    };
    let foxes = ClanRecord {
        character_side: Some(side(f.stranger)),
        ..ClanRecord::of(ClanChange::Found(founding), at())
    };
    let foxes = f.clans.commit(&foxes).await.unwrap().founded.unwrap();
    let ally = ClanChange::FormAlliance {
        parent: f.clan,
        child: foxes,
        left_before: at(),
    };
    f.clans.commit(&ClanRecord::of(ally, at())).await.unwrap();
    // The forming of an alliance is Task 13's: here the owner starts anew with it.
    let (tx, _wire) = mpsc::unbounded_channel();
    let deps = ActorDeps {
        route: Arc::new(Wire(tx)),
        commits: f.commits.clone(),
        clock: f.clock.clone(),
        queue: number(8),
    };
    let clans = Clans::load(f.clans.clone(), Arc::new(content()), ClanRules::default()).await;
    let (handle, _task) = spawn(clans.unwrap(), deps);
    let both = Group {
        id: f.clan.0,
        members: vec![f.leader, f.member, f.scout, f.stranger],
    };
    for by in [f.leader, f.stranger] {
        assert_eq!(hearers(&handle, by, true).await, Some(both.clone()));
    }
    let own = Group {
        id: foxes.0,
        members: vec![f.stranger],
    };
    assert_eq!(hearers(&handle, f.stranger, false).await, Some(own));
}

/// Knows one party, and never answers about a clan.
#[derive(Debug)]
struct OneParty(Vec<CharacterId>);

impl GroupSource for OneParty {
    fn group(&self, member: CharacterId, scope: GroupScope) -> Asking<Option<Group>> {
        let members = self.0.clone();
        Box::pin(async move {
            match scope {
                GroupScope::Party => members
                    .contains(&member)
                    .then_some(Group { id: 3, members }),
                GroupScope::Clan => std::future::pending().await,
                GroupScope::Alliance => None,
            }
        })
    }
}

macro_rules! no_rune {
    ($slot:ident) => {
        $slot {
            is_slot_empty: true,
            is_slot_open: false,
            slot_type: 0,
            slot_value: 0,
            limited_slot: 0,
            ruin_flag: 0,
            ruin_expiration_time: 0,
        }
    };
}

fn record() -> ChatItemLink {
    ChatItemLink {
        sender_actor_id_discarded: 9000,
        sender_name: "Ali".into(),
        my_player_id: 1,
        item_id: SWORD.0,
        item_count: 1,
        item_duration: 0,
        item_rental_time: 0,
        item_expiration_time: 0,
        item_flag: 0,
        item_type: 17,
        chat_type: 18,
        rune_slot1: no_rune!(ChatItemLinkRuneSlot1),
        rune_slot2: no_rune!(ChatItemLinkRuneSlot2),
        rune_slot3: no_rune!(ChatItemLinkRuneSlot3),
        rune_slot4: no_rune!(ChatItemLinkRuneSlot4),
        message_text: "look".into(),
        sender_nation: 1,
        verify_rank: 0,
    }
}

fn shown(by: CharacterId, scope: GroupScope, record: &Arc<ChatItemLink>) -> ShownItem {
    ShownItem {
        by,
        scope,
        record: record.clone(),
    }
}

/// An item shown to a party goes to every member's instance, the player's own too; who is in no party
/// shows it to nobody, and an owner that does not answer stops nobody for ever.
#[tokio::test(start_paused = true)]
async fn an_item_shown_to_a_group_reaches_every_member() {
    let [ali, bora, cem] = [CharacterId(1), CharacterId(2), CharacterId(3)];
    let (tx, mut wire) = mpsc::unbounded_channel();
    let groups = Arc::new(OneParty(vec![ali, bora]));
    let (shows, _task) = spawn_item_shows(groups, Arc::new(Wire(tx)), number(4));
    let record = Arc::new(record());
    assert!(shows.show(shown(cem, GroupScope::Party, &record)));
    assert!(shows.show(shown(ali, GroupScope::Clan, &record)));
    assert!(shows.show(shown(ali, GroupScope::Party, &record)));
    let mut got = Vec::new();
    for _ in 0..2 {
        let sent = wire.recv().await.unwrap();
        let SocialInput::Item(item) = sent.input else {
            panic!("an item: {:?}", sent.input);
        };
        assert_eq!((sent.admission, &item), (None, &record));
        got.push(sent.to);
    }
    assert_eq!(got, [ali, bora]);
    tokio::time::sleep(SETTLED).await;
    assert!(wire.try_recv().is_err(), "once each");
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_of_shown_items_refuses_without_waiting() {
    let (tx, _wire) = mpsc::unbounded_channel();
    let groups = Arc::new(OneParty(Vec::new()));
    let (shows, _task) = spawn_item_shows(groups, Arc::new(Wire(tx)), number(1));
    let record = Arc::new(record());
    assert!(shows.show(shown(CharacterId(1), GroupScope::Clan, &record)));
    assert!(!shows.show(shown(CharacterId(1), GroupScope::Clan, &record)));
}

/// P9-414: a group whose owner is slow to answer holds back no other item show.
#[tokio::test(start_paused = true)]
async fn a_slow_group_holds_back_no_other_show() {
    let [ali, bora] = [CharacterId(1), CharacterId(2)];
    let (tx, mut wire) = mpsc::unbounded_channel();
    let groups = Arc::new(OneParty(vec![ali, bora]));
    let (shows, _task) = spawn_item_shows(groups, Arc::new(Wire(tx)), number(4));
    let record = Arc::new(record());
    let started = tokio::time::Instant::now();
    // The clan's owner never answers this one.
    assert!(shows.show(shown(ali, GroupScope::Clan, &record)));
    assert!(shows.show(shown(ali, GroupScope::Party, &record)));
    for _ in 0..2 {
        wire.recv().await.unwrap();
    }
    let waited = started.elapsed();
    assert!(waited < Duration::from_secs(1), "{waited:?}");
}
