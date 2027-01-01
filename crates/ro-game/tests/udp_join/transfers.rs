//! Transfers of a joined player: the issued transfer and its cost, the GM transfer and channel move,
//! the position across the change and a leave behind a pending exchange.

use super::*;

/// A transfer port that serves Lunaskar and records the requests (Phase 2 Task 27).
#[derive(Debug, Default)]
struct TransferRecorder(Mutex<Vec<ro_game::world::TransferRequest>>);

impl ro_game::world::TransferPort for TransferRecorder {
    fn serves(&self, zone: ZoneId) -> bool {
        zone == ZoneId(common::LUNASKAR)
    }

    fn request(&self, request: ro_game::world::TransferRequest) {
        self.0.lock().unwrap().push(request);
    }
}

/// G-Q-72 (Task 27 re-review R2-M-1): an issued transfer is told only over a joined UDP session.
/// A player whose UDP link is attached but has not joined yet is neither told nor charged, and the
/// transfer ends (its TeleportHash expires unused); once joined, the next issued transfer goes out
/// and is charged.
#[tokio::test]
async fn an_issued_transfer_before_the_udp_join_is_neither_sent_nor_charged() {
    use ro_game::persist::PersistHandle;
    use ro_game::world::{TransferAnswer, TransferIssued};
    let port = Arc::new(TransferRecorder::default());
    let (persist, _jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let edit_port = port.clone();
    let mut h = Harness::with_deps(move |deps| {
        deps.session.transfers = edit_port;
        deps.persist = persist;
    })
    .await;
    let id = h.instance.player_id(h.character).unwrap();
    let gold = ro_util::Gold(2 * common::GATE_COST);
    h.instance.player_mut(id).unwrap().gold = gold;
    let gate_request = |h: &mut Harness| {
        h.input(InstanceInput::Tcp {
            character: h.character,
            admission: h.admission,
            msg: TcpMessage::GateTeleportRequest(ro_protocol::tcp::GateTeleportRequest {
                destination_index: 0,
                gate_guid: ro_protocol::text::AnsiString::from_bytes(
                    common::GATE_GUID.as_bytes().to_vec(),
                ),
            }),
        });
    };
    let issue = |h: &mut Harness| {
        h.input(InstanceInput::Transfer(Box::new(TransferAnswer {
            character: h.character,
            admission: h.admission,
            zone: ZoneId(common::LUNASKAR),
            outcome: Ok(TransferIssued {
                hash: ro_util::credential::TeleportHash::new(
                    "0123ABCD-4567EF01-89ABCDEF-01234567".to_owned(),
                ),
                zone: ZoneId(common::LUNASKAR),
                channel: ChannelNo::new(1).unwrap(),
                wire_zone: ZoneId(common::LUNASKAR),
                address: std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2000),
            }),
        })));
    };
    let sent = |h: &Harness, mark: usize| {
        h.rpcs_since(mark)
            .iter()
            .filter(|(_, name, ..)| *name == "TeleportUserSucces")
            .count()
    };

    // Attached, not joined: World is asked, its issued transfer is not told and costs nothing.
    assert!(!h.instance.udp_session(id).unwrap().is_joined());
    gate_request(&mut h);
    assert_eq!(port.0.lock().unwrap().len(), 1, "World is asked");
    assert!(h.instance.player(id).unwrap().transfer_pending());
    let mark = h.mark();
    issue(&mut h);
    assert_eq!(sent(&h, mark), 0, "not told");
    assert!(!h.instance.player(id).unwrap().transfer_pending(), "ended");
    assert_eq!(
        h.instance.player(id).unwrap().player.gold,
        gold,
        "not charged"
    );
    assert!(h.closed.is_empty(), "the link stays");

    // Joined: the next issued transfer is told and charged (control).
    h.join();
    assert!(h.instance.udp_session(id).unwrap().is_joined());
    gate_request(&mut h);
    assert_eq!(port.0.lock().unwrap().len(), 2);
    let mark = h.mark();
    issue(&mut h);
    assert_eq!(sent(&h, mark), 1, "told once");
    assert_eq!(
        h.instance.player(id).unwrap().player.gold,
        ro_util::Gold(common::GATE_COST)
    );
}

// covers: rpc:MMOPlayerState_C.TeleportUserSucces
// covers: tcp:0x05:gate_teleport_request
#[tokio::test]
async fn an_issued_transfer_sends_teleport_user_succes_then_leaves_with_the_destination_saved() {
    use ro_game::persist::{PersistHandle, PersistJob};
    use ro_game::world::{TransferAnswer, TransferIssued};
    let port = Arc::new(TransferRecorder::default());
    let (persist, mut jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let edit_port = port.clone();
    let mut h = Harness::with_deps(move |deps| {
        deps.session.transfers = edit_port;
        deps.persist = persist;
    })
    .await;
    h.join();
    // Phase 3 Task 23: the gate costs GATE_COST; the player carries twice that.
    let id = h.instance.player_id(h.character).unwrap();
    h.instance.player_mut(id).unwrap().gold = ro_util::Gold(2 * common::GATE_COST);
    // The gate request (the player stands at the Karus town, 10 m from the gate): World is asked.
    h.input(InstanceInput::Tcp {
        character: h.character,
        admission: h.admission,
        msg: TcpMessage::GateTeleportRequest(ro_protocol::tcp::GateTeleportRequest {
            destination_index: 0,
            gate_guid: ro_protocol::text::AnsiString::from_bytes(
                common::GATE_GUID.as_bytes().to_vec(),
            ),
        }),
    });
    let request = port.0.lock().unwrap().clone();
    assert_eq!(request.len(), 1);
    assert_eq!(request[0].zone, ZoneId(common::LUNASKAR));
    // Nothing is charged before World answers (a refused transfer costs nothing).
    assert_eq!(
        h.instance.player(id).unwrap().player.gold,
        ro_util::Gold(2 * common::GATE_COST)
    );

    // World's answer: TeleportUserSucces on the PlayerState, in this tick.
    let hash = "0123ABCD-4567EF01-89ABCDEF-01234567";
    let address = std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2000);
    let mark = h.mark();
    h.input(InstanceInput::Transfer(Box::new(TransferAnswer {
        character: h.character,
        admission: h.admission,
        zone: ZoneId(common::LUNASKAR),
        outcome: Ok(TransferIssued {
            hash: ro_util::credential::TeleportHash::new(hash.to_owned()),
            zone: ZoneId(common::LUNASKAR),
            channel: ChannelNo::new(1).unwrap(),
            wire_zone: ZoneId(common::LUNASKAR),
            address,
        }),
    })));
    let rpcs = h.rpcs_since(mark);
    let (channel, _, params, _) = rpcs
        .iter()
        .find(|(_, name, ..)| *name == "TeleportUserSucces")
        .expect("TeleportUserSucces sent");
    assert_eq!(*channel, h.ps());
    let call = decode::<ps::TeleportUserSuccesParams>(params);
    let info = call.teleport_info.unwrap();
    assert_eq!(info.zone_id, common::LUNASKAR);
    assert_eq!(info.zone_port, 2000);
    assert_eq!(info.zone_adress.to_text().unwrap(), "203.0.113.42");
    assert_eq!(info.zone_kanal_id, 1, "the observed ZoneKanalID");
    assert_eq!(info.teleport_error.to_text().unwrap(), "");
    assert_eq!(info.teleport_guid.to_text().unwrap(), hash);
    assert_eq!(i64::from(info.player_id), h.character.0);
    assert_eq!(
        call.zone_name_packet.unwrap().to_text().unwrap(),
        "L_LunaskarKingdom"
    );
    // The gate's cost is charged once World issued the transfer (Task 23): a Consume of the cost,
    // announced with ChangeGoldClinetSend(Type 1, cost, balance) in the same tick.
    assert_eq!(
        h.instance.player(id).unwrap().player.gold,
        ro_util::Gold(common::GATE_COST)
    );
    let (_, _, gold, _) = rpcs
        .iter()
        .find(|(_, name, ..)| *name == "ChangeGoldClinetSend")
        .expect("the gold record");
    let gold = decode::<pawn::ChangeGoldClinetSendParams>(gold);
    assert_eq!(
        (gold.type_value, gold.new_gold, gold.current_gold),
        (
            Some(1),
            Some(common::GATE_COST.unsigned_abs()),
            Some(common::GATE_COST.unsigned_abs())
        )
    );
    // The written-behind Consume is answered as the writer would (a dropped answer is a lost
    // writer: the player would be disconnected, K145).
    let mut charged = Vec::new();
    while let Ok(job) = jobs.try_recv() {
        if let PersistJob::ItemTxn(job) = job {
            charged.push(job.record.gold.map(|g| g.delta.get()));
            job.done.send(Ok(())).unwrap();
        }
    }
    assert_eq!(charged, [Some(-common::GATE_COST)]);

    // The player stays for the departure delay, then leaves; its final save is at the destination.
    let delay = ro_game::teleport::gate::TRANSFER_LEAVE_DELAY;
    h.clock.advance(delay - Duration::from_millis(1));
    h.tick();
    assert_eq!(h.instance.player_id(h.character), Some(id));
    h.clock.advance(Duration::from_millis(1));
    h.tick();
    h.tick();
    assert_eq!(h.instance.player_id(h.character), None, "left");
    let saved = loop {
        match jobs.try_recv().expect("a final save") {
            PersistJob::FinalSave { snapshot, .. } => break snapshot,
            PersistJob::Snapshot(_)
            | PersistJob::NoticedSnapshot { .. }
            | PersistJob::ItemTxn(_) => {}
            PersistJob::Barrier { .. } => {
                panic!("no fence: the instance reported the leave itself")
            }
            PersistJob::Trade(_) => panic!("nobody traded"),
            PersistJob::Social(_) => panic!("nobody paid a social service"),
            PersistJob::Quest(_) => panic!("nobody has a quest"),
            PersistJob::DetachedPoints { .. } => panic!("no detached stay"),
        }
    };
    assert_eq!(saved.zone_id, common::LUNASKAR);
    assert_eq!(saved.channel, Some(1));
    // One f32 rounding of each coordinate sum (spec 6.4) at most (review M-8).
    let rounding = 2.0 * common::LUNASKAR_TOWN.abs().max_element() * f32::EPSILON;
    let horizontal = (saved.position - common::LUNASKAR_TOWN).truncate().length();
    assert!(
        horizontal <= common::LUNASKAR_TOWN_RADIUS + rounding,
        "{horizontal}"
    );
}

/// Review r2-lifecycle-1 (K410 (16)): a stay detached from the stored character (Death Valley's mode) that leaves
/// through a zone transfer writes no save, but its final write carries the destination with its points: World admits
/// the login there only when the stored row names the destination zone.
#[tokio::test]
async fn a_detached_stay_that_leaves_through_a_transfer_writes_its_destination() {
    use ro_game::gm::{GmAction, GmOrder, GmReply};
    use ro_game::persist::{PersistHandle, PersistJob};
    use ro_game::world::{TransferAnswer, TransferIssued};
    let port = Arc::new(TransferRecorder::default());
    let (persist, mut jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let edit_port = port.clone();
    let mut h = Harness::with_deps(move |deps| {
        deps.session.transfers = edit_port;
        deps.persist = persist;
    })
    .await;
    h.join();
    let id = h.instance.player_id(h.character).unwrap();
    h.instance.player_mut(id).unwrap().detach();
    // Put out as the mode's end does: an order that costs nothing.
    let (reply, mut answer) = tokio::sync::oneshot::channel();
    h.input(InstanceInput::Gm(Box::new(GmOrder {
        action: GmAction::Transfer {
            character: h.character,
            zone: ZoneId(common::LUNASKAR),
            position: None,
        },
        reply,
    })));
    assert_eq!(answer.try_recv().unwrap(), GmReply::Done);
    assert_eq!(
        port.0.lock().unwrap().len(),
        1,
        "vacuum guard: World is asked"
    );
    let address = std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2000);
    h.input(InstanceInput::Transfer(Box::new(TransferAnswer {
        character: h.character,
        admission: h.admission,
        zone: ZoneId(common::LUNASKAR),
        outcome: Ok(TransferIssued {
            hash: ro_util::credential::TeleportHash::new(
                "0123ABCD-4567EF01-89ABCDEF-01234567".to_owned(),
            ),
            zone: ZoneId(common::LUNASKAR),
            channel: ChannelNo::new(1).unwrap(),
            wire_zone: ZoneId(common::LUNASKAR),
            address,
        }),
    })));
    h.clock
        .advance(ro_game::teleport::gate::TRANSFER_LEAVE_DELAY);
    h.tick();
    h.tick();
    assert_eq!(h.instance.player_id(h.character), None, "left");
    let exit = loop {
        match jobs.try_recv().expect("the stay's final write") {
            PersistJob::DetachedPoints { exit, .. } => break exit,
            PersistJob::FinalSave { .. } | PersistJob::Snapshot(_) => {
                panic!("a detached stay is never saved")
            }
            _ => {}
        }
    };
    let exit = exit.expect("the destination goes with the points");
    assert_eq!((exit.zone_id, exit.channel), (common::LUNASKAR, Some(1)));
    assert!(exit.position.is_some(), "the arrival spot");
}

#[tokio::test]
async fn an_issued_transfer_whose_cost_is_no_longer_covered_answers_the_cost_error_and_stays() {
    // Task 23 review I-2: the gate's cost is checked at the request and charged at World's issued
    // answer. When the gold no longer covers it by then, the charge is refused: the client hears
    // `Client_GateTeleportCostError(cost)`, no `TeleportUserSucces` and no gold record, nothing is
    // charged and the transfer ends, so the player stays.
    use ro_game::persist::{PersistHandle, PersistJob};
    use ro_game::world::{TransferAnswer, TransferIssued};
    let port = Arc::new(TransferRecorder::default());
    let (persist, mut jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let edit_port = port.clone();
    let mut h = Harness::with_deps(move |deps| {
        deps.session.transfers = edit_port;
        deps.persist = persist;
    })
    .await;
    h.join();
    let id = h.instance.player_id(h.character).unwrap();
    h.instance.player_mut(id).unwrap().gold = ro_util::Gold(2 * common::GATE_COST);
    h.input(InstanceInput::Tcp {
        character: h.character,
        admission: h.admission,
        msg: TcpMessage::GateTeleportRequest(ro_protocol::tcp::GateTeleportRequest {
            destination_index: 0,
            gate_guid: ro_protocol::text::AnsiString::from_bytes(
                common::GATE_GUID.as_bytes().to_vec(),
            ),
        }),
    });
    assert_eq!(port.0.lock().unwrap().len(), 1, "World was asked");
    assert!(h.instance.player(id).unwrap().transfer_pending());
    // The gold falls below the cost before World answers (no NPC function can do this any more,
    // the interaction gate refuses a player whose transfer is under way; a later gold consumer
    // could).
    let left = ro_util::Gold(common::GATE_COST - 1);
    h.instance.player_mut(id).unwrap().gold = left;

    let mark = h.mark();
    h.input(InstanceInput::Transfer(Box::new(TransferAnswer {
        character: h.character,
        admission: h.admission,
        zone: ZoneId(common::LUNASKAR),
        outcome: Ok(TransferIssued {
            hash: ro_util::credential::TeleportHash::new(
                "0123ABCD-4567EF01-89ABCDEF-01234567".to_owned(),
            ),
            zone: ZoneId(common::LUNASKAR),
            channel: ChannelNo::new(1).unwrap(),
            wire_zone: ZoneId(common::LUNASKAR),
            address: std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2000),
        }),
    })));
    let rpcs = h.rpcs_since(mark);
    let names: Vec<&str> = rpcs.iter().map(|(_, name, ..)| *name).collect();
    let (_, _, error, _) = rpcs
        .iter()
        .find(|(_, name, ..)| *name == "Client_GateTeleportCostError")
        .unwrap_or_else(|| panic!("the cost error is sent: {names:?}"));
    let error = decode::<pawn::ClientGateTeleportCostErrorParams>(error);
    assert_eq!(
        error.final_cost,
        Some(i32::try_from(common::GATE_COST).unwrap())
    );
    assert!(!names.contains(&"TeleportUserSucces"), "{names:?}");
    assert!(!names.contains(&"ChangeGoldClinetSend"), "{names:?}");
    // Nothing is charged, the transfer is over.
    assert_eq!(h.instance.player(id).unwrap().player.gold, left);
    assert!(!h.instance.player(id).unwrap().transfer_pending());
    assert!(
        !std::iter::from_fn(|| jobs.try_recv().ok())
            .any(|job| matches!(job, PersistJob::ItemTxn(_))),
        "no charge is written"
    );
    // The player stays past the departure delay.
    h.clock
        .advance(ro_game::teleport::gate::TRANSFER_LEAVE_DELAY);
    h.tick();
    h.tick();
    assert_eq!(h.instance.player_id(h.character), Some(id), "stayed");
}

#[tokio::test]
async fn a_gm_transfer_without_a_position_lands_on_the_zones_town_point() {
    // Task 29's ZoneTransfer seam (Task 27 fix round 2): World's GM order without a position starts
    // the gate's zone transfer to the destination zone's town points of the player's nation; the
    // final save holds the drawn spot.
    use ro_game::gm::{GmAction, GmOrder, GmReply};
    use ro_game::persist::{PersistHandle, PersistJob};
    use ro_game::world::{TransferAnswer, TransferIssued};
    let port = Arc::new(TransferRecorder::default());
    let (persist, mut jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let edit_port = port.clone();
    let mut h = Harness::with_deps(move |deps| {
        deps.session.transfers = edit_port;
        deps.persist = persist;
    })
    .await;
    h.join();
    let lunaskar = ZoneId(common::LUNASKAR);
    let (reply, mut answer) = tokio::sync::oneshot::channel();
    h.input(InstanceInput::Gm(Box::new(GmOrder {
        action: GmAction::Transfer {
            character: h.character,
            zone: lunaskar,
            position: None,
        },
        reply,
    })));
    assert_eq!(answer.try_recv().unwrap(), GmReply::Done);
    let requests = port.0.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].zone, lunaskar);
    h.input(InstanceInput::Transfer(Box::new(TransferAnswer {
        character: h.character,
        admission: h.admission,
        zone: lunaskar,
        outcome: Ok(TransferIssued {
            hash: ro_util::credential::TeleportHash::new(
                "0123ABCD-4567EF01-89ABCDEF-01234567".to_owned(),
            ),
            zone: lunaskar,
            channel: ChannelNo::new(1).unwrap(),
            wire_zone: lunaskar,
            address: std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2000),
        }),
    })));
    h.clock
        .advance(ro_game::teleport::gate::TRANSFER_LEAVE_DELAY);
    h.tick();
    h.tick();
    assert_eq!(h.instance.player_id(h.character), None, "left");
    let saved = loop {
        match jobs.try_recv().expect("a final save") {
            PersistJob::FinalSave { snapshot, .. } => break snapshot,
            PersistJob::Snapshot(_)
            | PersistJob::NoticedSnapshot { .. }
            | PersistJob::ItemTxn(_) => {}
            PersistJob::Barrier { .. } => {
                panic!("no fence: the instance reported the leave itself")
            }
            PersistJob::Trade(_) => panic!("nobody traded"),
            PersistJob::Social(_) => panic!("nobody paid a social service"),
            PersistJob::Quest(_) => panic!("nobody has a quest"),
            PersistJob::DetachedPoints { .. } => panic!("no detached stay"),
        }
    };
    assert_eq!(saved.zone_id, common::LUNASKAR);
    assert_eq!(saved.channel, Some(1));
    // The Karus town point's radius; one f32 rounding of each coordinate sum (spec 6.4) at most.
    let rounding = 2.0 * common::LUNASKAR_TOWN.abs().max_element() * f32::EPSILON;
    let horizontal = (saved.position - common::LUNASKAR_TOWN).truncate().length();
    assert!(
        horizontal <= common::LUNASKAR_TOWN_RADIUS + rounding,
        "{horizontal}"
    );
    assert_eq!(saved.position.z, common::LUNASKAR_TOWN.z);
}

// covers: tcp:0x05:channel_change_request
#[tokio::test]
async fn position_is_kept_across_the_change() {
    // Phase 2 Task 28: the client's c2s 0x05/0x04 to Dorion channel 2 (wire zone 7001, official
    // session 2) asks World for the strict-channel transfer; World's answer is the zone transfer's:
    // TeleportUserSucces as official session 2 frame 5314 carried it (ZoneID and ZonePort 7001,
    // ZoneKanalID 1, ZoneNamePacket the zone's own level), then the departure. The final save is on
    // channel 2 of the same zone, at the player's position when it leaves: the position is kept.
    use ro_game::persist::{PersistHandle, PersistJob};
    use ro_game::world::{TransferAnswer, TransferIssued};
    let port = Arc::new(TransferRecorder::default());
    let (persist, mut jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let edit_port = port.clone();
    let mut h = Harness::with_deps(move |deps| {
        deps.session.transfers = edit_port;
        deps.persist = persist;
    })
    .await;
    h.join();
    h.input(channel_list(1, &[1, 2]));
    h.input(InstanceInput::Tcp {
        character: h.character,
        admission: h.admission,
        msg: TcpMessage::ChannelChangeRequest(ro_protocol::tcp::ChannelChangeRequest {
            destination_zone: 7001,
        }),
    });
    let dorion = ZoneId(common::DORION);
    let two = ChannelNo::new(2).unwrap();
    let requests = port.0.lock().unwrap().clone();
    assert_eq!(
        requests,
        [ro_game::world::TransferRequest {
            character: h.character,
            admission: h.admission,
            zone: dorion,
            channel: Some(two),
            kind: ro_game::world::TransferKind::ChannelChange,
        }]
    );

    let hash = "0123ABCD-4567EF01-89ABCDEF-01234567";
    let mark = h.mark();
    h.input(InstanceInput::Transfer(Box::new(TransferAnswer {
        character: h.character,
        admission: h.admission,
        zone: dorion,
        outcome: Ok(TransferIssued {
            hash: ro_util::credential::TeleportHash::new(hash.to_owned()),
            zone: dorion,
            channel: two,
            wire_zone: ZoneId(7001),
            address: std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 41), 7001),
        }),
    })));
    let rpcs = h.rpcs_since(mark);
    let (channel, _, params, _) = rpcs
        .iter()
        .find(|(_, name, ..)| *name == "TeleportUserSucces")
        .expect("TeleportUserSucces sent");
    assert_eq!(*channel, h.ps());
    let call = decode::<ps::TeleportUserSuccesParams>(params);
    let info = call.teleport_info.unwrap();
    assert_eq!(info.zone_id, 7001);
    assert_eq!(info.zone_port, 7001);
    assert_eq!(info.zone_adress.to_text().unwrap(), "203.0.113.41");
    assert_eq!(info.zone_kanal_id, 1, "the observed ZoneKanalID");
    assert_eq!(info.teleport_guid.to_text().unwrap(), hash);
    assert_eq!(
        call.zone_name_packet.unwrap().to_text().unwrap(),
        "L_Dorion"
    );

    // The player still moves before it leaves; the final save writes where it is then.
    let id = h.instance.player_id(h.character).unwrap();
    let here = glam::Vec3::new(12_345.0, -6_789.0, 1_100.0);
    h.instance.player_mut(id).unwrap().unit.position = here;
    h.clock
        .advance(ro_game::teleport::gate::TRANSFER_LEAVE_DELAY);
    h.tick();
    h.tick();
    assert_eq!(h.instance.player_id(h.character), None, "left");
    let saved = loop {
        match jobs.try_recv().expect("a final save") {
            PersistJob::FinalSave { snapshot, .. } => break snapshot,
            PersistJob::Snapshot(_)
            | PersistJob::NoticedSnapshot { .. }
            | PersistJob::ItemTxn(_) => {}
            PersistJob::Barrier { .. } => {
                panic!("no fence: the instance reported the leave itself")
            }
            PersistJob::Trade(_) => panic!("nobody traded"),
            PersistJob::Social(_) => panic!("nobody paid a social service"),
            PersistJob::Quest(_) => panic!("nobody has a quest"),
            PersistJob::DetachedPoints { .. } => panic!("no detached stay"),
        }
    };
    assert_eq!(saved.zone_id, common::DORION);
    assert_eq!(saved.channel, Some(2));
    assert_eq!(saved.position, here);
}

#[tokio::test]
async fn a_gm_channel_move_lands_at_its_position_on_the_asked_channel() {
    // Fix round 1: a GM's summon between two channels of one zone. The player's instance asks
    // World for the GM's channel move (no cooldown) and answers the GM when World answers; the
    // final save puts the player on the GM's channel at the GM's position.
    use ro_game::gm::{GmAction, GmOrder, GmReply};
    use ro_game::persist::{PersistHandle, PersistJob};
    use ro_game::world::{TransferAnswer, TransferIssued, TransferKind};
    let port = Arc::new(TransferRecorder::default());
    let (persist, mut jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let edit_port = port.clone();
    let mut h = Harness::with_deps(move |deps| {
        deps.session.transfers = edit_port;
        deps.persist = persist;
    })
    .await;
    h.join();
    h.input(channel_list(1, &[1, 2]));
    let dorion = ZoneId(common::DORION);
    let two = ChannelNo::new(2).unwrap();
    let gm_at = glam::Vec3::new(5_000.0, 6_000.0, 700.0);
    let (reply, mut answer) = tokio::sync::oneshot::channel();
    h.input(InstanceInput::Gm(Box::new(GmOrder {
        action: GmAction::ChannelMove {
            character: h.character,
            channel: two,
            position: gm_at,
        },
        reply,
    })));
    let requests = port.0.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].kind, TransferKind::GmChannelMove);
    assert_eq!(requests[0].channel, Some(two));
    assert!(
        answer.try_recv().is_err(),
        "the GM waits for World's answer"
    );

    let mark = h.mark();
    h.input(InstanceInput::Transfer(Box::new(TransferAnswer {
        character: h.character,
        admission: h.admission,
        zone: dorion,
        outcome: Ok(TransferIssued {
            hash: ro_util::credential::TeleportHash::new(
                "0123ABCD-4567EF01-89ABCDEF-01234567".to_owned(),
            ),
            zone: dorion,
            channel: two,
            wire_zone: ZoneId(7001),
            address: std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 41), 7001),
        }),
    })));
    assert_eq!(answer.try_recv().unwrap(), GmReply::Done);
    assert!(
        h.rpcs_since(mark)
            .iter()
            .any(|(_, name, ..)| *name == "TeleportUserSucces")
    );
    h.clock
        .advance(ro_game::teleport::gate::TRANSFER_LEAVE_DELAY);
    h.tick();
    h.tick();
    assert_eq!(h.instance.player_id(h.character), None, "left");
    let saved = loop {
        match jobs.try_recv().expect("a final save") {
            PersistJob::FinalSave { snapshot, .. } => break snapshot,
            PersistJob::Snapshot(_)
            | PersistJob::NoticedSnapshot { .. }
            | PersistJob::ItemTxn(_) => {}
            PersistJob::Barrier { .. } => {
                panic!("no fence: the instance reported the leave itself")
            }
            PersistJob::Trade(_) => panic!("nobody traded"),
            PersistJob::Social(_) => panic!("nobody paid a social service"),
            PersistJob::Quest(_) => panic!("nobody has a quest"),
            PersistJob::DetachedPoints { .. } => panic!("no detached stay"),
        }
    };
    assert_eq!(saved.zone_id, common::DORION);
    assert_eq!(saved.channel, Some(2));
    assert_eq!(saved.position, gm_at);
}

/// Task 15 review I4: the handover barrier with a connected player. A logout that arrives while an
/// exchange of the player waits for its commit keeps the player, its link and its final save back;
/// once the commit is reported the player leaves, and its final save is queued behind the
/// transaction (the writer keeps a character's jobs in order, so the next entry loads the
/// committed state).
#[tokio::test]
async fn a_connected_player_with_a_pending_exchange_leaves_after_the_commit_and_saves_behind_it() {
    use ro_game::effect::Effect;
    use ro_game::instance::ItemDeps;
    use ro_game::item::{
        Counterpart, CountingSerials, EconomyReason, Exchange, TxnAction, TxnId, TxnLimits,
        TxnRequest, plan,
    };
    use ro_game::persist::{PersistHandle, PersistJob};
    use ro_protocol::enums::EGoldLossType;
    use ro_util::Gold;

    const CAP: Gold = Gold(1_000);
    let (persist, mut jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let content = Arc::new(Mutex::new(None));
    let content_out = content.clone();
    let mut h = Harness::with_deps(move |deps| {
        *content_out.lock().unwrap() = Some(deps.session.content.clone());
        deps.persist = persist;
        deps.items = ItemDeps {
            serials: Some(Box::new(CountingSerials::starting_at(5_000))),
            gold_carry_cap: CAP,
            pending_deadline: Duration::from_secs(30),
            test_shop_open: true,
            helper_every_channel: false,
            permissive_equip: false,
            seal_desk: None,
            shop_key: None,
            rewards: None,
            broken_pool: None,
        };
    })
    .await;
    h.join();
    let content = content.lock().unwrap().clone().unwrap();
    let id = h.instance.player_id(h.character).unwrap();

    // A gold pick-up of 50: an exchange with the ground, applied only after its commit.
    let player = &h.instance.player(id).unwrap().player;
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits {
            gold_carry_cap: CAP,
            max_weight: 500,
            now: None,
        },
        TxnRequest {
            id: TxnId::DRAFT,
            character: h.character,
            action: TxnAction::Exchange(Exchange {
                receive: Vec::new(),
                give: Vec::new(),
                gold_delta: 50,
                reason: EconomyReason::Gold(EGoldLossType::NpcDrop),
                counterpart: Counterpart::Ground,
            }),
        },
    )
    .unwrap();
    h.instance
        .apply(&mut vec![Effect::ItemTxn { player: id, txn }]);
    let exchange = loop {
        match jobs.try_recv().expect("the exchange's job") {
            PersistJob::ItemTxn(job) => break job,
            PersistJob::Snapshot(_) | PersistJob::NoticedSnapshot { .. } => {}
            PersistJob::FinalSave { .. } => panic!("no final save before the leave"),
            PersistJob::Barrier { .. } => panic!("no fence before the leave"),
            PersistJob::Trade(_) => panic!("nobody traded"),
            PersistJob::Social(_) => panic!("nobody paid a social service"),
            PersistJob::Quest(_) => panic!("nobody has a quest"),
            PersistJob::DetachedPoints { .. } => panic!("no detached stay"),
        }
    };

    // The player logs out while the exchange waits: it stays, connected, and nothing is saved.
    h.input(InstanceInput::PlayerLeave {
        character: h.character,
        admission: h.admission,
        reason: LeaveReason::Logout,
    });
    h.tick();
    assert_eq!(
        h.instance.player_id(h.character),
        Some(id),
        "the leave waits"
    );
    assert!(h.closed.is_empty(), "the link stays open");
    while let Ok(job) = jobs.try_recv() {
        assert!(
            !matches!(job, PersistJob::FinalSave { .. } | PersistJob::ItemTxn(_)),
            "nothing but a periodic save is queued while the exchange waits: {job:?}"
        );
    }

    // The commit is reported: the exchange is applied, then the player leaves.
    exchange.done.send(Ok(())).unwrap();
    h.tick();
    h.tick();
    assert_eq!(
        h.instance.player_id(h.character),
        None,
        "left after the commit"
    );
    assert_eq!(h.closed, [LINK], "the link closes with the leave");
    let saved = loop {
        match jobs.try_recv().expect("a final save after the commit") {
            PersistJob::FinalSave { snapshot, .. } => break snapshot,
            PersistJob::Snapshot(_) | PersistJob::NoticedSnapshot { .. } => {}
            PersistJob::ItemTxn(job) => panic!("no second transaction: {:?}", job.record),
            PersistJob::Barrier { .. } => {
                panic!("no fence: the instance reported the leave itself")
            }
            PersistJob::Trade(_) => panic!("nobody traded"),
            PersistJob::Social(_) => panic!("nobody paid a social service"),
            PersistJob::Quest(_) => panic!("nobody has a quest"),
            PersistJob::DetachedPoints { .. } => panic!("no detached stay"),
        }
    };
    assert_eq!(saved.id, h.character);
}

/// World's issued transfer into channel `channel` of `zone`.
fn issued(h: &Harness, zone: ZoneId, channel: u16) -> InstanceInput {
    use ro_game::world::{TransferAnswer, TransferIssued};
    let hash = "0123ABCD-4567EF01-89ABCDEF-01234567".to_owned();
    InstanceInput::Transfer(Box::new(TransferAnswer {
        character: h.character,
        admission: h.admission,
        zone,
        outcome: Ok(TransferIssued {
            hash: ro_util::credential::TeleportHash::new(hash),
            zone,
            channel: ChannelNo::new(channel).unwrap(),
            wire_zone: zone,
            address: std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2000),
        }),
    }))
}

/// Phase 4 Task 20 M-1: a player that dies or is stunned while World answers its gate request stays, pays
/// nothing and hears of no destination.
#[tokio::test]
async fn a_transfer_answered_for_a_dead_or_stunned_player_is_dropped() {
    use ro_game::effect::Effect;
    use ro_game::unit::UnitRef;
    let purse = ro_util::Gold(2 * common::GATE_COST);
    for case in ["alive", "dead", "stunned"] {
        let port = Arc::new(TransferRecorder::default());
        let edit_port = port.clone();
        let slots = std::num::NonZeroUsize::new(16).unwrap();
        let (persist, _jobs) = ro_game::persist::PersistHandle::unattached(slots);
        let mut h = Harness::with_deps(move |deps| {
            deps.session.transfers = edit_port;
            deps.persist = persist;
        })
        .await;
        h.join();
        let id = h.instance.player_id(h.character).unwrap();
        h.instance.player_mut(id).unwrap().gold = purse;
        h.input(InstanceInput::Tcp {
            character: h.character,
            admission: h.admission,
            msg: TcpMessage::GateTeleportRequest(ro_protocol::tcp::GateTeleportRequest {
                destination_index: 0,
                gate_guid: ro_protocol::text::AnsiString::from_bytes(
                    common::GATE_GUID.as_bytes().to_vec(),
                ),
            }),
        });
        assert_eq!(port.0.lock().unwrap().len(), 1, "World is asked");
        let unit = UnitRef::Player(id);
        let change = match case {
            "dead" => Some(Effect::Kill { unit, killer: None }),
            "stunned" => Some(stun(&h, unit)),
            _ => None,
        };
        h.instance.apply(&mut change.into_iter().collect());
        let mark = h.mark();
        let answer = issued(&h, ZoneId(common::LUNASKAR), 1);
        h.input(answer);
        let told = h
            .rpcs_since(mark)
            .iter()
            .any(|(_, name, ..)| *name == "TeleportUserSucces");
        let placed = h.instance.player(id).unwrap();
        let moves = case == "alive";
        assert_eq!((told, placed.transfer_pending()), (moves, moves), "{case}");
        let cost = if moves { common::GATE_COST } else { 0 };
        assert_eq!(placed.player.gold.0, purse.0 - cost, "{case}");
    }
}

/// A stun of five seconds on `unit`.
fn stun(h: &Harness, unit: ro_game::unit::UnitRef) -> ro_game::effect::Effect {
    ro_game::effect::Effect::ApplyBuff {
        to: unit,
        buff: ro_game::buff::Buff {
            magic: ro_content::MagicId(1),
            kind: ro_game::buff::BuffType::FREEZE,
            ends_at: h.clock.now() + Duration::from_secs(5),
            caster: unit,
            applied: Default::default(),
            debuff: true,
            speed_percent: 100,
        },
    }
}

/// Phase 4 Task 20, re-review N-1 and N-3: every GM order moves a player that is stunned before World
/// answers, the admin route `channel` included, and is answered done. The player's own channel change is
/// dropped without a word.
#[tokio::test]
async fn a_gms_order_moves_a_stunned_player_and_its_own_channel_change_does_not() {
    use ro_game::gm::{GmAction, GmOrder, GmReply};
    let (dorion, lunaskar) = (ZoneId(common::DORION), ZoneId(common::LUNASKAR));
    for case in ["zone move", "channel move", "admin channel", "own channel"] {
        let port = Arc::new(TransferRecorder::default());
        let edit_port = port.clone();
        let mut h = Harness::with_deps(move |deps| deps.session.transfers = edit_port).await;
        h.join();
        h.input(channel_list(2, &[1, 2]));
        let character = h.character;
        let channel = ChannelNo::new(2).unwrap();
        let position = common::LUNASKAR_ELMORAD_TOWN;
        let order = match case {
            "zone move" => Some(GmAction::Transfer {
                character,
                zone: lunaskar,
                position: Some(position),
            }),
            "channel move" => Some(GmAction::ChannelMove {
                character,
                channel,
                position,
            }),
            "admin channel" => Some(GmAction::ChangeChannel { character, channel }),
            _ => None,
        };
        let is_gm_order = order.is_some();
        let (reply, mut answer) = tokio::sync::oneshot::channel();
        h.input(match order {
            Some(action) => InstanceInput::Gm(Box::new(GmOrder { action, reply })),
            None => InstanceInput::Tcp {
                character,
                admission: h.admission,
                msg: TcpMessage::ChannelChangeRequest(ro_protocol::tcp::ChannelChangeRequest {
                    destination_zone: 7001,
                }),
            },
        });
        assert_eq!(port.0.lock().unwrap().len(), 1, "{case}: World is asked");
        let id = h.instance.player_id(character).unwrap();
        let effect = stun(&h, ro_game::unit::UnitRef::Player(id));
        h.instance.apply(&mut vec![effect]);
        h.tcp.drain().await;
        let mark = h.mark();
        let issue = match case {
            "zone move" => issued(&h, lunaskar, 1),
            _ => issued(&h, dorion, 2),
        };
        h.input(issue);
        let rpcs = h.rpcs_since(mark);
        let told = rpcs
            .iter()
            .any(|(_, name, ..)| *name == "TeleportUserSucces");
        let pending = h.instance.player(id).unwrap().transfer_pending();
        assert_eq!((told, pending), (is_gm_order, is_gm_order), "{case}");
        let refusals = h.tcp.drain().await;
        let is_refusal = |msg: &TcpMessage| matches!(msg, TcpMessage::TownTeleportReject(_));
        assert!(!refusals.iter().any(is_refusal), "{case}: no 0x38");
        if is_gm_order {
            assert_eq!(answer.try_recv(), Ok(GmReply::Done), "{case}");
        }
    }
}
