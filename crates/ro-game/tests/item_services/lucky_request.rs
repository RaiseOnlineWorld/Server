//! The pace of the ticket requests (Phase 7 Task 30a): each costs the event service a look at the player.

use std::time::Duration;

use jiff::Timestamp;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::event::message::{EventInput, EventReport, EventReporter, LuckyInput};
use ro_game::instance::InstanceInput;
use ro_game::moderation::punishment::Punishments;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::rpcs::modular_player_character_c as pawn;

use crate::{Services, services};

impl Services {
    /// The player asks over the clan socket.
    fn ask_for_a_ticket(&mut self) {
        let input = LuckyInput::Ask {
            character: self.player().character,
            choice: None,
        };
        self.h
            .inbound
            .try_send(InstanceInput::Event(EventInput::Lucky(input)))
            .unwrap();
        self.h.tick();
    }
}

#[tokio::test]
async fn a_flood_of_ticket_requests_reaches_the_service_once() {
    let mut s = services().await;
    let (reporter, mut reports) = EventReporter::channel();
    s.h.inbound
        .try_send(InstanceInput::Event(EventInput::Connect(reporter)))
        .unwrap();
    let mut joins = move || {
        std::iter::from_fn(|| reports.try_recv().ok())
            .filter(|report| matches!(report, EventReport::LuckyJoin { .. }))
            .count()
    };
    for _ in 0..5 {
        s.ask_for_a_ticket();
    }
    assert_eq!(joins(), 1);
    let wait = ("Wait a moment before the next ticket.".to_owned(), false);
    assert_eq!(s.lines().await, vec![wait; 4]);
    s.h.clock.advance(Duration::from_millis(500));
    s.ask_for_a_ticket();
    assert_eq!(joins(), 1);
}

/// The gift punishment closes the draw before anything is paid; without it the same request goes on.
#[tokio::test]
async fn a_player_whose_gifts_are_forbidden_buys_no_ticket() {
    let mut s = services().await;
    let (reporter, mut reports) = EventReporter::channel();
    s.h.inbound
        .try_send(InstanceInput::Event(EventInput::Connect(reporter)))
        .unwrap();
    let mut joins = move || {
        std::iter::from_fn(|| reports.try_recv().ok())
            .filter(|report| matches!(report, EventReport::LuckyJoin { .. }))
            .count()
    };
    let row = PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Character(s.player().character),
        kind: i16::from(u8::from(Kind::EarnEventGiftPunishment)),
        starts_at: Timestamp::UNIX_EPOCH,
        ends_at: None,
    };
    s.player_mut().punishments = std::sync::Arc::new(Punishments::from_rows(&[row]));
    let mark = s.mark();
    s.ask_for_a_ticket();
    assert_eq!(joins(), 0);
    let told = s.pawn_calls::<pawn::ClientUpdatePunishmentParams>(mark);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].punishment_type, Some(Kind::EarnEventGiftPunishment));
    s.player_mut().punishments = std::sync::Arc::default();
    s.h.clock.advance(Duration::from_millis(500));
    s.ask_for_a_ticket();
    assert_eq!(joins(), 1);
}
