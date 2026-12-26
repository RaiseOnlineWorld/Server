//! The titles World names (Phase 7 Task 26) on a player: the bonus of a rank and of a king's title comes
//! and goes with the title, the places above the head, the gains, and the bonus window of the client.
//! The bonuses are this test's own: the repository knows none for a king's title.

use std::sync::Arc;

use ro_content::king_title::KingTitleRow;
use ro_content::test_support::ContentBuilder;
use ro_content::{BonusClamp, KingTitleId, TitleBonus};
use ro_game::effect::Effect;
use ro_game::player::Player;
use ro_game::player::titles::HeldTitles;
use ro_game::unit::PlayerId;
use ro_game::world::ranking::title::{TitleUpdate, held_ranks};
use ro_protocol::enums::{EExternalBonusTypes as Kind, EExternalTitleTag, EPlayerRankingGroups};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{CharacterId, Exp};

use crate::common;
use crate::remote::{Harness, empty_setup, tuning};
use crate::world::{MAX_HEALTH, World, content};

const SCHOLAR: i16 = 15;

fn title(number: i16) -> KingTitleId {
    KingTitleId::from_stored(number).unwrap()
}

/// Legend gives 100 HP, Champion 75; the Scholar 40 HP and 5 % experience, Foolish 30 HP, the Trader no
/// auction tax, the Prince nothing.
fn with_titles(mut builder: ContentBuilder) -> ContentBuilder {
    let clamp = BonusClamp {
        flat: (-300, 300),
        percent: (-50, 50),
    };
    let bonus = |kind, value, is_percent| TitleBonus {
        kind,
        value,
        is_percent,
    };
    for kind in [Kind::MaxHpBonus, Kind::MonsterXp] {
        builder = builder.bonus_clamp(kind, clamp);
    }
    for (grade, value) in [(1, 100), (2, 75)] {
        builder = builder.title_bonus(
            EPlayerRankingGroups::PrimaryBpRanking,
            grade,
            bonus(Kind::MaxHpBonus, value, false),
        );
    }
    for number in [3, 13, SCHOLAR, 16] {
        builder = builder.king_title(KingTitleRow {
            title: number,
            name: format!("title {number}"),
            required_class: None,
            required_gender: None,
        });
    }
    builder
        .king_title_bonus(SCHOLAR, bonus(Kind::MaxHpBonus, 40, false))
        .king_title_bonus(SCHOLAR, bonus(Kind::MonsterXp, 5, true))
        .king_title_bonus(16, bonus(Kind::MaxHpBonus, 30, false))
        .king_title_bonus(13, bonus(Kind::FreeAhTax, 1, false))
}

fn world() -> (World, PlayerId, i32) {
    let mut w = World::new(with_titles(content(MAX_HEALTH)), 7);
    let p = w.add_player(1, 200.0);
    let content = w.content.clone();
    let player = w.instance.player_mut(p).unwrap();
    player.refresh_stats(&content, 0).unwrap();
    let bare = player.unit.max_health;
    (w, p, bare)
}

fn tell(w: &mut World, titles: HeldTitles) {
    w.apply(vec![Effect::Titles(Box::new(TitleUpdate {
        character: CharacterId(1),
        titles,
    }))]);
}

fn king(number: i16) -> HeldTitles {
    HeldTitles {
        king: Some(title(number)),
        ..HeldTitles::default()
    }
}

fn player(w: &World, p: PlayerId) -> &Player {
    &w.instance.player(p).unwrap().player
}

#[test]
fn title_change_recalculates_an_online_player() {
    let (mut w, p, bare) = world();
    // The third is a Champion, grade 2; the first the Legend.
    tell(&mut w, held_ranks(Some(3), None, None));
    assert_eq!(player(&w, p).unit.max_health, bare + 75);
    assert_eq!(player(&w, p).ranks.personal, 3);
    tell(&mut w, held_ranks(Some(1), None, Some(2)));
    assert_eq!(player(&w, p).unit.max_health, bare + 100);
    let ranks = player(&w, p).ranks;
    assert_eq!((ranks.personal, ranks.knights, ranks.king_title), (1, 2, 0));
}

#[test]
fn losing_the_place_removes_the_bonus() {
    let (mut w, p, bare) = world();
    tell(&mut w, held_ranks(Some(1), None, None));
    let full = bare + 100;
    w.instance.player_mut(p).unwrap().unit.health = full;
    // Place 51 has no title, place 300 does not fit the byte above the head.
    for (place, shown) in [(Some(51), 51), (Some(300), 0), (None, 0)] {
        tell(&mut w, held_ranks(place, None, None));
        let now = player(&w, p);
        assert_eq!((now.unit.max_health, now.ranks.personal), (bare, shown));
        assert_eq!(now.unit.health, bare, "held at the new maximum");
    }
}

#[test]
fn a_title_bonus_changes_its_stat() {
    let (mut w, p, bare) = world();
    tell(&mut w, king(SCHOLAR));
    let now = player(&w, p);
    assert_eq!(now.unit.max_health, bare + 40);
    assert_eq!(now.ranks.king_title, 15);
    assert_eq!(
        now.monster_experience(Exp(1000), &w.content),
        Exp(1050),
        "the 5 % of the title"
    );
    // Taken back.
    tell(&mut w, HeldTitles::default());
    let now = player(&w, p);
    assert_eq!((now.unit.max_health, now.ranks.king_title), (bare, 0));
    assert_eq!(now.monster_experience(Exp(1000), &w.content), Exp(1000));
}

#[test]
fn title_without_bonus_changes_no_stat() {
    let (mut w, p, bare) = world();
    // One with a row and no bonus, one that is a privilege only, one without a row.
    for number in [3, 13, 5] {
        tell(&mut w, king(number));
        let now = player(&w, p);
        assert_eq!(now.unit.max_health, bare, "title {number}");
        assert_eq!(i16::from(now.ranks.king_title), number);
        assert!(now.external.entries.is_empty(), "title {number}");
    }
}

#[test]
fn the_tax_rule_pays_no_tax() {
    let (mut w, p, _) = world();
    let is_free = |w: &World| {
        player(w, p)
            .king_title_used
            .as_ref()
            .is_some_and(|title| title.grants(Kind::FreeAhTax))
    };
    tell(&mut w, king(SCHOLAR));
    assert!(!is_free(&w));
    tell(&mut w, king(13));
    assert!(is_free(&w));
}

/// Foolish counts in the recalc and is named nowhere but in the game state's list.
#[test]
fn foolish_has_its_bonus_and_no_number() {
    let (mut w, p, bare) = world();
    tell(&mut w, king(16));
    let now = player(&w, p);
    assert_eq!((now.unit.max_health, now.ranks.king_title), (bare + 30, 0));
    let window = now.external_bonus_info().new_king_bonus.unwrap();
    assert_eq!(window.title_tag, EExternalTitleTag::None);
    assert_eq!(window.max_hp.value, 0);
}

#[test]
fn a_word_about_a_character_that_left_changes_nobody() {
    let (mut w, p, bare) = world();
    w.apply(vec![Effect::Titles(Box::new(TitleUpdate {
        character: CharacterId(99),
        titles: king(SCHOLAR),
    }))]);
    assert_eq!(player(&w, p).unit.max_health, bare);
}

// covers: rpc:ModularPlayerCharacter_C.ClientExternalBonusInfo
#[tokio::test]
async fn bonus_window_shows_what_the_recalc_used() {
    let content = with_titles(common::content_builder(common::dorion()))
        .build()
        .unwrap();
    let mut h = Harness::new_using(empty_setup(), &tuning(128, 0), None, move |deps| {
        deps.session.content = Arc::new(content);
    })
    .await;
    let channel = h.pawn_channel();
    let mut windows = Vec::new();
    for titles in [king(SCHOLAR), HeldTitles::default()] {
        let mark = h.client.delivered.len();
        h.input(ro_game::instance::InstanceInput::Titles(Box::new(
            TitleUpdate {
                character: h.character,
                titles,
            },
        )));
        h.ack();
        let calls = h.calls_since::<pawn::ClientExternalBonusInfoParams>(mark, channel);
        assert_eq!(calls.len(), 1, "one word per change");
        windows.extend(calls);
    }
    let blocks: Vec<_> = windows
        .iter()
        .map(|w| w.new_king_bonus.as_ref().unwrap())
        .collect();
    assert_eq!(blocks[0].title_tag, EExternalTitleTag::KingTitleScholar);
    let hp = &blocks[0].max_hp;
    assert_eq!(
        (hp.tag, hp.value, hp.is_percent),
        (Kind::MaxHpBonus, 40, false)
    );
    let xp = &blocks[0].xp_bonus;
    assert_eq!(
        (xp.tag, xp.value, xp.is_percent),
        (Kind::MonsterXp, 5, true)
    );
    assert_eq!(blocks[0].gold_bonus.tag, Kind::None);
    assert_eq!(blocks[1].title_tag, EExternalTitleTag::None);
    assert_eq!(blocks[1].max_hp.value, 0);
}

/// The achievement block is there and empty: no source says which achievement gives what (G-P7-10).
#[test]
fn achievement_block_is_empty_not_missing() {
    let (mut w, p, _) = world();
    tell(&mut w, king(SCHOLAR));
    let info = player(&w, p).external_bonus_info();
    let achievement = info.new_achievement_bonus.expect("sent");
    assert_eq!(achievement.title_tag, EExternalTitleTag::None);
    assert_eq!(achievement.max_hp.tag, Kind::None);
    assert_ne!(Some(achievement), info.new_king_bonus);
}
