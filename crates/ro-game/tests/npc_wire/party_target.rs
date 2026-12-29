//! The party target (Phase 6 Task 7; RE batch 17, `docs/phase-9/re-p9-phase6-sweep-batch17.md`): c2s 0x27/0x31
//! names the selected pawn by the low 32 bits of its IRep, and s2c 0x27/0x31 echoes it to the party here.

use super::*;
use ro_game::instance::InstanceInput;
use ro_game::party::{PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView};
use ro_protocol::tcp::PartySetTarget;

/// The low 32 bits of `irep`, as the client's i32.
fn low_bits(irep: i64) -> i32 {
    let low = u32::try_from(irep & 0xFFFF_FFFF).unwrap();
    i32::from_ne_bytes(low.to_ne_bytes())
}

/// The party targets the viewer's client was told since the last look.
async fn echoed(w: &mut Wire) -> Vec<i32> {
    w.h.tcp
        .drain()
        .await
        .into_iter()
        .filter_map(|msg| match msg {
            TcpMessage::PartyTargetSet(set) => Some(set.target_id),
            _ => None,
        })
        .collect()
}

/// A monster the viewer sees is the party's target: its id comes back verbatim. An id no monster in view has,
/// and the IRep of a player pawn (the registry is AIRep, `guessed`), come back as nothing; without a party
/// nothing comes either.
// covers: tcp:0x27:party_set_target tcp:0x27:party_target_set
#[tokio::test]
async fn a_party_target_on_a_monster_in_view_is_echoed() {
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    assert!(
        w.observers(key).contains(&w.h.viewer),
        "vacuum guard: the viewer sees it"
    );
    let target = low_bits(npc.actor_id.irep());
    w.h.tcp.drain().await;
    // Without a party.
    w.h.send_tcp(TcpMessage::PartySetTarget(PartySetTarget {
        target_id: target,
    }));
    assert_eq!(echoed(&mut w).await, Vec::<i32>::new());

    let (mate, _) = w.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
    let member = |w: &Wire, id| PartyMember::of(&w.h.instance.player(id).unwrap().player).unwrap();
    let (me, other) = (member(&w, w.h.viewer), member(&w, mate));
    let view = PartyView {
        id: PartyId(77),
        leader: me.character,
        members: vec![me.clone(), other],
        version: 1,
    };
    w.h.input(InstanceInput::Party(PartyInput::Update(
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who: me.character,
        },
    )));
    w.h.tcp.drain().await;

    w.h.send_tcp(TcpMessage::PartySetTarget(PartySetTarget {
        target_id: target,
    }));
    assert_eq!(echoed(&mut w).await, [target]);
    w.h.send_tcp(TcpMessage::PartySetTarget(PartySetTarget {
        target_id: target.wrapping_add(1),
    }));
    assert_eq!(
        echoed(&mut w).await,
        Vec::<i32>::new(),
        "no monster in view has it"
    );
    let pawn = low_bits(w.h.instance.player(mate).unwrap().player.actor_id.irep());
    w.h.send_tcp(TcpMessage::PartySetTarget(PartySetTarget {
        target_id: pawn,
    }));
    assert_eq!(
        echoed(&mut w).await,
        Vec::<i32>::new(),
        "a player pawn is no AIRep"
    );
}

/// P9-412: party targets go through the party requests' counter, and a flood is one violation per window, as
/// for the other party requests.
#[tokio::test]
async fn a_flood_of_party_targets_is_one_violation() {
    let mut w = Wire::new(1, 0).await;
    let (_, npc) = w.only();
    let target = low_bits(npc.actor_id.irep());
    let (mate, _) = w.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
    let member = |w: &Wire, id| PartyMember::of(&w.h.instance.player(id).unwrap().player).unwrap();
    let (me, other) = (member(&w, w.h.viewer), member(&w, mate));
    let view = PartyView {
        id: PartyId(78),
        leader: me.character,
        members: vec![me.clone(), other],
        version: 1,
    };
    w.h.input(InstanceInput::Party(PartyInput::Update(
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who: me.character,
        },
    )));
    w.h.tcp.drain().await;
    let log = crate::log_lines::LogLines::default();
    let guard = log.install();
    for _ in 0..12 {
        w.h.send_tcp(TcpMessage::PartySetTarget(PartySetTarget {
            target_id: target,
        }));
    }
    drop(guard);
    let echoes = echoed(&mut w).await;
    assert_eq!(echoes.len(), 10, "the window serves ten");
    assert_eq!(log.count(&["party targets too fast"]), 1);
}

/// P9-408: a member that is leaving (its exchanges still wait) or whose zone transfer is under way is not a
/// member here: the party's heals, buffs, warps and records leave it out (K223 (3), plan T7b).
#[tokio::test]
async fn a_member_on_its_way_out_is_not_here() {
    let mut w = Wire::new(1, 0).await;
    let (mate, _) = w.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
    let (third, _) = w.h.subject(VIEWER + Vec3::new(-200.0, 0.0, 0.0));
    let member = |w: &Wire, id| PartyMember::of(&w.h.instance.player(id).unwrap().player).unwrap();
    let (me, other, last) = (member(&w, w.h.viewer), member(&w, mate), member(&w, third));
    let view = PartyView {
        id: PartyId(79),
        leader: me.character,
        members: vec![me.clone(), other, last],
        version: 1,
    };
    w.h.input(InstanceInput::Party(PartyInput::Update(
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who: me.character,
        },
    )));
    let here = |w: &Wire| {
        let mut ids = w.h.instance.party_members_here(me.character);
        ids.sort();
        ids
    };
    let mut all = vec![w.h.viewer, mate, third];
    all.sort();
    assert_eq!(here(&w), all, "vacuum guard: all three are here");
    w.h.instance.hold_leaving(mate);
    w.h.instance.hold_in_transfer(third, ro_util::ZoneId(2000));
    assert_eq!(here(&w), [w.h.viewer]);
}
