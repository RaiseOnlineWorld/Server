//! Buildings, Warehouse, bonuses, Clan Premium and Clan Bank (Phase 6 Tasks 12b and 12c): the running
//! owner, an instance with one player, the writer and the memory repositories together. The buildings are the
//! test's own, small and cheap; that the official ones are loaded is `ro-content`'s test.

use super::whole::Whole;
use super::*;
use jiff::SignedDuration;
use ro_content::ClanCostVersion;
use ro_content::clan_building::{
    ClanBuildingPrice, ClanBuildingRows, ClanBuildingType, ClanEffect,
};
use ro_db::{ItemRepo, Place};
use ro_game::social::clan::{BankRules, PremiumRules, spawn_clan_sweep};
use ro_protocol::enums::EExternalBonusTypes;

const HALL: i32 = 1;
const LIBRARY: i32 = 2;
const TREASURY: i32 = 3;
const COURAGE: i32 = 10;
const WAREHOUSE: i32 = 13;

/// Building materials: the second only the Treasury asks for.
pub(super) const PLANK: ItemId = ItemId(650_001_120);
pub(super) const STONE: ItemId = ItemId(650_002_070);

const GOLD: i64 = 100;
const POINTS: i64 = 10;
const BUILD_S: i64 = 60;
const DAY_S: i64 = 86_400;
const STRENGTH: i32 = 100;

/// Level n costs n hundred gold, n times ten battle points and n planks, on Galantis twenty times the gold,
/// and takes a minute.
pub(super) fn buildings() -> ClanBuildingRows {
    let xp = ClanEffect::Bonus(EExternalBonusTypes::MonsterXp);
    let coins = ClanEffect::Bonus(EExternalBonusTypes::EarnedDropGold);
    let strength = ClanEffect::Bonus(EExternalBonusTypes::StrStat);
    let places = ClanEffect::Bonus(EExternalBonusTypes::ClanBuildingItemSlot);
    let mut rows = ClanBuildingRows {
        needs: vec![(HALL, 3, (LIBRARY, 2)), (HALL, 3, (TREASURY, 2))],
        ..ClanBuildingRows::default()
    };
    for (building, levels, effect, is_damaged) in [
        (HALL, 3, ClanEffect::MemberPlaces, false),
        (LIBRARY, 2, xp, true),
        (TREASURY, 2, coins, true),
        (COURAGE, 1, strength, true),
        (WAREHOUSE, 1, places, false),
    ] {
        let kind = ClanBuildingType {
            name_protean: format!("Building {building}"),
            name_lunaskar: format!("Building {building}"),
            maximum_level: levels,
        };
        rows.types.push((building, kind));
        for level in 1..=levels {
            for (version, times, seconds) in [
                (ClanCostVersion::Aarvad, 1, 60),
                // P9-423: the other list builds ten times as long.
                (ClanCostVersion::Galantis, 20, 600),
            ] {
                let mut materials = vec![(PLANK, level)];
                if building == TREASURY {
                    materials.push((STONE, 1));
                }
                let price = ClanBuildingPrice {
                    gold: GOLD * i64::from(level) * times,
                    battle_points: POINTS * i64::from(level),
                    blueprints: 0,
                    upgrade_seconds: seconds,
                    materials,
                    repair: if is_damaged {
                        vec![(PLANK, 1)]
                    } else {
                        Vec::new()
                    },
                };
                rows.prices.push((version, building, level, price));
            }
            // Enough strength to show in the attack of a level 1 warrior without a weapon.
            let each = if building == COURAGE { STRENGTH } else { 4 };
            rows.effects.push((building, level, effect, each * level));
            if building == HALL {
                let grade = 1 + level / 3;
                rows.effects
                    .push((building, level, ClanEffect::Grade, grade));
            }
        }
    }
    rows
}

fn planks(serial: i64, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), PLANK, amount, 0)
}

impl Whole {
    /// `by` opens the bank, or somebody else has it.
    pub(super) async fn at_bank(&mut self, by: CharacterId) {
        let answer = self.asks(by, ClanCommand::BankOpen).await;
        assert!(matches!(answer, Ok(ClanAnswer::Bank { .. })), "{answer:?}");
    }

    /// The leader plays and holds `items`, in the game and in the database.
    pub(super) async fn led(
        change: impl FnOnce(ClanRules) -> ClanRules,
        items: &[(u16, ItemInstance)],
    ) -> Self {
        let mut w = Self::with(change, |f| f.leader, items).await;
        let ops = items.iter().map(|(slot_number, item)| {
            let at = Place {
                container: 2,
                slot_number: i32::from(*slot_number),
            };
            let item = item.to_row().unwrap();
            ro_db::ItemOpRecord::Create { at, item }
        });
        let stock = ItemTxnRecord {
            ops: ops.collect(),
            ..side(w.f.leader)
        };
        w.f.characters.apply_txn(&stock).await.unwrap();
        let inside = Asker {
            character: w.f.leader,
            admission: ADMISSION,
        };
        assert!(w.f.handle.entered(inside));
        w.run().await;
        w
    }

    /// What `command` of `by` came to, with everything that follows from it.
    pub(super) async fn asks(
        &mut self,
        by: CharacterId,
        command: ClanCommand,
    ) -> Result<ClanAnswer, SocialRefusal> {
        let asked = self.f.ask(by, command);
        self.run().await;
        let answer = asked.await.unwrap();
        let stored = self.f.clans.read(self.f.clan).await.unwrap();
        let seen = self.f.look().await;
        // The time of a logout comes into the repository with the character's save, which these tests do not
        // write; the owner keeps it from `ClanCommand::Gone` at once.
        let without_logouts = |state: &ClanState| {
            let mut state = state.clone();
            for member in &mut state.members {
                member.logged_out_at = None;
            }
            state
        };
        assert_eq!(
            seen.as_deref().map(without_logouts),
            stored.as_ref().map(without_logouts),
            "memory and repository"
        );
        answer
    }

    async fn leads(&mut self, command: ClanCommand) -> Result<ClanAnswer, SocialRefusal> {
        self.asks(self.f.leader, command).await
    }

    pub(super) async fn done(&mut self, command: ClanCommand) {
        let what = format!("{command:?}");
        assert_eq!(self.leads(command).await, Ok(ClanAnswer::Done), "{what}");
    }

    pub(super) async fn refused(&mut self, command: ClanCommand) -> SocialRefusal {
        self.leads(command).await.unwrap_err()
    }

    /// The leader fills the clan's balances and its Warehouse.
    async fn fund(&mut self, planks: u32) {
        for (currency, amount) in [
            (ClanCurrency::Gold, 2_000),
            (ClanCurrency::BattlePoints, 400),
        ] {
            self.done(ClanCommand::Donate { currency, amount }).await;
        }
        self.done(material(PLANK, planks)).await;
    }

    pub(super) async fn clan(&self) -> Arc<ClanState> {
        self.f.look().await.unwrap()
    }

    /// Lets the server look for finished constructions once.
    async fn sweep(&mut self) {
        let sweep = spawn_clan_sweep(self.f.handle.clone(), Duration::from_secs(3_600));
        self.run().await;
        sweep.abort();
    }

    pub(super) async fn later(&mut self, seconds: i64) {
        let seconds = u64::try_from(seconds).unwrap();
        self.f.clock.advance(Duration::from_secs(seconds));
        self.sweep().await;
    }

    async fn build(&mut self, building: i32) {
        self.done(ClanCommand::Upgrade(building)).await;
        self.later(BUILD_S).await;
    }

    fn hero(&self) -> &ro_game::player::Player {
        let hero = self.stage.hero;
        &self.stage.instance.player(hero).unwrap().player
    }

    pub(super) fn held(&self, slot_number: u16) -> Option<ItemInstance> {
        self.hero().inventory.get(slot(slot_number)).copied()
    }
}

fn material(item: ItemId, count: u32) -> ClanCommand {
    ClanCommand::DonateMaterial { item, count }
}

/// P9-425: the members hear of a material donation and of the start of a construction (texts ours,
/// `guessed`).
#[tokio::test(start_paused = true)]
async fn the_members_hear_of_the_works_of_their_clan() {
    let mut w = Whole::led(|rules| rules, &[(0, planks(90, 9))]).await;
    w.fund(9).await;
    w.done(ClanCommand::Upgrade(HALL)).await;
    let members = [w.f.leader, w.f.member, w.f.scout];
    for line in [
        "A member donated materials to your clan.",
        "A building of your clan is being built.",
    ] {
        let mut told: Vec<_> = w
            .heard
            .iter()
            .filter(|(_, event)| *event == ClanEvent::Word(line))
            .map(|(to, _)| *to)
            .collect();
        told.sort();
        let mut all = members.to_vec();
        all.sort();
        assert_eq!(told, all, "{line}");
    }
}

/// `two_upgrades_pay_once`, `grade_follows_the_hall`: the second request finds the building busy, and the
/// level comes with its last second and not before.
#[tokio::test(start_paused = true)]
async fn an_upgrade_is_paid_once_and_finished_on_time() {
    let mut w = Whole::led(|rules| rules, &[(0, planks(90, 9))]).await;
    w.fund(9).await;
    let (first, second) = (
        w.f.ask(w.f.leader, ClanCommand::Upgrade(HALL)),
        w.f.ask(w.f.leader, ClanCommand::Upgrade(HALL)),
    );
    w.run().await;
    let answers = [first.await.unwrap(), second.await.unwrap()];
    assert_eq!(answers[0], Ok(ClanAnswer::Done));
    // One command of a character at a time; asked again it is the building that says no.
    assert_eq!(answers[1], Err(SocialRefusal::Busy));
    let busy = w.refused(ClanCommand::Upgrade(HALL)).await;
    assert_eq!(busy, SocialRefusal::BuildingBusy);
    let clan = w.clan().await;
    let balances = clan.clan.balances;
    assert_eq!((balances.gold, balances.battle_points), (1_900, 390));
    assert_eq!(clan.materials[0].amount, 8);
    w.later(BUILD_S - 1).await;
    let clan = w.clan().await;
    assert_eq!((clan.buildings[0].level, clan.clan.grade), (0, 0));
    w.later(1).await;
    let clan = w.clan().await;
    assert_eq!((clan.buildings[0].level, clan.clan.grade), (1, 1));
    assert_eq!(clan.buildings[0].upgrade_ends_at, None);
    let tag = w.hero().clan.clone().unwrap();
    assert_eq!(tag.grade, 1, "the members see the new grade");
}

/// `an_upgrade_survives_a_restart`: another owner starts from the repository after the end has passed.
#[tokio::test(start_paused = true)]
async fn a_construction_that_ended_while_the_server_was_down_is_finished_at_the_start() {
    let mut w = Whole::led(|rules| rules, &[(0, planks(90, 9))]).await;
    w.fund(9).await;
    w.done(ClanCommand::Upgrade(HALL)).await;
    w.f.handle.stop().await;
    w.f.clock.advance(Duration::from_secs(3_600));
    let (tx, _wire) = mpsc::unbounded_channel();
    let deps = ActorDeps {
        route: Arc::new(Wire(tx)),
        commits: w.f.commits.clone(),
        clock: w.f.clock.clone(),
        queue: number(8),
    };
    let rules = ClanRules::default();
    let clans = Clans::load(w.f.clans.clone(), Arc::new(content()), rules).await;
    let (handle, _task) = spawn(clans.unwrap(), deps);
    let sweep = spawn_clan_sweep(handle.clone(), Duration::from_secs(1));
    tokio::time::sleep(REPAIRED).await;
    let own = handle.ask(w.f.leader, ClanCommand::Own).await;
    let Ok(ClanAnswer::Clan(Some(clan))) = own else {
        panic!("no clan: {own:?}");
    };
    assert_eq!(clan.buildings[0].level, 1);
    handle.stop().await;
    tokio::time::sleep(REPAIRED).await;
    assert!(sweep.is_finished(), "it ends with the clans");
}

/// `a_member_without_the_right_is_refused`, `hall_needs_library_and_treasury` and what a clan lacks.
#[tokio::test(start_paused = true)]
async fn an_upgrade_needs_the_rank_the_buildings_and_the_price() {
    let mut w = Whole::led(|rules| rules, &[(0, planks(90, 20))]).await;
    let member = w.f.member;
    let by_member = w.asks(member, ClanCommand::Upgrade(HALL)).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
    let unknown = w.refused(ClanCommand::Upgrade(99)).await;
    assert_eq!(unknown, SocialRefusal::Invalid);
    let poor = w.refused(ClanCommand::Upgrade(HALL)).await;
    assert_eq!(poor, SocialRefusal::ClanTooPoor);
    w.fund(2).await;
    w.build(HALL).await;
    // One plank is left, the second level asks for two.
    let lacks = w.refused(ClanCommand::Upgrade(HALL)).await;
    assert_eq!(lacks, SocialRefusal::ClanLacksMaterials);
    w.done(material(PLANK, 10)).await;
    w.build(HALL).await;
    let needs = w.refused(ClanCommand::Upgrade(HALL)).await;
    assert_eq!(needs, SocialRefusal::NeedsBuilding);
    // Only the server ends a construction, and only when its time is over.
    let ends = ClanCommand::FinishUpgrade {
        clan: w.f.clan,
        building: HALL,
    };
    assert_eq!(w.refused(ends).await, SocialRefusal::Invalid);
    w.done(ClanCommand::SetAssistant {
        who: MemberRef::Id(member),
        on: true,
    })
    .await;
    let by_assistant = w.asks(member, ClanCommand::Upgrade(COURAGE)).await;
    assert_eq!(by_assistant, Ok(ClanAnswer::Done));
    w.later(BUILD_S).await;
    let complete = w.refused(ClanCommand::Upgrade(COURAGE)).await;
    assert_eq!(complete, SocialRefusal::BuildingComplete);
}

/// `building_bonus_reaches_online_members`: activated, gone at its last second, a day of waiting, three
/// times until the repair.
#[tokio::test(start_paused = true)]
async fn a_bonus_reaches_the_player_for_its_three_hours() {
    let mut w = Whole::led(|rules| rules, &[(0, planks(90, 9))]).await;
    w.fund(9).await;
    w.build(COURAGE).await;
    let strength = ClanCommand::ActivateBonus(EExternalBonusTypes::StrStat);
    assert_eq!(w.hero().clan_bonuses.strength, 0, "it is not on by itself");
    let without = w.hero().derived.total_hit;
    let other = ClanCommand::ActivateBonus(EExternalBonusTypes::MonsterXp);
    assert_eq!(w.refused(other).await, SocialRefusal::Invalid);
    for time in 1..=3 {
        w.done(strength.clone()).await;
        assert_eq!(w.hero().clan_bonuses.strength, STRENGTH, "time {time}");
        assert!(w.hero().derived.total_hit > without);
        let waits = w.refused(strength.clone()).await;
        let expected = if time < 3 {
            SocialRefusal::BonusWaits
        } else {
            SocialRefusal::NeedsRepair
        };
        assert_eq!(waits, expected);
        w.later(10_799).await;
        assert_eq!(w.hero().clan_bonuses.strength, STRENGTH, "its last second");
        w.later(1).await;
        assert_eq!(w.hero().clan_bonuses.strength, 0);
        assert_eq!(w.hero().derived.total_hit, without);
        w.later(DAY_S - 10_800).await;
    }
    assert_eq!(
        w.refused(strength.clone()).await,
        SocialRefusal::NeedsRepair
    );
    let before = w.clan().await.materials[0].amount;
    w.done(ClanCommand::Repair(COURAGE)).await;
    assert_eq!(w.clan().await.materials[0].amount, before - 1);
    let again = w.refused(ClanCommand::Repair(COURAGE)).await;
    assert_eq!(again, SocialRefusal::NotDamaged);
    w.done(strength).await;
    // It ends with the membership: the clan keeps its gold (K273 (4)), so the hero hands the lead on and leaves.
    let member = w.f.member;
    w.done(ClanCommand::SetLeader(MemberRef::Id(member))).await;
    w.done(ClanCommand::Leave).await;
    assert_eq!(w.hero().clan_bonuses.strength, 0);
}

/// RE-2.5 (K412; F 17332): only so many activated bonuses run at once, 3 (`guessed`, the upper of the official
/// "2 or 3"). With 3 running, a 4th is refused; once the first has ended, at its very second, the 4th runs. The
/// test's content gets two more buildings with a bonus to activate, and no building waits for the Main Hall.
#[tokio::test(start_paused = true)]
async fn a_fourth_bonus_waits_until_one_of_three_has_ended() {
    const DEXTERITY: i32 = 11;
    const MAGIC: i32 = 12;
    let mut rows = buildings();
    rows.needs.clear();
    for (building, kind) in [
        (DEXTERITY, EExternalBonusTypes::DexStat),
        (MAGIC, EExternalBonusTypes::MpStat),
    ] {
        rows.types.push((
            building,
            ClanBuildingType {
                name_protean: format!("Building {building}"),
                name_lunaskar: format!("Building {building}"),
                maximum_level: 1,
            },
        ));
        for version in [ClanCostVersion::Aarvad, ClanCostVersion::Galantis] {
            let price = ClanBuildingPrice {
                gold: GOLD,
                battle_points: POINTS,
                blueprints: 0,
                upgrade_seconds: i32::try_from(BUILD_S).expect("a minute fits"),
                materials: vec![(PLANK, 1)],
                repair: vec![(PLANK, 1)],
            };
            rows.prices.push((version, building, 1, price));
        }
        rows.effects.push((building, 1, ClanEffect::Bonus(kind), 4));
    }
    let mut w = Whole::led(|rules| rules, &[(0, planks(90, 9))]).await;
    assert_eq!(ClanRules::default().bonus_active_max, 3);
    w.f.content
        .replace(content_of(super::alliance::capes(), rows))
        .unwrap();
    w.fund(9).await;
    for building in [LIBRARY, COURAGE, DEXTERITY, MAGIC] {
        w.build(building).await;
    }
    let activate = |kind| ClanCommand::ActivateBonus(kind);
    w.done(activate(EExternalBonusTypes::MonsterXp)).await;
    w.later(60).await;
    w.done(activate(EExternalBonusTypes::StrStat)).await;
    w.done(activate(EExternalBonusTypes::DexStat)).await;
    let fourth = activate(EExternalBonusTypes::MpStat);
    assert_eq!(
        w.refused(fourth.clone()).await,
        SocialRefusal::ActiveBonusLimit
    );
    // The first runs 10,800 s from its activation, 60 s before the others: its last second still counts.
    w.later(10_800 - 60 - 1).await;
    assert_eq!(
        w.refused(fourth.clone()).await,
        SocialRefusal::ActiveBonusLimit
    );
    w.later(1).await;
    w.done(fourth).await;
    // Vacuum guard: the three that run now are the two of the second activation and the fourth.
    let now = jiff::Timestamp::from_millisecond(w.f.clock.unix_millis()).unwrap();
    let running: Vec<i32> = w
        .clan()
        .await
        .buildings
        .iter()
        .filter(|row| row.bonus_ends_at.is_some_and(|end| end > now))
        .map(|row| row.building_id)
        .collect();
    assert_eq!(running, [COURAGE, DEXTERITY, MAGIC]);
}

/// `a_donated_material_leaves_the_bag_once`, `a_full_warehouse_refuses_a_fifth_kind`,
/// `a_bound_material_is_refused`, `a_protected_material_is_refused`.
#[tokio::test(start_paused = true)]
async fn the_warehouse_takes_free_materials_while_it_has_a_place() {
    let bound = ItemInstance {
        flag: ItemFlag::ItemFlagBound,
        ..planks(91, 5)
    };
    let stones = ItemInstance::plain(ItemSerial(92), STONE, 5, 0);
    let items = [
        (0, bound),
        (1, planks(93, 2)),
        (2, planks(94, 2)),
        (3, stones),
        (4, potions(95, 2)),
    ];
    let one_kind = |rules| ClanRules {
        material_places: 1,
        ..rules
    };
    let mut w = Whole::led(one_kind, &items).await;
    let none = w.refused(material(PLANK, 0)).await;
    assert_eq!(none, SocialRefusal::Invalid);
    let potion = w.refused(material(POTION, 1)).await;
    assert_eq!(potion, SocialRefusal::NotAMaterial);
    let with_the_bound = w.refused(material(PLANK, 5)).await;
    assert_eq!(with_the_bound, SocialRefusal::Untradeable);
    w.done(material(PLANK, 3)).await;
    let bag = w.stage.state().1;
    assert_eq!(bag, [(0, 91, 5), (2, 94, 1), (3, 92, 5), (4, 95, 2)]);
    let full = w.refused(material(STONE, 1)).await;
    assert_eq!(full, SocialRefusal::WarehouseFull);
    w.done(material(PLANK, 1)).await;
    assert_eq!(w.clan().await.materials[0].amount, 4);
}

/// WP-2.9 (official, F 17974): a material given by mistake is never given back; the leader or an assistant can only
/// destroy it from the Warehouse, all its pieces, and the place is free again. A member cannot.
#[tokio::test(start_paused = true)]
async fn the_warehouse_destroys_a_material_with_all_its_pieces() {
    let items = [(0, planks(93, 5))];
    let mut w = Whole::led(|rules| rules, &items).await;
    w.done(material(PLANK, 3)).await;
    assert_eq!(w.clan().await.materials[0].amount, 3, "vacuum guard");
    let member = w.f.member;
    let by_member = w.asks(member, ClanCommand::DestroyMaterial(PLANK)).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
    // `asks` checks that memory and repository agree after each step.
    w.done(ClanCommand::DestroyMaterial(PLANK)).await;
    assert!(w.clan().await.materials.is_empty());
    let again = w.refused(ClanCommand::DestroyMaterial(PLANK)).await;
    assert_eq!(again, SocialRefusal::ClanLacksMaterials);
    // Nothing came back to the leader's bag: the two planks left there are those never given.
    assert_eq!(w.held(0).map(|item| item.amount), Some(2));
}

/// The whole stack `item`, wherever there is room.
pub(super) fn whole(item: ItemInstance) -> ClanCommand {
    ClanCommand::BankDeposit {
        item: Box::new(item),
        count: item.amount,
        slot: None,
    }
}

/// The sword 90 out of the first slot.
fn take_sword() -> ClanCommand {
    ClanCommand::BankWithdraw {
        slot: 0,
        serial: ItemSerial(90),
        count: 1,
        into: None,
    }
}

pub(super) fn open_bank(rules: ClanRules) -> ClanRules {
    ClanRules {
        bank: BankRules {
            grade: 0,
            slots: 1,
            ..rules.bank
        },
        premium: PremiumRules {
            cash: 0,
            ..rules.premium
        },
        ..rules
    }
}

/// `premium_bonus_reaches_every_member`, `a_second_purchase_extends`, `only_the_leader_buys`,
/// `too_little_clan_cash_is_refused`.
#[tokio::test(start_paused = true)]
async fn clan_premium_is_the_leaders_to_buy_and_everybodys_to_have() {
    let mut poor = Whole::led(|rules| rules, &[]).await;
    let reason = poor.refused(ClanCommand::BuyPremium).await;
    assert_eq!(reason, SocialRefusal::ClanTooPoor);
    let mut w = Whole::led(open_bank, &[]).await;
    let by_member = w.asks(w.f.member, ClanCommand::BuyPremium).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
    w.done(ClanCommand::BuyPremium).await;
    let bonuses = w.hero().clan_bonuses;
    let seen = (
        bonuses.experience_percent,
        bonuses.gold_percent,
        bonuses.battle_points,
    );
    assert_eq!(seen, (20, 5, 5));
    w.done(ClanCommand::BuyPremium).await;
    let ends = w.clan().await.clan.premium_ends_at.unwrap();
    assert_eq!(ends, at() + SignedDuration::from_hours(60 * 24));
    w.later(60 * DAY_S - 1).await;
    assert_eq!(w.hero().clan_bonuses.gold_percent, 5);
    w.later(1).await;
    assert_eq!(w.hero().clan_bonuses.gold_percent, 0);
}

/// A sword whose last save had 7 left and that was used since: the bank takes it with what the game knows,
/// and gives it back so. A sword that was used after the request is not taken.
#[tokio::test(start_paused = true)]
async fn a_partly_used_item_comes_out_of_the_clan_bank_as_used_as_it_went_in() {
    let fresh = ItemInstance::plain(ItemSerial(90), SWORD, 1, 7);
    let mut w = Whole::led(open_bank, &[(3, fresh)]).await;
    let deposit = |item: ItemInstance| whole(item);
    let closed = w.refused(ClanCommand::BankOpen).await;
    assert_eq!(closed, SocialRefusal::BankClosed);
    w.done(ClanCommand::BuyPremium).await;
    let unopened = w.refused(deposit(fresh)).await;
    assert_eq!(unopened, SocialRefusal::BankNotOpen);
    w.at_bank(w.f.leader).await;
    let used = ItemInstance {
        duration: 2,
        ..fresh
    };
    let hero = w.stage.hero;
    let bag = &mut w.stage.instance.player_mut(hero).unwrap().inventory;
    let mut worn = Inventory::new();
    worn.place(slot(3), used, false).unwrap();
    *bag = worn;
    assert_eq!(w.refused(deposit(fresh)).await, SocialRefusal::Busy);
    w.done(deposit(used)).await;
    assert_eq!(w.held(3), None);
    let bank = w.clan().await.bank.clone();
    assert_eq!((bank[0].serial, bank[0].duration), (90, 2), "not 7");
    let take = take_sword();
    let by_member = w.asks(w.f.member, take.clone()).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
    let end = w.refused(ClanCommand::Disband).await;
    assert_eq!(end, SocialRefusal::BankNotEmpty);
    // The premium ends: what lies there can still be taken (`an_ended_premium_keeps_the_items`).
    w.later(30 * DAY_S).await;
    w.at_bank(w.f.leader).await;
    w.done(take.clone()).await;
    assert_eq!(w.held(0), Some(used));
    let entry =
        w.f.characters
            .load_entry(w.f.leader)
            .await
            .unwrap()
            .unwrap();
    let stored: Vec<_> = entry.items.iter().map(|i| (i.serial, i.duration)).collect();
    assert_eq!(stored, [(90, 2)]);
    assert_eq!(w.refused(take).await, SocialRefusal::NoBankItem);
    assert_eq!(w.refused(deposit(used)).await, SocialRefusal::BankClosed);
}

/// `a_bound_item_cannot_be_deposited`, `a_protected_item_cannot_be_deposited`,
/// `a_timed_item_cannot_be_deposited`, and a bank of one slot.
#[tokio::test(start_paused = true)]
async fn the_clan_bank_takes_only_free_items_while_it_has_a_slot() {
    let plain = |serial| ItemInstance::plain(ItemSerial(serial), SWORD, 1, 7);
    let bound = ItemInstance {
        flag: ItemFlag::ItemFlagBound,
        ..plain(91)
    };
    let timed = ItemInstance {
        expires_at: Some(at() + SignedDuration::from_hours(1)),
        ..plain(92)
    };
    let test_shop = ItemInstance {
        is_test_shop_item: true,
        ..plain(93)
    };
    let items = [
        (0, bound),
        (1, timed),
        (2, test_shop),
        (3, plain(94)),
        (4, plain(95)),
    ];
    let mut w = Whole::led(open_bank, &items).await;
    w.done(ClanCommand::BuyPremium).await;
    w.at_bank(w.f.leader).await;
    let deposit = |item: ItemInstance| whole(item);
    for item in [bound, timed, test_shop] {
        let reason = w.refused(deposit(item)).await;
        assert_eq!(reason, SocialRefusal::Untradeable, "{item:?}");
    }
    w.done(deposit(plain(94))).await;
    let full = w.refused(deposit(plain(95))).await;
    assert_eq!(full, SocialRefusal::BankFull);
}

/// `unknown_outcome_of_a_deposit_leaves_one_item`, `unknown_outcome_of_a_withdrawal_leaves_one_item`:
/// whatever became of the commit, the sword is in one place, and the owner reads the clan again.
#[tokio::test(start_paused = true)]
async fn an_unknown_outcome_leaves_one_sword() {
    let sword = ItemInstance::plain(ItemSerial(90), SWORD, 1, 7);
    for withdraws in [false, true] {
        for is_written in [false, true] {
            let mut w = Whole::led(open_bank, &[(3, sword)]).await;
            w.done(ClanCommand::BuyPremium).await;
            w.at_bank(w.f.leader).await;
            let deposit = whole(sword);
            let command = if withdraws {
                w.done(deposit).await;
                take_sword()
            } else {
                deposit
            };
            if is_written {
                w.f.characters.inject_txn_fault(TxnFault::LoseAnswer);
            } else {
                w.f.commits.loses.store(true, Ordering::SeqCst);
            }
            let answer = w.leads(command).await;
            assert_eq!(answer, Err(SocialRefusal::OutcomeUnknown));
            let banked = w.clan().await.bank.len();
            let entry = w.f.characters.load_entry(w.f.leader).await.unwrap();
            let held = entry.unwrap().items.len();
            let what = format!("withdraws {withdraws}, written {is_written}");
            assert_eq!(banked + held, 1, "{what}");
            assert_eq!(banked == 1, withdraws != is_written, "{what}");
        }
    }
}

/// Phase 8 Task 22: a reload of the content reaches the owner of the clans. The first level is paid at the
/// price of the start, 100 gold; the second, after a reload that makes it 700, at 700 and not at 200.
#[tokio::test(start_paused = true)]
async fn an_upgrade_after_a_reload_costs_what_the_new_content_says() {
    let mut w = Whole::led(|rules| rules, &[(0, planks(90, 9))]).await;
    w.fund(9).await;
    w.build(HALL).await;
    let clan = w.clan().await;
    assert_eq!(
        (clan.buildings[0].level, clan.clan.balances.gold),
        (1, 1_900)
    );
    let mut rows = buildings();
    for (_, building, level, price) in &mut rows.prices {
        if (*building, *level) == (HALL, 2) {
            price.gold = 700;
        }
    }
    let edited = content_of(super::alliance::capes(), rows);
    w.f.content.replace(edited).unwrap();
    w.done(ClanCommand::Upgrade(HALL)).await;
    let balances = w.clan().await.clan.balances;
    assert_eq!((balances.gold, balances.battle_points), (1_200, 370));
}

/// The setting picks the other list; what was started before keeps its price.
#[tokio::test(start_paused = true)]
async fn galantis_asks_for_twenty_times_the_gold() {
    let galantis = |rules| ClanRules {
        cost_version: ClanCostVersion::Galantis,
        ..rules
    };
    let mut w = Whole::led(galantis, &[(0, planks(90, 9))]).await;
    w.fund(9).await;
    w.done(ClanCommand::Upgrade(HALL)).await;
    assert_eq!(w.clan().await.clan.balances.gold, 0);
}

/// `an_upgrade_racing_a_donation_counts_once`: both are asked for at once, and both count.
#[tokio::test(start_paused = true)]
async fn an_upgrade_beside_a_donation_of_material_counts_both() {
    let mut w = Whole::led(|rules| rules, &[(0, planks(90, 9))]).await;
    w.fund(3).await;
    w.done(ClanCommand::SetAssistant {
        who: MemberRef::Id(w.f.member),
        on: true,
    })
    .await;
    let given = w.f.ask(w.f.leader, material(PLANK, 2));
    let built = w.f.ask(w.f.member, ClanCommand::Upgrade(HALL));
    w.run().await;
    assert_eq!(given.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(built.await.unwrap(), Ok(ClanAnswer::Done));
    let clan = w.clan().await;
    assert_eq!(clan.materials[0].amount, 4);
    let stored = w.f.clans.read(w.f.clan).await.unwrap();
    assert_eq!(stored.as_ref(), Some(&*clan));
}

/// The clan shop: only the leader buys, the clan's Rise Cash pays, the Warehouse gets it.
#[tokio::test(start_paused = true)]
async fn blueprints_are_bought_into_the_warehouse() {
    let stones = |count| ClanCommand::BuyGoods { item: STONE, count };
    let mut poor = Whole::led(
        |rules| ClanRules {
            blueprint: STONE,
            ..rules
        },
        &[],
    )
    .await;
    let reason = poor.refused(stones(1)).await;
    assert_eq!(reason, SocialRefusal::ClanTooPoor);
    let free = |rules| ClanRules {
        blueprint: STONE,
        blueprint_cash: 0,
        material_places: 1,
        ..rules
    };
    let mut w = Whole::led(free, &[(3, planks(90, 5))]).await;
    let by_member = w.asks(w.f.member, stones(1)).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
    let none = w.refused(stones(0)).await;
    assert_eq!(none, SocialRefusal::Invalid);
    w.done(stones(2)).await;
    w.done(stones(3)).await;
    let clan = w.clan().await;
    let held: Vec<_> = clan
        .materials
        .iter()
        .map(|m| (m.item_id, m.amount))
        .collect();
    assert_eq!(held, [(STONE.0, 5)]);
    let full = w.refused(material(PLANK, 5)).await;
    assert_eq!(full, SocialRefusal::WarehouseFull);
}

const FIVE_MINUTES: ItemId = ItemId(607_020_000);

fn speed_ups(count: u32) -> ClanCommand {
    ClanCommand::BuyGoods {
        item: FIVE_MINUTES,
        count,
    }
}

fn hurry(building: i32) -> ClanCommand {
    ClanCommand::UseSpeedUp {
        building,
        item: FIVE_MINUTES,
    }
}

/// A clan with `cash` Rise Cash whose speed-ups may take off `percent` of a construction.
async fn hurried(percent: i64, cash: i64) -> Whole {
    let rules = |rules| ClanRules {
        speed_up_percent: percent,
        material_places: 1,
        ..rules
    };
    let mut w = Whole::led(rules, &[(0, planks(90, 9))]).await;
    w.fund(9).await;
    let entry = w.f.characters.load_entry(w.f.leader).await;
    let account = entry.unwrap().unwrap().row.account;
    w.f.accounts.set_cash(account, cash);
    w.done(ClanCommand::Donate {
        currency: ClanCurrency::Cash,
        amount: cash,
    })
    .await;
    w
}

/// `a_speed_up_finishes_what_is_left`: a construction of a minute with 40 seconds left ends at once, and only
/// the 40 seconds count.
#[tokio::test(start_paused = true)]
async fn a_speed_up_ends_a_construction_that_has_less_left() {
    let mut w = hurried(70, 100).await;
    // The one place of the Warehouse holds the planks: a speed-up takes none.
    w.done(speed_ups(2)).await;
    assert_eq!(w.clan().await.clan.balances.cash, 0);
    assert_eq!(w.refused(speed_ups(1)).await, SocialRefusal::ClanTooPoor);
    assert_eq!(w.refused(hurry(HALL)).await, SocialRefusal::NothingBuilt);
    w.done(ClanCommand::Upgrade(HALL)).await;
    let by_member = w.asks(w.f.member, hurry(HALL)).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
    assert_eq!(w.refused(hurry(LIBRARY)).await, SocialRefusal::NothingBuilt);
    let no_speed_up = ClanCommand::UseSpeedUp {
        building: HALL,
        item: PLANK,
    };
    assert_eq!(w.refused(no_speed_up).await, SocialRefusal::Invalid);
    // The whole minute would be more than 70 percent of it.
    assert_eq!(w.refused(hurry(HALL)).await, SocialRefusal::SpeedUpLimit);
    w.later(20).await;
    w.done(hurry(HALL)).await;
    let clan = w.clan().await;
    assert_eq!(clan.buildings[0].sped_up_seconds, 40);
    let pieces = clan.materials.iter().map(|m| (m.item_id, m.amount));
    let expected = [(FIVE_MINUTES.0, 1), (PLANK.0, 8)];
    assert_eq!(pieces.collect::<Vec<_>>(), expected);
    w.later(0).await;
    let hall = w.clan().await.buildings[0];
    assert_eq!(
        (hall.level, hall.upgrade_ends_at, hall.sped_up_seconds),
        (1, None, 0)
    );
}

/// P9-423: the limit of the speed-ups is the whole time the construction was started with, kept on its row; a
/// price list chosen later (the setting `ClanBuildingCostVersion`) does not move it.
#[tokio::test(start_paused = true)]
async fn the_speed_up_limit_keeps_the_time_the_construction_started_with() {
    let mut w = hurried(70, 100).await;
    w.done(speed_ups(2)).await;
    w.done(ClanCommand::Upgrade(HALL)).await;
    let hall = w.clan().await.buildings[0];
    assert_eq!(hall.upgrade_total_seconds, Some(60));
    w.f.handle.stop().await;
    let (tx, _wire) = mpsc::unbounded_channel();
    let deps = ActorDeps {
        route: Arc::new(Wire(tx)),
        commits: w.f.commits.clone(),
        clock: w.f.clock.clone(),
        queue: number(8),
    };
    // The other list: 600 seconds, whose 70 percent would let the whole minute pass.
    let rules = ClanRules {
        speed_up_percent: 70,
        material_places: 1,
        cost_version: ClanCostVersion::Galantis,
        ..ClanRules::default()
    };
    let clans = Clans::load(w.f.clans.clone(), Arc::new(content()), rules).await;
    let (handle, _task) = spawn(clans.unwrap(), deps);
    let asked = handle.ask(w.f.leader, hurry(HALL)).await;
    assert_eq!(asked, Err(SocialRefusal::SpeedUpLimit));
    handle.stop().await;
}

/// Without the piece nothing is shortened, and only the shop's goods are sold.
#[tokio::test(start_paused = true)]
async fn a_speed_up_has_to_be_there() {
    let mut w = hurried(100, 50).await;
    w.done(ClanCommand::Upgrade(HALL)).await;
    let without = w.refused(hurry(HALL)).await;
    assert_eq!(without, SocialRefusal::ClanLacksMaterials);
    let plank = ClanCommand::BuyGoods {
        item: PLANK,
        count: 1,
    };
    assert_eq!(w.refused(plank).await, SocialRefusal::Invalid);
    w.done(speed_ups(1)).await;
    w.done(hurry(HALL)).await;
    w.later(0).await;
    assert_eq!(w.clan().await.buildings[0].level, 1);
}

/// The leader gives the clan `cash` Rise Cash out of its account.
async fn donate_cash(w: &mut Whole, cash: i64) {
    let entry = w.f.characters.load_entry(w.f.leader).await;
    let account = entry.unwrap().unwrap().row.account;
    w.f.accounts.set_cash(account, cash);
    w.done(ClanCommand::Donate {
        currency: ClanCurrency::Cash,
        amount: cash,
    })
    .await;
}

/// K392 (official forum guide): a new name costs the clan's donated Rise Cash, no scroll, and shows 15 to 20 minutes
/// later (the delay is a setting, guessed). It is reserved at once: nobody else can take it meanwhile, and the clan
/// waits for one name at a time.
#[tokio::test(start_paused = true)]
async fn a_new_name_costs_the_clans_rise_cash_and_shows_later() {
    assert_eq!(ClanRules::default().rename_cash, 2_750);
    assert_eq!(
        ClanRules::default().rename_delay,
        SignedDuration::from_mins(15)
    );
    let rules = |rules| ClanRules {
        rename_cash: 30,
        rename_delay: SignedDuration::from_mins(15),
        ..rules
    };
    let mut w = Whole::led(rules, &[]).await;
    let rename = |name: &str| ClanCommand::Rename(name.to_owned());
    assert_eq!(w.refused(rename("Foxes")).await, SocialRefusal::ClanTooPoor);
    donate_cash(&mut w, 40).await;
    let by_member = w.asks(w.f.member, rename("Foxes")).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
    w.done(rename("Foxes")).await;
    let clan = w.clan().await;
    assert_eq!(clan.clan.name, "Wolves", "it does not show yet");
    assert_eq!(clan.clan.pending_name.as_deref(), Some("Foxes"));
    assert_eq!(clan.clan.balances.cash, 10);
    assert_eq!(w.refused(rename("Bears")).await, SocialRefusal::NameWaits);
    // A founder cannot take the waiting name.
    let founding = w.asks(
        w.f.stranger,
        ClanCommand::Create(ClanDraft {
            name: "FOXES".to_owned(),
            symbol: 1,
            recruitment: Recruitment::default(),
        }),
    );
    assert_eq!(founding.await, Err(SocialRefusal::NameTaken));
    w.later(14 * 60).await;
    assert_eq!(w.clan().await.clan.name, "Wolves", "the delay is not over");
    w.later(60).await;
    let clan = w.clan().await;
    assert_eq!(clan.clan.name, "Foxes");
    assert_eq!(clan.clan.pending_name, None);
    assert_eq!(clan.clan.pending_name_at, None);
    let told = w
        .heard
        .iter()
        .filter(|(_, event)| *event == ClanEvent::Renamed("Foxes".to_owned()))
        .count();
    assert_eq!(
        told,
        clan.members.len(),
        "every member hears the new name once"
    );
}

/// K391 (2): only the leader moves the clan, and only with the price in its donated Rise Cash, without an ally and
/// outside a castle war (guessed); a content whose races have no counterpart refuses it with that reason. Nothing
/// is written then.
#[tokio::test(start_paused = true)]
async fn the_clan_nation_change_is_judged_before_anything_is_written() {
    assert_eq!(
        ClanRules::default().nation_pause,
        SignedDuration::from_mins(10)
    );
    let rules = |rules| ClanRules {
        nation_cash: 30,
        ..rules
    };
    let mut w = Whole::led(rules, &[]).await;
    let by_member = w.asks(w.f.member, ClanCommand::ChangeNation).await;
    assert_eq!(by_member, Err(SocialRefusal::NotAllowed));
    assert_eq!(
        w.refused(ClanCommand::ChangeNation).await,
        SocialRefusal::ClanTooPoor
    );
    donate_cash(&mut w, 40).await;
    w.done(ClanCommand::CastleWar { running: true }).await;
    assert_eq!(
        w.refused(ClanCommand::ChangeNation).await,
        SocialRefusal::CastleWarRuns
    );
    w.done(ClanCommand::CastleWar { running: false }).await;
    // The test content has only Karus rows: nobody has a counterpart in Elmorad.
    assert_eq!(
        w.refused(ClanCommand::ChangeNation).await,
        SocialRefusal::NationNoCounterpart
    );
    let clan = w.clan().await;
    assert_eq!((clan.clan.nation, clan.clan.balances.cash), (1, 40));
}

/// PN 17.0.0 (observed): a clan with Clan Premium makes one nation change free, so the price is not asked; the
/// test content then refuses it for want of a counterpart, never for want of Rise Cash.
#[tokio::test(start_paused = true)]
async fn clan_premium_makes_one_nation_change_free() {
    let rules = |rules| ClanRules {
        nation_cash: 30,
        ..open_bank(rules)
    };
    let mut w = Whole::led(rules, &[]).await;
    assert_eq!(
        w.refused(ClanCommand::ChangeNation).await,
        SocialRefusal::ClanTooPoor
    );
    w.done(ClanCommand::BuyPremium).await;
    assert_eq!(
        w.refused(ClanCommand::ChangeNation).await,
        SocialRefusal::NationNoCounterpart
    );
}
