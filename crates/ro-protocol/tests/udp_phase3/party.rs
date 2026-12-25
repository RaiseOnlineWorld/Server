//! The party records (Phase 5 Task 7, `docs/phase-6/re-party.md`): the calls on `MMOPlayerState_C` and the
//! party rows of tcp 0x27. The roster and s2c 0x27/0x06 were captured once; the values here are
//! constructed (R-PROTO-9), in the captured order of the fields.

use super::*;
use ro_protocol::tcp::{
    PartyChangeLeader, PartyDisband, PartyInvite, PartyInviteAccept, PartyInviteDecline,
    PartyKickMember, PartyLeave, PartyMembershipSet,
};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

/// One `MMOPartyFrame`: name, player id, class, level, HP, MP, the replication id, two repair warnings,
/// awakening level.
fn frame(name: &'static str, player_id: u64, rep_id: u64) -> Vec<W> {
    let mut out = vec![W::Str(name)];
    out.extend([player_id, 106, 85, 8400, 8000, 3300, 3200].map(|v| W::Int(v, 32)));
    out.extend([
        W::Int(rep_id, 64),
        W::Bool(true),
        W::Bool(false),
        W::Int(7, 32),
    ]);
    out
}

// covers: rpc:MMOPlayerState_C.ClinetStatePartyInvite rpc:MMOPlayerState_C.ClinetSendPartFrame
// covers: rpc:MMOPlayerState_C.ClinetSendInsertPartFrame rpc:MMOPlayerState_C.ClinetRemovePartFrame
#[test]
fn the_party_calls_round_trip() {
    use mmo_player_state_c as m;
    let mut cases = [
        case!(
            m::ClinetStatePartyInviteParams,
            [W::Send, W::Str("Bea"), W::Send, W::Int(77, 32)]
        ),
        case!(m::ClinetSendPartFrameParams, []),
        case!(m::ClinetSendInsertPartFrameParams, []),
        case!(m::ClinetRemovePartFrameParams, [W::Send, W::Int(5001, 32)]),
    ];
    let party = [W::Send, W::Int(77, 32)];
    let mut roster = party.to_vec();
    roster.extend([W::Send, W::Int(5001, 32), W::Send, W::Int(2, 16)]);
    roster.extend(frame("Bea", 5001, 9001));
    roster.extend(frame("Cem", 5002, 0));
    cases[1].spec = roster;
    let mut inserted = party.to_vec();
    inserted.push(W::Send);
    inserted.extend(frame("Cem", 5002, 9002));
    cases[2].spec = inserted;
    let mut refused = 0;
    for case in &cases {
        let id = format!("rpc:{}.{}", case.class, case.name);
        let (bytes, n) = write(&case.spec);
        let back = (case.roundtrip)(&mut BitReader::new(&bytes, n))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        let m = back.num_bits();
        assert_eq!((back.finish(false), m), (bytes.clone(), n), "{id}");
        for k in 0..n {
            assert!(
                (case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err(),
                "{id}: {k} bits"
            );
            refused += 1;
        }
        let row = matrix::record(&id).unwrap();
        assert_eq!(row.phase, 5, "{id}");
        assert_eq!(row.impl_state, matrix::Impl::Implemented, "{id}");
    }
    assert!(refused > 1000, "vacuum guard: {refused}");
}

// covers: tcp:0x27:party_leave tcp:0x27:party_invite tcp:0x27:party_invite_accept
// covers: tcp:0x27:party_invite_decline tcp:0x27:party_disband tcp:0x27:party_kick_member
// covers: tcp:0x27:party_change_leader tcp:0x27:party_membership_set
#[test]
fn the_party_rows_of_0x27_round_trip() {
    let rows: [(Dir, TcpMessage, Vec<u8>); 8] = [
        (
            Dir::C2S,
            TcpMessage::PartyLeave(PartyLeave {}),
            vec![0x27, 0x01],
        ),
        (
            Dir::C2S,
            TcpMessage::PartyInvite(PartyInvite { user_id: 5001 }),
            vec![0x27, 0x03, 0x89, 0x13, 0, 0],
        ),
        (
            Dir::C2S,
            TcpMessage::PartyInviteAccept(PartyInviteAccept { invite_part_id: 77 }),
            vec![0x27, 0x04, 77, 0, 0, 0],
        ),
        (
            Dir::C2S,
            TcpMessage::PartyInviteDecline(PartyInviteDecline { invite_part_id: 77 }),
            vec![0x27, 0x05, 77, 0, 0, 0],
        ),
        (
            Dir::C2S,
            TcpMessage::PartyDisband(PartyDisband {}),
            vec![0x27, 0x07],
        ),
        (
            Dir::C2S,
            TcpMessage::PartyKickMember(PartyKickMember { member_id: -1 }),
            vec![0x27, 0x08, 0xFF, 0xFF, 0xFF, 0xFF],
        ),
        (
            Dir::C2S,
            TcpMessage::PartyChangeLeader(PartyChangeLeader {
                new_leader_id: 5001,
            }),
            vec![0x27, 0x09, 0x89, 0x13, 0, 0],
        ),
        (
            Dir::S2C,
            TcpMessage::PartyMembershipSet(PartyMembershipSet {
                actor_id: 9001,
                party_id: -1,
                is_party_leader: true,
            }),
            vec![
                0x27, 0x06, 0x29, 0x23, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 1,
            ],
        ),
    ];
    let mut refused = 0;
    for (dir, msg, bytes) in rows {
        let mut written = Vec::new();
        msg.encode(&mut written).unwrap();
        assert_eq!(written, bytes, "{msg:?}");
        assert_eq!(decode_tcp(dir, &bytes).unwrap(), msg);
        for cut in 2..bytes.len() {
            assert!(decode_tcp(dir, &bytes[..cut]).is_err(), "{msg:?} at {cut}");
            refused += 1;
        }
        let mut longer = bytes;
        longer.push(0);
        assert!(decode_tcp(dir, &longer).is_err(), "{msg:?}: a byte more");
        refused += 1;
    }
    assert_eq!(refused, 8 + 5 * 4 + 13, "vacuum guard");
}
