//! The test content of the simulation: the items, the merchant's list and the level actors of
//! Dorion, and the helpers the tests build requests with.

use super::*;
use ro_content::fishing::{Fish, FishingArea, FishingRod, FishingTable};
use ro_content::gathering::{GatheringNode, GatheringRows, NodeDrop, NodeTool};
use ro_content::profession::{
    CraftingRecipe, DismantleRule, ProfessionLevel, ProfessionReward, ProfessionRows, RecipeInput,
    RewardList, RewardRune,
};
use ro_content::quest::{
    QuestRegistration, QuestTasks, RegistrationType, RewardClass, RewardItem, SkillQuest,
    SkillQuestCost, SlotTeleport, ZoneBase,
};
use ro_content::test_support::{ContentBuilder, bring_quest};
use ro_content::upgrade::{AccessoryRow, CostRow, MaterialRow, RateRow, UpgradeRows};
use ro_content::{CharacterClass, ClassStart, Mount};
use ro_content::{CrossExchangeGroup, ItemChange, ItemRecovery};
use ro_content::{Expiration, MagicId, RuneBonusRow, RuneBonusTable};
use ro_content::{RecipeScroll, RewindableRecipe, UpgradeMaterial, UpgradeRate};
use ro_protocol::enums::{
    CraftSytemType, EQuestSystemType, ERuinFlagType, ERuinLimitedSlotType, ERuinType,
    SpinBoardPriceType,
};

fn guessed<T>(value: T) -> Option<Stat<T>> {
    Some(Stat {
        value,
        status: ValueStatus::Guessed,
    })
}

pub(super) fn item_def(id: ItemId, countable: i32, weight: i32, price: i64) -> ItemDef {
    ItemDef {
        buy_price: Gold(price),
        sells_at_full_price: false,
        ..ItemDef::from_item(Item {
            item_id: id,
            extension_number: 0,
            name: String::new(),
            kind: 0,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 7500,
            countable,
        })
    }
}

fn cape(id: ItemId) -> ItemDef {
    let mut cape = item_def(id, 0, 0, 1);
    cape.item.kind = COSTUME_KIND;
    cape
}

fn placed(name: &str, class: &str, npc: Option<i32>, at: Vec3) -> LevelActor {
    LevelActor {
        actor_name: name.to_owned(),
        actor_class: class.to_owned(),
        npc_id: npc.map(NpcId),
        placement: Some(Placement {
            location_cm: at,
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        }),
    }
}

/// The items of the upgrade runs and their rows.
fn upgrades() -> (Vec<ItemDef>, UpgradeRows) {
    let gear = |id: ItemId, name: String, kind: i32, quality: i32| {
        let mut def = item_def(id, 0, 10, 600);
        def.item.name = name;
        def.item.kind = kind;
        def.gear.quality = quality;
        def
    };
    let mut items: Vec<ItemDef> = (1..)
        .zip(BLADES)
        .map(|(grade, id)| gear(id, format!("Sim Blade (+{grade})"), 210, 1))
        .chain(
            (5..)
                .zip(NYRAS)
                .map(|(level, id)| gear(id, format!("Nyra (Lv{level})"), 229, 100)),
        )
        .collect();
    items.extend(
        (1..)
            .zip(EARRINGS)
            .map(|(grade, id)| gear(id, format!("Sim Earring (+{grade})"), 91, 3)),
    );
    items.extend(
        [SCROLL, NYRA_SCROLL, SHARD, EARRING_SCROLL, EARRING_SHARD].map(|id| item_def(id, 1, 1, 5)),
    );
    let rate = |base| UpgradeRate { base, booster: 0 };
    let rows = UpgradeRows {
        rates: [(1, 10_000), (2, 5_000), (3, 0)]
            .map(|(grade, base)| RateRow {
                group: 1,
                class: 1,
                grade,
                sub_grade: 0,
                scroll: SCROLL,
                rate: rate(base),
            })
            .into_iter()
            .chain([RateRow {
                group: 3,
                class: 3,
                grade: 1,
                sub_grade: 0,
                scroll: EARRING_SCROLL,
                rate: rate(5_000),
            }])
            .collect(),
        accessories: vec![AccessoryRow {
            class: 3,
            grade: 1,
            is_degrade: false,
            scroll: EARRING_SCROLL,
            gold: Gold(100),
            material: UpgradeMaterial {
                item: EARRING_SHARD,
                count: 2,
            },
        }],
        costs: (1..4)
            .map(|grade| CostRow {
                scroll: SCROLL,
                class: 1,
                grade,
                sub_grade: None,
                gold: Gold(100),
            })
            .collect(),
        materials: vec![MaterialRow {
            group: 1,
            class: 1,
            grade: 2,
            material: UpgradeMaterial {
                item: SHARD,
                count: 2,
            },
        }],
        recipes: [(0, 6, 1), (1, 7, 2)]
            .map(|(at, next_grade, success)| RewindableRecipe {
                item: NYRAS[at],
                next_grade,
                booster: ItemId(379_258_000),
                success: NYRAS[success],
                fail: NYRAS[0],
                scrolls: vec![RecipeScroll {
                    scroll: NYRA_SCROLL,
                    rate: rate(5_000),
                    gold: Gold(50),
                }],
            })
            .to_vec(),
        ..UpgradeRows::default()
    };
    (items, rows)
}

/// Dorion with the three wares on the merchant's list, the merchant 5 m from the characters, and
/// the combat world's monster 3 m from them: a shared box whose slot 0 always drops a potion and
/// whose gold comes from `money` 100; the box lives `box_life_s` seconds.
pub fn content(box_life_s: f32) -> Content {
    let mut template = world::template();
    template.box_life = RawBoxLife(box_life_s);
    let mut b = world::content_at(MONSTER_HP, MONSTER_AT)
        .npc(template)
        .npc_stat(ro_content::NpcStat {
            money: guessed(100.0),
            box_mode: guessed(BoxMode::Shared),
            ..world::stat(MONSTER_HP)
        })
        .drop_link(world::MONSTER, world::MONSTER.0)
        .drop_slot(
            world::MONSTER.0,
            DropSlotDef {
                reward: DropReward::Item(POTION),
                rate: Some(DropRate(10_000)),
                rune_layout: RuneLayout::None,
            },
        );
    let (blades, upgrades) = upgrades();
    b = b.upgrades(upgrades);
    for def in [
        item_def(POTION, 1, 2, 200),
        item_def(ARROW, 1, 1, 2),
        item_def(SWORD, 0, 30, 600),
        item_def(BAG, 0, 0, 1),
        cape(CAPE),
        cape(OTHER_CAPE),
        item_def(BOUND_SWORD, 0, 30, 600),
        item_def(FREE_SWORD, 0, 30, 600),
        item_def(GEM, 0, 1, 50),
        item_def(PURE_GEM, 0, 1, 50),
        item_def(ORB, 1, 1, 5),
        item_def(ROD, 0, 1, 50),
        item_def(BAIT, 1, 1, 5),
        item_def(FISH, 1, 1, 5),
        item_def(HERB, 1, 1, 5),
        packs::def(),
        item_def(NAME_SCROLL, 0, 1, 5),
        item_def(PACK_CHEST, 1, 1, 5),
    ]
    .into_iter()
    .chain(blades)
    {
        let id = def.item.item_id;
        b = b
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(def)
            .shop_row(LIST, id, 0);
    }
    // K201: an upgrade needs the level's anvil within reach; the characters stand around HOME.
    identities_and_animals(quest_rows(professions(services(b))))
        .cash_shop_product(packs::product())
        .chest_lot(PACK_CHEST, chests::lot())
        .anvil(common::DORION_LEVEL, "DorionAnvil_2", HOME)
        .level_actor(
            common::DORION_LEVEL,
            placed(MERCHANT, udp::NPC_C.name, Some(MERCHANT_NPC), MERCHANT_AT),
        )
        .level_actor(
            common::DORION_LEVEL,
            LevelActor {
                placement: None,
                ..placed(WORLD_SETTINGS, udp::WORLD_SETTINGS.name, None, Vec3::ZERO)
            },
        )
        .level_actor(
            common::DORION_LEVEL,
            placed(BANKER, udp::NPC_C.name, Some(BANKER_NPC), BANKER_AT),
        )
        .npc_init_seed(NpcInitSeed {
            npc_id: NpcId(BANKER_NPC),
            name: "[Bank] Gordo".to_owned(),
            npc_type: 31,
            selling_group: 201,
            level: 70,
            title: 0,
            box_drop_type: 0,
            maximum_health: 10_000,
            maximum_mana: None,
            status: ValueStatus::Observed,
        })
        .npc_init_seed(NpcInitSeed {
            npc_id: NpcId(MERCHANT_NPC),
            name: "[Potion Merchant] Althea".to_owned(),
            npc_type: 21,
            selling_group: LIST.0,
            level: 70,
            title: 0,
            box_drop_type: 0,
            maximum_health: 100_000,
            maximum_mana: Some(2000),
            status: ValueStatus::Observed,
        })
        .build()
        .unwrap()
}

/// The quest paths (Phase 5 acceptance, line 6; `sim/quests.rs`): the quest giver, the quests, the wheel,
/// the skill quests, the slot of the quest teleport, the rune socket's bonus and their items. None of the
/// items is on the merchant's list.
fn quest_rows(mut b: ContentBuilder) -> ContentBuilder {
    const RUNE_HP: i32 = 30;
    let reward = |item, amount| RewardItem {
        item,
        amount,
        duration: None,
        class: RewardClass::All,
        flag: ItemFlag::ItemFlagNone,
        expiration: Expiration::Never,
    };
    let key = |quest: QuestId| format!("Test/Quest{}", quest.0);
    let mut bounty = bring_quest(BOUNTY.0, &key(BOUNTY), HIDE, BOUNTY_HIDES);
    bounty.is_repeatable = true;
    bounty.rewards.items = vec![reward(TOKEN, BOUNTY_TOKENS)];
    bounty.rewards.gold = Gold(BOUNTY_GOLD);
    let mut mail = bring_quest(MAIL.0, &key(MAIL), LETTER, 1);
    mail.ends_at_other_npc = true;
    mail.rewards.gold = Gold(MAIL_GOLD);
    // Never turned in: it asks for more hides than anybody holds.
    let mut trip = bring_quest(TRIP.0, &key(TRIP), HIDE, 999);
    if let QuestTasks::Bring(tasks) = &mut trip.tasks {
        for task in tasks {
            task.slot_names = vec![TRIP_SLOT.to_owned()];
        }
    }
    trip.slot_teleport = Some(SlotTeleport {
        price: Gold(0),
        item: Some(TRIP_SCROLL),
        cooldown_seconds: TRIP_COOLDOWN_S,
    });
    let registration = |id, quest, kind, npc: Option<i32>| QuestRegistration {
        id,
        quest,
        kind,
        npc: npc.map(NpcId),
        zone: ZoneBase(if npc.is_some() { common::DORION } else { 0 }),
        is_every_server: true,
        is_enabled: true,
    };
    let start = RegistrationType::Start;
    b = b
        .quest_registration(registration(1, BOUNTY, start, Some(GIVER_NPC)))
        .quest_registration(registration(2, MAIL, start, Some(GIVER_NPC)))
        .quest_registration(registration(
            3,
            MAIL,
            RegistrationType::End,
            Some(MERCHANT_NPC),
        ))
        .quest_registration(registration(4, TRIP, start, Some(GIVER_NPC)))
        .quest(bounty)
        .quest(mail)
        .quest(trip);
    for (id, quest) in (5..).zip(WHEEL_QUESTS) {
        let mut wheel = bring_quest(quest.0, &key(quest), HIDE, 999);
        wheel.system = EQuestSystemType::DynamicWheelQuest;
        wheel.is_only_solo = true;
        wheel.is_auto_complete = true;
        b = b
            .quest_registration(registration(id, quest, RegistrationType::WheelSolo, None))
            .quest(wheel);
    }
    for magic in SKILLS {
        b = b.skill_quest(SkillQuest {
            magic: MagicId(magic),
            asset_path: skill_path(magic),
            nation: Nation::Karus,
            class: PlayerClass::Warlord,
            minimum_level: 1,
            primary: SkillQuestCost {
                gold: Gold(SKILL_GOLD),
                items: vec![(BOOK, SKILL_BOOKS)],
            },
            secondary: SkillQuestCost {
                gold: Gold(0),
                items: vec![(BOOK, SKILL_BOOKS_ALONE)],
            },
        });
    }
    let mut blade = item_def(RUNE_BLADE, 0, 10, 600);
    // A one-handed weapon of the common class.
    blade.item.kind = 21;
    blade.gear.quality = 1;
    let stone = |id, countable| {
        let mut stone = item_def(id, countable, 1, 5);
        stone.item.kind = 97;
        stone.item.slot = 17;
        stone
    };
    for def in [
        item_def(HIDE, 1, 1, 5),
        item_def(TOKEN, 1, 1, 5),
        item_def(LETTER, 0, 1, 5),
        item_def(TRIP_SCROLL, 1, 1, 5),
        item_def(BOOK, 1, 1, 5),
        blade,
        stone(GENESIS, 0),
        stone(COMMON_RUNE, 1),
        stone(DESTRUCTION, 0),
    ] {
        let id = def.item.item_id;
        b = b
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(def);
    }
    b.rune_bonus(
        RuneBonusTable::OneHand,
        COMMON_RUNE.0,
        RuneBonusRow {
            kind: ERuinType::Hpbonus,
            minimum: RUNE_HP,
            maximum: RUNE_HP,
            weight: 800,
            flag: ERuinFlagType::None,
            limited: ERuinLimitedSlotType::None,
            lifetime_minutes: 0,
        },
    )
    .named_slot(common::DORION_LEVEL, TRIP_SLOT, TRIP_SLOT_AT)
    .level_actor(
        common::DORION_LEVEL,
        placed(GIVER, udp::NPC_C.name, Some(GIVER_NPC), GIVER_AT),
    )
    .npc_init_seed(NpcInitSeed {
        npc_id: NpcId(GIVER_NPC),
        name: "[Quest] Agatha".to_owned(),
        npc_type: 0,
        selling_group: 0,
        level: 70,
        title: 0,
        box_drop_type: 0,
        maximum_health: 100_000,
        maximum_mana: Some(2000),
        status: ValueStatus::Observed,
    })
}

/// The tables of the item services (Phase 4 Task 11c).
fn services(b: ContentBuilder) -> ContentBuilder {
    let recipe = |id, kept_on_failure| ItemChange {
        id,
        required: vec![GEM, ORB, ORB],
        given: PURE_GEM,
        rate: 5_000,
        kept_on_failure,
    };
    b.cross_exchange(CrossExchangeGroup {
        asset: "/Game/Test/Capes.Capes".to_owned(),
        price_type: SpinBoardPriceType::PriceGold,
        price: SERVICE_PRICE,
        items: [CAPE, OTHER_CAPE].into(),
    })
    .item_recovery(ItemRecovery {
        asset: "/Game/Test/Recovery.Recovery".to_owned(),
        item: BOUND_SWORD,
        flag: ItemFlag::ItemFlagSoulbound,
        recovered: FREE_SWORD,
        recovered_flag: ItemFlag::ItemFlagNone,
        price: SERVICE_PRICE,
        needs_premium: false,
    })
    .item_change(recipe(RECIPE, None))
    .item_change(recipe(KEEPING_RECIPE, Some(GEM)))
}

/// The hours of the mount, the pet and the emote items (`Duration` 720 in the build).
const ANIMAL_HOURS: i32 = 720;

/// The character services and the registrations of Phase 8 Task 11: the premium coupon, the nation and
/// race scrolls with the starts they lead to (an orc warrioress of Karus; a human warrior and warrioress of
/// El Morad, the counterparts), and a mount, a pet and an emote with their skills. None of the items is on
/// the merchant's list.
fn identities_and_animals(mut b: ContentBuilder) -> ContentBuilder {
    let animal = |id: ItemId, kind: i32, magic: i32| {
        let mut def = item_def(id, 0, 1, 5);
        def.item.kind = kind;
        def.item.duration = ANIMAL_HOURS;
        def.effect_magic = magic;
        def
    };
    let mut coupon = item_def(COUPON, 0, 1, 5);
    coupon.item.duration = COUPON_HOURS;
    for def in [
        coupon,
        item_def(NATION_SCROLL, 0, 1, 5),
        item_def(RACE_SCROLL, 0, 1, 5),
        animal(MOUNT, 222, crate::rows::DINO_MOUNT),
        animal(PET, 221, crate::rows::RAE_PET),
        animal(EMOTE, 223, crate::rows::ANIM_83),
    ] {
        let id = def.item.item_id;
        b = b
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(def);
    }
    for (base, effects) in [
        crate::rows::dino_mount(),
        crate::rows::rae_pet(),
        crate::rows::anim_83(),
    ] {
        b = b.magic_def(base, effects);
    }
    let start = |nation, race, family, class| ClassStart {
        nation,
        ..common::start(
            race,
            family,
            class,
            [70, 70, 60, 50, 40],
            (41, 21),
            ValueStatus::Guessed,
        )
    };
    b.mount(Mount {
        item_id: MOUNT,
        speed_cm_per_s: 900.0,
    })
    .class_start(start(
        Nation::Karus,
        Race::OrcWarriorFemale,
        CharacterClass::Warrior,
        PlayerClass::Warlord,
    ))
    .class_start(start(
        Nation::Elmorad,
        Race::HumanWarriorBarbar,
        CharacterClass::Warrior,
        PlayerClass::ProteanKnight,
    ))
    .class_start(start(
        Nation::Elmorad,
        Race::HumanWarriorFemale,
        CharacterClass::Warrior,
        PlayerClass::ProteanKnight,
    ))
    .class_coefficient(common::coefficient(
        PlayerClass::ProteanKnight,
        0.0026,
        0.0,
        0.003,
    ))
    .with_premiums()
}
/// The recipe list of the server number 1 (`ServerNumber::DEVELOPMENT`, `Set_DBInfo` 1 AArvad).
const OFFERED_LIST: &str = "DT_CraftExchange_AArvadDB";

/// The tables of the professions (Phase 4 Task 32).
fn professions(b: ContentBuilder) -> ContentBuilder {
    const ALCHEMY: &str = "/Game/Test/Career/Alchemy.Alchemy";
    const FISHING: &str = "/Game/Test/Career/Fishing.Fishing";
    const HERBALISM: &str = "/Game/Test/Career/Herbalism.Herbalism";
    const HERRING: &str = "/Game/Test/Fish/Herring.Herring";
    const TEST_ROD: &str = "/Game/Test/Fish/Rod.Rod";
    let one = |item, amount| RewardList {
        gives_all: false,
        rewards: vec![ProfessionReward {
            item: Some(item),
            amount,
            duration: 1,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: ItemFlag::ItemFlagNone,
            runes: [RewardRune {
                is_empty: false,
                is_open: false,
                kind: ERuinType::Lock,
                value: 0,
                limited: ERuinLimitedSlotType::None,
                flag: ERuinFlagType::None,
                expiration_time: 0,
            }; 4],
            drop_rate: 10_000,
        }],
    };
    let input = |item, amount| RecipeInput { item, amount };
    let recipe = |asset: &str, cooldown_minutes| CraftingRecipe {
        asset: asset.to_owned(),
        is_active: true,
        crafting_type: CraftSytemType::Alchemy,
        profession_asset: Some(ALCHEMY.to_owned()),
        required_weight: 0,
        minimum_crafting_level: 1,
        success_time_s: 1.0,
        cooldown_minutes,
        required_level: 0,
        gained_experience: CRAFT_XP,
        lost_experience: 0,
        lost_crafting_type: CraftSytemType::None,
        price: SERVICE_PRICE,
        inputs: vec![input(GEM, 1), input(ORB, 2)],
        required_experience: Vec::new(),
        rewards: one(SWORD, 1),
        extra_rewards: RewardList::default(),
    };
    let level = |asset: &str| {
        let level = ProfessionLevel {
            level: 1,
            minimum_experience: 0,
            maximum_experience: 1_000_000,
        };
        (asset.to_owned(), level)
    };
    let node = GatheringNode {
        turns: 200,
        maximum_players: 10,
        respawn_s: 1.0,
        tools: vec![NodeTool {
            tool: None,
            experience: 10,
            // Twice that without a premium.
            turn_s: 1.0,
            drops: vec![NodeDrop {
                item: Some(HERB),
                flag: ItemFlag::ItemFlagNone,
            }],
        }],
        ..GatheringNode::bare(NODE, CraftSytemType::Herbalism, HOME)
    };
    let area = FishingArea {
        actor_name: FISH_AREA.to_owned(),
        bait: Some(BAIT),
        maximum_players: 10,
        line: vec![HOME, HOME + Vec3::X * 500.0],
        volume: None,
        rods: vec![TEST_ROD.to_owned()],
        fish: [
            vec![(HERRING.to_owned(), 1)],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    };
    b.professions(ProfessionRows {
        kinds: vec![
            (CraftSytemType::Alchemy, ALCHEMY.to_owned()),
            (CraftSytemType::FishCraft, FISHING.to_owned()),
            (CraftSytemType::Herbalism, HERBALISM.to_owned()),
        ],
        levels: vec![level(ALCHEMY), level(FISHING), level(HERBALISM)],
        recipes: vec![recipe(CRAFT_RECIPE, 0), recipe(COOLING_RECIPE, 1)],
        lists: [CRAFT_RECIPE, COOLING_RECIPE]
            .map(|asset| (OFFERED_LIST.to_owned(), asset.to_owned()))
            .into(),
        dismantle_rules: vec![DismantleRule {
            asset: DISMANTLE_RULE.to_owned(),
            is_active: true,
            item_class: 0,
            required_weight: 0,
            price: SERVICE_PRICE,
            rewards: one(ORB, 3),
        }],
        class_speeds: Vec::new(),
        reward_items: Vec::new(),
    })
    .fishing(FishingTable::new(
        [Fish {
            asset: HERRING.to_owned(),
            item: FISH,
            weight: 1,
            pull_seconds: 1.0,
            catch_percent: 100.0,
            experience: 100.0,
        }],
        [FishingRod {
            asset: TEST_ROD.to_owned(),
            item: ROD,
            level: 1,
            minimum_wait_s: 2.0,
            maximum_wait_s: 2.0,
            speed_percent: 0.0,
            catch_percent: 0.0,
            experience_percent: 0.0,
        }],
        [(common::DORION_LEVEL.to_owned(), area)],
    ))
    .gathering(GatheringRows {
        nodes: vec![(common::DORION_LEVEL.to_owned(), node)],
        ..GatheringRows::default()
    })
}

/// The rune slots of a plain item, as the client sends them (the server ignores them).
pub(super) fn no_runes() -> ItemRuinSlot {
    ro_game::item::wire::slot_info(&ro_game::player::ItemSlot::default()).ruin
}

/// An inventory slot.
pub fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// Polls a future that is ready at once (the in-memory repositories compute before they return).
pub fn ready<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the in-memory repository answers at once"),
    }
}
