//! Who may duel, where, and who may harm and help a duellist.

use glam::Vec3;
use ro_content::Nation;
use ro_game::combat::HpChange;
use ro_game::combat::stats::player_fields;
use ro_game::combat::target::{Combatant, TargetRefusal, ZoneRules, validate};
use ro_game::duel::{
    DuelPhase, DuelRefusal, DuelRules, DuelTie, Duellist, Relation, check, may_help, relation,
    zone_refuses,
};
use ro_game::player::Player;
use ro_game::unit::{Faction, PlayerId, UnitRef};
use ro_protocol::enums::{EDungeonType, EevtRoomType, RoomType};
use slotmap::SlotMap;

use crate::common;

const FIT: Duellist = Duellist {
    position: Vec3::ZERO,
    health: 100,
    taken: false,
    duelling: false,
    fighting: false,
};

/// One refusal each, from either side; the health limit is the client's 100 HP.
#[test]
fn every_refusal_of_the_players() {
    let rules = DuelRules::default();
    assert_eq!(check(&FIT, &FIT, &rules), Ok(()));
    let cases = [
        (
            Duellist { taken: true, ..FIT },
            DuelRefusal::PvpDualShopOrDeadError,
        ),
        (
            Duellist {
                position: Vec3::X * 1_000.0,
                ..FIT
            },
            DuelRefusal::PvpDualFar,
        ),
        (
            Duellist {
                duelling: true,
                ..FIT
            },
            DuelRefusal::PvpDualalready,
        ),
        (Duellist { health: 99, ..FIT }, DuelRefusal::PvpDualHpLimit),
        (
            Duellist {
                fighting: true,
                ..FIT
            },
            DuelRefusal::PvpDualStateError,
        ),
    ];
    for (other, why) in cases {
        assert_eq!(check(&FIT, &other, &rules), Err(why));
        assert_eq!(check(&other, &FIT, &rules), Err(why));
    }
    let near = Duellist {
        position: Vec3::X * 999.0,
        ..FIT
    };
    assert_eq!(check(&FIT, &near, &rules), Ok(()));
}

#[test]
fn no_duel_in_a_war_zone_or_a_room() {
    let room = Some(DuelRefusal::PvpDualEventMapError);
    let war = Some(DuelRefusal::PvpDualDisabledZone);
    let refused = |edit: fn(&mut ro_content::ZoneDefinition)| {
        let mut zone = common::dorion();
        edit(&mut zone);
        zone_refuses(&zone)
    };
    assert_eq!(refused(|_| {}), None, "Dorion");
    assert_eq!(refused(|z| z.is_war_zone = true), war);
    assert_eq!(refused(|z| z.is_player_kill_zone = true), war);
    assert_eq!(refused(|z| z.is_player_kill_event_zone = true), war);
    assert_eq!(refused(|z| z.is_event_zone = true), room);
    assert_eq!(refused(|z| z.room_type = RoomType::Dungeon), room);
    assert_eq!(
        refused(|z| z.event_room_type = EevtRoomType::try_from(1_u8).ok()),
        room
    );
    assert_eq!(
        refused(|z| z.dungeon_type = EDungeonType::try_from(1_u8).ok()),
        room
    );
}

fn player(nation: Nation, tie: Option<(PlayerId, DuelPhase)>) -> Player {
    let mut player = common::player(&common::warrior_row(), 1);
    player.nation = nation;
    player.unit.faction = Faction(nation);
    player.unit.combat.duel = tie.map(|(opponent, phase)| DuelTie { opponent, phase });
    player
}

/// Two of one nation duel in Dorion, beside a real enemy of theirs and a friend: only the two may hit each
/// other, and only while the fight runs. The zone's own rule (the nations fight, one nation does not)
/// holds for everybody else, and for the two again after the truce. The user's rule K304 (2).
#[test]
fn outsider_cannot_hit_a_duellist() {
    let mut keys: SlotMap<PlayerId, ()> = SlotMap::with_key();
    let [a, b, friend, enemy, foe] = [(); 5].map(|()| keys.insert(()));
    let rules = ZoneRules::of(&common::dorion());
    assert!(
        rules.attack_other_nation && !rules.attack_same_nation,
        "vacuum guard"
    );
    let content = common::content();
    let may = |(ia, pa): (PlayerId, &Player), (ib, pb): (PlayerId, &Player)| {
        let fields = (
            player_fields(pa, &content.items),
            player_fields(pb, &content.items),
        );
        fn side<'a>(
            id: PlayerId,
            player: &'a Player,
            fields: &'a ro_game::combat::stats::CombatFields,
        ) -> Combatant<'a> {
            Combatant {
                who: UnitRef::Player(id),
                unit: &player.unit,
                fields,
                can_attack: true,
                can_be_attacked: true,
                sitting: false,
            }
        }
        validate(&side(ia, pa, &fields.0), &side(ib, pb, &fields.1), &rules)
    };
    let refused = Err(TargetRefusal::Friendly);
    let plain = player(Nation::Karus, None);
    let other_nation = player(Nation::Elmorad, None);
    for (phase, fight, outside) in [
        (DuelPhase::Countdown, refused, refused),
        (DuelPhase::Fight, Ok(()), refused),
        // After the end a real enemy is one again, and a friend stays one.
        (DuelPhase::Truce, refused, Ok(())),
    ] {
        let pa = player(Nation::Karus, Some((b, phase)));
        let pb = player(Nation::Karus, Some((a, phase)));
        assert_eq!(may((a, &pa), (b, &pb)), fight, "{phase:?}");
        assert_eq!(may((b, &pb), (a, &pa)), fight, "{phase:?}");
        assert_eq!(may((enemy, &other_nation), (a, &pa)), outside, "{phase:?}");
        assert_eq!(may((a, &pa), (enemy, &other_nation)), outside, "{phase:?}");
        assert_eq!(may((friend, &plain), (a, &pa)), refused, "{phase:?}");
    }
    // Next to them the war goes on.
    assert_eq!(may((friend, &plain), (enemy, &other_nation)), Ok(()));
    assert_eq!(may((foe, &other_nation), (enemy, &other_nation)), refused);
}

/// A monster hits a duellist as anybody; a tie only one side holds keeps the two apart.
#[test]
fn a_duel_binds_only_its_two_players() {
    let mut keys: SlotMap<PlayerId, ()> = SlotMap::with_key();
    let [a, b] = [(); 2].map(|()| keys.insert(()));
    let mut npcs: SlotMap<ro_game::npc::NpcKey, ()> = SlotMap::with_key();
    let monster = UnitRef::Npc(npcs.insert(()));
    let tied = player(Nation::Karus, Some((b, DuelPhase::Fight)));
    let plain = player(Nation::Karus, None);
    assert_eq!(
        relation((monster, &plain.unit), (UnitRef::Player(a), &tied.unit)),
        Relation::Unbound
    );
    assert_eq!(
        relation(
            (UnitRef::Player(a), &tied.unit),
            (UnitRef::Player(b), &plain.unit)
        ),
        Relation::Apart
    );
}

/// A third player's heal does not reach a duellist, nor does the duellist's own reach its friends or its
/// opponent; it still helps itself, and after the end everybody helps again.
#[test]
fn nobody_helps_a_duellist() {
    let mut keys: SlotMap<PlayerId, ()> = SlotMap::with_key();
    let [a, b, healer] = [(); 3].map(|()| UnitRef::Player(keys.insert(())));
    let UnitRef::Player(opponent) = b else {
        unreachable!("a player")
    };
    let plain = player(Nation::Karus, None);
    for (phase, helped) in [
        (DuelPhase::Countdown, false),
        (DuelPhase::Fight, false),
        (DuelPhase::Truce, true),
    ] {
        let tied = player(Nation::Karus, Some((opponent, phase)));
        assert_eq!(
            may_help((healer, &plain.unit), (a, &tied.unit)),
            helped,
            "{phase:?}"
        );
        assert_eq!(may_help((a, &tied.unit), (healer, &plain.unit)), helped);
        assert_eq!(may_help((a, &tied.unit), (b, &tied.unit)), helped);
        assert!(may_help((a, &tied.unit), (a, &tied.unit)), "itself");
    }
}

/// The opponent's hit keeps the last HP and wears nothing, lethal or not.
#[test]
fn a_duel_hit_kills_and_wears_nothing() {
    let lethal = HpChange {
        hp_after: 0,
        dealt_wear: Some(50),
        taken_wear: Some(50),
        notify: true,
        dies: true,
        ..HpChange::default()
    };
    let mut hit = lethal;
    assert!(hit.spare());
    assert_eq!(
        hit,
        HpChange {
            hp_after: 1,
            notify: true,
            ..HpChange::default()
        }
    );
    let mut hit = HpChange {
        hp_after: 40,
        dies: false,
        ..lethal
    };
    assert!(!hit.spare());
    assert_eq!(
        (hit.hp_after, hit.dealt_wear, hit.taken_wear),
        (40, None, None)
    );
}
