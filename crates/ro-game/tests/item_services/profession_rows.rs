//! The rows of the profession tests (Phase 4 Task 32): the items, recipes, rules and levels.

use ro_content::profession::{
    CraftingRecipe, DismantleRule, ProfessionLevel, ProfessionReward, ProfessionRows, RecipeInput,
    RewardList, RewardRune,
};
use ro_content::test_support::ContentBuilder;
use ro_content::{Item, ItemBase, ItemDef};
use ro_protocol::enums::{
    CraftSytemType, ERuinFlagType, ERuinLimitedSlotType, ERuinType, ItemFlag,
};
use ro_protocol::structs::Itemtable;
use ro_util::{Gold, ItemId};

pub const ALCHEMY: CraftSytemType = CraftSytemType::Alchemy;
pub const COOKING: CraftSytemType = CraftSytemType::Cooking;

/// Test items: two materials, two products, one too heavy, one that can be dismantled at +6 and one at +7.
pub const ORE: ItemId = ItemId(650_011_010);
pub const COAL: ItemId = ItemId(650_012_010);
pub const BLADE: ItemId = ItemId(120_110_000);
pub const DUST: ItemId = ItemId(650_013_010);
pub const RARE: ItemId = ItemId(120_120_006);
pub const RARE_7: ItemId = ItemId(120_120_007);
pub const EARRING: ItemId = ItemId(310_120_001);
pub const POWDER: ItemId = ItemId(370_014_000);
/// A material bag: a single item whose recipe names 720 pieces and the duration 720.
pub const BAG: ItemId = ItemId(700_012_001);

pub const LEVELS: &str = "/Game/Test/Career/Alchemy.Alchemy";
/// 2 ore and 1 coal become a blade for 1,000 gold; 40 seconds, 60 minutes, 12 experience.
pub const PLAIN: &str = "/Game/Test/Exchanging/Plain.Plain";
/// The same with every condition: level 2, 500 cooking experience, 5 cooking experience given up.
pub const HARD: &str = "/Game/Test/Exchanging/Hard.Hard";
/// Gives a blade and dust, and dust once more from the extra list.
pub const FULL: &str = "/Game/Test/Exchanging/Full.Full";
/// Its rates add up to 20000.
pub const BROKEN: &str = "/Game/Test/Exchanging/Broken.Broken";
/// Gives the bag, as `Tailoring/MaterialBag7` does.
pub const BAG_RECIPE: &str = "/Game/Test/Exchanging/Bag.Bag";
/// As [`PLAIN`], in the offered list, but switched off.
pub const HIDDEN: &str = "/Game/Test/Exchanging/Hidden.Hidden";
/// As [`PLAIN`], in lists this server does not offer only.
pub const UNLISTED: &str = "/Game/Test/Exchanging/Unlisted.Unlisted";
/// The list of the server number 1 (`ServerNumber::DEVELOPMENT`, `Set_DBInfo` 1 AArvad).
const OFFERED_LIST: &str = "DT_CraftExchange_AArvadDB";
pub const RULE: &str = "/Game/Test/Dismantle/RareWeapon.RareWeapon";
pub const RULE_OFF: &str = "/Game/Test/Dismantle/Off.Off";

pub const PRICE: i64 = 1_000;
pub const RARE_QUALITY: i32 = 2;
/// `EGiveItemType` 7 and 10, `EItemDeleteOperationType` 12 and 8, `EGoldLossType` 14 and 17.
pub const CRAFT_CODES: (i16, i16, i16) = (7, 12, 14);
pub const DISMANTLE_CODES: (i16, i16, i16) = (10, 8, 17);

pub fn def(
    id: ItemId,
    name: &str,
    (kind, quality): (i32, i32),
    countable: i32,
    weight: i32,
) -> ItemDef {
    let mut def = ItemDef::from_item(Item {
        name: name.to_owned(),
        ..crate::item(id, kind, countable, weight, 0)
    });
    def.gear.quality = quality;
    def
}

pub fn reward(item: ItemId, amount: u32, drop_rate: i32) -> ProfessionReward {
    let rune = RewardRune {
        is_empty: false,
        is_open: false,
        kind: ERuinType::Lock,
        value: 0,
        limited: ERuinLimitedSlotType::None,
        flag: ERuinFlagType::None,
        expiration_time: 0,
    };
    ProfessionReward {
        item: Some(item),
        amount,
        duration: 9,
        remaining_rental_time: 0,
        expiration_time: 0,
        flag: ItemFlag::ItemFlagNone,
        runes: [rune; 4],
        drop_rate,
    }
}

pub fn list(gives_all: bool, rewards: &[ProfessionReward]) -> RewardList {
    RewardList {
        gives_all,
        rewards: rewards.to_vec(),
    }
}

pub fn recipe(asset: &str) -> CraftingRecipe {
    let input = |item, amount| RecipeInput { item, amount };
    CraftingRecipe {
        asset: asset.to_owned(),
        is_active: true,
        crafting_type: ALCHEMY,
        profession_asset: Some(LEVELS.to_owned()),
        required_weight: 3,
        minimum_crafting_level: 1,
        success_time_s: 40.0,
        cooldown_minutes: 60,
        required_level: 0,
        gained_experience: 12,
        lost_experience: 0,
        lost_crafting_type: CraftSytemType::None,
        price: Gold(PRICE),
        inputs: vec![input(ORE, 2), input(COAL, 1)],
        required_experience: Vec::new(),
        rewards: list(false, &[reward(BLADE, 1, 10_000)]),
        extra_rewards: RewardList::default(),
    }
}

/// The client's row of an item: only what tells it apart here.
pub fn client_row(item: ItemId, name: &str) -> Itemtable {
    let mut row = zero_row();
    row.num = item.0;
    row.str_name = ro_protocol::FString::new(name);
    row
}

/// An `ITEMTABLE` row of zeros, read from the wire form the record has.
pub fn zero_row() -> Itemtable {
    use ro_protocol::bits::BitCodec;
    let zeros = [0_u8; 512];
    let mut reader = ro_bitstream::BitReader::new(&zeros, zeros.len() * 8);
    Itemtable::read(&mut reader, "row").unwrap()
}

pub fn profession_rows(mut builder: ContentBuilder) -> ContentBuilder {
    for row in [
        def(ORE, "Ore", (99, 1), 1, 1),
        def(COAL, "Coal", (99, 1), 1, 1),
        def(BLADE, "Blade", (21, 1), 0, 4),
        def(DUST, "Dust", (99, 1), 1, 1),
        def(RARE, "Rare Sword (+6)", (21, RARE_QUALITY), 0, 5),
        def(RARE_7, "Rare Sword (+7)", (21, RARE_QUALITY), 0, 5),
        def(EARRING, "Rare Earring (+1)", (91, RARE_QUALITY), 0, 1),
        def(POWDER, "Powder", (99, 1), 1, 1),
        def(BAG, "Bag", (99, 1), 0, 0),
    ] {
        builder = builder.item_base(ItemBase {
            item_base_id: ItemId(row.item.item_id.0 / 1000 * 1000),
            extension_number: 0,
        });
        builder = builder.item_def(row);
    }
    let level = |level, minimum_experience, maximum_experience| {
        let level = ProfessionLevel {
            level,
            minimum_experience,
            maximum_experience,
        };
        (LEVELS.to_owned(), level)
    };
    let rule = |asset: &str, is_active| DismantleRule {
        asset: asset.to_owned(),
        is_active,
        item_class: RARE_QUALITY,
        required_weight: 5,
        price: Gold(PRICE),
        rewards: list(false, &[reward(POWDER, 2, 10_000)]),
    };
    let mut professions = ProfessionRows {
        kinds: vec![(ALCHEMY, LEVELS.to_owned())],
        levels: vec![level(1, 0, 99), level(2, 100, 999)],
        recipes: vec![
            recipe(PLAIN),
            recipe(UNLISTED),
            CraftingRecipe {
                is_active: false,
                ..recipe(HIDDEN)
            },
            CraftingRecipe {
                minimum_crafting_level: 2,
                required_level: 10,
                required_experience: vec![(COOKING, 500)],
                lost_experience: 5,
                lost_crafting_type: COOKING,
                ..recipe(HARD)
            },
            CraftingRecipe {
                rewards: list(true, &[reward(BLADE, 1, 0), reward(DUST, 3, 0)]),
                extra_rewards: list(false, &[reward(DUST, 1, 10_000)]),
                cooldown_minutes: 0,
                ..recipe(FULL)
            },
            CraftingRecipe {
                rewards: list(false, &[reward(BLADE, 1, 10_000), reward(DUST, 1, 10_000)]),
                ..recipe(BROKEN)
            },
            CraftingRecipe {
                rewards: list(
                    false,
                    &[ProfessionReward {
                        duration: 720,
                        ..reward(BAG, 720, 10_000)
                    }],
                ),
                ..recipe(BAG_RECIPE)
            },
        ],
        lists: [
            // The list of the server number 1 (`ServerNumber::DEVELOPMENT`), written in another case as
            // the client may; the lists of other numbers; the one every number offers.
            (OFFERED_LIST, HARD),
            (OFFERED_LIST, FULL),
            (OFFERED_LIST, BROKEN),
            (OFFERED_LIST, BAG_RECIPE),
            (OFFERED_LIST, HIDDEN),
            ("DT_CraftExchange_DefaultDB", UNLISTED),
            ("DT_CraftExchange_GalantisDB", UNLISTED),
            ("DT_CraftExchange_GalantisDB", HARD),
            ("DT_NonCareer_Craft_ExchangeDB", PLAIN),
        ]
        .map(|(list, asset)| (list.to_owned(), asset.to_owned()))
        .into(),
        dismantle_rules: vec![rule(RULE, true), rule(RULE_OFF, false)],
        class_speeds: Vec::new(),
        reward_items: vec![
            client_row(BLADE, "Blade"),
            client_row(DUST, "Dust"),
            client_row(BAG, "Bag"),
        ],
    };
    builder = crate::fishing::fishing_rows(builder, &mut professions);
    builder = crate::gathering::gathering_rows(builder, &mut professions);
    builder.professions(professions)
}
