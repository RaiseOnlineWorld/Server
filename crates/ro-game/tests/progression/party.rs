//! The experience of a kill in a party (plan Phase 6 Task 6, `party::share::experience`, `guessed`): the
//! damage of the party's members makes one pool, the members alive and within 50 m of the monster share it
//! by level, a member above the monster's `maximum_experience_drop_level` gets nothing, a member that is not
//! in the instance (K223 (3): another zone, a broken connection) gets nothing and takes nothing from the
//! others, and a party of one gets what a solo player gets.

use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::instance::InstanceInput;
use ro_game::party::{
    PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView, PartyVitals,
};
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::enums::PlayerResHpType;
use ro_util::CharacterId;

use crate::flow::{World, content_with, world_with};
use crate::ports::monster;

/// The party of the tests.
const PARTY: PartyId = PartyId(77);
/// A monster whose level is above every player here, so no level cut applies.
const EXPERIENCE: f32 = 900.0;
/// The monster's health ([`World`]'s).
const HEALTH: i32 = 1500;
/// A character of the party that plays in no instance here.
const AWAY: CharacterId = CharacterId(99);

/// A player `c` of `level`, `east_m` metres east of the monster.
fn player(w: &mut World, c: i64, level: i32, east_m: f32) -> PlayerId {
    let p = w.add_player(c, east_m * 100.0);
    w.instance.player_mut(p).unwrap().level = level;
    p
}

fn member(w: &World, p: PlayerId) -> PartyMember {
    PartyMember::of(&w.instance.player(p).unwrap().player).unwrap()
}

/// A member of the party that is not in the game here.
fn away() -> PartyMember {
    PartyMember {
        character: AWAY,
        player_id: 99,
        name: "Away".to_owned(),
        class: 1,
        level: 30,
        awake_level: 0,
        channel: None,
        vitals: PartyVitals::default(),
    }
}

/// World says that `members` are the party [`PARTY`].
fn party(w: &mut World, members: Vec<PartyMember>) {
    let who = members.last().unwrap().character;
    let view = PartyView {
        id: PARTY,
        leader: members[0].character,
        members,
        version: 1,
    };
    let update = PartyUpdate::Changed {
        view,
        cause: PartyCause::Joined,
        who,
    };
    w.inbound
        .try_send(InstanceInput::Party(PartyInput::Update(update)))
        .unwrap();
    w.step();
}

fn party_of(w: &mut World, players: &[PlayerId]) {
    let members = players.iter().map(|p| member(w, *p)).collect();
    party(w, members);
}

/// The monster dies of `hits`, which add up to its health.
fn kill(w: &mut World, hits: &[(PlayerId, i32)]) {
    assert_eq!(hits.iter().map(|(_, d)| d).sum::<i32>(), HEALTH);
    let effects = hits
        .iter()
        .map(|(from, amount)| Effect::Damage {
            from: UnitRef::Player(*from),
            to: UnitRef::Npc(w.npc),
            amount: *amount,
            kind: DamageKind::Basic,
            magic: None,
        })
        .collect();
    w.apply(effects);
    assert!(!w.monster().is_alive(), "the hits kill");
}

fn exp_of(w: &World, players: &[PlayerId]) -> Vec<i64> {
    players
        .iter()
        .map(|p| w.instance.player(*p).unwrap().player.exp.0)
        .collect()
}

#[test]
fn a_party_shares_the_experience_of_a_kill_by_level() {
    let (mut w, killer) = world_with(content_with(monster(EXPERIENCE, None)), 30, 0);
    let near = player(&mut w, 2, 60, 4.0);
    let far = player(&mut w, 3, 30, 60.0);
    let dead = player(&mut w, 4, 30, 3.0);
    let stranger = player(&mut w, 5, 30, 3.0);
    party_of(&mut w, &[killer, near, far, dead]);
    assert_eq!(
        w.instance.party_members_here(CharacterId(1)).len(),
        4,
        "vacuum guard: the party is here"
    );
    w.instance.player_mut(dead).unwrap().activity.posture = PlayerResHpType::PlayerUserDead;
    kill(&mut w, &[(killer, HEALTH)]);
    // 900 by the levels 30 and 60 of the two that share; the far, the dead and the stranger get nothing.
    assert_eq!(
        exp_of(&w, &[killer, near, far, dead, stranger]),
        [300, 600, 0, 0, 0]
    );
}

#[test]
fn a_party_of_one_here_gets_what_a_solo_player_gets() {
    let solo = {
        let (mut w, killer) = world_with(content_with(monster(EXPERIENCE, None)), 30, 0);
        kill(&mut w, &[(killer, HEALTH)]);
        exp_of(&w, &[killer])
    };
    assert_eq!(solo, [900], "vacuum guard: the solo kill gives the whole");
    let (mut w, killer) = world_with(content_with(monster(EXPERIENCE, None)), 30, 0);
    // The other member is not in the instance (K223 (3)): it has no share and takes none.
    let killer_member = member(&w, killer);
    party(&mut w, vec![killer_member, away()]);
    assert_eq!(
        w.instance.party_of(CharacterId(1)).unwrap().members.len(),
        2,
        "vacuum guard: the party holds the absent member"
    );
    kill(&mut w, &[(killer, HEALTH)]);
    assert_eq!(exp_of(&w, &[killer]), solo);
}

#[test]
fn a_member_above_the_level_limit_gets_nothing_and_takes_nothing() {
    let (mut w, killer) = world_with(content_with(monster(EXPERIENCE, Some(50))), 30, 0);
    let above = player(&mut w, 2, 60, 4.0);
    party_of(&mut w, &[killer, above]);
    kill(&mut w, &[(above, HEALTH)]);
    // The damage is the party's; the one above the limit is no sharer, so the other takes the pool.
    assert_eq!(exp_of(&w, &[killer, above]), [900, 0]);
}

#[test]
fn a_party_pools_its_damage_and_a_stranger_keeps_its_own_share() {
    let (mut w, killer) = world_with(content_with(monster(EXPERIENCE, None)), 30, 0);
    let mate = player(&mut w, 2, 60, 4.0);
    let stranger = player(&mut w, 3, 30, 3.0);
    party_of(&mut w, &[killer, mate]);
    // The party dealt half (500 + 250 of 1500), the stranger the other half.
    kill(&mut w, &[(stranger, 750), (mate, 250), (killer, 500)]);
    // The party's 450 by the levels 30 and 60; the stranger's own 450.
    assert_eq!(exp_of(&w, &[killer, mate, stranger]), [150, 300, 450]);
    let shared: i64 = exp_of(&w, &[killer, mate]).iter().sum();
    assert!(shared <= 450, "the shares never exceed the pool");
}

#[test]
fn a_member_far_from_the_monster_still_earns_for_the_party() {
    // The damage of a member beyond 50 m counts for the party's pool; only the members in range share it.
    let (mut w, near) = world_with(content_with(monster(EXPERIENCE, None)), 30, 0);
    let archer = player(&mut w, 2, 30, 60.0);
    party_of(&mut w, &[near, archer]);
    kill(&mut w, &[(archer, HEALTH)]);
    assert_eq!(exp_of(&w, &[near, archer]), [900, 0]);
    // Placed somewhere else, the same kill alone gives the archer nothing at all (the solo range).
    let (mut w, _) = world_with(content_with(monster(EXPERIENCE, None)), 30, 0);
    let alone = player(&mut w, 2, 30, 60.0);
    kill(&mut w, &[(alone, HEALTH)]);
    assert_eq!(exp_of(&w, &[alone]), [0]);
}
