//! The clans in the simulation (P9-416; Phase 6 Tasks 10, 12, 12b and 12c): their owner runs on a runtime of the
//! sim's own with paused time, as the market's does (`sim/market.rs`); the payments it asks for enter the
//! instances as World delivers them, and the stub writes them in the character's order, as every other exchange,
//! into the same in-memory database, with the same faults. The changes no character pays for (a move inside the
//! Clan Bank, Clan Premium, a disband) the owner writes itself; a move can lose its answer
//! ([`ro_db::TxnFault::LoseAnswer`] queued before it).
//!
//! One clan of a leader and a member, whose Clan Bank opens at any grade (the bank's grade is set to 0 and Clan
//! Premium costs nothing, as `open_bank` of the social tests does); a third character founds a clan of its own
//! and disbands it again. Material donations need an item that a building asks for, and the sim's content has
//! no buildings: [`MATERIAL`] is the rules' blueprint, which the Warehouse takes as a material too. No sweep
//! runs: nothing here ends by time within a case (the sessions last an hour, the premium 30 days).
//!
//! **The clan's part of the invariant** ([`AntiDupeSim::check_clan`]): the items of the Clan Bank, its coins, the
//! Warehouse's materials, the gold balance and every member's donated total are exactly what the log rows say
//! went there and did not come back; every founding row is the price of a clan its founder founded; no serial
//! lies in the Clan Bank and in a bag; once everything is settled the owner's memory is the database.

use ro_db::clan::{ClanChange, ClanLogEvent, ClanRecord, ClanState, Founding, Recruitment};
use ro_db::{CLAN_BANK_CONTAINER, ClanRepo, MemClanRepo, MemMarketRepo, SocialRepoError};
use ro_game::social::actor::{ActorDeps, spawn};
use ro_game::social::clan::{BankRules, ClanRules, Clans, PremiumRules};
use ro_game::social::{
    Asker, ClanAnswer, ClanCommand, ClanHandle, PaymentOutcome, Route, SocialCommitted,
    SocialDelivery, SocialInput, SocialRefusal, SocialRepos, Ticket,
};
use ro_protocol::enums::ServerEconomyReason;
use ro_util::ClanId;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

use super::market::{item_answer, paused_runtime};
use super::*;

/// The leader of the clan, its member, and the character that founds clans of its own.
pub const LEADER: usize = 0;
pub const MEMBER: usize = 1;
pub const FOUNDER: usize = 2;
/// The material of the Warehouse: the rules' blueprint (module documentation).
pub const MATERIAL: ItemId = ORB;
/// The slots of the Clan Bank: few, so that it fills and stacks join.
pub const BANK_SLOTS: i32 = 8;
/// The gold of a new clan.
const CLAN_PRICE: i64 = 1_000;

/// What the clans saw, for the vacuum guards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClanStats {
    /// Committed deposits: a whole stack under its serial, a part under a new serial, pieces that joined a
    /// stack of the bank.
    pub deposited_whole: usize,
    pub deposited_part: usize,
    pub deposited_joined: usize,
    /// Committed withdrawals: a whole stack under its serial, a part.
    pub withdrawn_whole: usize,
    pub withdrawn_part: usize,
    /// Moves inside the bank that were carried out, and those whose answer was lost.
    pub moved: usize,
    pub moves_lost: usize,
    /// Committed coins into the bank and out of it.
    pub coins_in: usize,
    pub coins_out: usize,
    /// Committed donations of gold and of materials.
    pub donated_gold: usize,
    pub donated_material: usize,
    /// Committed foundings, and clans disbanded again.
    pub founded: usize,
    pub disbanded: usize,
    /// Commands refused by the owner's judgement or by the instance.
    pub refused: usize,
    /// Commands whose outcome was unknown, and of the payments those that the database holds.
    pub unknown: usize,
    pub unknown_written: usize,
    /// Commands refused while their clan was read again.
    pub while_frozen: usize,
    pub restarts: usize,
}

/// What the owner sends: to whom, under which admission.
type Delivered = (CharacterId, Option<AdmissionId>, SocialInput);

/// The way of the owner into the sim.
#[derive(Debug)]
struct ClanWire(mpsc::UnboundedSender<Delivered>);

impl Route for ClanWire {
    fn deliver(&self, to: CharacterId, admission: Option<AdmissionId>, input: SocialInput) {
        let _ = self.0.send((to, admission, input));
    }
}

type AskedClan = (ClanCommand, JoinHandle<Result<ClanAnswer, SocialRefusal>>);

/// The clans of the sim.
pub struct ClanSide {
    runtime: Runtime,
    repo: Arc<MemClanRepo>,
    /// The boxes the gold of a refund goes to; nobody is removed here, so they stay empty.
    refunds: Arc<MemMarketRepo>,
    handle: ClanHandle,
    wire: mpsc::UnboundedReceiver<Delivered>,
    asked: Vec<AskedClan>,
    /// The clan of [`LEADER`] and [`MEMBER`].
    clan: ClanId,
    /// Foundings asked for: no clan has a higher number than one more than these.
    foundings: usize,
    pub stats: ClanStats,
}

/// The rules of the sim (module documentation).
fn rules() -> ClanRules {
    let usual = ClanRules::default();
    ClanRules {
        create_cost: CLAN_PRICE,
        blueprint: MATERIAL,
        premium: PremiumRules {
            cash: 0,
            ..usual.premium
        },
        bank: BankRules {
            grade: 0,
            slots: BANK_SLOTS,
            session: jiff::SignedDuration::from_hours(1),
            ..usual.bank
        },
        ..usual
    }
}

/// The character side of a change `character` pays nothing for.
fn pays_nothing(character: CharacterId, at: jiff::Timestamp) -> ItemTxnRecord {
    ItemTxnRecord {
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        service: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: at,
        shop_order: None,
        skill_unlock: None,
        quest: None,
        recovery: None,
        broken_pool: None,
        sign_in: None,
        bingo: None,
        reward: None,
    }
}

/// The clan with the logouts left out: the repository reads them from the characters' saves, which the owner
/// does not hear of.
fn without_logouts(state: &ClanState) -> ClanState {
    let mut state = state.clone();
    for member in &mut state.members {
        member.logged_out_at = None;
    }
    state
}

fn clan_owner(
    runtime: &Runtime,
    sim: &AntiDupeSim,
    (repo, refunds): (&Arc<MemClanRepo>, &Arc<MemMarketRepo>),
    generation: u64,
) -> (ClanHandle, mpsc::UnboundedReceiver<Delivered>) {
    let (tx, wire) = mpsc::unbounded_channel();
    // Far from the ranges of the channels and of the market, a new one per restart.
    let first = 6_000_000_000 + 10_000_000 * i64::try_from(generation).unwrap();
    let deps = ActorDeps {
        route: Arc::new(ClanWire(tx)),
        commits: Arc::new(SocialRepos::new(repo.clone(), refunds.clone())),
        clock: sim.clock.clone(),
        queue: NonZeroUsize::new(64).unwrap(),
    };
    let clans = ready(Clans::load(repo.clone(), sim.content.clone(), rules()))
        .unwrap()
        .with_serials(Box::new(CountingSerials::starting_at(first)));
    let handle = runtime.block_on(async move { spawn(clans, deps).0 });
    (handle, wire)
}

impl AntiDupeSim {
    /// [`Self::new`] with the clans: characters [`LEADER`] and [`MEMBER`] are a clan whose Clan Bank is open (its
    /// premium bought through the owner), [`FOUNDER`] is in none. The clan's founding and the join are written
    /// directly, before the owner loads.
    pub fn with_clan(starts: &[Start]) -> Self {
        let mut sim = Self::new(1, starts);
        sim.attach_clan();
        sim
    }

    /// [`Self::with_market`] with the clan of [`Self::with_clan`] beside it (G-P8-73): the last character is the
    /// market's merchant, so it must not be [`LEADER`] or [`MEMBER`].
    pub fn with_market_and_clan(starts: &[Start], price: i64) -> Self {
        assert!(
            starts.len() > MEMBER + 1,
            "the merchant is neither the leader nor the member"
        );
        let mut sim = Self::with_market(starts, price);
        sim.attach_clan();
        sim
    }

    /// The clan of [`Self::with_clan`] in this sim.
    fn attach_clan(&mut self) {
        let sim = self;
        let refunds = Arc::new(MemMarketRepo::new(sim.repo.clone()));
        let repo = Arc::new(MemClanRepo::new(sim.repo.clone(), refunds.clone()));
        let at = jiff::Timestamp::from_millisecond(sim.clock.unix_millis()).unwrap();
        let leader = sim.chars[LEADER].id;
        let founding = ClanChange::Found(Founding {
            name: "Wolves".to_owned(),
            leader,
            type_flag: 0,
            grade: 0,
            symbol: 3,
            recruitment: Recruitment::default(),
        });
        let record = ClanRecord {
            character_side: Some(pays_nothing(leader, at)),
            ..ClanRecord::of(founding, at)
        };
        let clan = ready(repo.commit(&record)).unwrap().founded.unwrap();
        let join = ClanChange::Join {
            clan,
            character: sim.chars[MEMBER].id,
            member_limit: 30,
        };
        ready(repo.commit(&ClanRecord::of(join, at))).unwrap();
        let runtime = paused_runtime();
        let (handle, wire) = clan_owner(&runtime, sim, (&repo, &refunds), 0);
        sim.clan = Some(ClanSide {
            runtime,
            repo,
            refunds,
            handle,
            wire,
            asked: Vec::new(),
            clan,
            foundings: 0,
            stats: ClanStats::default(),
        });
        let premium = sim.ask_clan_now(LEADER, ClanCommand::BuyPremium);
        assert_eq!(premium, Ok(ClanAnswer::Done), "the premium of the clan");
        sim.run_clans();
        sim.check();
    }

    /// `who` asks the clans for `command`, as its instance does.
    pub fn ask_clan(&mut self, who: usize, command: ClanCommand) {
        let by = self.chars[who].id;
        let side = self.clan.as_mut().unwrap();
        if matches!(command, ClanCommand::Create(_)) {
            side.foundings += 1;
        }
        let handle = side.handle.clone();
        let asked = command.clone();
        let task = side
            .runtime
            .spawn(async move { handle.ask(by, asked).await });
        side.asked.push((command, task));
        self.run_clans();
    }

    /// What `command` of `who` comes to, waited for: only for a command that no payment holds up and while
    /// nothing of the clans waits.
    fn ask_clan_now(
        &mut self,
        who: usize,
        command: ClanCommand,
    ) -> Result<ClanAnswer, SocialRefusal> {
        let by = self.chars[who].id;
        let side = self.clan.as_mut().unwrap();
        let handle = side.handle.clone();
        side.runtime
            .block_on(async move { handle.ask(by, command).await })
    }

    /// The owner does everything it can, and what it sends reaches the channels.
    pub(super) fn run_clans(&mut self) {
        let Some(side) = &mut self.clan else {
            return;
        };
        // Paused time passes only once every task waits: longer than the clock that repairs.
        side.runtime
            .block_on(async { tokio::time::sleep(Duration::from_millis(1_100)).await });
        while let Ok((to, admission, input)) = side.wire.try_recv() {
            let place = self.chars.iter().find(|c| c.id == to).and_then(|c| {
                let At::In { channel, player } = c.at else {
                    return None;
                };
                let is_here = self.channels[channel].instance.player(player).is_some();
                (is_here && admission.is_none_or(|a| a == c.admission))
                    .then_some((channel, c.admission))
            });
            let Some((channel, admission)) = place else {
                input.absent();
                continue;
            };
            let to = Asker {
                character: to,
                admission,
            };
            let delivery = InstanceInput::Social(Box::new(SocialDelivery { to, input }));
            self.channels[channel].inbound.try_send(delivery).unwrap();
        }
        let (ended, waiting) = std::mem::take(&mut side.asked)
            .into_iter()
            .partition::<Vec<AskedClan>, _>(|(_, task)| task.is_finished());
        side.asked = waiting;
        for (command, task) in ended {
            let answer = side.runtime.block_on(task).unwrap();
            let stats = &mut side.stats;
            match (command, answer) {
                (ClanCommand::BankMove { .. }, Err(SocialRefusal::OutcomeUnknown)) => {
                    stats.unknown += 1;
                    stats.moves_lost += 1;
                }
                (_, Err(SocialRefusal::OutcomeUnknown)) => stats.unknown += 1,
                (_, Err(SocialRefusal::BeingChecked)) => stats.while_frozen += 1,
                (_, Err(_)) => stats.refused += 1,
                (ClanCommand::BankMove { .. }, Ok(_)) => stats.moved += 1,
                (ClanCommand::Disband, Ok(_)) => stats.disbanded += 1,
                (_, Ok(_)) => {}
            }
        }
    }

    /// Whether nothing of the clans waits: no command without its answer, no job of the stub unanswered.
    pub fn clan_is_quiet(&self) -> bool {
        !self.clan_is_busy() && self.stub.jobs.iter().all(|j| j.finished)
    }

    /// Whether a command has no answer yet.
    pub(super) fn clan_is_busy(&self) -> bool {
        self.clan.as_ref().is_some_and(|c| !c.asked.is_empty())
    }

    /// The Clan Bank of the clan as the database holds it, by slot.
    pub fn clan_bank(&self) -> Vec<CharacterItem> {
        let side = self.clan.as_ref().unwrap();
        let state = ready(side.repo.read(side.clan)).unwrap();
        state.map(|state| state.bank).unwrap_or_default()
    }

    /// What the clan of [`LEADER`] and [`MEMBER`] holds as the database holds it (G-P8-73): the stacks of its
    /// Clan Bank, the pieces of each material of its Warehouse, and its gold with the coins of the Clan Bank.
    /// `None` in a run without clans.
    pub(super) fn clan_holdings(&self) -> Option<(Vec<CharacterItem>, BTreeMap<ItemId, i64>, i64)> {
        let side = self.clan.as_ref()?;
        let state = ready(side.repo.read(side.clan)).unwrap()?;
        let materials = totals_of(
            state
                .materials
                .iter()
                .map(|m| (ItemId(m.item_id), m.amount)),
        );
        let balances = &state.clan.balances;
        let gold = balances.gold + balances.bank_gold;
        Some((state.bank, materials, gold))
    }

    /// Commits the clan's half of the payment of job `index`, whose fault is injected already, and tells both who
    /// wait.
    pub(super) fn commit_clan(
        &mut self,
        index: usize,
        step: u64,
        record: &ClanRecord,
        ticket: Ticket,
    ) {
        let character = self.stub.jobs[index].character;
        let before = self.db_state(character);
        let rows = self.repo.economy_log(character).len();
        let repo = Arc::clone(&self.clan.as_ref().unwrap().repo);
        let answer = ready(repo.commit(record));
        if self.account(index, &before, rows, answer.is_ok()) {
            self.note_clan(record);
            if matches!(answer, Err(SocialRepoError::OutcomeUnknown(_))) {
                self.clan.as_mut().unwrap().stats.unknown_written += 1;
            }
        }
        // The owner hears the writer at once, the instance when the fault lets it.
        match &answer {
            Ok(made) => ticket.end(PaymentOutcome::Committed(SocialCommitted::Clan(*made))),
            Err(SocialRepoError::OutcomeUnknown(_)) => {
                if index.is_multiple_of(2) {
                    ticket.end(PaymentOutcome::Unknown);
                } else {
                    // The writer died: the ticket says the same by itself.
                    drop(ticket);
                }
            }
            Err(error) => ticket.refuse(SocialRefusal::from(error)),
        }
        self.answer(index, item_answer(answer), step);
    }

    fn note_clan(&mut self, record: &ClanRecord) {
        let stats = &mut self.clan.as_mut().unwrap().stats;
        match &record.change {
            ClanChange::BankDeposit {
                source, item, held, ..
            } => {
                if *held > 0 {
                    stats.deposited_joined += 1;
                } else if item.serial == *source {
                    stats.deposited_whole += 1;
                } else {
                    stats.deposited_part += 1;
                }
            }
            ClanChange::BankWithdraw { item, held, .. } => {
                if item.amount == *held {
                    stats.withdrawn_whole += 1;
                } else {
                    stats.withdrawn_part += 1;
                }
            }
            ClanChange::BankCoins { delta, .. } => {
                if *delta > 0 {
                    stats.coins_in += 1;
                } else {
                    stats.coins_out += 1;
                }
            }
            ClanChange::Donate { .. } => stats.donated_gold += 1,
            ClanChange::DonateMaterial { .. } => stats.donated_material += 1,
            ClanChange::Found(_) => stats.founded += 1,
            other => panic!("no payment of the clan sim: {other:?}"),
        }
    }

    /// The process died: the owner starts again from what the database holds; the bank sessions, which only
    /// its memory knew, are gone.
    pub(super) fn restart_clans(&mut self) {
        let Some(mut side) = self.clan.take() else {
            return;
        };
        // The old tasks end with their runtime: a dead process writes nothing any more.
        side.runtime = paused_runtime();
        let (handle, wire) = clan_owner(
            &side.runtime,
            self,
            (&side.repo, &side.refunds),
            self.restarts,
        );
        side.handle = handle;
        side.wire = wire;
        side.asked.clear();
        side.stats.restarts += 1;
        self.clan = Some(side);
    }

    /// The numbers every clan of the sim can have.
    fn clan_numbers(side: &ClanSide) -> std::ops::RangeInclusive<i32> {
        1..=i32::try_from(side.foundings + 1).unwrap()
    }

    /// The clans' part of the invariant (module documentation); the serials that lie in the Clan Bank.
    pub(super) fn check_clan(&self) -> Vec<i64> {
        let Some(side) = &self.clan else {
            return Vec::new();
        };
        let state = ready(side.repo.read(side.clan))
            .unwrap()
            .expect("the clan lives");
        let mut places = BTreeSet::new();
        for item in &state.bank {
            assert_eq!(item.container, CLAN_BANK_CONTAINER.0, "{item:?}");
            assert!(
                (0..BANK_SLOTS).contains(&item.slot_number),
                "outside the bank: {item:?}"
            );
            assert!(
                places.insert(item.slot_number),
                "bank slot {} holds two stacks",
                item.slot_number
            );
            let limit = self
                .content
                .items
                .get(ItemId(item.item_id))
                .and_then(ro_content::ItemDef::stack_limit)
                .unwrap_or(1);
            assert!(
                item.amount > 0 && u32::try_from(item.amount).unwrap() <= limit,
                "{item:?}"
            );
        }
        // What went there and did not come back, by the rows of the log.
        let clan_kind = i16::from(u8::from(EconomyCounterpartKind::Clan));
        let code = |reason: ServerEconomyReason| i16::try_from(u16::from(reason)).unwrap();
        let deposit = code(ServerEconomyReason::ClanBankDeposit);
        let withdrawal = code(ServerEconomyReason::ClanBankWithdrawal);
        let material = code(ServerEconomyReason::ClanMaterialDonated);
        let gift = i16::from(u8::from(EGoldLossType::Clan));
        let ours = Some(i64::from(side.clan.0));
        let log = self.repo.all_economy_log();
        let with_clan = |id: Option<i64>| {
            log.iter()
                .filter(move |r| r.counterpart_kind == Some(clan_kind) && r.counterpart_id == id)
        };
        let banked = |reason: i16| reason == deposit || reason == withdrawal;
        let went = totals_of(
            with_clan(ours)
                .filter(|r| banked(r.reason))
                .filter_map(|r| Some((ItemId(r.item_id?), -i64::from(r.amount?)))),
        );
        let lies = totals_of(
            state
                .bank
                .iter()
                .map(|i| (ItemId(i.item_id), i64::from(i.amount))),
        );
        assert_eq!(
            lies, went,
            "the items of the Clan Bank are not those that went there"
        );
        let given = totals_of(
            with_clan(ours)
                .filter(|r| r.reason == material)
                .filter_map(|r| Some((ItemId(r.item_id?), -i64::from(r.amount?)))),
        );
        let stored = totals_of(
            state
                .materials
                .iter()
                .map(|m| (ItemId(m.item_id), m.amount)),
        );
        assert_eq!(
            stored, given,
            "the Warehouse holds other materials than were donated"
        );
        let coins: i64 = with_clan(ours)
            .filter(|r| banked(r.reason))
            .filter_map(|r| r.gold_delta)
            .sum();
        assert_eq!(
            state.clan.balances.bank_gold, -coins,
            "the coins of the Clan Bank are not what went there"
        );
        let donated = |who: Option<CharacterId>| -> i64 {
            with_clan(ours)
                .filter(|r| r.reason == gift && who.is_none_or(|who| r.character == who))
                .filter_map(|r| r.gold_delta)
                .sum()
        };
        assert_eq!(
            state.clan.balances.gold,
            -donated(None),
            "the gold of the clan is not what was donated"
        );
        for member in &state.members {
            assert_eq!(
                member.donated.gold,
                -donated(Some(member.character)),
                "the donated total of {:?}",
                member.character
            );
        }
        let balances = &state.clan.balances;
        assert_eq!(
            (
                balances.battle_points,
                balances.cash,
                balances.action_points
            ),
            (0, 0, 0),
            "nobody gave points or Rise Cash"
        );
        // Every founding row is the price of one clan its founder founded.
        let paid: Vec<i64> = with_clan(None)
            .filter(|r| r.reason == gift)
            .filter_map(|r| r.gold_delta)
            .collect();
        assert!(
            paid.iter().all(|gold| *gold == -CLAN_PRICE),
            "a founding paid another price: {paid:?}"
        );
        let founder = self.chars[FOUNDER].id;
        let founded: usize = Self::clan_numbers(side)
            .map(|id| {
                let diary = ready(side.repo.log(ClanId(id), None, i64::MAX)).unwrap();
                diary
                    .iter()
                    .filter(|row| row.event == ClanLogEvent::Founded)
                    .filter(|row| row.character == Some(founder))
                    .count()
            })
            .sum();
        assert_eq!(paid.len(), founded, "foundings and their prices");
        state.bank.iter().map(|item| item.serial).collect()
    }

    /// Everything is settled: what the owner knows of every clan is what the database holds.
    pub(super) fn check_clan_quiet(&mut self) {
        let Some(side) = &self.clan else {
            return;
        };
        let (repo, numbers) = (Arc::clone(&side.repo), Self::clan_numbers(side));
        for id in numbers {
            let seen = match self.ask_clan_now(LEADER, ClanCommand::Look(ClanId(id))) {
                Ok(ClanAnswer::Clan(clan)) => clan,
                other => panic!("no look at clan {id}: {other:?}"),
            };
            let stored = ready(repo.read(ClanId(id))).unwrap();
            assert_eq!(
                seen.as_deref().map(without_logouts),
                stored.as_ref().map(without_logouts),
                "clan {id}: memory and repository"
            );
        }
    }
}
