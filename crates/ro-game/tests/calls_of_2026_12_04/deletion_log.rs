//! The client's deletion log (`AddDeleteItemLogCPP`), moved here from `inventory_wire/requests.rs`: client 17.0.0
//! no longer has the call.

use std::sync::{Arc, Mutex};

use ro_game::item::Container;
use ro_game::item::wire::slot_info;
use ro_game::player::ItemSlot;
use ro_protocol::enums::{EItemDeleteOperationType, EItemDeleteType};
use ro_protocol::rpcs::modular_player_character_c as pawn;

use crate::harness::{Wire, wire};

/// A `tracing` writer that keeps every line (the instance logs on the test's thread).
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    fn lines(&self, text: &str) -> Vec<String> {
        self.text()
            .lines()
            .filter(|l| l.contains(text))
            .map(str::to_owned)
            .collect()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn capture_logs() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (captured, tracing::subscriber::set_default(subscriber))
}

/// The inventory as (slot, serial, item, amount).
fn state(w: &Wire) -> Vec<(u16, i64, i32, u32)> {
    w.player()
        .inventory
        .iter(Container::Inventory)
        .map(|(at, item)| (at.index(), item.serial.0, item.item.0, item.amount))
        .collect()
}

/// `AddDeleteItemLogCPP` is the client's own deletion log: decoded and logged, never applied.
// covers: rpc:ModularPlayerCharacter_C.AddDeleteItemLogCPP
#[tokio::test]
async fn the_client_deletion_log_is_logged_not_applied() {
    let mut w = wire().await;
    let (logs, _guard) = capture_logs();
    let before = state(&w);
    let mut deleted = slot_info(&ItemSlot::default());
    deleted.serial_num = 2;
    w.pawn_rpc(&pawn::AddDeleteItemLogCppParams {
        slot_index: Some(1),
        item_slot_info: Some(deleted),
        item_slot_info_new: Some(slot_info(&ItemSlot::default())),
        delete_type: Some(EItemDeleteType::Inv),
        delete_operation_type: Some(EItemDeleteOperationType::DeleteOperationUserSelf),
    });
    assert_eq!(state(&w), before);
    let lines = logs.lines("client item deletion log (not applied)");
    assert_eq!(lines.len(), 1, "{}", logs.text());
    assert!(lines[0].contains("item_serial=2") && lines[0].contains("slot=1"));
}
