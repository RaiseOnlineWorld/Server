//! What one client may ask for (Phase 4 Task 20; `ro_game::pace`): the pace of its bag operations and of all
//! its calls, and the calls it makes on what it does not own.

use std::time::Duration;

use glam::Vec3;
use ro_bitstream::BitWriter;
use ro_game::pace::{self, TOO_FAST_TEXT};
use ro_net_ue::replication::ContentObject;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};

use super::*;
use crate::remote::VIEWER;

const STORED_BURST: usize = pace::STORED.burst.get() as usize;
const CALL_BURST: usize = pace::CALLS.burst.get() as usize;
/// Calls that fit one packet.
const PER_PACKET: usize = 40;

/// The client's `calls` on the actor of `channel`, in one tick per packet and no time between them.
fn send_all(w: &mut Wire, channel: u32, calls: &[BitWriter]) {
    for packet in calls.chunks(PER_PACKET) {
        let bunch = w.h.client.actor_calls(channel, true, packet);
        w.h.send(&[bunch]);
    }
}

fn swap() -> BitWriter {
    call(
        &request(MmoBagInvOpr::BagToBag, 0, 0, 1, 0),
        &udp::MODULAR_PLAYER_CHARACTER_C,
    )
}

fn two_stacks() -> [(SlotRef, ItemInstance); 2] {
    [(bag(0, 0), potions(1, 10)), (bag(0, 1), arrows(2, 20))]
}

/// The (item, amount) of the first two bag slots.
fn first_two(w: &Wire) -> Vec<(i32, u32)> {
    [bag(0, 0), bag(0, 1)]
        .iter()
        .filter_map(|at| w.player().inventory.get(*at))
        .map(|held| (held.item.0, held.amount))
        .collect()
}

/// A burst of swaps beyond the limit: the first ones are carried out and queued, every other one is
/// answered with the two slots as they are and a text, so the client shows what the server holds.
#[tokio::test]
async fn swaps_over_the_limit_are_refused_and_leave_both_sides_the_same() {
    let mut w = wire().await;
    w.set_items(&two_stacks());
    let mark = w.mark();
    let asked = STORED_BURST + 7;
    let channel = w.pawn;
    send_all(&mut w, channel, &vec![swap(); asked]);
    w.h.ack();
    let queued: Vec<PersistJob> = std::iter::from_fn(|| w.jobs.try_recv().ok()).collect();
    assert_eq!(queued.len(), STORED_BURST);
    let answers = w.calls::<pawn::ClinetBagProcessParams>(mark);
    assert_eq!(answers.len(), asked, "none is dropped in silence");
    let last = answers.last().unwrap();
    let shown: Vec<(i32, u32)> = [&last.source_slot_info, &last.target_slot_info]
        .into_iter()
        .map(|slot| slot.as_ref().unwrap())
        .map(|slot| (slot.item_num, u32::try_from(slot.amount).unwrap()))
        .collect();
    assert_eq!(shown, first_two(&w));
    let told = w.h.tcp.drain().await;
    let refused = told
        .iter()
        .filter(|msg| match msg {
            TcpMessage::WriteLogFromServer(line) => {
                line.log_text.to_str().unwrap() == TOO_FAST_TEXT
            }
            _ => false,
        })
        .count();
    assert_eq!(refused, 7);
    assert!((w.violations("flood_rate") - 7.0).abs() < 0.5);
    // A moment later the player goes on.
    for job in queued {
        let PersistJob::ItemTxn(job) = job else {
            panic!("an item transaction, got {job:?}");
        };
        job.done.send(Ok(())).unwrap();
    }
    w.h.clock.advance(Duration::from_secs(1));
    w.h.tick();
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::BagToBag, 0, 0, 1, 0)).await;
    assert_eq!((answers.len(), texts.len()), (1, 0));
    w.next_job();
}

/// While the writer owes too many answers no further swap starts, however slowly it is asked for; an answer
/// makes room again.
#[tokio::test]
async fn swaps_wait_for_a_writer_that_does_not_answer() {
    let mut w = wire().await;
    w.set_items(&two_stacks());
    let mut waiting = Vec::new();
    let channel = w.pawn;
    for _ in 0..pace::UNANSWERED + 3 {
        w.h.clock.advance(Duration::from_secs(1));
        send_all(&mut w, channel, &[swap()]);
        waiting.extend(w.jobs.try_recv().ok());
    }
    assert_eq!(waiting.len(), pace::UNANSWERED);
    // The others stay unanswered: a dropped one would be an unknown outcome.
    let PersistJob::ItemTxn(job) = waiting.remove(0) else {
        panic!("vacuum guard: an item transaction");
    };
    job.done.send(Ok(())).unwrap();
    w.h.ack();
    w.h.tcp.drain().await;
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::BagToBag, 0, 0, 1, 0)).await;
    assert_eq!((answers.len(), texts.len()), (1, 0));
}

/// The settings call the budget tests send: its last value is kept, and nothing else limits it.
fn gain_option(disabled: bool) -> BitWriter {
    call(
        &pawn::ServerSetDisableXpGainParams { n_value: disabled },
        &udp::MODULAR_PLAYER_CHARACTER_C,
    )
}

fn gain_is_off(w: &Wire) -> bool {
    w.h.instance.player(w.h.viewer).unwrap().xp_gain_disabled()
}

/// A flood of calls: those over the budget are skipped and recorded, the connection stays, and the calls of
/// a moment later are served.
#[tokio::test]
async fn calls_over_the_budget_are_skipped_and_the_client_stays() {
    let mut w = wire().await;
    let channel = w.pawn;
    let mut calls = vec![gain_option(false); CALL_BURST + PER_PACKET];
    calls.push(gain_option(true));
    send_all(&mut w, channel, &calls);
    assert!(!gain_is_off(&w), "the call after the flood is skipped");
    assert!(w.violations("flood_rate") >= 1.0);
    w.h.clock.advance(Duration::from_secs(1));
    send_all(&mut w, channel, &[gain_option(true)]);
    assert!(gain_is_off(&w));
}

/// The input of a two-second lag spike arrives at once and is served whole.
#[tokio::test]
async fn the_calls_of_a_lag_spike_are_all_served() {
    let mut w = wire().await;
    let channel = w.pawn;
    let two_seconds = 2 * pace::MEASURED_CALLS_PER_S as usize;
    let mut calls = vec![gain_option(false); two_seconds];
    calls.push(gain_option(true));
    send_all(&mut w, channel, &calls);
    assert!(gain_is_off(&w));
    assert_eq!(w.violations("flood_rate"), 0.0);
}

/// A call over the channel of another player's pawn: nothing is served and it is a violation; the same call
/// on the own pawn is served.
#[tokio::test]
async fn a_call_on_another_pawn_is_refused() {
    let mut w = wire().await;
    w.set_items(&two_stacks());
    let (_, other) = w.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
    w.h.update();
    let foreign = w.h.channel_of(other.pawn);
    assert_ne!(foreign, w.pawn, "vacuum guard: the other pawn is open");
    let before = w.state();
    send_all(&mut w, foreign, &[swap()]);
    assert_eq!(w.state(), before);
    w.no_job();
    assert_eq!(w.violations("unexpected_message"), 1.0);
    let own = w.pawn;
    send_all(&mut w, own, &[swap()]);
    assert_ne!(w.state(), before);
    w.next_job();
    assert_eq!(w.violations("unexpected_message"), 1.0);
}

/// The controller's `SocialSystemComponent` as the client names it.
fn component(w: &Wire) -> ContentObject {
    let controller = w.h.session().actor_ids().unwrap().controller;
    ContentObject::ClientSubObject(ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
            path: Some(ObjectPath {
                outer: ObjectRef::new(controller.0),
                name: ro_protocol::FString::new("SocialSystemComponent"),
                network_checksum: udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
            }),
        })),
    })
}

/// The component belongs to the controller: a call on it over the pawn's channel is refused.
#[tokio::test]
async fn a_component_call_over_another_channel_is_refused() {
    let mut w = wire().await;
    let target = component(&w);
    let controller = w.h.pc_channel();
    let reset = call(
        &social::ServerSocialCommandResetPointsParams {
            b_is_stat: true,
            b_is_free: true,
        },
        &udp::SOCIAL_SYSTEM_COMPONENT_C,
    );
    let answers = |w: &Wire, mark| w.calls::<pawn::AllPointChangeClinetParams>(mark).len();
    let mark = w.mark();
    let channel = w.pawn;
    let bunch =
        w.h.client
            .object_calls(channel, &target, std::slice::from_ref(&reset));
    w.h.send(&[bunch]);
    w.h.ack();
    assert_eq!(answers(&w, mark), 0);
    assert_eq!(w.violations("unexpected_message"), 1.0);
    let bunch = w.h.client.object_calls(controller, &target, &[reset]);
    w.h.send(&[bunch]);
    w.h.ack();
    assert_eq!(
        answers(&w, mark),
        1,
        "vacuum guard: the same call is served"
    );
    assert_eq!(w.violations("unexpected_message"), 1.0);
}

/// A field header without its field in a component block is a violation, as in an actor block.
#[tokio::test]
async fn a_malformed_component_block_is_a_violation() {
    let mut w = wire().await;
    let target = component(&w);
    let controller = w.h.pc_channel();
    // A field that says it is longer than its block, and one that names no field.
    let mut beyond = BitWriter::new();
    let fields = u32::from(udp::SOCIAL_SYSTEM_COMPONENT_C.net_field_count.unwrap()) + 1;
    beyond.write_int_wrapped(0, fields);
    beyond.write_int_packed(500);
    let mut unknown = BitWriter::new();
    unknown.write_int_wrapped(fields - 1, fields);
    for (n, field) in [beyond, unknown].into_iter().enumerate() {
        let bunch = w.h.client.object_calls(controller, &target, &[field]);
        w.h.send(&[bunch]);
        let expected = u32::try_from(n + 1).unwrap();
        assert_eq!(w.violations("malformed_packet"), f64::from(expected));
    }
}

/// A stunned player and one on its way out change nothing in their bags, as at the bank and the item
/// services.
#[tokio::test]
async fn a_stunned_player_moves_nothing_in_its_bags() {
    use ro_game::buff::{AppliedAmounts, Buff, BuffSet, BuffType};
    use ro_game::unit::UnitRef;

    let mut w = wire().await;
    w.set_items(&two_stacks());
    let before = w.state();
    let mut buffs = BuffSet::default();
    buffs.apply(Buff {
        magic: ro_content::MagicId(1),
        kind: BuffType::STUN,
        ends_at: w.h.clock.now() + Duration::from_secs(5),
        caster: UnitRef::Level(ro_game::unit::LevelActorIndex::new(0).unwrap()),
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    });
    let viewer = w.h.viewer;
    w.h.instance.player_mut(viewer).unwrap().unit.buffs = buffs;
    let swap = request(MmoBagInvOpr::BagToBag, 0, 0, 1, 0);
    let (answers, _) = w.bag(&swap).await;
    assert!(answers.is_empty());
    assert_eq!(w.state(), before);
    w.h.clock.advance(Duration::from_secs(6));
    w.h.tick();
    let (answers, _) = w.bag(&swap).await;
    assert_eq!(answers.len(), 1, "vacuum guard: free again");
}
