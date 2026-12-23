//! The load-time repair of the points (K184 (1), `docs/phase-4/skill-points.md` §7 items 8 and 10):
//! a stored row whose free and spent points do not match its level loads with the reset values and
//! a `warn` line per broken side; a consistent row loads unchanged and quietly; the login record
//! 0x31/0x01 of the repaired character carries the 142 in the wire order `skill_po10 … skill_po0`.

use std::sync::{Arc, Mutex};

use ro_content::PlayerClass;
use ro_db::CharacterRow;
use ro_game::player::Player;
use ro_game::progression::points::class_base_stats;
use ro_protocol::{Dir, TcpMessage, decode_tcp};

use crate::common::{self, player, warrior_row};

/// The 0x31/0x01 point block of a level-80 character after the repair: `skill_po10` … `skill_po1`
/// 0, then `skill_po0` 142, each an `i32` little-endian (our own record; the official one names a
/// player and is not committed).
const POINT_BLOCK_L80: [u8; 44] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 142, 0, 0, 0,
];

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn lines(&self, level: &str, text: &str) -> Vec<String> {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .filter(|l| l.contains(level) && l.contains(text))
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

const REPAIRED: &str = "stored points do not match the level";

/// The warrior row raised to level 80 offline: every skill entry 0, the level-1 stat points 10.
fn level_80_row() -> CharacterRow {
    let mut row = warrior_row();
    row.level = 80;
    row
}

fn encoded(p: &Player) -> Vec<u8> {
    let msg = TcpMessage::InventoryFullSync(p.inventory_sync().unwrap());
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    bytes
}

#[test]
fn a_level_80_row_without_points_loads_repaired_with_a_warn_per_side() {
    let (logs, _guard) = capture_logs();
    let p = player(&level_80_row(), 1);
    assert_eq!(p.skill_points, [142, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(p.stat_points, 287);
    assert_eq!(p.stats, class_base_stats(PlayerClass::Warlord).unwrap());
    let warns = logs.lines("WARN", REPAIRED);
    assert_eq!(warns.len(), 2, "{warns:?}");
    assert!(
        warns
            .iter()
            .any(|l| l.contains("side=\"skill\"") && l.contains("expected=142"))
    );
    assert!(
        warns
            .iter()
            .any(|l| l.contains("side=\"stat\"") && l.contains("expected=287"))
    );
    assert!(warns.iter().all(|l| l.contains("character_id=170647")));
}

#[test]
fn a_consistent_row_loads_unchanged_without_a_warn() {
    let (logs, _guard) = capture_logs();
    // Level 1: no skill point, 10 free stat points with the creation stats (sum 290).
    let p = player(&warrior_row(), 1);
    assert_eq!(p.skill_points, [0; 11]);
    assert_eq!(p.stat_points, 10);
    // Level 82 with the observation Priest's entries and a spent stat spread.
    let mut row = warrior_row();
    row.level = 82;
    row.skill_points = [6, 0, 0, 0, 0, 60, 68, 2, 10, 0, 0];
    row.strength = 255;
    row.stamina = 70 + 91;
    row.stat_points = 297 - (255 - 70) - 91;
    let p = player(&row, 1);
    assert_eq!(p.skill_points, row.skill_points);
    assert_eq!((p.stats.strength, p.stats.stamina), (255, 161));
    assert_eq!(p.stat_points, 21);
    assert!(logs.lines("WARN", REPAIRED).is_empty(), "no repair");
    // Vacuum guard: the same capture sees a repair.
    let _ = player(&level_80_row(), 1);
    assert_eq!(logs.lines("WARN", REPAIRED).len(), 2);
}

#[test]
fn a_row_with_points_outside_the_trees_is_repaired() {
    for index in [1, 2, 3, 4, 9, 10] {
        let mut row = level_80_row();
        row.stat_points = 287;
        row.skill_points = [141, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        row.skill_points[index] = 1;
        let (logs, _guard) = capture_logs();
        let p = player(&row, 1);
        assert_eq!(
            p.skill_points,
            [142, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            "entry {index}"
        );
        assert_eq!(p.stat_points, 287, "the stat side is consistent");
        assert_eq!(logs.lines("WARN", REPAIRED).len(), 1, "entry {index}");
    }
}

/// §7 item 10: the 0x31/0x01 point block of the repaired level-80 character, in the wire order
/// `skill_po10` first.
#[test]
fn the_login_record_carries_the_repaired_points_in_wire_order() {
    // The order: distinct values per entry show where each lands.
    let mut marked = player(&warrior_row(), 1);
    marked.skill_points = [100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110];
    let order: Vec<u8> = (100..=110)
        .rev()
        .flat_map(|v: i32| v.to_le_bytes())
        .collect();
    let bytes = encoded(&marked);
    let at: Vec<usize> = bytes
        .windows(order.len())
        .enumerate()
        .filter(|(_, w)| *w == order.as_slice())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(at.len(), 1, "the block appears once, skill_po10 first");
    let offset = at[0];

    let repaired = player(&level_80_row(), 1);
    let bytes = encoded(&repaired);
    assert_eq!(&bytes[offset..offset + 44], &POINT_BLOCK_L80[..]);
    let TcpMessage::InventoryFullSync(sync) = decode_tcp(Dir::S2C, &bytes).unwrap() else {
        panic!("not 0x31/0x01");
    };
    assert_eq!((sync.skill_po0, sync.skill_po10), (142, 0));
    // The level's total, not a constant: level 82 carries 146.
    let mut row = warrior_row();
    row.level = 82;
    assert_eq!(common::player(&row, 1).skill_points[0], 146);
}
