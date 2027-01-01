//! The rules that read a player's side follow a nation change at once (fix round 1 I-1).

use super::*;
use ro_content::{MagicBase, MagicId};
use ro_game::combat::attack::fields_of;
use ro_game::magic::area;
use ro_game::magic::cast::Caster;
use ro_game::player::AbnormalType;
use ro_game::unit::{Faction, PlayerId, UnitRef};
use ro_protocol::enums::SkillMoral;

const FRIENDS: MagicId = MagicId(106_011);
const ENEMIES: MagicId = MagicId(106_012);
const RADIUS_CM: u32 = 1_000;

/// An area for the caster's side and one against enemy players.
pub fn area_skills(builder: ContentBuilder) -> ContentBuilder {
    [
        (FRIENDS, SkillMoral::MoralAreaFriend),
        (ENEMIES, SkillMoral::MoralAreaEnemyOnlyPlayer),
    ]
    .into_iter()
    .fold(builder, |builder, (id, target)| {
        let (base, rows) = crate::common::speed_buff(id.0, 600, 100);
        // No class's: the trees of the classes stay as they are.
        let base = MagicBase {
            target,
            class: None,
            category: None,
            skill_page_id: 0,
            ..base
        };
        builder.magic_def(base, rows)
    })
}

/// Whether the area skill `magic` of `caster` takes `target`: the area rule, and for enemies the
/// attack rule of the zone (PvP between the nations only).
fn takes(s: &Services, magic: MagicId, caster: PlayerId, target: PlayerId) -> bool {
    let view = s.h.instance.view();
    let who = UnitRef::Player(caster);
    let player = &s.h.instance.player(caster).unwrap().player;
    let fields = fields_of(&view, who).unwrap();
    let caster = Caster {
        who,
        unit: &player.unit,
        owner: Some(player),
        fields: &fields,
    };
    let def = s.h.instance.content().magic.get(magic).unwrap();
    area::targets(&caster, def, player.unit.position, RADIUS_CM, &view)
        .contains(&UnitRef::Player(target))
}

#[tokio::test]
async fn combat_and_friendly_skills_follow_the_new_nation() {
    let mut s = with(NATION_SCROLL).await;
    let me = s.h.viewer;
    let at = s.h.viewer_at();
    let (karus, _) = s.h.subject(at);
    let (elmorad, _) = s.h.subject(at);
    let other = s.h.instance.player_mut(elmorad).unwrap();
    other.nation = Nation::Elmorad;
    other.unit.faction = Faction(Nation::Elmorad);
    // Nobody is under the protection of its entry.
    for id in [me, karus, elmorad] {
        s.h.instance.player_mut(id).unwrap().abnormal_type = AbnormalType::Normal;
    }
    let sides = |s: &Services| {
        [karus, elmorad].map(|other| {
            [
                takes(s, FRIENDS, me, other),
                takes(s, FRIENDS, other, me),
                takes(s, ENEMIES, me, other),
                takes(s, ENEMIES, other, me),
            ]
        })
    };
    let friend = [true, true, false, false];
    let enemy = [false, false, true, true];
    assert_eq!(sides(&s), [friend, enemy], "vacuum guard: a Karus player");
    ask_nation(&mut s, Nation::Elmorad);
    s.answer(Ok(()));
    assert_eq!(s.player().unit.faction, Faction(Nation::Elmorad));
    assert_eq!(sides(&s), [enemy, friend]);
}

/// The character stays where it stands; its next town return goes to the new nation's town of the level.
#[tokio::test]
async fn the_character_stays_and_returns_to_the_new_nations_town() {
    let mut s = with(NATION_SCROLL).await;
    let before = s.player().unit.position;
    ask_nation(&mut s, Nation::Elmorad);
    s.answer(Ok(()));
    assert_eq!(s.player().unit.position, before);
    let level = s.h.instance.zone().unwrap().level_path().to_owned();
    let zones = &s.h.instance.content().zones;
    let [town] = zones.town_points(&level, Nation::Elmorad)[..] else {
        panic!("one town of the new nation");
    };
    let (center, radius) = (town.location_cm, town.random_radius_cm);
    assert!(before.distance(center) > radius, "vacuum guard");
    // Below half its health the return is refused.
    let unit = &mut s.player_mut().unit;
    unit.health = unit.max_health;
    s.h.send_tcp(TcpMessage::TownReturnRequest(
        ro_protocol::tcp::TownReturnRequest {},
    ));
    s.h.tick();
    let after = s.player().unit.position;
    assert!(
        after.distance(center) <= radius,
        "{after} is not in {center}"
    );
}

/// The final save of the session's end.
fn final_save(s: &mut Services) -> ro_db::CharacterSnapshot {
    std::iter::from_fn(|| s.jobs.try_recv().ok())
        .find_map(|job| match job {
            PersistJob::FinalSave { snapshot, .. } => Some(snapshot),
            _ => None,
        })
        .expect("the final save of the session's end")
}

/// K411 (13), F 31136: the server ends the session after a nation change, once the client had its result; the player
/// leaves as a kick, so World ends the login session too.
#[tokio::test]
async fn the_session_ends_after_a_nation_change() {
    let mut s = with(NATION_SCROLL).await;
    let before = s.player().unit.position;
    ask_nation(&mut s, Nation::Elmorad);
    s.answer(Ok(()));
    assert_eq!(s.player().nation, Nation::Elmorad, "the result first");
    let wait = ro_game::character_service::NATION_CHANGE_SESSION_END;
    s.h.clock.advance(wait - Duration::from_millis(100));
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_some(), "vacuum guard");
    s.h.clock.advance(Duration::from_millis(100));
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_none());
    let saved = final_save(&mut s);
    assert_eq!(saved.zone_id, 7000);
    assert_eq!(saved.position, before, "in Dorion it stays where it stood");
}

/// A gender change ends no session.
#[tokio::test]
async fn a_gender_change_keeps_the_session() {
    let mut s = with(RACE_SCROLL).await;
    ask_race(&mut s, Race::OrcWarriorFemale);
    s.answer(Ok(()));
    assert_eq!(s.player().race, Race::OrcWarriorFemale, "vacuum guard");
    s.h.clock
        .advance(ro_game::character_service::NATION_CHANGE_SESSION_END * 2);
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_some());
}

/// K411 (12): a player that asks on a map of the nation it leaves is saved in Dorion at the new nation's town when its
/// session ends, as the database puts the account's other characters there.
#[tokio::test]
async fn a_player_on_its_old_nations_map_is_saved_in_dorion() {
    let mut s = with(NATION_SCROLL).await;
    s.player_mut().zone = ZoneId(2000);
    ask_nation(&mut s, Nation::Elmorad);
    s.answer(Ok(()));
    s.h.clock
        .advance(ro_game::character_service::NATION_CHANGE_SESSION_END);
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_none(), "vacuum guard");
    let zones = &s.h.instance.content().zones;
    let dorion = zones.default_level(ZoneId(7000)).unwrap();
    let town = zones
        .start_point(&dorion.level_path, Nation::Elmorad)
        .unwrap()
        .location_cm
        .round();
    let saved = final_save(&mut s);
    assert_eq!(
        (saved.zone_id, saved.channel, saved.position),
        (7000, Some(1), town)
    );
}

/// Dorion's town of the nation `to`, where a nation change saves a player from its old nation's map (K411 (12)).
fn dorion_town(s: &Services, to: Nation) -> glam::Vec3 {
    let zones = &s.h.instance.content().zones;
    let dorion = zones.default_level(ZoneId(7000)).unwrap();
    zones
        .start_point(&dorion.level_path, to)
        .unwrap()
        .location_cm
        .round()
}

/// The next session end World announces.
async fn session_end(
    ends: &mut tokio::sync::broadcast::Receiver<ro_game::world::SessionEnded>,
) -> ro_game::world::SessionEnded {
    tokio::time::timeout(Duration::from_secs(5), ends.recv())
        .await
        .expect("World announced no session end")
        .unwrap()
}

/// K411 (12) and (13) (review instance-1): a player that logs out or loses its connection on its old nation's map
/// before its session's end is saved in Dorion all the same, and World ends its login session.
#[tokio::test]
async fn a_leave_before_the_session_end_saves_in_dorion_and_ends_the_session() {
    use ro_game::instance::LeaveReason;
    for reason in [LeaveReason::Logout, LeaveReason::Disconnected] {
        let mut s = with(NATION_SCROLL).await;
        let mut ends = s.h.world.subscribe_session_ends();
        s.player_mut().zone = ZoneId(2000);
        ask_nation(&mut s, Nation::Elmorad);
        s.answer(Ok(()));
        assert!(
            s.h.instance.player(s.h.viewer).is_some(),
            "vacuum guard: {reason:?} comes before the session's end"
        );
        s.leave(reason);
        s.h.tick();
        assert!(s.h.instance.player(s.h.viewer).is_none(), "{reason:?}");
        let saved = final_save(&mut s);
        assert_eq!(
            (saved.zone_id, saved.channel, saved.position),
            (7000, Some(1), dorion_town(&s, Nation::Elmorad)),
            "{reason:?}"
        );
        let end = session_end(&mut ends).await;
        assert_eq!(
            (end.character, end.cause),
            (s.h.character, "kicked"),
            "{reason:?}"
        );
    }
}

/// K411 (12) and (13) (review instance-1): a zone change into a map of the nation left, before the session's end,
/// saves the player in Dorion instead of the destination, and World ends its login session.
#[tokio::test]
async fn a_zone_change_before_the_session_end_saves_in_dorion_and_ends_the_session() {
    let mut s = with(NATION_SCROLL).await;
    let mut ends = s.h.world.subscribe_session_ends();
    ask_nation(&mut s, Nation::Elmorad);
    s.answer(Ok(()));
    let viewer = s.h.viewer;
    s.h.instance
        .hold_issued_transfer(viewer, ZoneId(3000), glam::Vec3::new(100.0, 200.0, 300.0));
    s.h.clock
        .advance(ro_game::teleport::gate::TRANSFER_LEAVE_DELAY);
    s.h.tick();
    assert!(
        s.h.instance.player(viewer).is_none(),
        "vacuum guard: it left by the transfer, before the session's end"
    );
    let saved = final_save(&mut s);
    assert_eq!(
        (saved.zone_id, saved.channel, saved.position),
        (7000, Some(1), dorion_town(&s, Nation::Elmorad))
    );
    let end = session_end(&mut ends).await;
    assert_eq!((end.character, end.cause), (s.h.character, "kicked"));
}

/// K423 (6), K391 (2): World drops an online member of a clan that moved to the other nation, telling the instance of
/// the change first. A member standing on a map of the nation left is saved in Dorion at the new nation's town, as the
/// database put the clan's other characters there; one standing elsewhere is saved where it stands.
#[tokio::test]
async fn a_clan_nation_change_saves_a_member_on_its_old_nations_map_in_dorion() {
    use ro_game::instance::{InstanceInput, LeaveReason};
    for (zone, moved) in [(2000, true), (7000, false)] {
        let mut s = with(NATION_SCROLL).await;
        s.player_mut().zone = ZoneId(zone);
        let before = s.player().unit.position;
        let character = s.player().character;
        let notice = InstanceInput::ClanNationChanged {
            character,
            admission: s.h.admission,
        };
        s.h.inbound.try_send(notice).unwrap();
        s.leave(LeaveReason::Replaced);
        s.h.tick();
        assert!(s.h.instance.player(s.h.viewer).is_none(), "{zone}");
        let saved = final_save(&mut s);
        if moved {
            assert_eq!(
                (saved.zone_id, saved.channel, saved.position),
                (7000, Some(1), dorion_town(&s, Nation::Elmorad))
            );
        } else {
            assert_eq!(
                (saved.zone_id, saved.position),
                (zone, before),
                "vacuum guard: not on a map of the nation left"
            );
        }
    }
}

/// Without the notice, the same leave saves the member where it stands: the notice moves it (vacuum guard).
#[tokio::test]
async fn a_replaced_leave_alone_saves_a_member_where_it_stands() {
    use ro_game::instance::LeaveReason;
    let mut s = with(NATION_SCROLL).await;
    s.player_mut().zone = ZoneId(2000);
    let before = s.player().unit.position;
    s.leave(LeaveReason::Replaced);
    s.h.tick();
    let saved = final_save(&mut s);
    assert_eq!((saved.zone_id, saved.position), (2000, before));
}
