//! The apply-time judge of a landing (Task 25 fix round 1; review I-1, I-2, I-3, I-5): the item, the
//! MP and the cooldown are judged against the state at apply and consumed with the effect, so that
//! neither an item nor an effect is lost or given twice; a caster without an owning player pays no
//! MP.

use std::time::Duration;

use jiff::Timestamp;
use ro_content::{MagicId, PlayerClass, RawItemGroup, SkillPointCategory};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::item::inbound::destroy_request;
use ro_game::item::{
    Container, Counterpart, EconomyReason, Exchange, Give, Inventory, SlotRef, TxnAction, TxnId,
    TxnNotice, TxnRequest, plan, use_item,
};
use ro_game::unit::UnitRef;
use ro_protocol::enums::{EItemDeleteOperationType, SkillFailedType, SkillMoral};
use ro_util::{Gold, NpcId};

use crate::harness::{
    CASTING, Cast, EFFECTING, at_point, capture_logs, every_skill, flatten, on_self, result_of,
};
use crate::rows::{self, ARROW_ITEM, ARROW_SHOWER, GREAT_HEALTH_POTION, HEALTH_POTION_ITEM};

/// Inventory slot `index`.
fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// The sale of `count` pieces at `at` to an NPC for 50 gold, planned against the caster now: an
/// exchange, which locks the stack until its commit.
fn sale(c: &Cast, at: SlotRef, count: u32) -> Effect {
    let view = c.w.instance.view();
    let player = &c.w.instance.player(c.p).unwrap().player;
    let limits = c.w.instance.txn_limits(c.p).unwrap();
    let txn = plan(
        &player.inventory,
        player.gold,
        &view.content().items,
        &limits,
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive: Vec::new(),
                give: vec![Give { at, count }],
                gold_delta: 50,
                reason: EconomyReason::ItemRemoval(
                    EItemDeleteOperationType::DeleteOperationNpcSelling,
                ),
                counterpart: Counterpart::Npc(NpcId(7)),
            }),
        },
    )
    .unwrap();
    Effect::ItemTxnNoticed {
        player: c.p,
        txn,
        notice: TxnNotice::Sold {
            gain: Gold(50),
            cap: Gold(2_100_000_000),
        },
    }
}

/// The bag path's use of the potion at `at` ([`use_item`]).
fn bag_use(c: &Cast, at: SlotRef) -> Vec<Effect> {
    let view = c.w.instance.view();
    let content = view.content();
    let base = &content
        .magic
        .get(MagicId(GREAT_HEALTH_POTION))
        .unwrap()
        .base;
    let player = &c.w.instance.player(c.p).unwrap().player;
    use_item(player, c.p, at, base, &content.items, Timestamp::UNIX_EPOCH).unwrap()
}

/// A sale of the last potion applied in the cast's tick before its landing (the exchange locks the
/// stack) refuses the landing at apply: no heal, no cooldown; the piece stays with the sale.
#[test]
fn a_same_tick_sale_of_the_last_piece_refuses_the_potion_landing() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.give(0, HEALTH_POTION_ITEM, 1, 9_000_001);
    c.player_mut().unit.health = 3000;
    let (logs, _guard) = capture_logs();
    let landing = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        result_of(&landing),
        Some(None),
        "vacuum guard: compute lands"
    );
    let mut tick = vec![sale(&c, inv(0), 1)];
    tick.extend(landing);
    c.w.apply(tick);
    assert_eq!(c.unit().health, 3000, "no heal without its item");
    assert!(c.unit().combat.cooldowns.is_empty(), "no cooldown stamped");
    assert!(
        c.player_mut().inventory.is_locked(inv(0)),
        "the piece is the sale's"
    );
    let refused = logs.lines("DEBUG", "cast landing refused at apply");
    assert_eq!(refused.len(), 1, "{}", logs.text());
}

/// A destroy of the last potion applied in the cast's tick before its landing refuses the landing
/// at apply: no heal, no cooldown.
#[test]
fn a_same_tick_destroy_of_the_last_piece_refuses_the_potion_landing() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.give(0, HEALTH_POTION_ITEM, 1, 9_000_001);
    c.player_mut().unit.health = 3000;
    let landing = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        result_of(&landing),
        Some(None),
        "vacuum guard: compute lands"
    );
    let mut tick = {
        let view = c.w.instance.view();
        let player = &c.w.instance.player(c.p).unwrap().player;
        let limits = c.w.instance.txn_limits(c.p).unwrap();
        destroy_request(player, c.p, 0, &view.content().items, &limits)
    };
    assert!(!tick.is_empty(), "vacuum guard: the destroy is planned");
    tick.extend(landing);
    c.w.apply(tick);
    assert_eq!(c.count(HEALTH_POTION_ITEM), 0, "destroyed");
    assert_eq!(c.unit().health, 3000, "no heal without its item");
    assert!(c.unit().combat.cooldowns.is_empty(), "no cooldown stamped");
}

/// Two casts of an item magic without a cooldown in one tick (the build has seven type-3 item
/// magics with `ReCastTime` 0, the foods among them) take a piece each: with one piece the second
/// landing is refused at apply and heals nothing; with two both land.
#[test]
fn two_same_tick_casts_of_an_item_magic_take_a_piece_each_or_refuse() {
    let (mut base, effects) = rows::great_health_potion();
    base.cooldown = Duration::ZERO;
    let mut c = Cast::new(vec![(base, effects)], 20_000);
    let cast = on_self(CASTING, GREAT_HEALTH_POTION);
    c.give(0, HEALTH_POTION_ITEM, 1, 9_000_001);
    c.player_mut().unit.health = 1000;
    let mut tick = c.judge(&cast);
    tick.extend(c.judge(&cast));
    c.w.apply(tick);
    assert_eq!(c.unit().health, 1800, "one heal for one piece");
    assert_eq!(c.count(HEALTH_POTION_ITEM), 0);
    // Vacuum guard: two pieces, two heals.
    c.give(0, HEALTH_POTION_ITEM, 2, 9_000_002);
    c.player_mut().unit.health = 1000;
    let mut tick = c.judge(&cast);
    tick.extend(c.judge(&cast));
    c.w.apply(tick);
    assert_eq!(c.unit().health, 2600);
    assert_eq!(c.count(HEALTH_POTION_ITEM), 0);
}

/// The bag path judges the cast before anything is paid: the last piece of a stack heals and is
/// consumed by its landing in the next tick.
#[test]
fn the_last_piece_of_a_stack_heals_through_the_bag_path() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.give(3, HEALTH_POTION_ITEM, 1, 9_000_001);
    c.player_mut().unit.health = 1000;
    let used = bag_use(&c, inv(3));
    c.w.apply(used);
    assert_eq!(
        c.count(HEALTH_POTION_ITEM),
        1,
        "nothing is paid before the judge"
    );
    c.w.step();
    assert_eq!(c.unit().health, 1800);
    assert_eq!(c.count(HEALTH_POTION_ITEM), 0, "the landing consumed it");
}

/// A bag use the cast refuses (a health potion inside the normal potion lock) keeps its piece;
/// once the cooldown has passed the same use consumes one.
#[test]
fn a_refused_bag_use_keeps_its_piece() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.give(3, HEALTH_POTION_ITEM, 5, 9_000_001);
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        c.count(HEALTH_POTION_ITEM),
        4,
        "vacuum guard: the cast landed"
    );
    let used = bag_use(&c, inv(3));
    c.w.apply(used);
    c.w.step();
    assert_eq!(
        c.count(HEALTH_POTION_ITEM),
        4,
        "refused inside the cooldown: kept"
    );
    assert_eq!(c.unit().health, 1800);
    // Vacuum guard.
    c.wait(Duration::from_secs(3));
    c.player_mut().unit.health = 1000;
    let used = bag_use(&c, inv(3));
    c.w.apply(used);
    c.w.step();
    assert_eq!(c.unit().health, 1800);
    assert_eq!(c.count(HEALTH_POTION_ITEM), 3);
}

/// `Arrow Shower` (`Type1` 3, an arrow-area skill that lands on c2s 0x19) is judged on its arrow at
/// both phases, and its landing consumes one with its MP.
#[test]
fn arrow_shower_needs_its_arrow_at_both_phases_and_consumes_one() {
    let (mut base, effects) = rows::arrow_shower();
    // On the Paladin's page without its bow requirement (as the ground gate's test).
    base.skill_page_id = 1125;
    base.class = Some(PlayerClass::Paladin);
    base.category = Some(SkillPointCategory::SkillPointCat1);
    base.item_group = RawItemGroup(9);
    let mut c = Cast::new(vec![(base, effects)], 1_000_000);
    let point = c.w.monster().unit.position;
    let open = at_point(CASTING, ARROW_SHOWER, point);
    let land = at_point(EFFECTING, ARROW_SHOWER, point);
    // No arrow: the open is refused.
    let effects = c.judge(&open);
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(!effects.iter().any(|e| matches!(e, Effect::OpenCast { .. })));
    // Arrows at the open, none at the landing: refused, nothing charged.
    c.give(0, ARROW_ITEM, 3, 9_000_002);
    c.send(open.clone());
    assert!(c.unit().combat.open_cast.is_some(), "opened with arrows");
    let arrows = std::mem::replace(&mut c.player_mut().inventory, Inventory::new());
    c.wait(Duration::from_millis(1300));
    c.send(land.clone());
    assert_eq!(c.unit().mana, 3336, "no MP");
    assert!(c.unit().combat.cooldowns.is_empty(), "no cooldown");
    // With its arrows: the landing consumes one, with its MP.
    c.player_mut().inventory = arrows;
    c.send(open);
    c.wait(Duration::from_millis(1300));
    c.send(land);
    assert_eq!(c.count(ARROW_ITEM), 2, "one arrow");
    assert_eq!(c.unit().mana, 3336 - 45, "Msp 45");
}

/// A monster's spell with an MP cost lands: a caster without an owning player pays no MP (a
/// monster's MP is 0 while `npc_stat.maximum_mana` is unobserved; the official curses have `Msp`
/// 10).
#[test]
fn a_monster_spell_with_an_mp_cost_lands_at_zero_mp() {
    let id = 30_900_006;
    let base = rows::base(
        id,
        0,
        0,
        10,
        0,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralEnemy,
        (3, 0),
        100,
        9,
    );
    let mut c = Cast::new(
        vec![(base, vec![rows::vital(id, 1, -50, 0, 0, 0, 0)])],
        20_000,
    );
    assert_eq!(c.w.monster().unit.mana, 0, "vacuum guard: no MP");
    let before = c.unit().health;
    c.w.apply(vec![Effect::NpcCast {
        npc: c.w.npc,
        target: UnitRef::Player(c.p),
        magic: MagicId(id),
    }]);
    c.w.step();
    assert!(c.unit().health < before, "the monster's spell landed");
    assert_eq!(c.w.monster().unit.mana, 0);
}

/// The MP and the item of a cast are taken once: the landing names exactly one Consume of one piece
/// and one MP charge, and applying it takes exactly that (review m-7).
#[test]
fn mp_and_item_costs_are_taken_once() {
    let (mut base, effects) = rows::great_health_potion();
    base.mana_cost = 30;
    let mut c = Cast::new(vec![(base, effects)], 20_000);
    c.give(0, HEALTH_POTION_ITEM, 10, 9_000_001);
    c.player_mut().unit.health = 1000;
    let effects = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    let landings: Vec<&ro_game::magic::Landing> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::CastLanding(landing) => Some(&**landing),
            _ => None,
        })
        .collect();
    assert_eq!(landings.len(), 1);
    let item = landings[0].item.expect("the landing consumes its item");
    assert_eq!(
        (item.item, item.count),
        (ro_util::ItemId(HEALTH_POTION_ITEM), 1)
    );
    assert_eq!(landings[0].mana_cost, 30);
    assert!(
        !flatten(&effects)
            .iter()
            .any(|e| matches!(e, Effect::ItemTxnNoticed { .. } | Effect::ManaChange { .. })),
        "no second consume or charge among its effects"
    );
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(c.count(HEALTH_POTION_ITEM), 9, "one piece");
    assert_eq!(c.unit().mana, 3336 - 30, "one charge");
}

/// A potion with an MP cost whose landing the apply-time judge refuses (its last piece sold in the
/// same tick) keeps its MP: nothing is charged before the judge passes (re-review n-5).
#[test]
fn a_potion_with_an_mp_cost_refused_at_apply_keeps_its_mp() {
    let (mut base, effects) = rows::great_health_potion();
    base.mana_cost = 30;
    let mut c = Cast::new(vec![(base, effects)], 20_000);
    c.give(0, HEALTH_POTION_ITEM, 1, 9_000_001);
    c.player_mut().unit.health = 3000;
    let landing = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        result_of(&landing),
        Some(None),
        "vacuum guard: compute lands"
    );
    let mut tick = vec![sale(&c, inv(0), 1)];
    tick.extend(landing);
    c.w.apply(tick);
    assert_eq!(c.unit().mana, 3336, "no MP");
    assert_eq!(c.unit().health, 3000, "no heal");
    assert!(c.unit().combat.cooldowns.is_empty(), "no cooldown");
}

/// A caster killed earlier in the same apply pass pays nothing for its landing: no item, no MP, no
/// cooldown (re-review n-1).
#[test]
fn a_caster_killed_earlier_in_the_apply_pass_pays_nothing() {
    let (mut base, effects) = rows::great_health_potion();
    base.mana_cost = 30;
    let mut c = Cast::new(vec![(base, effects)], 20_000);
    c.give(0, HEALTH_POTION_ITEM, 5, 9_000_001);
    c.player_mut().unit.health = 1000;
    let landing = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        result_of(&landing),
        Some(None),
        "vacuum guard: compute lands"
    );
    let mut tick = vec![Effect::Damage {
        from: UnitRef::Npc(c.w.npc),
        to: UnitRef::Player(c.p),
        amount: 100_000,
        kind: DamageKind::Basic,
        magic: None,
    }];
    tick.extend(landing);
    c.w.apply(tick);
    assert_eq!(c.unit().health, 0, "vacuum guard: the hit killed");
    assert_eq!(c.count(HEALTH_POTION_ITEM), 5, "no item");
    assert_eq!(c.unit().mana, 3336, "no MP");
    assert!(c.unit().combat.cooldowns.is_empty(), "no cooldown");
}
