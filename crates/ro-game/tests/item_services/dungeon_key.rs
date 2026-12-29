//! The key of a dungeon at the door (Phase 7 Task 10): it leaves the bag with the commit that writes the
//! room record, and only then. The test is the desk that asks for it and the writer that commits. With it
//! the dungeon requests the instance answers itself.

use std::time::Duration;

use jiff::Timestamp;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_db::{
    EconomyLogEntry, EnterBatch, EnteringCharacter, EntryCharge, EventRoomRunId, RewardWrite,
};
use ro_game::event::dungeon::port::{
    DungeonDesk, DungeonInput, DungeonRequest, KeyPayment, MemberFacts, MemberQuestion,
};
use ro_game::instance::InstanceInput;
use ro_game::item::ItemTxnFailure;
use ro_game::moderation::punishment::Punishments;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::enums::{EDungeonType, ItemFlag, ServerEconomyReason};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{Clock, ZoneId};
use tokio::sync::{mpsc, oneshot};

use crate::{ORB, Services, flagged, held, inv, services};

/// The key is played by a stackable item the content of these tests has.
const KEY: ro_util::ItemId = ORB;
const ROOM: EventRoomRunId = EventRoomRunId(77);

impl Services {
    fn say(&mut self, input: DungeonInput) {
        self.h
            .inbound
            .try_send(InstanceInput::Dungeon(Box::new(input)))
            .unwrap();
        self.h.tick();
    }

    fn desk(&mut self) -> (DungeonDesk, mpsc::Receiver<DungeonRequest>) {
        let (desk, asked) = mpsc::channel(4);
        self.say(DungeonInput::Connect(desk.clone()));
        (desk, asked)
    }

    fn entry(&self) -> EnterBatch {
        EnterBatch {
            run: ROOM,
            room_type: 4,
            members: vec![EnteringCharacter {
                character: self.player().character,
                team: 0,
                charge: EntryCharge::Item {
                    item: KEY,
                    count: 1,
                },
            }],
            at: Timestamp::from_millisecond(self.h.clock.unix_millis()).unwrap(),
        }
    }

    fn pay(&mut self) -> oneshot::Receiver<bool> {
        let (reply, answer) = oneshot::channel();
        let payment = KeyPayment {
            character: self.player().character,
            key: KEY,
            entry: self.entry(),
            reply,
        };
        self.say(DungeonInput::PayKey(payment));
        answer
    }

    fn facts(&mut self) -> MemberFacts {
        let (reply, mut answer) = oneshot::channel();
        self.say(DungeonInput::Ask(MemberQuestion {
            character: self.player().character,
            key: Some(KEY),
            reply,
        }));
        answer.try_recv().unwrap()
    }

    fn keys(&self) -> u32 {
        self.items().iter().map(|(_, held)| held.amount).sum()
    }
}

#[tokio::test]
async fn key_and_entry_move_together() {
    let mut s = services().await;
    s.set_items(&[(inv(3), held(50, KEY, 2))]);
    let mut paid = s.pay();
    let job = s.next_item_job();
    assert_eq!(
        job.record.reward.as_deref(),
        Some(&RewardWrite::EnterRoom(s.entry()))
    );
    let [EconomyLogEntry::Item { amount, reason, .. }] = job.record.log.as_slice() else {
        panic!("one log row: {:?}", job.record.log);
    };
    assert_eq!(amount.get(), -1);
    assert_eq!(
        reason.get(),
        i16::try_from(u16::from(ServerEconomyReason::DungeonKey)).unwrap()
    );
    // Before the commit nothing has happened.
    assert!(paid.try_recv().is_err());
    assert_eq!(s.keys(), 2);
    // Its stack is locked, so a second request finds the player busy.
    let mut twice = s.pay();
    assert_eq!(twice.try_recv(), Ok(false));
    s.no_item_job();
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(paid.try_recv(), Ok(true));
    assert_eq!(s.keys(), 1);
}

#[tokio::test]
async fn a_refused_key_stays_in_the_bag() {
    let mut s = services().await;
    s.set_items(&[(inv(3), held(50, KEY, 1))]);
    let mut paid = s.pay();
    let job = s.next_item_job();
    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    s.h.tick();
    assert_eq!(paid.try_recv(), Ok(false));
    assert_eq!(s.keys(), 1);
}

#[tokio::test]
async fn only_a_plain_key_opens_a_dungeon() {
    let mut s = services().await;
    s.set_items(&[(
        inv(3),
        flagged(held(50, KEY, 5), ItemFlag::ItemFlagSoulbound),
    )]);
    assert_eq!(s.facts().keys, 0);
    let mut paid = s.pay();
    assert_eq!(paid.try_recv(), Ok(false));
    s.no_item_job();
    s.set_items(&[
        (inv(3), held(50, KEY, 5)),
        (
            inv(4),
            flagged(held(51, KEY, 5), ItemFlag::ItemFlagSoulbound),
        ),
    ]);
    let facts = s.facts();
    assert_eq!(facts.keys, 5);
    assert_eq!(facts.account, s.player().account);
    assert!(facts.is_alive && !facts.is_busy && !facts.is_in_room);
}

// covers: rpc:ModularPlayerCharacter_C.ClientGetDungoenRemainingEntrance
// covers: rpc:ModularPlayerCharacter_C.ServerGetDungoenRemainingEntrance
#[tokio::test]
async fn a_question_reaches_the_desk_and_its_answer_the_client() {
    let mut s = services().await;
    let (_desk, mut asked) = s.desk();
    let zone = 17_000;
    let question = pawn::ServerGetDungoenRemainingEntranceParams {
        dungeon_port: Some(zone),
    };
    s.pawn_rpc(&question);
    let character = s.player().character;
    assert!(matches!(
        asked.try_recv(),
        Ok(DungeonRequest::Remaining { by, zone: ZoneId(port), .. })
            if by == character && port == zone
    ));
    // Asked again at once: not taken.
    s.pawn_rpc(&question);
    assert!(asked.try_recv().is_err());
    s.h.clock.advance(Duration::from_millis(500));
    s.pawn_rpc(&question);
    assert!(asked.try_recv().is_ok());
    let mark = s.mark();
    s.say(DungeonInput::Tell {
        character,
        notice: ro_game::event::dungeon::port::DungeonNotice::Remaining((true, 1)),
    });
    assert_eq!(
        s.pawn_calls::<pawn::ClientGetDungoenRemainingEntranceParams>(mark),
        [pawn::ClientGetDungoenRemainingEntranceParams {
            can_open: true,
            remaining: Some(1),
        }]
    );
}

// covers: rpc:ModularPlayerCharacter_C.Server_Dungeon_Reset_Item
#[tokio::test]
async fn item_reset_without_an_item_id_is_refused() {
    let mut s = services().await;
    let (_desk, mut asked) = s.desk();
    // The second one comes too soon: neither a line nor a log entry.
    for _ in 0..2 {
        s.pawn_rpc(&pawn::ServerDungeonResetItemParams { item_id: None });
    }
    assert!(asked.try_recv().is_err());
    s.no_item_job();
    assert_eq!(
        s.lines().await,
        [(
            "Dungeon entries cannot be reset with an item.".to_owned(),
            false
        )]
    );
}

// covers: rpc:MMOPlayerController_C.reducePlayerHak
#[tokio::test]
async fn entry_request_from_the_client_counts_nothing() {
    let mut s = services().await;
    let (_desk, mut asked) = s.desk();
    s.controller_rpc(&ro_protocol::rpcs::mmo_player_controller_c::ReducePlayerHakParams {});
    assert!(asked.try_recv().is_err());
    s.no_item_job();
    assert_eq!(s.lines().await, []);
}

/// The instance tells the player itself and does not trouble the desk; what it says of the player follows the clock.
// covers: rpc:ModularPlayerCharacter_C.Server_RegisterIntoDungeonMap
#[tokio::test]
async fn a_punished_player_asks_for_no_dungeon() {
    let mut s = services().await;
    let (_desk, mut asked) = s.desk();
    for (kind, dungeon) in [
        (Kind::PunishmentSoloDungeon, EDungeonType::Solo),
        (Kind::PunishmentGroupDungeon, EDungeonType::Group),
    ] {
        let register = pawn::ServerRegisterIntoDungeonMapParams {
            dungeon_port: Some(17_000),
            dungeon_type: Some(dungeon),
            dungeon_difficulty: None,
            players_counter: None,
        };
        let now = Timestamp::from_millisecond(s.h.clock.unix_millis()).unwrap();
        let row = PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(s.player().character),
            kind: i16::from(u8::from(kind)),
            starts_at: now,
            ends_at: Some(now + Duration::from_secs(10)),
        };
        s.player_mut().punishments = std::sync::Arc::new(Punishments::from_rows(&[row]));
        let facts = s.facts();
        let is_solo = dungeon == EDungeonType::Solo;
        assert_eq!(
            (facts.is_solo_punished, facts.is_group_punished),
            (is_solo, !is_solo)
        );
        let mark = s.mark();
        s.pawn_rpc(&register);
        let told = s.pawn_calls::<pawn::ClientUpdatePunishmentParams>(mark);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].punishment_type, Some(kind));
        assert!(asked.try_recv().is_err());
        // At its end it holds no more.
        s.h.clock.advance(Duration::from_secs(10));
        s.pawn_rpc(&register);
        assert!(
            matches!(asked.try_recv(), Ok(DungeonRequest::Enter { kind, .. }) if kind == dungeon)
        );
        s.h.clock.advance(Duration::from_secs(1));
    }
}

/// The pool and the reset of the dungeon window reach the desk with who asks, the dungeon and the difficulty.
// covers: rpc:ModularPlayerCharacter_C.ServerGroupDungeonPoolReg rpc:ModularPlayerCharacter_C.ServerResetGroupDungeon
#[tokio::test]
async fn the_pool_and_the_reset_reach_the_desk() {
    let mut s = services().await;
    let (_desk, mut asked) = s.desk();
    let character = s.player().character;
    s.pawn_rpc(&pawn::ServerGroupDungeonPoolRegParams {
        dungeon_port: Some(9000),
        dungeon_difficulty: Some(ro_protocol::enums::EDungeonDifficulty::Hard),
        players_count: None,
    });
    assert!(matches!(
        asked.try_recv(),
        Ok(DungeonRequest::Pool { by, zone: ZoneId(9000), difficulty })
            if by == character && difficulty == ro_protocol::enums::EDungeonDifficulty::Hard
    ));
    s.h.clock.advance(Duration::from_millis(500));
    s.pawn_rpc(&pawn::ServerResetGroupDungeonParams {});
    assert!(matches!(
        asked.try_recv(),
        Ok(DungeonRequest::Reset { by }) if by == character
    ));
}
