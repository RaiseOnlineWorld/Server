//! A teleport punishment (kind 9, `TeleportPunishment`; the jail's, Phase 8 Task 19, G-P8-70): the player's
//! own gates and town return are refused with s2c 0x38 reason 14 (`Blocked`, as under `TP Block`), judged
//! again at apply; a GM's summon and zone transfer still move it.

use super::*;
use jiff::Timestamp;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::moderation::punishment::Punishments;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::tcp::TownReturnRequest;

/// The player's rows: a teleport punishment from now on without an end, as the jail holds it until the
/// player is let out.
fn punish(g: &mut Gates) {
    let now = Timestamp::from_millisecond(g.z.clock.unix_millis()).unwrap();
    let character = g.z.character;
    let rows = [PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Character(character),
        kind: i16::from(u8::from(Kind::TeleportPunishment)),
        starts_at: now,
        ends_at: None,
    }];
    g.z.instance.player_mut(g.id).unwrap().punishments = Arc::new(Punishments::from_rows(&rows));
}

/// The punishment is lifted.
fn lift(g: &mut Gates) {
    g.z.instance.player_mut(g.id).unwrap().punishments = Arc::default();
}

fn position(g: &Gates) -> Vec3 {
    g.z.instance.player(g.id).unwrap().player.unit.position
}

/// Asks for the town return and runs one tick.
fn town(g: &mut Gates) {
    g.z.inbound
        .try_send(InstanceInput::Tcp {
            character: g.z.character,
            admission: g.z.admission,
            msg: TcpMessage::TownReturnRequest(TownReturnRequest {}),
        })
        .unwrap();
    g.tick();
}

/// Both gates (another zone, the same zone) and the town return are refused with reason 14, nothing moves
/// or is charged or asked of World. Lifted, the same gate and the town return go.
#[tokio::test]
async fn a_teleport_punished_player_uses_no_gate_and_no_town_return() {
    let mut g = Gates::new().await;
    punish(&mut g);
    let at = position(&g);
    for destination in [TO_LUNASKAR, TO_ORC_CAMP] {
        g.request(destination, common::GATE_GUID);
        assert_eq!(
            reasons(&g.answers().await),
            [RejectReason::Blocked as u8],
            "{destination}"
        );
    }
    town(&mut g);
    assert_eq!(reasons(&g.answers().await), [RejectReason::Blocked as u8]);
    assert_eq!(RejectReason::Blocked as u8, 14);
    assert!(!g.pending() && g.requests().is_empty());
    assert_eq!(g.gold(), GOLD, "nothing charged");
    assert_eq!(position(&g), at, "nothing moved");
    assert_eq!(g.violations(), 0.0);
    // Vacuum guard: lifted, the gate into the same zone and the town return go.
    lift(&mut g);
    g.request(TO_ORC_CAMP, common::GATE_GUID);
    assert!(reasons(&g.answers().await).is_empty());
    assert_ne!(position(&g), at, "the gate goes");
    town(&mut g);
    assert!(reasons(&g.answers().await).is_empty());
    let away = (position(&g) - common::KARUS_TOWN).truncate().length();
    assert!(
        away <= common::KARUS_TOWN_RADIUS,
        "the town return goes: {away}"
    );
}

/// A zone transfer of the player's own wish that passed compute is refused at apply with reason 14; a GM's
/// summon in the zone and a GM's zone transfer move the punished player.
#[tokio::test]
async fn a_gm_still_moves_a_teleport_punished_player() {
    let mut g = Gates::new().await;
    punish(&mut g);
    g.answers().await;
    let own_wish = Effect::StartTransfer {
        unit: ro_game::unit::UnitRef::Player(g.id),
        zone: ZoneId(common::LUNASKAR),
        points: vec![ro_game::teleport::town::TownPoint {
            center: common::ORC_CAMP,
            radius_cm: 0.0,
        }],
        at: g.z.clock.now(),
        cost: Gold(common::GATE_COST),
        is_gm_order: false,
    };
    g.z.instance.apply(&mut vec![own_wish]);
    g.tick();
    assert_eq!(reasons(&g.answers().await), [RejectReason::Blocked as u8]);
    assert!(!g.pending() && g.requests().is_empty());
    let character = g.z.character;
    let to = position(&g) + Vec3::X * 500.0;
    assert_eq!(
        g.gm(GmAction::Place {
            character,
            position: to,
        }),
        GmReply::Done
    );
    assert_eq!(position(&g), to, "a GM's summon moves it");
    assert_eq!(
        g.gm(GmAction::Transfer {
            character,
            zone: ZoneId(common::LUNASKAR),
            position: Some(common::LUNASKAR_ELMORAD_TOWN),
        }),
        GmReply::Done
    );
    assert!(g.pending(), "a GM's zone transfer moves it");
    assert_eq!(g.requests().len(), 1);
}
