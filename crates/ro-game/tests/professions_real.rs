//! Fishing, crafting and dismantling as a player does them (Phase 4 Task 20 I-1): every step is a request of
//! the client (the equip by c2s 0x29, the rest by RPC), on the rows of the real snapshot of build 2026-12-17,
//! the build the server serves (K272 (2)), as the server loads them. The items lie in the bag; no test puts
//! one into a hand. `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use remote::{Harness, tuning};
use ro_content::profession::{CraftingRecipe, DismantleRule, REWARD_RATE_SUM};
use ro_content::{Content, load_content};
use ro_game::item::{Container, CountingSerials, Inventory, ItemInstance, SlotRef};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{CraftSytemType, EquipmentType, MmoFishingState, PlayerResHpType};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::SendEquipItem;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, TcpMessage, udp};
use ro_util::{ClientBuild, Gold, ItemId, ItemSerial};
use tokio::sync::mpsc;
use ue_client::call;

const BUILD: &str = "2026-12-23";
/// The rod a character of level 1 with a new fishing profession uses.
const COMMON_ROD: ItemId = ItemId(191_382_000);
const PURSE: Gold = Gold(1_000_000_000);

/// The tables of the items, the professions and what the loader needs beside them, as
/// `ro-content::phase3_items_real`.
const MAPPINGS: [&str; 42] = [
    "level_exp",
    "class_coefficient",
    "class_start",
    "item",
    "item_base",
    "npc_template",
    "map_start_point",
    "race_appearance_option",
    "race_tattoo_option",
    "morph_slider_limit",
    "map_replicated_actor",
    "mount",
    "npc_shop_item",
    "premium_type",
    "premium_exp",
    "item_drop_limit",
    "monster_drop_info",
    "monster_drop_pool_item",
    "item_set",
    "item_set_extra",
    "item_rune_gear_score",
    "specific_title_bonus",
    "specific_title_bonus_effect",
    "bonus_clamp_limit",
    "bonus_max_limit",
    "class_reduce",
    "profession",
    "profession_level",
    "crafting_recipe",
    "crafting_recipe_input",
    "crafting_recipe_list",
    "crafting_recipe_profession",
    "crafting_recipe_reward",
    "dismantle_rule",
    "dismantle_rule_reward",
    "gathering_class_bonus",
    "fish",
    "fishing_rod",
    "map_fishing_area",
    "map_fishing_area_fish",
    "map_fishing_area_rod",
    "map_fishing_area_spline_point",
];

/// The content of the snapshot, imported as a template clone (K130).
async fn content() -> Arc<Content> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS {
        let file = format!("{name}.toml");
        let from = root.join("docs/data/mapping").join(&file);
        fs::copy(from, mapping_dir.path().join(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let options = ImportOptions {
        builds_dir: root.join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
        mapping_dir: mapping_dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: root,
    };
    let db = ro_import::test_support::imported(&options).await;
    Arc::new(load_content(db.pool()).await.unwrap())
}

/// A joined player of level 1 in Dorion on the real content, and its persistence jobs.
struct Real {
    h: Harness,
    jobs: mpsc::Receiver<PersistJob>,
    content: Arc<Content>,
}

fn named(outer: ObjectRef, name: &str) -> ObjectRef {
    ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH,
            path: Some(ObjectPath {
                outer,
                name: FString::new(name),
                network_checksum: None,
            }),
        })),
    }
}

/// The reference of a data asset as the client writes it: its package, then its object.
fn asset(path: &str) -> ObjectRef {
    let (package, object) = path.rsplit_once('.').unwrap();
    named(named(ObjectRef::new(0), package), object)
}

/// The reference of an actor of Dorion's level.
fn actor(name: &str) -> ObjectRef {
    let level = common::DORION_LEVEL;
    let world = level.rsplit('/').next().unwrap();
    [level, world, "PersistentLevel", name]
        .iter()
        .fold(ObjectRef::new(0), |outer, name| named(outer, name))
}

fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

impl Real {
    async fn new(content: &Arc<Content>) -> Self {
        let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
        let shared = Arc::clone(content);
        let h = Harness::new_using(remote::empty_setup(), &tuning(128, 0), None, move |deps| {
            deps.session.content = shared;
            deps.persist = persist;
            deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
        })
        .await;
        let mut real = Self {
            h,
            jobs,
            content: Arc::clone(content),
        };
        real.send(&pc::AuthorizeEnterGameParams {}, false);
        real
    }

    fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    fn player_mut(&mut self) -> &mut Player {
        self.h.instance.player_mut(self.h.viewer).unwrap()
    }

    /// The bag holds `items`, each a new one in a slot of its own; nothing is worn.
    fn carry(&mut self, items: &[(ItemId, u32)]) {
        let content = Arc::clone(&self.content);
        let mut inventory = Inventory::new();
        for (index, (item, amount)) in (0_u16..).zip(items) {
            let def = content.items.get(*item).unwrap();
            let serial = ItemSerial(1 + i64::from(index));
            let held = ItemInstance::plain(serial, *item, *amount, def.item.duration.max(1));
            inventory.place(inv(index), held, def.is_stack()).unwrap();
        }
        let weight = i32::try_from(inventory.total_weight(&content.items).unwrap()).unwrap();
        let player = self.player_mut();
        player.inventory = inventory;
        player.gold = PURSE;
        player.weight.carried = weight;
        player.refresh_stats(&content, 0).unwrap();
    }

    fn holds(&self, item: ItemId) -> bool {
        self.player().inventory.all().any(|e| e.item.item == item)
    }

    /// The client calls `rpc` on its controller, or on its `SocialSystemComponent` (one tick).
    fn send<R: Rpc>(&mut self, rpc: &R, social: bool) {
        let channel = self.h.pc_channel();
        let bunch = if social {
            let controller = self.h.session().actor_ids().unwrap().controller;
            let mut target = named(ObjectRef::new(controller.0), "SocialSystemComponent");
            if let Some(export) = &mut target.export {
                export.flags |= ObjectRef::HAS_NETWORK_CHECKSUM;
                if let Some(path) = &mut export.path {
                    path.network_checksum = udp::SOCIAL_SYSTEM_COMPONENT_C.checksum;
                }
            }
            let target = ContentObject::ClientSubObject(target);
            let call = call(rpc, &udp::SOCIAL_SYSTEM_COMPONENT_C);
            self.h.client.object_calls(channel, &target, &[call])
        } else {
            let call = call(rpc, &udp::MMO_PLAYER_CONTROLLER_C);
            self.h.client.actor_calls(channel, true, &[call])
        };
        self.h.send(&[bunch]);
    }

    fn told<R: Rpc>(&self, mark: usize) -> Vec<R> {
        let channel = self.h.pc_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, params) | ue_client::Item::SubRpc(_, name, params)
                    if name == R::INFO.name =>
                {
                    Some(ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The database commits every item transaction that waits; one tick.
    fn commit(&mut self) {
        while let Ok(job) = self.jobs.try_recv() {
            if let PersistJob::ItemTxn(job) = job {
                job.done.send(Ok(())).unwrap();
            }
        }
        self.h.tick();
    }

    fn wait(&mut self, time: Duration) {
        self.h.clock.advance(time);
        self.h.tick();
        self.commit();
    }

    /// The texts of the fishing since `mark`.
    fn fishing_texts(&self, mark: usize) -> Vec<String> {
        self.told::<social::ClientPossesFishMessageParams>(mark)
            .into_iter()
            .map(|told| told.message_fish.unwrap().to_text().unwrap())
            .collect()
    }
}

/// K130: this binary's import as a clone of its snapshot template; the CI runs it first.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    assert_eq!(content().await.build.as_str(), BUILD);
}

/// At every fishing area of Dorion a new character equips the common rod from its bag, starts, and catches a
/// fish it can lift.
#[tokio::test]
async fn a_new_character_fishes_at_every_area_of_dorion() {
    let content = content().await;
    let areas: Vec<_> = content
        .fishing
        .areas()
        .filter(|(level, _)| *level == common::DORION_LEVEL)
        .map(|(_, area)| area.clone())
        .collect();
    assert_eq!(areas.len(), 9, "vacuum guard");
    for area in areas {
        let name = &area.actor_name;
        let mut r = Real::new(&content).await;
        r.carry(&[(COMMON_ROD, 1), (area.bait.unwrap(), 50)]);
        r.player_mut().unit.position = area.line[0];
        let mark = r.mark();
        let ask = social::ServerPossesFishSlotParams {
            posses_object: Some(actor(name)),
        };
        r.h.send_tcp(TcpMessage::SendEquipItem(SendEquipItem {
            inv_index: 0,
            equip_type: EquipmentType::WeaponRight,
        }));
        r.commit();
        let right = SlotRef::new(Container::Equipment, 6).unwrap();
        let worn = r.player().inventory.get(right).map(|held| held.item);
        assert_eq!(worn, Some(COMMON_ROD), "{name}");
        r.send(&ask, true);
        assert_eq!(r.fishing_texts(mark), ["Start Fishing Mode"], "{name}");
        // Until the first fish: a wait is at most 100 seconds, a pull less.
        for _ in 0..100 {
            r.wait(Duration::from_secs(20));
            let pulled = r.told::<social::ClientWacthFishParams>(mark);
            if pulled
                .iter()
                .any(|fish| fish.fish_state == Some(MmoFishingState::FishPull))
            {
                break;
            }
        }
        assert_eq!(r.fishing_texts(mark).len(), 1, "{name}: nothing ended it");
        assert_eq!(
            r.player().activity.posture,
            PlayerResHpType::PlayerUserIsFish
        );
        let mut fish = area.fish.iter().flatten().map(|(fish, _)| fish);
        assert!(
            fish.any(|fish| r.holds(content.fishing.fish(fish).unwrap().item)),
            "{name}: the fish is in the bag"
        );
        let experience = r
            .player()
            .professions
            .get(CraftSytemType::FishCraft)
            .unwrap();
        assert!(experience.experience > 0, "{name}");
    }
}

/// Whether a new character with the materials can craft `recipe`, by its rows alone.
fn is_for_beginners(recipe: &CraftingRecipe, content: &Content) -> bool {
    let input = |i: &ro_content::profession::RecipeInput| {
        let def = content.items.get(i.item).unwrap();
        i.amount <= def.stack_limit().unwrap_or(1)
    };
    recipe.required_level <= 1
        && recipe.minimum_crafting_level <= 1
        && recipe
            .required_experience
            .iter()
            .all(|(_, needed)| *needed <= 0)
        && !recipe.inputs.is_empty()
        && recipe.inputs.iter().all(input)
        && recipe.price <= PURSE
        && recipe.rewards.drawn(REWARD_RATE_SUM - 1).is_some()
}

/// One recipe of every profession, from the start to the reward.
#[tokio::test]
async fn a_new_character_crafts_a_recipe_of_every_profession() {
    let content = content().await;
    let mut recipes: BTreeMap<u8, &CraftingRecipe> = BTreeMap::new();
    let mut kinds = std::collections::BTreeSet::new();
    for recipe in content.professions.recipes() {
        let kind = u8::from(recipe.crafting_type);
        kinds.insert(kind);
        if is_for_beginners(recipe, &content) {
            recipes.entry(kind).or_insert(recipe);
        }
    }
    let without: Vec<_> = kinds.iter().filter(|k| !recipes.contains_key(k)).collect();
    assert_eq!(without, [&0_u8; 0], "professions nobody can begin");
    assert!(recipes.len() > 3, "vacuum guard: {}", recipes.len());
    for recipe in recipes.values() {
        let mut r = Real::new(&content).await;
        let inputs: Vec<_> = recipe.inputs.iter().map(|i| (i.item, i.amount)).collect();
        r.carry(&inputs);
        r.player_mut().weight.maximum = i32::MAX;
        let mark = r.mark();
        r.send(&social::ServerCraftingStartParams::default(), true);
        r.wait(Duration::from_secs_f32(recipe.success_time_s.max(1.0)));
        let run = social::ServerRunCraftingExchangeParams {
            crafting_exchange_info: Some(asset(&recipe.asset)),
        };
        r.send(&run, true);
        r.commit();
        let told = r.told::<social::ClientCraftExchangeResultParams>(mark);
        assert_eq!(told.len(), 1, "{}", recipe.asset);
        assert_eq!(told[0].i_result_code.unwrap_or(0), 0, "{}", recipe.asset);
        let given = told[0].reward_item_array.clone().unwrap_or_default();
        assert!(!given.is_empty(), "{}", recipe.asset);
        for row in given {
            assert!(r.holds(ItemId(row.num)), "{}: {}", recipe.asset, row.num);
        }
    }
}

/// The Treasure Token of the Mount Race (places 4 to 10, PN 9.0.4): nine of them make one Royal Chest at Craft > Other
/// (official guide F 16917, F 19479). The recipe is the client's own (`Exchanging/HalHal/TreasureToken`, listed in
/// `DT_NonCareer_Craft_ExchangeDB`), so a player crafts it like any other exchange.
#[tokio::test]
async fn nine_treasure_tokens_make_a_royal_chest() {
    const TREASURE_TOKEN: ItemId = ItemId(385_065_000);
    const ROYAL_CHEST: ItemId = ItemId(385_054_000);
    let content = content().await;
    let recipe = content
        .professions
        .recipes()
        .find(|recipe| {
            recipe
                .asset
                .ends_with("/HalHal/TreasureToken.TreasureToken")
        })
        .expect("the recipe of the Treasure Token");
    let inputs: Vec<(ItemId, u32)> = recipe.inputs.iter().map(|i| (i.item, i.amount)).collect();
    assert_eq!(inputs, [(TREASURE_TOKEN, 9)]);
    // No profession: a non-career exchange.
    assert_eq!(recipe.crafting_type, CraftSytemType::None);
    let mut r = Real::new(&content).await;
    let token = content.items.get(TREASURE_TOKEN).unwrap();
    if token.is_stack() {
        r.carry(&[(TREASURE_TOKEN, 9)]);
    } else {
        r.carry(&[(TREASURE_TOKEN, 1); 9]);
    }
    r.player_mut().weight.maximum = i32::MAX;
    let mark = r.mark();
    r.send(&social::ServerCraftingStartParams::default(), true);
    r.wait(Duration::from_secs_f32(recipe.success_time_s.max(1.0)));
    let run = social::ServerRunCraftingExchangeParams {
        crafting_exchange_info: Some(asset(&recipe.asset)),
    };
    r.send(&run, true);
    r.commit();
    let told = r.told::<social::ClientCraftExchangeResultParams>(mark);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].i_result_code.unwrap_or(0), 0);
    assert!(r.holds(ROYAL_CHEST), "the Royal Chest");
    assert!(!r.holds(TREASURE_TOKEN), "the nine tokens are used up");
}

/// An item `rule` takes: of its quality, not upgraded, weighing something.
fn item_of(rule: &DismantleRule, content: &Content) -> Option<ItemId> {
    content
        .items
        .iter()
        .filter(|def| {
            let name = &def.item.name;
            def.gear.quality == rule.item_class
                && !def.is_stack()
                && !def.is_pseudo()
                && !name.contains("(+")
                && content.items.is_reachable(def.item.item_id)
        })
        .map(|def| def.item.item_id)
        .min_by_key(|item| item.0)
}

/// An item of every active dismantle rule becomes its reward.
#[tokio::test]
async fn an_item_of_every_dismantle_rule_becomes_its_reward() {
    let content = content().await;
    let mut done = 0;
    for rule in content.professions.dismantle_rules() {
        let Some(item) = item_of(rule, &content) else {
            panic!("no item for {}", rule.asset);
        };
        let mut r = Real::new(&content).await;
        r.carry(&[(item, 1)]);
        r.player_mut().weight.maximum = i32::MAX;
        let mark = r.mark();
        let run = social::ServerRunDismantleParams {
            dismantle_asset: Some(asset(&rule.asset)),
            slot_index: Some(0),
            item_id: Some(item.0),
        };
        r.send(&run, true);
        r.commit();
        let told = r.told::<social::ClientDismantleResultParams>(mark);
        assert_eq!(told.len(), 1, "{}", rule.asset);
        let code = told[0].i_result_code.unwrap_or(0);
        if !rule.is_active {
            assert_eq!(code, 2, "{} is off", rule.asset);
            continue;
        }
        assert_eq!(code, 0, "{} with {item:?}", rule.asset);
        let reward = told[0].reward_item.as_ref().unwrap().item_num;
        assert!(r.holds(ItemId(reward)) && !r.holds(item), "{}", rule.asset);
        done += 1;
    }
    assert!(done > 0, "vacuum guard");
}
