//! Exile Island in the instance (K245 (2), Phase 8 Task 19): out of its bank only, nobody leaves by the own wish,
//! and its gate asks the desk for a player who stands at it with the scroll. The sentences:
//! `ro-server`, `tests/content_editor/jail.rs`.

use ro_game::jail::{
    BANK_OUT_ONLY, GATE_REACH_CM, JAIL_ZONE, JailAsk, NO_SCROLL, REDEMPTION_SCROLL, gate_position,
};
use ro_protocol::rpcs::mmo_player_controller_c as pc;

use super::*;

/// A prisoner beside the banker, and what the instance asks.
async fn prisoner() -> (Bank, mpsc::Receiver<JailAsk>) {
    let mut b = at_the_bank_in(JAIL_ZONE, WireDump::off()).await;
    let (desk, asked) = mpsc::channel(8);
    b.h.instance.set_jail_desk(desk);
    (b, asked)
}

#[tokio::test]
async fn things_come_out_of_the_bank_and_none_goes_in() {
    let (mut b, _asked) = prisoner().await;
    b.set_items(&[(inv(0), sword(1)), (bank(9), sword(2))]);
    b.refused((DEPOSIT, 0, 0, 1), Some(BANK_OUT_ONLY)).await;
    b.carried_out((WITHDRAW, 9, 1, 1)).await;

    let npc = b.npc(BANKER);
    b.player_mut().bank_money = Gold(50);
    for (kind, is_done) in [(2, false), (1, true)] {
        b.pawn_rpc(&pawn::BankaGoldIslemServerParams {
            b_type: Some(kind),
            new_gold: Some(10),
            p_target_npc: Some(npc.clone()),
        });
        if is_done {
            b.answer(Ok(()));
        } else {
            b.no_job();
        }
    }
    assert_eq!(
        (b.player().bank_money, b.player().gold),
        (Gold(40), Gold(110))
    );
}

/// The click on the gate (one tick); the lines the player reads.
async fn click(b: &mut Bank) -> String {
    let channel = b.h.pc_channel();
    let field = call(
        &pc::JailEscapeParams { escape_obje: None },
        &udp::MMO_PLAYER_CONTROLLER_C,
    );
    let bunch = b.h.client.actor_calls(channel, false, &[field]);
    b.h.send(&[bunch]);
    let messages = b.h.tcp.drain().await;
    // The texts of the lines: their Debug form shows the bytes, not the words.
    let lines: Vec<&str> = messages
        .iter()
        .filter_map(|m| match m {
            TcpMessage::WriteLogFromServer(line) => Some(line.log_text.to_str().unwrap()),
            _ => None,
        })
        .collect();
    format!("{lines:?}")
}

/// Puts the player at the gate and the scroll into the bag, if asked.
fn at_the_gate(b: &mut Bank, has_scroll: bool) {
    b.set_items(&[]);
    let gate = gate_position(&b.content);
    let player = b.player_mut();
    player.unit.position = gate + Vec3::X * 300.0;
    if has_scroll {
        let scroll = ItemInstance::plain(ItemSerial(77), REDEMPTION_SCROLL, 1, 0);
        player.inventory.place(inv(3), scroll, false).unwrap();
    }
}

// covers: rpc:MMOPlayerController_C.JailEscape
#[tokio::test]
async fn the_gate_asks_only_for_somebody_with_the_scroll_who_stands_there() {
    let (mut b, mut asked) = prisoner().await;
    let character = b.h.character;
    at_the_gate(&mut b, false);
    // Diagnostic (p8-fix3): the lines and the violations when the answer is missing.
    let lines = click(&mut b).await;
    assert!(
        lines.contains(NO_SCROLL),
        "lines {lines}; unexpected {}, refused {}",
        b.violations("unexpected_message"),
        b.violations("refused_call")
    );
    assert!(asked.try_recv().is_err());

    b.pass(std::time::Duration::from_secs(3));
    at_the_gate(&mut b, true);
    click(&mut b).await;
    assert_eq!(asked.try_recv(), Ok(JailAsk::AtTheGate(character)));
    // The scroll stays, and a second click at once asks nothing.
    click(&mut b).await;
    assert!(asked.try_recv().is_err());
    assert_eq!(b.state().len(), 1);
    assert_eq!(b.violations("unexpected_message"), 0.0);

    b.pass(std::time::Duration::from_secs(3));
    at_the_gate(&mut b, true);
    let gate = gate_position(&b.content);
    b.player_mut().unit.position = gate + Vec3::X * (GATE_REACH_CM + 1.0);
    click(&mut b).await;
    assert!(asked.try_recv().is_err());
    assert_eq!(b.violations("unexpected_message"), 1.0, "from afar");

    b.pass(std::time::Duration::from_secs(3));
    at_the_gate(&mut b, true);
    b.player_mut().unit.position = gate + Vec3::X * (GATE_REACH_CM - 1.0);
    click(&mut b).await;
    assert_eq!(asked.try_recv(), Ok(JailAsk::AtTheGate(character)));
}

#[tokio::test]
async fn a_jail_escape_outside_the_jail_changes_nothing() {
    let mut b = at_the_bank().await;
    let (desk, mut asked) = mpsc::channel(8);
    b.h.instance.set_jail_desk(desk);
    at_the_gate(&mut b, true);
    click(&mut b).await;
    assert!(asked.try_recv().is_err());
    assert_eq!(b.violations("unexpected_message"), 1.0);
    b.set_items(&[(inv(0), sword(1))]);
    b.player_mut().unit.position = BANKER_AT;
    b.carried_out((DEPOSIT, 0, 0, 1)).await;
}

/// Every entry tells the desk who came and when it had left the game.
#[tokio::test]
async fn an_entry_tells_the_desk_since_when_the_player_was_away() {
    let (mut b, mut asked) = prisoner().await;
    let at = BANKER_AT + Vec3::Y * 200.0;
    let _other = b.h.zone_login("Mahkum", at).await;
    let JailAsk::Entered {
        character,
        logged_out_at,
    } = asked.try_recv().unwrap()
    else {
        panic!("an entry");
    };
    assert_ne!(character, b.h.character);
    assert_eq!(logged_out_at, None, "a character that never left the game");
}
