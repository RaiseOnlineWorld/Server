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
