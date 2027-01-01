//! Gathering (Phase 5 Task 15b): the request with every refusal, the turn with its time, its item and its
//! experience, the node that empties and comes back, two players at one node, and the waits. What ends a
//! gathering is in `gathering_ends.rs`.

use std::time::Duration;

use glam::Vec3;
use ro_content::gathering::{
    Bounds, GatheringNode, GatheringPoint, GatheringRows, GatheringTool, NodeDrop, NodeTool,
    ToolBonus,
};
use ro_content::profession::{ProfessionLevel, ProfessionRows};
use ro_content::test_support::ContentBuilder;
use ro_content::{ItemBase, ItemDef, MagicId};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::gathering::node::{NodeShow, SEASONAL};
use ro_game::item::service::ServiceRpc;
use ro_game::item::{Container, ItemInstance, ItemTxnFailure, SlotRef};
use ro_game::unit::UnitRef;
use ro_protocol::enums::{
    CraftSytemType, EObjectErrorMessageType as Code, ItemFlag, MmoObjeStatus, PlayerResHpType,
};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Clock, ItemId};

use crate::fishing::actor;
use crate::helper::premium;
use crate::{Services, common, held, rows, services};

/// Pickaxes: level 1 with bonuses, the same at step +7, level 20 for profession level 2.
pub const PICK: ItemId = ItemId(191_395_000);
const PICK_7: ItemId = ItemId(191_395_007);
/// The same at step +3 with no bonus of its own and a row of `GATHERING_TOOLBONUS` ([`PICK_3_BONUS`]), as the
/// tools that cannot be upgraded.
const PICK_3: ItemId = ItemId(191_395_003);
/// A synthetic row: the import of the table comes with `phase-4/gamedb` (K265 (1)).
const PICK_3_BONUS: ToolBonus = ToolBonus {
    speed_percent: 100,
    experience_percent: 50,
};
const HIGH_PICK: ItemId = ItemId(191_393_000);
pub const SHEARS: ItemId = ItemId(191_492_000);
pub const ORE: ItemId = ItemId(650_004_010);
const HERB: ItemId = ItemId(616_500_000);

const MINE: CraftSytemType = CraftSytemType::MineCraft;
const HERBS: CraftSytemType = CraftSytemType::Herbalism;
const MINE_LEVELS: &str = "/Game/Test/Career/Mining.Mining";
const HERB_LEVELS: &str = "/Game/Test/Career/Herbalism.Herbalism";

/// Where the nodes stand.
const QUARRY: Vec3 = Vec3::new(-90_000.0, 20_000.0, -300.0);

/// Two turns, two players; back after 900 s.
pub const COPPER: &str = "CopperMine1_C_1";
/// Eight turns of a quest item.
pub const MINT: &str = "Herbalism_Peppermint_C_1";
const FULL: &str = "FullMine_C_1";
const RICH: &str = "RichMine_C_1";
const POOR: &str = "PoorMine_C_1";
const MASTER: &str = "MasterMine_C_1";
const DEEP: &str = "DeepMine_C_1";
const HIGH: &str = "HighMine_C_1";
const BARREN: &str = "BarrenMine_C_1";
/// One turn, at a point of its own kind.
const WANDERER: &str = "WanderingMine_C_1";
const WANDERERS: i16 = 77;
const WANDERERS_POINT: Vec3 = Vec3::new(-90_000.0, 60_000.0, -300.0);
/// A tree of the New Year event.
const XMAS_TREE: &str = "XmasTree_C_1";
/// A node that also takes the bare hands.
pub const BRANCHES: &str = "Branches_C_1";

/// `EGiveItemType::ObjectDrop`.
pub const GIVE: i16 = 7;
/// 10 s of the entry, twice that without a premium, and 25 % speed of the tool.
pub const TURN_S: u64 = 16;

pub fn gathering_rows(
    mut builder: ContentBuilder,
    professions: &mut ProfessionRows,
) -> ContentBuilder {
    for (id, kind, countable, weight) in [
        (PICK, 150, 0, 1),
        (PICK_7, 150, 0, 1),
        (PICK_3, 150, 0, 1),
        (HIGH_PICK, 150, 0, 1),
        (SHEARS, 157, 0, 1),
        (ORE, 99, 1, 5),
        (HERB, 0, 1, 0),
    ] {
        builder = builder
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(ItemDef::from_item(crate::item(
                id, kind, countable, weight, 0,
            )));
    }
    for (kind, asset) in [(MINE, MINE_LEVELS), (HERBS, HERB_LEVELS)] {
        professions.kinds.push((kind, asset.to_owned()));
        for (level, minimum_experience, maximum_experience) in [(1, 0, 999), (2, 1_000, 9_999)] {
            let level = ProfessionLevel {
                level,
                minimum_experience,
                maximum_experience,
            };
            professions.levels.push((asset.to_owned(), level));
        }
    }
    let tool = |item, kind, level, least, speed_percent, experience_percent| GatheringTool {
        item,
        kind,
        level,
        player_levels: (1, 100),
        profession_levels: (least, 60),
        speed_percent,
        experience_percent,
    };
    let entry = |tool: Option<ItemId>, item: ItemId, flag| NodeTool {
        tool,
        experience: 100,
        turn_s: 10.0,
        drops: vec![
            NodeDrop {
                item: Some(item),
                flag
            };
            2
        ],
    };
    let plain = ItemFlag::ItemFlagNone;
    let mine = |name: &str| GatheringNode {
        object: 6_000,
        drop_zone: common::DORION,
        turns: 2,
        maximum_players: 2,
        respawn_s: 900.0,
        tools: vec![
            entry(Some(PICK), ORE, plain),
            entry(Some(HIGH_PICK), ORE, plain),
        ],
        ..GatheringNode::bare(name, MINE, QUARRY)
    };
    let bound = |least, most| Bounds { least, most };
    let nodes = [
        mine(COPPER),
        GatheringNode {
            object: 5_000,
            kind: HERBS,
            stance: PlayerResHpType::PlayerUserIsFarm2,
            turns: 8,
            tools: vec![entry(
                Some(SHEARS),
                HERB,
                ItemFlag::ItemFlagNotTrademerchant,
            )],
            ..mine(MINT)
        },
        GatheringNode {
            maximum_players: 0,
            ..mine(FULL)
        },
        GatheringNode {
            gear_score: bound(1_000_000, 0),
            ..mine(RICH)
        },
        GatheringNode {
            action_points: bound(1_000_000, 0),
            ..mine(POOR)
        },
        GatheringNode {
            grand_master_level: bound(3, 0),
            ..mine(MASTER)
        },
        GatheringNode {
            level: 2,
            ..mine(DEEP)
        },
        GatheringNode {
            tools: vec![entry(Some(HIGH_PICK), ORE, plain)],
            ..mine(HIGH)
        },
        GatheringNode {
            tools: Vec::new(),
            ..mine(BARREN)
        },
        GatheringNode {
            class: SEASONAL[0].to_owned(),
            ..mine(XMAS_TREE)
        },
        GatheringNode {
            spawn_type: WANDERERS,
            turns: 1,
            ..mine(WANDERER)
        },
        GatheringNode {
            tools: vec![entry(None, ORE, plain), entry(Some(PICK), ORE, plain)],
            ..mine(BRANCHES)
        },
    ];
    builder.gathering(GatheringRows {
        tools: vec![
            tool(PICK, MINE, 1, 1, 25, 10),
            tool(PICK_7, MINE, 1, 1, 100, 10),
            tool(PICK_3, MINE, 1, 1, 0, 0),
            tool(HIGH_PICK, MINE, 20, 2, 0, 0),
            tool(SHEARS, HERBS, 1, 1, 25, 10),
        ],
        nodes: nodes
            .map(|node| (common::DORION_LEVEL.to_owned(), node))
            .into(),
        points: vec![(
            common::DORION_LEVEL.to_owned(),
            GatheringPoint {
                location: WANDERERS_POINT,
                spawn_type: WANDERERS,
                capacity: 1,
            },
        )],
        rules: Vec::new(),
        drops: Vec::new(),
        tool_bonuses: vec![(PICK_3, PICK_3_BONUS)],
        quest_items: Vec::new(),
    })
}

/// The magic of the tests' foods: no row of the content, so no item and no levels to ask.
const FOOD_MAGIC: i32 = 30_900_180;

/// A food or scroll of a profession `kind` that adds `percent`, running for an hour, put on as its landing
/// would.
pub fn fed(s: &mut Services, kind: BuffType, percent: i32) {
    let unit = UnitRef::Player(s.h.viewer);
    let buff = Buff {
        magic: MagicId(FOOD_MAGIC + kind.0),
        kind,
        ends_at: s.h.clock.now() + Duration::from_secs(3_600),
        caster: unit,
        applied: AppliedAmounts {
            profession_percent: percent,
            ..AppliedAmounts::default()
        },
        debuff: false,
        speed_percent: 100,
    };
    s.h.instance
        .apply(&mut vec![Effect::ApplyBuff { to: unit, buff }]);
    assert!(s.player().unit.buffs.get(kind).is_some(), "{kind:?} runs");
}

/// The slots of a pickaxe (`CRAFTITEM_TYPE5`) and of shears (`CRAFTITEM_TYPE2`).
pub fn pick_slot() -> SlotRef {
    SlotRef::new(Container::Equipment, 28).unwrap()
}

fn shears_slot() -> SlotRef {
    SlotRef::new(Container::Equipment, 25).unwrap()
}

pub fn ask(name: &str) -> social::ServerPossesObjectParams {
    social::ServerPossesObjectParams {
        posses_object: Some(actor(name)),
    }
}

/// Enough for every turn of a test.
const TOOL_DURATION: i32 = 500;

/// A tool that lasts for the whole test.
fn lasting(serial: i64, item: ItemId) -> ItemInstance {
    ItemInstance {
        duration: TOOL_DURATION,
        ..held(serial, item, 1)
    }
}

/// A pickaxe and shears worn, 3 m from the nodes.
pub async fn at_the_quarry() -> Services {
    let mut s = services().await;
    s.set_items(&[
        (pick_slot(), lasting(1, PICK)),
        (shears_slot(), lasting(2, SHEARS)),
    ]);
    s.player_mut().unit.position = QUARRY + Vec3::new(300.0, 0.0, 0.0);
    s
}

/// The answers since `mark`.
pub fn codes(s: &Services, mark: usize) -> Vec<Code> {
    s.controller_calls::<social::ClientObjectEventLogMessageParams>(mark)
        .into_iter()
        // The engine does not send a zero parameter.
        .map(|call| call.err_type.unwrap_or(Code::SuccessPosses))
        .collect()
}

pub fn wait(s: &mut Services, seconds: u64) {
    s.h.clock.advance(Duration::from_secs(seconds));
    s.h.tick();
}

pub fn posture(s: &Services) -> PlayerResHpType {
    s.player().activity.posture
}

pub fn shown(s: &Services, node: &str) -> (MmoObjeStatus, u8) {
    let NodeShow { status, left } = s.h.instance.zone().unwrap().gathering_node(node).unwrap();
    (status, left)
}

pub fn pieces(s: &Services, item: ItemId) -> u32 {
    let items = s.items();
    let of = items.iter().filter(|(_, held)| held.item == item);
    of.map(|(_, held)| held.amount).sum()
}

fn experience(s: &Services, kind: CraftSytemType) -> i64 {
    s.player().professions.get(kind).unwrap().experience
}

// covers: rpc:SocialSystemComponent_C.Server_PossesObject rpc:SocialSystemComponent_C.Client_ObjectEventLogMessage
#[tokio::test]
async fn a_turn_takes_the_tools_time() {
    let mut s = at_the_quarry().await;
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitPosses, 2));
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    assert_eq!(codes(&s, mark), [Code::SuccessPosses]);
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsMining);
    wait(&mut s, TURN_S - 1);
    s.no_item_job();
    assert_eq!(shown(&s, COPPER).1, 2);
    wait(&mut s, 2);
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitPosses, 1));
    assert_eq!(pieces(&s, ORE), 0, "nothing before the commit");
    assert_eq!(experience(&s, MINE), 0, "nothing before the commit");
    let job = s.next_item_job();
    let given = rows(&job.record).0;
    // 1 to 3 pieces (K298 (2)), or twice that on the roll for the double.
    assert!(
        matches!(given[..], [(item, 1..=6, GIVE)] if item == ORE.0),
        "{given:?}"
    );
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(i64::from(pieces(&s, ORE)), i64::from(given[0].1));
    // 100 and the tool's 10 %, or twice that on the one roll in 10,001.
    let gained = experience(&s, MINE);
    assert!(gained == 110 || gained == 220, "{gained}");
    let told = s.controller_calls::<social::ClientCraftSytemXpParams>(mark);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].new_xp, Some(gained));
    // trunc(sqrt(800 ..= 1000 × 0.05)) = 6 or 7, on the tool of the profession alone.
    let worn = |at| TOOL_DURATION - s.item(at).unwrap().duration;
    assert!((6..=7).contains(&worn(pick_slot())));
    assert_eq!(worn(shears_slot()), 0);
    // It goes on by itself.
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsMining);
}

/// The step of the tool counts with its own bonus: 20 s / (1 + 100 %) = 10 s.
#[tokio::test]
async fn an_upgraded_tool_is_quicker() {
    let mut s = at_the_quarry().await;
    s.set_items(&[(pick_slot(), held(1, PICK_7, 1))]);
    s.social_rpc(&ask(COPPER));
    wait(&mut s, 9);
    s.no_item_job();
    wait(&mut s, 2);
    s.next_item_job();
}

// covers-skill: buff-183 buff-189 buff-206
/// The speed foods and scrolls join the speed percents: the tool's 25, a mining soup's 35 and a gathering
/// speed scroll's 40 make 100 %, 20 s / 2 = 10 s. A woodcutting soup does nothing for a pickaxe.
// covers-skill: buff-189 buff-206
#[tokio::test]
async fn the_speed_foods_shorten_a_turn() {
    let mut s = at_the_quarry().await;
    fed(&mut s, BuffType::WOODCUTTING_SPEED, 75);
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S - 1);
    s.no_item_job();
    wait(&mut s, 2);
    s.next_item_job();

    let mut s = at_the_quarry().await;
    fed(&mut s, BuffType::MINING_SPEED, 35);
    fed(&mut s, BuffType::GATHERING_SPEED, 40);
    s.social_rpc(&ask(COPPER));
    wait(&mut s, 9);
    s.no_item_job();
    wait(&mut s, 2);
    s.next_item_job();
}

// covers-skill: buff-188 buff-203
/// An experience food adds its percent of the entry's experience beside the tool's: 100 + 10 + 15. A
/// herbalism food does nothing for mining.
// covers-skill: buff-188
#[tokio::test]
async fn an_experience_food_raises_what_a_turn_teaches() {
    let mut s = at_the_quarry().await;
    fed(&mut s, BuffType::MINING_EXPERIENCE, 15);
    fed(&mut s, BuffType::HERBALISM_EXPERIENCE, 50);
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    // Or twice that on the one roll in 10,001.
    let gained = experience(&s, MINE);
    assert!(gained == 125 || gained == 250, "{gained}");
}

/// K401 (1): a tool without a bonus of its own gathers with its row of `GATHERING_TOOLBONUS`: 100 % speed,
/// 20 s / (1 + 100 %) = 10 s, and 50 % experience, 100 + 50.
#[tokio::test]
async fn a_tool_with_a_bonus_row_gathers_with_its_bonuses() {
    let mut s = at_the_quarry().await;
    s.set_items(&[(pick_slot(), lasting(1, PICK_3))]);
    s.social_rpc(&ask(COPPER));
    wait(&mut s, 9);
    s.no_item_job();
    wait(&mut s, 2);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    let gained = experience(&s, MINE);
    assert!(gained == 150 || gained == 300, "{gained}");
}

/// The premiums and the time of a turn: only Elite gathers as slowly as a player without one.
#[tokio::test]
async fn a_premium_halves_the_time_of_a_turn_unless_it_is_elite() {
    const ELITE: i16 = 1;
    const BATTLE: i16 = 5;
    for (kind, turn_s) in [(ELITE, TURN_S), (BATTLE, TURN_S / 2)] {
        let mut s = at_the_quarry().await;
        let own = premium(&s, kind);
        s.player_mut().premiums = own;
        s.social_rpc(&ask(COPPER));
        wait(&mut s, turn_s - 1);
        s.no_item_job();
        wait(&mut s, 2);
        s.next_item_job();
    }
}

#[tokio::test]
async fn the_node_is_gone_after_its_turns_and_returns() {
    let mut s = at_the_quarry().await;
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    for _ in 0..2 {
        wait(&mut s, TURN_S + 1);
        s.next_item_job().done.send(Ok(())).unwrap();
        s.h.tick();
    }
    assert_eq!(
        codes(&s, mark),
        [Code::SuccessPosses, Code::SuccessUnPosses]
    );
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitCrack, 0));
    wait(&mut s, 3);
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitCrack, 0));
    wait(&mut s, 1);
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitSpawn, 0));
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    assert_eq!(codes(&s, mark), [Code::ObjectHasBeenDestoreyed]);
    wait(&mut s, 890);
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitSpawn, 0));
    wait(&mut s, 10);
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitPosses, 2));
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    assert_eq!(codes(&s, mark), [Code::SuccessPosses]);
}

/// A node stands at a point of its kind, not where the level has it, and comes back somewhere else.
#[tokio::test]
async fn a_node_stands_at_a_point_and_comes_back_at_another_spot() {
    let place = |s: &Services| {
        let zone = s.h.instance.zone().unwrap();
        zone.gathering_node_place(WANDERER).unwrap()
    };
    let mut s = at_the_quarry().await;
    let first = place(&s);
    let off = first.truncate().distance(WANDERERS_POINT.truncate());
    assert!(off <= 1_000.0, "{off}");
    let mark = s.mark();
    s.social_rpc(&ask(WANDERER));
    assert_eq!(codes(&s, mark), [Code::PossesDistanceError]);
    s.player_mut().unit.position = first;
    let mark = s.mark();
    s.social_rpc(&ask(WANDERER));
    assert_eq!(codes(&s, mark), [Code::SuccessPosses]);
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(place(&s), first, "it is hidden where it stood");
    wait(&mut s, 901);
    assert_eq!(shown(&s, WANDERER), (MmoObjeStatus::WaitPosses, 1));
    let second = place(&s);
    assert_ne!(second, first);
    assert!(second.truncate().distance(WANDERERS_POINT.truncate()) <= 1_000.0);
}

/// A node of an event is hidden and refused until the event asks for it, and its end stops who gathers it.
#[tokio::test]
async fn a_seasonal_node_stands_only_while_its_event_asks_for_it() {
    let gone = (MmoObjeStatus::WaitSpawn, 0);
    let full = (MmoObjeStatus::WaitPosses, 2);
    let mut s = at_the_quarry().await;
    assert_eq!(shown(&s, XMAS_TREE), gone);
    let mark = s.mark();
    s.social_rpc(&ask(XMAS_TREE));
    assert_eq!(codes(&s, mark), [Code::ObjectHasBeenDestoreyed]);

    assert_eq!(s.h.instance.set_nodes_of_class(SEASONAL[0], true), 1);
    assert_eq!(s.h.instance.set_nodes_of_class(SEASONAL[0], true), 0);
    assert_eq!(shown(&s, XMAS_TREE), full);
    assert_eq!(shown(&s, COPPER), full, "the others do not care");
    let mark = s.mark();
    s.social_rpc(&ask(XMAS_TREE));
    assert_eq!(codes(&s, mark), [Code::SuccessPosses]);

    assert_eq!(s.h.instance.set_nodes_of_class(SEASONAL[0], false), 1);
    assert_eq!(shown(&s, XMAS_TREE), gone);
    let mark = s.mark();
    wait(&mut s, TURN_S + 1);
    assert_eq!(codes(&s, mark), [Code::ObjectHasBeenDestoreyed]);
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    s.no_item_job();
}

/// Two players reach the last turn in the same tick: one item, and the other is told that the node is gone.
#[tokio::test]
async fn two_players_on_the_last_turn_get_one_item() {
    let mut s = at_the_quarry().await;
    // One turn is used up first.
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    s.player_mut().unit.position.x += 100.0;
    s.h.tick();
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    s.player_mut().unit.position.x -= 100.0;
    assert_eq!(shown(&s, COPPER).1, 1);

    let (other, _) = s.h.subject(QUARRY);
    let player = s.h.instance.player_mut(other).unwrap();
    let pick = held(77, PICK, 1);
    player.inventory.place(pick_slot(), pick, false).unwrap();
    player.weight.maximum = 100;
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    let request = ServiceRpc::GatherObject(ask(COPPER));
    s.h.instance.service_request(other, request);
    let stance = |s: &Services| s.h.instance.player(other).unwrap().player.activity.posture;
    assert_eq!(stance(&s), PlayerResHpType::PlayerUserIsMining);
    wait(&mut s, TURN_S + 1);
    // The viewer asked first.
    let job = s.next_item_job();
    assert_eq!(rows(&job.record).0.len(), 1);
    s.no_item_job();
    assert_eq!(
        codes(&s, mark),
        [Code::SuccessPosses, Code::SuccessUnPosses]
    );
    assert_eq!(stance(&s), PlayerResHpType::PlayerUserStanding);
    assert!(
        s.h.instance
            .player(other)
            .unwrap()
            .player
            .pending_txns()
            .is_empty()
    );
    assert_eq!(shown(&s, COPPER).1, 0);
}

/// A node that lists one ordinary item gives it every turn, with the flag of the list (K298 (2); a quest item
/// comes by a chance instead, `gathering::yields`).
#[tokio::test]
async fn a_node_with_one_item_gives_it_every_turn() {
    let mut s = at_the_quarry().await;
    s.social_rpc(&ask(MINT));
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsFarm2);
    for turn in 1..=5 {
        wait(&mut s, TURN_S + 1);
        s.next_item_job().done.send(Ok(())).unwrap();
        s.h.tick();
        assert!(pieces(&s, HERB) >= turn, "turn {turn}");
    }
    let items = s.items();
    let (_, herb) = items.iter().find(|(_, held)| held.item == HERB).unwrap();
    assert_eq!(herb.flag, ItemFlag::ItemFlagNotTrademerchant);
}

/// Official guide F 17072: the gathering captcha after so many gathered materials (50; here the setting's 2), 60 s
/// to answer. Asked, it ends the gathering, and nothing is gathered while it waits.
// covers: rpc:MMOPlayerController_C.Client_ForceCaptchaReason
#[tokio::test]
async fn the_gathered_materials_bring_the_gathering_captcha() {
    use ro_protocol::enums::ECaptchaType;
    use ro_protocol::rpcs::mmo_player_controller_c as pc;
    let mut s = at_the_quarry().await;
    s.h.instance.set_gathering_captcha_every(2);
    let mark = s.mark();
    s.social_rpc(&ask(MINT));
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    s.h.tick();
    assert!(
        s.controller_calls::<pc::ClientForceCaptchaReasonParams>(mark)
            .is_empty(),
        "vacuum guard: not after one material"
    );
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsFarm2);
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    s.h.tick();
    let asked = s.controller_calls::<pc::ClientForceCaptchaReasonParams>(mark);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].data_type, Some(ECaptchaType::PossesNativeObjects));
    assert_eq!(
        posture(&s),
        PlayerResHpType::PlayerUserStanding,
        "the gathering ended"
    );
    let again = s.mark();
    s.social_rpc(&ask(MINT));
    assert_eq!(codes(&s, again), [Code::BusyOrDead]);
    s.no_item_job();
}

/// What is tried, the node, the worn pickaxe, a change of the player, and the answer.
type RefusalCase = (
    &'static str,
    &'static str,
    Option<ItemInstance>,
    fn(&mut Services),
    Code,
);

#[tokio::test]
async fn gathering_refuses_with_the_code_of_the_first_check_that_fails() {
    let same: fn(&mut Services) = |_| {};
    let pick = Some(held(1, PICK, 1));
    let broken = pick.map(|pick| ItemInstance {
        duration: 0,
        ..pick
    });
    let high = Some(held(1, HIGH_PICK, 1));
    let cases: Vec<RefusalCase> = vec![
        (
            "no such node",
            "Mine9",
            pick,
            same,
            Code::ObjectHasBeenDestoreyed,
        ),
        (
            "too far",
            COPPER,
            pick,
            |s| s.player_mut().unit.position.x += 1_701.0,
            Code::PossesDistanceError,
        ),
        ("full", FULL, pick, same, Code::PossesMaxUserCount),
        (
            "fishing",
            COPPER,
            pick,
            |s| s.player_mut().activity.posture = PlayerResHpType::PlayerUserIsFish,
            Code::AlreadyAnyObjectPosses,
        ),
        (
            "mounted",
            COPPER,
            pick,
            |s| s.player_mut().activity.mount_item = 7,
            Code::MountError,
        ),
        (
            "dead",
            COPPER,
            pick,
            |s| s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead,
            Code::BusyOrDead,
        ),
        ("gear score", RICH, pick, same, Code::GearScoreNotEnough),
        (
            "action points",
            POOR,
            pick,
            same,
            Code::ActionPointsNotEnough,
        ),
        (
            "grand master",
            MASTER,
            pick,
            same,
            Code::GrandMasterLevelNotEnough,
        ),
        ("node level", DEEP, pick, same, Code::ObjectLevelError),
        (
            "no tool",
            COPPER,
            None,
            same,
            Code::RequiredItemDataNotFound,
        ),
        // The shears are worn, and they are no pickaxe.
        (
            "broken",
            COPPER,
            broken,
            same,
            Code::RequiredItemDurationBurned,
        ),
        (
            "tool above the player",
            COPPER,
            high,
            same,
            Code::EquipLevelNotInRange,
        ),
        (
            "tool below the node",
            HIGH,
            pick,
            same,
            Code::EquipLevelNotInRange,
        ),
        ("no drop data", BARREN, pick, same, Code::InvalidDropData),
        ("bag full", COPPER, pick, fill_bag, Code::InventoryFull),
        ("too heavy", COPPER, pick, fill_weight, Code::WeightFull),
    ];
    assert_eq!(cases.len(), 17, "vacuum guard");
    for (what, node, pick, change, code) in cases {
        let mut s = at_the_quarry().await;
        let mut items = vec![(shears_slot(), held(2, SHEARS, 1))];
        items.extend(pick.map(|pick| (pick_slot(), pick)));
        s.set_items(&items);
        change(&mut s);
        let before = posture(&s);
        let mark = s.mark();
        s.social_rpc(&ask(node));
        assert_eq!(codes(&s, mark), [code], "{what}");
        assert_eq!(posture(&s), before, "{what}");
        let is_malformed = what == "no such node";
        assert_eq!(
            s.violations("malformed_packet"),
            f64::from(u8::from(is_malformed)),
            "{what}"
        );
        s.no_item_job();
    }
}

/// Every free inventory slot holds a pickaxe.
pub fn fill_bag(s: &mut Services) {
    let mut items = s.items();
    let free = (0..).map_while(|index| SlotRef::new(Container::Inventory, index));
    items.extend(
        (100..)
            .zip(free)
            .map(|(serial, at)| (at, held(serial, PICK, 1))),
    );
    s.set_items(&items);
    s.player_mut().weight.carried = 0;
    s.player_mut().weight.maximum = 1_000_000;
}

/// Room for four of the five an ore weighs.
pub fn fill_weight(s: &mut Services) {
    let weight = &mut s.player_mut().weight;
    weight.maximum = weight.carried + 4;
}

#[tokio::test]
async fn a_request_without_a_node_is_refused() {
    let mut s = at_the_quarry().await;
    let mark = s.mark();
    s.social_rpc(&social::ServerPossesObjectParams {
        posses_object: None,
    });
    assert_eq!(codes(&s, mark), [Code::ObjectHasBeenDestoreyed]);
    assert_eq!(s.violations("malformed_packet"), 1.0);
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
}

#[tokio::test]
async fn a_second_request_does_not_restart_the_turn() {
    let mut s = at_the_quarry().await;
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    wait(&mut s, 5);
    s.social_rpc(&ask(COPPER));
    assert_eq!(
        codes(&s, mark),
        [Code::SuccessPosses, Code::AlreadyAnyObjectPosses]
    );
    // The turn ends `TURN_S` after the first request, not after the second.
    wait(&mut s, TURN_S - 5 + 1);
    s.next_item_job();
}

/// A node that lists an entry without a tool takes the bare hands, also beside a broken tool.
#[tokio::test]
async fn bare_hands_work_where_the_node_allows_them() {
    let broken = ItemInstance {
        duration: 0,
        ..held(1, PICK, 1)
    };
    for worn in [None, Some(broken)] {
        let mut s = at_the_quarry().await;
        s.set_items(
            &worn
                .map(|pick| vec![(pick_slot(), pick)])
                .unwrap_or_default(),
        );
        let mark = s.mark();
        s.social_rpc(&ask(BRANCHES));
        assert_eq!(codes(&s, mark), [Code::SuccessPosses], "{worn:?}");
        // No tool, no bonus: 10 s, twice that without a premium.
        wait(&mut s, 19);
        s.no_item_job();
        wait(&mut s, 2);
        s.next_item_job();
    }
}

#[tokio::test]
async fn another_profession_waits_two_minutes() {
    let mut s = at_the_quarry().await;
    s.social_rpc(&ask(COPPER));
    s.player_mut().unit.position.x += 100.0;
    s.h.tick();
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    s.lines().await;
    let mark = s.mark();
    s.social_rpc(&ask(MINT));
    assert_eq!(codes(&s, mark), [], "the wait has a line of its own");
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains(" 120 sec ")),
        "{lines:?}"
    );
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    // The same profession does not wait.
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    assert_eq!(codes(&s, mark), [Code::SuccessPosses]);
    s.player_mut().unit.position.x -= 100.0;
    s.h.tick();
    wait(&mut s, 119);
    let mark = s.mark();
    s.social_rpc(&ask(MINT));
    assert_eq!(codes(&s, mark), []);
    wait(&mut s, 1);
    s.social_rpc(&ask(MINT));
    assert_eq!(codes(&s, mark), [Code::SuccessPosses]);
}

/// A teleport skill makes the player wait before it gathers; a town return, whose teleport is told the same
/// way, does not.
#[tokio::test]
async fn a_teleport_skill_makes_the_player_wait() {
    use ro_game::teleport::TeleportKind;
    for (kind, waits) in [(TeleportKind::Town, false), (TeleportKind::Skill, true)] {
        let mut s = at_the_quarry().await;
        let unit = UnitRef::Player(s.h.viewer);
        s.h.instance
            .apply(&mut vec![Effect::Teleported { unit, kind }]);
        s.lines().await;
        let mark = s.mark();
        s.social_rpc(&ask(COPPER));
        let started = codes(&s, mark) == [Code::SuccessPosses];
        assert_eq!(started, !waits, "{kind:?}");
        let lines = s.lines().await;
        let is_told = lines
            .iter()
            .any(|(text, done)| !done && text.starts_with("You used a teleport skill."));
        assert_eq!(is_told, waits, "{kind:?}: {lines:?}");
    }
}

/// A player that changed the channel a moment ago waits before it gathers (`0x1457CB380`); its join takes the
/// time of the change from the admission (`tick::players`), which the hook stands in for here.
#[tokio::test]
async fn a_channel_change_makes_the_player_wait() {
    let mut s = at_the_quarry().await;
    let now = s.h.clock.now();
    let viewer = s.h.viewer;
    assert!(s.h.instance.set_channel_change_at(viewer, Some(now)));
    s.lines().await;
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    assert_eq!(codes(&s, mark), [], "the wait has a line of its own");
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)]
            if text.starts_with("You changed the channel.") && text.contains(" 120 sec ")),
        "{lines:?}"
    );
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    wait(&mut s, 119);
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    assert_eq!(codes(&s, mark), [], "one second is left");
    wait(&mut s, 1);
    s.social_rpc(&ask(COPPER));
    assert_eq!(codes(&s, mark), [Code::SuccessPosses]);
}

/// A refused Exchange gives the turn back to the node, also the last one, and teaches nothing.
#[tokio::test]
async fn a_refused_exchange_gives_the_turn_back() {
    let mut s = at_the_quarry().await;
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    let learned = experience(&s, MINE);
    let held = pieces(&s, ORE);
    wait(&mut s, TURN_S + 1);
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitCrack, 0));
    let job = s.next_item_job();
    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    s.h.tick();
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitPosses, 1));
    assert_eq!((experience(&s, MINE), pieces(&s, ORE)), (learned, held));
}

/// A turn whose Exchange is refused gave nothing, so it does not wear the tool either; a committed turn does.
#[tokio::test]
async fn a_refused_turn_does_not_wear_the_tool() {
    let mut s = at_the_quarry().await;
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S + 1);
    assert_eq!(
        s.item(pick_slot()).unwrap().duration,
        TOOL_DURATION,
        "nothing before the answer"
    );
    let job = s.next_item_job();
    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    s.h.tick();
    assert_eq!(s.item(pick_slot()).unwrap().duration, TOOL_DURATION);
    // The turn given back is taken again, and this time committed.
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    let worn = TOOL_DURATION - s.item(pick_slot()).unwrap().duration;
    assert!((6..=7).contains(&worn), "{worn}");
}

/// The hook of the gathering tasks (`Instance::gathered`; Phase 7 raises `Effect::Gathered` there) runs once per
/// commit, never on a refusal or an unknown outcome. Its debug line is the proof that it ran.
#[tokio::test]
async fn a_gathered_item_raises_the_hook_once() {
    use crate::log_lines::LogLines;
    const HOOK: [&str; 2] = ["DEBUG", "item gathered"];
    for (answer, raised) in [
        (Ok(()), 1),
        (Err(ItemTxnFailure::Conflict), 0),
        (Err(ItemTxnFailure::OutcomeUnknown), 0),
    ] {
        let lines = LogLines::default();
        let guard = lines.install();
        let mut s = at_the_quarry().await;
        s.social_rpc(&ask(COPPER));
        wait(&mut s, TURN_S + 1);
        assert_eq!(lines.count(&HOOK), 0, "nothing before the answer");
        s.next_item_job().done.send(answer).unwrap();
        s.h.tick();
        s.h.tick();
        drop(guard);
        assert_eq!(lines.count(&HOOK), raised, "{answer:?}");
    }
}

/// Every refusal of a request and every end of a gathering leaves a debug line with its reason: on 17.0.1 a misread
/// index made gathering fail without any (controller note 2026-12-25).
#[tokio::test]
async fn a_refused_or_ended_gathering_leaves_a_debug_line() {
    use crate::log_lines::LogLines;
    const REFUSED: [&str; 3] = ["DEBUG", "gathering refused", "UnknownNode"];
    const ENDED: [&str; 3] = ["DEBUG", "gathering ended", "Ended"];
    let lines = LogLines::default();
    let guard = lines.install();
    let mut s = at_the_quarry().await;
    s.social_rpc(&social::ServerPossesObjectParams {
        posses_object: None,
    });
    assert_eq!(lines.count(&REFUSED), 1);
    s.social_rpc(&ask(COPPER));
    wait(&mut s, 2);
    // The player walks away from the node.
    s.player_mut().unit.position = QUARRY + Vec3::new(5_000.0, 0.0, 0.0);
    wait(&mut s, 1);
    drop(guard);
    assert_eq!(lines.count(&ENDED), 1);
}

/// The database may hold the item: the player goes, and the node keeps the turn taken.
#[tokio::test]
async fn an_unknown_outcome_gives_at_most_one() {
    let mut s = at_the_quarry().await;
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S + 1);
    let job = s.next_item_job();
    job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_none(), "disconnected");
    assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitPosses, 1));
    wait(&mut s, TURN_S + 1);
    s.no_item_job();
}
