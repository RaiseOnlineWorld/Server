//! The rules of joining and leaving a party.

use super::{DORION, LUNASKAR, channel_of, member};
use ro_game::party::{
    PartyBook, PartyCause, PartyCommand, PartyEnd, PartyId, PartyMember, PartyRefusal, PartyRules,
    PartyUpdate, PartyView,
};
use ro_util::CharacterId;
use std::time::{Duration, Instant};

const SECOND: Duration = Duration::from_secs(1);

fn invite(to: i32) -> PartyCommand {
    PartyCommand::Invite {
        to: member(to).character,
        mixed_nations: false,
    }
}

fn id(n: i32) -> CharacterId {
    member(n).character
}

/// The book of one test and its time.
struct Book {
    book: PartyBook,
    now: Instant,
}

impl Book {
    fn new() -> Self {
        Self {
            book: PartyBook::new(PartyRules::default()),
            now: Instant::now(),
        }
    }

    /// A command as World carries it out: the sweep first.
    fn run(&mut self, by: i32, command: PartyCommand) -> Result<Vec<PartyUpdate>, PartyRefusal> {
        let mut updates = self.book.sweep(self.now);
        updates.extend(self.book.apply(&member(by), command, self.now)?);
        Ok(updates)
    }

    /// `by` invites `to`; the id the invite carries.
    fn invited(&mut self, by: i32, to: i32) -> PartyId {
        let updates = self.run(by, invite(to)).unwrap();
        match updates.as_slice() {
            [PartyUpdate::Invited { invite, to: who }] => {
                assert_eq!(*who, id(to));
                assert_eq!(invite.leader_name, member(by).name);
                invite.party
            }
            other => panic!("{other:?}"),
        }
    }

    fn joins(&mut self, by: i32, to: i32) -> PartyId {
        let party = self.invited(by, to);
        self.run(to, PartyCommand::Accept(party)).unwrap();
        party
    }

    /// A party led by 1 with the members 1 to `n`, who joined in this order.
    fn of(n: i32) -> (Self, PartyId) {
        let mut book = Self::new();
        let mut party = None;
        for to in 2..=n {
            party = Some(book.joins(1, to));
        }
        assert_eq!(book.members(1), (1..=n).collect::<Vec<_>>());
        (book, party.unwrap())
    }

    fn view(&self, of: i32) -> Option<&PartyView> {
        self.book.party_of(id(of))
    }

    /// The members of the party of `of`, by number, in the view's order.
    fn members(&self, of: i32) -> Vec<i32> {
        self.view(of)
            .map(|view| view.members.iter().map(|m| m.player_id).collect())
            .unwrap_or_default()
    }

    fn leader(&self, of: i32) -> CharacterId {
        self.view(of).unwrap().leader
    }

    fn later(&mut self, by: Duration) {
        self.now += by;
    }
}

/// The causes of the changes among `updates`, with the member each is about.
fn causes(updates: &[PartyUpdate]) -> Vec<(PartyCause, CharacterId)> {
    updates
        .iter()
        .filter_map(|update| match update {
            PartyUpdate::Changed { cause, who, .. } => Some((*cause, *who)),
            _ => None,
        })
        .collect()
}

#[test]
fn an_accepted_invite_forms_a_party() {
    let mut b = Book::new();
    let party = b.invited(1, 2);
    assert!(b.view(1).is_none(), "an invite alone is no party");
    let updates = b.run(2, PartyCommand::Accept(party)).unwrap();
    let [
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who,
        },
    ] = updates.as_slice()
    else {
        panic!("{updates:?}");
    };
    assert_eq!((view.id, view.leader, *who), (party, id(1), id(2)));
    assert_eq!(view.members, [member(1), member(2)]);
    assert_eq!(b.view(1), Some(view));
    assert_eq!(b.view(2), Some(view));
}

/// Exactly 30 seconds after the invite it is over; a moment before it still holds.
#[test]
fn an_expired_invite_is_refused() {
    let mut b = Book::new();
    let party = b.invited(1, 2);
    b.later(30 * SECOND);
    assert_eq!(
        b.run(2, PartyCommand::Accept(party)),
        Err(PartyRefusal::NoInvite)
    );
    assert!(b.view(1).is_none());
    assert!(!b.book.is_waiting(), "nothing of the invite is left");

    let party = b.invited(1, 2);
    b.later(30 * SECOND - Duration::from_millis(1));
    b.run(2, PartyCommand::Accept(party)).unwrap();
    assert_eq!(b.members(2), [1, 2]);
}

#[test]
fn the_ninth_member_is_refused() {
    let (mut b, _) = Book::of(7);
    // One place is free: the second invite is refused, because the first may take it.
    let party = b.invited(1, 8);
    assert_eq!(b.run(1, invite(9)), Err(PartyRefusal::PartyFull));
    b.run(8, PartyCommand::Accept(party)).unwrap();
    assert_eq!(b.members(8).len(), 8);
    assert_eq!(b.run(1, invite(9)), Err(PartyRefusal::PartyFull));
}

#[test]
fn only_the_leader_kicks_disbands_and_promotes() {
    let (mut b, party) = Book::of(3);
    let before = b.view(1).cloned();
    for command in [
        PartyCommand::Kick(id(3)),
        PartyCommand::Promote(id(2)),
        PartyCommand::Disband,
        invite(4),
    ] {
        assert_eq!(b.run(2, command), Err(PartyRefusal::NotLeader));
    }
    assert_eq!(b.view(1).cloned(), before, "a refusal changes nothing");
    assert_eq!(
        b.run(1, PartyCommand::Kick(id(4))),
        Err(PartyRefusal::NotAMember)
    );
    assert_eq!(
        b.run(1, PartyCommand::Kick(id(1))),
        Err(PartyRefusal::Yourself)
    );
    assert_eq!(b.run(4, PartyCommand::Leave), Err(PartyRefusal::NotInParty));

    let updates = b.run(1, PartyCommand::Promote(id(2))).unwrap();
    assert_eq!(causes(&updates), [(PartyCause::Promoted, id(2))]);
    assert_eq!(b.leader(1), id(2));
    assert_eq!(
        b.run(1, PartyCommand::Kick(id(3))),
        Err(PartyRefusal::NotLeader)
    );
    assert_eq!(
        b.run(2, PartyCommand::Disband),
        Ok(vec![PartyUpdate::Ended {
            id: party,
            members: vec![id(1), id(2), id(3)],
            end: PartyEnd::Disbanded,
        }])
    );
    assert!((1..=3).all(|n| b.view(n).is_none()));
}

#[test]
fn the_leader_leaving_promotes_the_oldest_member() {
    let (mut b, _) = Book::of(4);
    // 2 is not in the game: the lead goes to the oldest member that is.
    b.book.left(id(2), b.now);
    let updates = b.run(1, PartyCommand::Leave).unwrap();
    assert_eq!(causes(&updates), [(PartyCause::Left, id(1))]);
    assert_eq!((b.leader(3), b.members(3)), (id(3), vec![2, 3, 4]));
    b.book.entered(id(2), channel_of(DORION));
    b.run(3, PartyCommand::Leave).unwrap();
    assert_eq!((b.leader(4), b.members(4)), (id(2), vec![2, 4]));
}

#[test]
fn the_last_member_ends_the_party() {
    let (mut b, party) = Book::of(2);
    b.invited(1, 3);
    let updates = b.run(2, PartyCommand::Leave).unwrap();
    let [
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Left,
            who,
        },
        ended,
    ] = updates.as_slice()
    else {
        panic!("{updates:?}");
    };
    assert_eq!((view.members.len(), *who), (1, id(2)));
    assert_eq!(
        *ended,
        PartyUpdate::Ended {
            id: party,
            members: vec![id(1)],
            end: PartyEnd::TooFew,
        }
    );
    assert!(b.view(1).is_none());
    assert_eq!(
        b.run(3, PartyCommand::Accept(party)),
        Err(PartyRefusal::NoInvite),
        "the invites of an ended party end with it"
    );
}

/// K357 (the user's official play; Phase 6 T7's `party_survives_a_zone_change`, carried as A-9): all members play
/// in one zone and channel. A member that comes into another zone or channel is no member any more (the leader
/// too: the lead passes on); one that comes back into the channel it left keeps its place, and a room of an event
/// or a dungeon, which the party enters together, is no change.
#[test]
fn a_zone_or_channel_change_removes_the_member_from_the_party() {
    let (mut b, _) = Book::of(3);
    let updates = b.book.left(id(1), b.now);
    assert_eq!(causes(&updates), [(PartyCause::Moved, id(1))]);
    assert_eq!(b.view(2).unwrap().members[0].channel, None);
    b.later(20 * SECOND);
    let updates = b.book.entered(id(1), channel_of(LUNASKAR));
    assert_eq!(causes(&updates), [(PartyCause::Left, id(1))]);
    assert_eq!((b.leader(2), b.members(2)), (id(2), vec![2, 3]));
    assert!(b.view(1).is_none());
    // Back into the same channel: the place is kept.
    b.book.left(id(2), b.now);
    let updates = b.book.entered(id(2), channel_of(DORION));
    assert_eq!(causes(&updates), [(PartyCause::Moved, id(2))]);
    assert_eq!(b.members(3), [2, 3]);
    // A room and the way home from it into the old channel: the place is kept.
    b.book.left(id(3), b.now);
    b.book.entered_room(id(3), channel_of(LUNASKAR));
    b.book.left(id(3), b.now);
    b.book.entered(id(3), channel_of(DORION));
    assert_eq!(b.members(2), [2, 3]);
}

#[test]
fn a_lost_member_keeps_the_place_for_sixty_seconds() {
    let (mut b, _) = Book::of(3);
    b.book.left(id(1), b.now);
    b.later(60 * SECOND - Duration::from_millis(1));
    assert_eq!(b.book.sweep(b.now), []);
    assert_eq!((b.leader(2), b.members(2)), (id(1), vec![1, 2, 3]));
    b.later(Duration::from_millis(1));
    let updates = b.book.sweep(b.now);
    assert_eq!(causes(&updates), [(PartyCause::Lost, id(1))]);
    assert_eq!((b.leader(2), b.members(2)), (id(2), vec![2, 3]));
    assert!(!b.book.is_waiting());
}

/// A login that is under way when the time runs out keeps the place until it ends.
#[test]
fn a_member_being_admitted_keeps_the_place() {
    let (mut b, _) = Book::of(2);
    b.book.left(id(2), b.now);
    b.later(59 * SECOND);
    b.book.keep_place(id(2), b.now);
    b.later(30 * SECOND);
    assert_eq!(b.book.sweep(b.now), []);
    b.book.entered(id(2), channel_of(DORION));
    assert_eq!(b.members(1), [1, 2]);
}

/// Everybody is gone: the party ends once, whoever is swept first.
#[test]
fn a_party_whose_members_are_all_lost_ends_once() {
    let (mut b, party) = Book::of(3);
    for n in 1..=3 {
        b.book.left(id(n), b.now);
    }
    b.later(60 * SECOND);
    let updates = b.book.sweep(b.now);
    let ends = updates
        .iter()
        .filter(|u| matches!(u, PartyUpdate::Ended { id, .. } if *id == party))
        .count();
    assert_eq!((causes(&updates).len(), ends), (2, 1), "{updates:?}");
    assert!((1..=3).all(|n| b.view(n).is_none()));
}

#[test]
fn a_member_that_is_away_can_be_kicked() {
    let (mut b, _) = Book::of(3);
    b.book.left(id(2), b.now);
    let updates = b.run(1, PartyCommand::Kick(id(2))).unwrap();
    assert_eq!(causes(&updates), [(PartyCause::Kicked, id(2))]);
    // It comes back into no party.
    assert_eq!(b.book.entered(id(2), channel_of(LUNASKAR)), []);
    assert_eq!(b.book.state_of(id(2), b.now).party, None);
    assert_eq!(b.members(1), [1, 3]);
}

#[test]
fn two_accepts_of_one_invite_add_one_member() {
    let mut b = Book::new();
    let party = b.invited(1, 2);
    b.run(2, PartyCommand::Accept(party)).unwrap();
    assert_eq!(
        b.run(2, PartyCommand::Accept(party)),
        Err(PartyRefusal::AlreadyInParty)
    );
    assert_eq!(b.members(1), [1, 2]);
    // Nor does the used invite serve once it left again.
    b.joins(1, 3);
    b.run(2, PartyCommand::Leave).unwrap();
    assert_eq!(
        b.run(2, PartyCommand::Accept(party)),
        Err(PartyRefusal::NoInvite)
    );
}

#[test]
fn a_party_id_without_an_invite_is_refused() {
    let (mut b, party) = Book::of(2);
    for command in [PartyCommand::Accept(party), PartyCommand::Decline(party)] {
        assert_eq!(b.run(3, command), Err(PartyRefusal::NoInvite));
    }
    // An open invite is not used up by a wrong id.
    b.invited(1, 3);
    assert_eq!(
        b.run(3, PartyCommand::Accept(PartyId(party.0 + 1))),
        Err(PartyRefusal::NoInvite)
    );
    b.run(3, PartyCommand::Accept(party)).unwrap();
    assert_eq!(b.members(3), [1, 2, 3]);
}

/// Two players invite the same one: the second is refused while the first invite is open.
#[test]
fn two_invites_to_one_player_leave_one_open() {
    let mut b = Book::new();
    let first = b.invited(1, 3);
    assert_eq!(b.run(2, invite(3)), Err(PartyRefusal::TargetInvited));
    assert_eq!(b.run(1, invite(3)), Err(PartyRefusal::TargetInvited));
    let updates = b.run(3, PartyCommand::Decline(first)).unwrap();
    assert_eq!(
        updates,
        [PartyUpdate::Declined {
            by: id(3),
            name: "Hero3".to_owned(),
            to: id(1),
        }]
    );
    let second = b.invited(2, 3);
    assert_ne!(first, second);
    b.run(3, PartyCommand::Accept(second)).unwrap();
    assert_eq!(b.members(3), [2, 3]);
    assert!(b.view(1).is_none());
}

/// One player invites two before it has a party: both invites lead into the same party, whoever
/// accepts first.
#[test]
fn two_invites_of_a_player_without_a_party_lead_into_one() {
    let mut b = Book::new();
    let (to_two, to_three) = (b.invited(1, 2), b.invited(1, 3));
    assert_eq!(to_two, to_three);
    b.run(3, PartyCommand::Accept(to_three)).unwrap();
    b.run(2, PartyCommand::Accept(to_two)).unwrap();
    assert_eq!((b.leader(2), b.members(2)), (id(1), vec![1, 3, 2]));
}

/// Two players invite each other: the first accept decides, the other invite is gone.
#[test]
fn players_that_invite_each_other_end_in_one_party() {
    let mut b = Book::new();
    let (of_one, of_two) = (b.invited(1, 2), b.invited(2, 1));
    b.run(1, PartyCommand::Accept(of_two)).unwrap();
    assert_eq!((b.leader(1), b.members(1)), (id(2), vec![2, 1]));
    assert_eq!(
        b.run(2, PartyCommand::Accept(of_one)),
        Err(PartyRefusal::AlreadyInParty)
    );
    assert!(!b.book.is_waiting());
}

/// An inviter that joins another party takes its own invites with it.
#[test]
fn an_inviter_that_joins_elsewhere_ends_its_invites() {
    let mut b = Book::new();
    let own = b.invited(1, 2);
    b.joins(3, 1);
    assert_eq!(
        b.run(2, PartyCommand::Accept(own)),
        Err(PartyRefusal::NoInvite)
    );
    assert_eq!(b.members(1), [3, 1]);
}

/// The inviter changes the zone before the answer: the party forms with it away, and its time runs.
#[test]
fn an_accept_while_the_inviter_is_away_forms_the_party() {
    let mut b = Book::new();
    let party = b.invited(1, 2);
    b.book.left(id(1), b.now);
    b.later(10 * SECOND);
    b.run(2, PartyCommand::Accept(party)).unwrap();
    assert_eq!((b.leader(2), b.members(2)), (id(1), vec![1, 2]));
    b.later(50 * SECOND);
    let updates = b.book.sweep(b.now);
    assert_eq!(causes(&updates), [(PartyCause::Lost, id(1))]);
    assert!(b.view(2).is_none());
}

#[test]
fn a_kick_and_a_leave_carry_their_cause() {
    let (mut b, _) = Book::of(4);
    let kick = b.run(1, PartyCommand::Kick(id(2))).unwrap();
    let leave = b.run(3, PartyCommand::Leave).unwrap();
    assert_eq!(causes(&kick), [(PartyCause::Kicked, id(2))]);
    assert_eq!(causes(&leave), [(PartyCause::Left, id(3))]);
}

#[test]
fn every_change_raises_the_version() {
    let (mut b, _) = Book::of(3);
    let mut last = b.view(1).unwrap().version;
    let mut raised = 0;
    // The refresh names another channel than World's: the book keeps World's.
    let higher = PartyMember {
        level: 61,
        channel: Some(channel_of(LUNASKAR)),
        ..member(2)
    };
    for step in 0..4 {
        let updates = match step {
            0 => b.book.left(id(2), b.now),
            // Back on the channel it left: another one would take it out of the party (K357).
            1 => b.book.entered(id(2), channel_of(DORION)),
            2 => b.book.apply(&higher, PartyCommand::Refresh, b.now).unwrap(),
            _ => b.run(1, PartyCommand::Promote(id(2))).unwrap(),
        };
        let [PartyUpdate::Changed { view, .. }] = updates.as_slice() else {
            panic!("{updates:?}");
        };
        assert!(view.version > last);
        last = view.version;
        raised += 1;
    }
    assert_eq!(raised, 4);
    // What is told again changes nothing.
    assert_eq!(
        b.book.apply(&higher, PartyCommand::Refresh, b.now),
        Ok(vec![])
    );
    let member = b.view(1).unwrap().member(id(2)).unwrap().clone();
    assert_eq!(
        (member.level, member.channel),
        (61, Some(channel_of(DORION))),
        "the channel is World's, not the sender's"
    );
}

#[test]
fn a_changed_nation_leaves_the_party() {
    let (mut b, _) = Book::of(3);
    let updates = b.book.changed_nation(id(1));
    assert_eq!(causes(&updates), [(PartyCause::Left, id(1))]);
    assert_eq!((b.leader(2), b.members(2)), (id(2), vec![2, 3]));
}

/// The room of the Crystal Fortress War tests: team A of instance 7.
const ROOM_A: ro_game::party::RoomTeam = ro_game::party::RoomTeam {
    instance: ro_game::instance::InstanceId(7),
    team: 1,
};

/// RE E3 (WP-A 10): the server forms the party of a room's team. The first member waits, the second makes the party
/// with the first as its leader, the next ones join it; a member of the party already changes nothing.
#[test]
fn the_server_forms_the_party_of_a_rooms_team() {
    let mut b = Book::new();
    assert_eq!(b.book.join_room_party(ROOM_A, &member(1)), []);
    assert!(b.view(1).is_none(), "one member is no party");
    let updates = b.book.join_room_party(ROOM_A, &member(2));
    assert_eq!(causes(&updates), [(PartyCause::Joined, id(2))]);
    assert_eq!((b.leader(2), b.members(2)), (id(1), vec![1, 2]));
    let updates = b.book.join_room_party(ROOM_A, &member(3));
    assert_eq!(causes(&updates), [(PartyCause::Joined, id(3))]);
    assert_eq!(b.members(1), [1, 2, 3]);
    assert_eq!(b.book.join_room_party(ROOM_A, &member(3)), [], "once");
    // The other team, and the same team of another room, have parties of their own.
    let team_b = ro_game::party::RoomTeam { team: 2, ..ROOM_A };
    b.book.join_room_party(team_b, &member(4));
    b.book.join_room_party(team_b, &member(5));
    assert_eq!((b.leader(5), b.members(5)), (id(4), vec![4, 5]));
    assert_ne!(b.view(1).unwrap().id, b.view(4).unwrap().id);
}

/// A member's own party is left for the room party (its old party goes on without it, or ends when one is left), and a
/// full room party (8) takes nobody more.
#[test]
fn a_room_party_takes_its_members_out_of_their_parties_and_holds_eight() {
    let (mut b, old) = Book::of(3);
    for n in 10..17 {
        b.book.join_room_party(ROOM_A, &member(n));
    }
    assert_eq!(b.members(10).len(), 7);
    let updates = b.book.join_room_party(ROOM_A, &member(3));
    assert_eq!(
        causes(&updates),
        [(PartyCause::Left, id(3)), (PartyCause::Joined, id(3))]
    );
    assert_eq!(b.view(1).unwrap().id, old, "1 and 2 keep their party");
    assert_eq!(b.members(10).len(), 8);
    // The ninth stays out of every party: its own one ended with its leave.
    let updates = b.book.join_room_party(ROOM_A, &member(2));
    assert_eq!(causes(&updates), [(PartyCause::Left, id(2))]);
    assert!(b.view(2).is_none());
    assert!(b.view(1).is_none(), "one left alone is no party");
    assert_eq!(b.members(10).len(), 8);
}

/// Back from the room in a channel, a member leaves the room party; the party ends when one is left, who waits for the
/// next of its team.
#[test]
fn a_member_back_from_the_room_leaves_the_room_party() {
    let mut b = Book::new();
    b.book.join_room_party(ROOM_A, &member(1));
    b.book.join_room_party(ROOM_A, &member(2));
    b.book.join_room_party(ROOM_A, &member(3));
    let updates = b.book.entered(id(3), channel_of(DORION));
    assert_eq!(causes(&updates), [(PartyCause::Left, id(3))]);
    assert_eq!(b.members(1), [1, 2]);
    let updates = b.book.entered(id(2), channel_of(DORION));
    assert!(
        updates.iter().any(|u| matches!(
            u,
            PartyUpdate::Ended {
                end: PartyEnd::TooFew,
                ..
            }
        )),
        "{updates:?}"
    );
    assert!(b.view(1).is_none());
    // The one left in the room waits for its team again (review game-rest-2): the next member makes the party with it.
    let updates = b.book.join_room_party(ROOM_A, &member(4));
    assert_eq!(causes(&updates), [(PartyCause::Joined, id(4))]);
    assert_eq!((b.leader(4), b.members(4)), (id(1), vec![1, 4]));
    b.book.join_room_party(ROOM_A, &member(5));
    assert_eq!(b.members(5), [1, 4, 5]);
}

/// Review game-rest-2: the one member a room party keeps when it ends waits for its team only while it is in the
/// room; an absent one gets its turn at its next entry.
#[test]
fn an_absent_member_left_alone_by_its_room_party_does_not_wait() {
    let mut b = Book::new();
    b.book.join_room_party(ROOM_A, &member(1));
    b.book.join_room_party(ROOM_A, &member(2));
    b.book.left(id(1), b.now);
    b.book.entered(id(2), channel_of(DORION));
    assert!(b.view(1).is_none(), "vacuum guard: the party ended");
    assert_eq!(b.book.join_room_party(ROOM_A, &member(3)), [], "3 waits");
    b.book.join_room_party(ROOM_A, &member(4));
    assert_eq!((b.leader(4), b.members(4)), (id(3), vec![3, 4]));
}

/// Review game-rest-1: a member that waits for its team's party and leaves the game waits no more, so the next one
/// does not make a party led by who is gone; back in the room, it is asked again and joins.
#[test]
fn a_waiting_member_that_leaves_the_game_leads_no_room_party() {
    let mut b = Book::new();
    assert_eq!(b.book.join_room_party(ROOM_A, &member(1)), []);
    b.book.left(id(1), b.now);
    assert_eq!(
        b.book.join_room_party(ROOM_A, &member(2)),
        [],
        "2 waits in its place"
    );
    assert!(b.view(2).is_none());
    let updates = b.book.join_room_party(ROOM_A, &member(3));
    assert_eq!(causes(&updates), [(PartyCause::Joined, id(3))]);
    assert_eq!((b.leader(3), b.members(3)), (id(2), vec![2, 3]));
    b.book.entered_room(id(1), channel_of(DORION));
    b.book.join_room_party(ROOM_A, &member(1));
    assert_eq!(b.members(1), [2, 3, 1]);
}
