//! Every item the web shop sells does something when it is used (K222), on the imported magic and item
//! rows of the build: the magics that use it up have a built effect, and the experience boosts, the
//! battle point items and the repairs hold what their texts say.

use ro_content::MagicEffect;
use ro_game::magic::cast::{leg_not_built, uses_an_item_for_nothing};
use ro_game::magic::type3::builds;

use super::*;

/// Item, `BuffType`, the amount of its text, the levels of its text.
const GAINS: [(i32, i32, i32, i32, i32); 11] = [
    (810_411_300, 11, 100, 1, 50),
    (810_411_400, 11, 60, 1, 60),
    (810_411_500, 11, 30, 1, 70),
    (810_411_800, 11, 20, 1, 75),
    (810_411_900, 11, 15, 1, 85),
    (800_051_000, 11, 20, 0, 75),
    (800_052_000, 11, 50, 0, 55),
    (800_027_000, 55, 10, 60, 100),
    (650_012_701, 55, 1, 0, 100),
    (650_012_702, 55, 2, 0, 100),
    (650_006_240, 55, 3, 0, 100),
];

/// `Repair Hammer` and the seven repairing foods with the percent of their texts.
const REPAIRS: [(i32, i32); 8] = [
    (810_417_000, 100),
    (650_006_270, 100),
    (650_006_260, 65),
    (650_006_250, 50),
    (650_012_650, 40),
    (650_006_220, 25),
    (650_006_230, 20),
    (650_006_200, 10),
];

/// Sold bag items that no magic uses up: each works by a request or a rule of its own. Watcher (508220001, the
/// scroll of `/playerinfo`, `ro_game::instance::EQUIPMENT_VIEW_COUPON`) joins them in a test that imports client
/// build 2026-12-17 or later: this test imports build 2026-12-04, which has no such item ([`OF_A_LATER_BUILD`]).
const WITHOUT_A_MAGIC: [(i32, &str); 16] = [
    (379_258_000, "Lucky Charm: laid into the anvil"),
    (
        389_041_000,
        "Redemption Scroll: carried to the gate of Exile Island (K245 (2), K312)",
    ),
    (389_046_000, "Skill Recovery Scroll: the skill transfer"),
    (
        391_010_101,
        "Quiver of Eternity: carried, a shot takes no arrow (item/quiver.rs)",
    ),
    (508_150_105, "Tome of Destruction: the rune socket"),
    (700_011_001, "Bag Expansion: worn as a bag"),
    (700_012_001, "Material Bag: worn as a bag"),
    (800_751_000, "Magical Looter: looting"),
    (810_410_200, "Character Name Change: character services"),
    (810_410_500, "Faction Change Scroll: character services"),
    (810_410_600, "Reset Scroll: the point resets"),
    (810_411_000, "Power Up: the player helper"),
    (810_411_200, "Arcana Scroll: laid into the anvil"),
    (810_411_700, "Gender Change: character services"),
    (
        810_412_000,
        "Export Character Scroll: the transfer on the account page (K245 (1), K312)",
    ),
    (810_413_000, "Magic Puppet: the player helper"),
];

/// Products on sale whose item the imported build 2026-12-04 does not have, with that item: content/0292 (G-P8-71)
/// puts product 548 "Watcher" on sale with item 508220001 of client build 2026-12-17 in every database since the
/// switch to that build (K272 (2)). Its item cannot be judged here; every other sold item must be in the content.
const OF_A_LATER_BUILD: [(i32, i32); 1] = [(548, 508_220_001)];

/// Sold bag items without an effect on this server (K241: all of them get one). An item that is built moves
/// to the list above, in the same change.
const NOT_BUILT: [(i32, &str); 0] = [];
/// The emotes (K241, G-P4-85, built): `Kind` 223, registered like a mount and played by their own magic
/// (`animal`).
const EMOTE_KIND: i32 = 223;
const EMOTES: usize = 22;
/// Pets and mounts: registered, then called by their own magic.
const ANIMAL_KINDS: [i32; 2] = [221, 222];
/// `item.slot` codes from here on are worn slots (`item.md`): costumes, wings, regalia, relics.
const FIRST_WORN_SLOT: i32 = 100;

/// The two scrolls of K312 are the items the server looks for: the jail's gate for the Redemption Scroll, the
/// transfer for the Export Character Scroll.
#[test]
fn the_scrolls_of_k312_are_the_items_their_rules_look_for() {
    let named = |item: i32| WITHOUT_A_MAGIC.iter().any(|(listed, _)| *listed == item);
    assert_eq!(ro_game::jail::REDEMPTION_SCROLL, ItemId(389_041_000));
    assert_eq!(ro_db::character_export::EXPORT_SCROLL, 810_412_000);
    assert!(named(ro_game::jail::REDEMPTION_SCROLL.0));
    assert!(named(ro_db::character_export::EXPORT_SCROLL));
}

#[tokio::test]
async fn every_sold_item_has_an_effect_and_the_gains_hold_their_texts() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let using = |item: ItemId| {
        content
            .magic
            .defs()
            .filter(move |def| def.base.required_item == Some(item))
    };
    let mut sold = 0;
    let mut skipped = BTreeSet::new();
    let mut emotes = BTreeSet::new();
    let mut later = BTreeSet::new();
    for product in content.cash_shop.in_list_order() {
        for item in product.items.iter().filter(|_| product.is_on_sale) {
            let Some(row) = content.items.get(item.item) else {
                later.insert((product.id.0, item.item.0));
                continue;
            };
            if using(item.item).next().is_none() {
                let def = &row.item;
                if def.kind == EMOTE_KIND {
                    emotes.insert(item.item.0);
                } else if def.slot < FIRST_WORN_SLOT && !ANIMAL_KINDS.contains(&def.kind) {
                    skipped.insert(item.item.0);
                }
            }
            for def in using(item.item) {
                let arrows = content.magic.type2_row_of(def.base.magic_id).is_some();
                assert!(
                    !leg_not_built(def, arrows),
                    "product {}: magic {} of item {} does nothing",
                    product.id.0,
                    def.base.magic_id.0,
                    item.item.0
                );
                sold += 1;
            }
        }
    }
    assert!(sold >= 30, "vacuum guard: {sold}");
    assert_eq!(
        later,
        OF_A_LATER_BUILD.into_iter().collect::<BTreeSet<_>>(),
        "sold items the imported content does not have"
    );
    let named = WITHOUT_A_MAGIC.iter().chain(&NOT_BUILT);
    let named: BTreeSet<i32> = named.map(|(item, _)| *item).collect();
    assert_eq!(skipped, named, "sold items that no magic uses up");
    assert_eq!(emotes.len(), EMOTES);
    let mut gains = 0;
    for (item, kind, amount, first, last) in GAINS {
        let def = content.items.get(ItemId(item)).unwrap();
        assert_eq!(
            (def.item.required_level, def.required_maximum_level),
            (first, last),
            "{item}"
        );
        for magic in using(ItemId(item)) {
            let Some(MagicEffect::Buff(row)) = &magic.first else {
                panic!("{item}")
            };
            let held = if kind == 11 {
                row.experience_percent
            } else {
                row.special_amount
            };
            assert_eq!((row.buff_type, held), (kind, amount), "{item}");
            gains += 1;
        }
    }
    assert_eq!(gains, GAINS.len());
    let rows = content.magic.defs();
    assert_eq!(
        rows.filter(|def| matches!(&def.first, Some(MagicEffect::Buff(row)) if [11, 55].contains(&row.buff_type)))
            .count(),
        GAINS.len(),
        "no other row of the two kinds"
    );
    for (item, percent) in REPAIRS {
        let mut magics = using(ItemId(item));
        let Some(MagicEffect::Vital(row)) = &magics.next().unwrap().first else {
            panic!("{item}")
        };
        assert_eq!((row.direct_type, row.first_damage), (35, percent), "{item}");
        assert!(builds(row) && magics.next().is_none(), "{item}");
    }
    // The items refused until their effect is built (G-P3-112).
    let refused = content
        .magic
        .defs()
        .filter(|def| uses_an_item_for_nothing(def));
    let refused = refused.count();
    // 59 since the staff defence scroll (233) has its effect (Phase 4 skill gaps), 11 since the 48 profession
    // foods and scrolls have theirs (Phase 5, K265 (1), K269).
    assert!(refused >= 11, "vacuum guard: {refused}");
}
