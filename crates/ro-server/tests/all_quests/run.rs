//! The way of one quest: accept, do, turn in, be paid, relog, and be refused a second pay.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::Timestamp;
use ro_content::quest::{KillTarget, QuestTasks, RewardClass, RewardItem};
use ro_content::{CharacterClass, Content, CountKey, Nation, Quest};
use ro_db::{OwedPoints, QuestRow};
use ro_game::game_day::server_hour;
use ro_game::instance::InstanceInput;
use ro_game::item::Container;
use ro_game::party::{PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView};
use ro_game::player::Player;
use ro_game::quest::QuestRpc;
use ro_game::quest::progress::Victim;
use ro_game::quest::rules::{AcceptPlace, QuestSettings, can_accept, expires_at};
use ro_game::server_zone::ServerZone;
use ro_protocol::enums::EQuestAreaType;
use ro_script::ScriptDesk;
use ro_util::{CharacterId, Clock, ItemId, ZoneId};

use crate::content::{GIVER, RECEIVER};
use crate::player::{Stay, Who};

const DORION: ZoneId = ZoneId(7000);
/// 2026-12-04 12:00 UTC.
const START_MS: i64 = 1_796_385_600_000;
const HOUR_MS: i64 = 3_600_000;
/// A tick after so many kills gives the scripts new time.
const KILLS_PER_TICK: i32 = 16;
/// What the client sends when there is nothing to choose (all captured turn-ins).
const NO_CHOICE: i32 = -1;

/// What a character owns, as far as a quest can change it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wealth {
    items: BTreeMap<ItemId, u64>,
    gold: i64,
    /// Summed over the levels: how many levels one gain raises does not change it.
    experience: i64,
    battle_points: i64,
    monthly_battle_points: i64,
}

impl Wealth {
    fn of(player: &Player, content: &Content) -> Self {
        let mut items = BTreeMap::new();
        for (_, held) in player.inventory.iter(Container::Inventory) {
            *items.entry(held.item).or_default() += u64::from(held.amount);
        }
        let below: i64 = (1..player.level)
            .map(|level| content.levels.exp_for(level).unwrap().0)
            .sum();
        Self {
            items,
            gold: player.gold.0,
            experience: below + player.exp.0,
            battle_points: player.loyalty,
            monthly_battle_points: player.loyalty_monthly,
        }
    }
}

fn check(holds: bool, problem: impl FnOnce() -> String) -> Result<(), String> {
    if holds { Ok(()) } else { Err(problem()) }
}

/// The class of the runner: the one the first reward item is for, so that something is given.
fn family_for(quest: &Quest) -> CharacterClass {
    match quest.rewards.items.first().map(|reward| reward.class) {
        Some(RewardClass::Family(family)) => family,
        _ => CharacterClass::Warrior,
    }
}

/// The `RewardIndex` a player of `family` sends who takes the first reward that is for it, and what it gets.
fn rewards_for(quest: &Quest, family: CharacterClass) -> (i32, Vec<&RewardItem>) {
    let is_mine = |reward: &RewardItem| match reward.class {
        RewardClass::All => true,
        RewardClass::Family(wanted) => wanted == family,
        RewardClass::Exact(_) => false,
    };
    let rewards = &quest.rewards;
    if rewards.gives_all_items {
        let mine = rewards.items.iter().filter(|reward| is_mine(reward));
        return (NO_CHOICE, mine.collect());
    }
    match rewards.items.iter().position(is_mine) {
        Some(first) => (i32::try_from(first).unwrap(), vec![&rewards.items[first]]),
        None => (NO_CHOICE, Vec::new()),
    }
}

/// Where the kills of `quest` count: a zone it asks for, or one with an area of the kind it asks for.
fn zone_for(quest: &Quest, content: &Content) -> Result<ZoneId, String> {
    let conditions = &quest.conditions;
    if let Some(zone) = conditions.zones.first() {
        return Ok(*zone);
    }
    if conditions.area == EQuestAreaType::None {
        return Ok(DORION);
    }
    // A provisional zone (Phase 5 Task 5b, package 6) has a default level but is never served.
    let mut levels = content.zones.default_levels();
    let with_area = levels.find(|level| {
        let areas = content.quest_areas.areas_in(&level.level_path);
        !level.zone_id.is_provisional() && areas.iter().any(|area| area.kind == conditions.area)
    });
    with_area
        .map(|level| level.zone_id)
        .ok_or("no level has a quest area of its kind".to_owned())
}

/// The first full hour from [`START_MS`] on in which every kill task of `quest` counts.
fn start_for(quest: &Quest) -> Result<i64, String> {
    (0..24)
        .map(|hours| START_MS + hours * HOUR_MS)
        .find(|at| {
            let hour = server_hour(
                Timestamp::from_millisecond(*at).unwrap(),
                ServerZone::default(),
            );
            let mut tasks = quest.tasks.kill_tasks();
            tasks.all(|(_, task)| task.hours.is_none_or(|hours| hours.holds(hour)))
        })
        .ok_or("no hour of the day lies in the windows of all its tasks".to_owned())
}

/// The quest before it, finished two days ago.
fn finished_before(quest: &Quest) -> Result<Vec<QuestRow>, String> {
    let Some(previous) = quest.previous else {
        return Ok(Vec::new());
    };
    let hash = previous
        .hash
        .ok_or("the quest before it was never an asset")?;
    let at = Timestamp::from_millisecond(START_MS - 48 * HOUR_MS).unwrap();
    Ok(vec![QuestRow {
        quest: previous.quest,
        hash,
        completed: true,
        tasks: [0; ro_db::QUEST_COUNTERS],
        accepted_at: at,
        completed_at: Some(at),
        count: 1,
        repeatable_at: None,
        expires_at: None,
        owed: OwedPoints::default(),
    }])
}

fn is_accepted(player: &Player, quest: &Quest) -> bool {
    player.quests.get(quest.id).is_some()
}

fn has_completed(player: &Player, quest: &Quest) -> bool {
    player.quests.completed().any(|done| done.quest == quest.id)
}

fn accept(s: &mut Stay, quest: &Quest) {
    s.prepare(quest);
    let request = QuestRpc::Accept {
        quest: Some(Stay::asset(quest)),
        npc: Some(s.npc(GIVER)),
    };
    let id = s.id();
    s.instance.quest_request(id, request);
}

/// As the client does it: from afar when the quest allows that, otherwise at the NPC; a delivery always at
/// its receiver.
fn turn_in(s: &mut Stay, quest: &Quest, reward: i32) {
    s.prepare(quest);
    let npc = match (quest.ends_at_other_npc, quest.is_auto_complete) {
        (true, _) => Some(s.npc(RECEIVER)),
        (false, true) => None,
        (false, false) => Some(s.npc(GIVER)),
    };
    let request = QuestRpc::TurnIn {
        quest: Some(Stay::asset(quest)),
        reward,
        is_remote: npc.is_none(),
        npc,
    };
    let id = s.id();
    s.instance.quest_request(id, request);
}

/// A party of two, whose other member plays elsewhere: a quest of the wheel for a party counts only in one.
async fn join_a_party(s: &mut Stay) -> Result<(), String> {
    let me = PartyMember::of(s.player()).map_err(|e| e.to_string())?;
    let mut mate = me.clone();
    mate.character = CharacterId(me.character.0 + 1);
    mate.player_id += 1;
    "Mate".clone_into(&mut mate.name);
    let who = mate.character;
    let view = PartyView {
        id: PartyId(1),
        leader: me.character,
        members: vec![me, mate],
        version: 1,
    };
    let cause = PartyCause::Joined;
    let update = PartyUpdate::Changed { view, cause, who };
    s.input(InstanceInput::Party(PartyInput::Update(update)))
        .await;
    Ok(())
}

/// Kills the targets of every task in turn until the task is done: each kill counts one.
async fn do_kills(
    s: &mut Stay,
    quest: &Quest,
    zone: ZoneId,
    content: &Content,
) -> Result<(), String> {
    let kind = quest.conditions.area;
    if kind != EQuestAreaType::None {
        let level = content.zones.default_level(zone).unwrap();
        let areas = content.quest_areas.areas_in(&level.level_path);
        let area = areas.iter().find(|area| area.kind == kind).unwrap();
        s.player_mut().unit.position = area.a_point_inside().ok_or("an area without a piece")?;
    }
    if quest.is_party {
        join_a_party(s).await?;
    }
    for (index, task) in quest.tasks.kill_tasks() {
        let counted = |s: &Stay| {
            let accepted = s.player().quests.get(quest.id);
            accepted
                .map(|accepted| accepted.tasks[usize::from(index.0)])
                .ok_or("no longer accepted")
        };
        let mut targets = task.targets.iter().cycle();
        let mut before = counted(s)?;
        while before < task.kills {
            let target = targets.next().ok_or("a task without a target")?;
            let victim = match target {
                KillTarget::Monster(npc) => Victim::Monster(*npc),
                KillTarget::LunaskarPlayer => Victim::Player(Nation::Karus),
                KillTarget::ProteanPlayer => Victim::Player(Nation::Elmorad),
            };
            let id = s.id();
            s.instance.quest_kill(id, victim);
            let now = counted(s)?;
            check(now == before + 1, || {
                format!(
                    "a kill of {target:?} moved task {} from {before} to {now}",
                    index.0
                )
            })?;
            before = now;
            if before % KILLS_PER_TICK == 0 {
                s.tick().await;
            }
        }
        check(before == task.kills, || {
            format!("task {} counts {before} of {}", index.0, task.kills)
        })?;
    }
    s.settle().await;
    Ok(())
}

/// What the bag must hold at the turn-in.
fn to_bring(quest: &Quest) -> Vec<(ItemId, u32)> {
    let tasks = quest.tasks.bring_tasks().iter();
    tasks.map(|task| (task.item, task.amount)).collect()
}

/// `before`, once `quest` has taken and paid.
fn paid(before: Wealth, quest: &Quest, rewards: &[&RewardItem], has_premium: bool) -> Wealth {
    let mut after = before;
    for (item, amount) in to_bring(quest) {
        let left = after.items.entry(item).or_default();
        *left = left.saturating_sub(u64::from(amount));
    }
    for reward in rewards {
        *after.items.entry(reward.item).or_default() += u64::from(reward.amount);
    }
    after.items.retain(|_, amount| *amount > 0);
    // The row's own values: a premium chooses the second experience and raises nothing (captured).
    let given = &quest.rewards;
    let experience = match given.premium_experience {
        Some(with_premium) if has_premium => with_premium,
        _ => given.experience,
    };
    after.gold += given.gold.0;
    after.experience += experience.0;
    after.battle_points += given.battle_points;
    after.monthly_battle_points += given.battle_points;
    after
}

/// The whole way of `quest`.
pub async fn finish_once(
    content: &Arc<Content>,
    scripts: &ScriptDesk,
    quest: &Quest,
) -> Result<(), String> {
    let zone = zone_for(quest, content)?;
    let family = family_for(quest);
    // The accept of a delivery gives its item.
    let bag = if quest.ends_at_other_npc {
        Vec::new()
    } else {
        to_bring(quest)
    };
    let who = Who {
        nation: match quest.nation {
            Nation::Elmorad => Nation::Elmorad,
            _ => Nation::Karus,
        },
        family,
        quest,
        items: &bag,
        finished: &finished_before(quest)?,
        zone,
        start_ms: start_for(quest)?,
    };
    let mut s = Stay::new(content, scripts, &who).await?;

    // The instance's own lines of the accept: what it refused, for the message below.
    let lines = Lines::default();
    let guard = lines.install();
    accept(&mut s, quest);
    let taken = s.until(|player| is_accepted(player, quest)).await;
    drop(guard);
    check(taken, || {
        let player = s.player();
        // The rule's own answer, so that a refusal names its reason.
        let place = AcceptPlace { npc: GIVER, zone };
        let rule = can_accept(
            player,
            quest,
            &place,
            &content.quests,
            &QuestSettings::default(),
            Timestamp::from_millisecond(s.clock.unix_millis()).unwrap(),
        );
        format!(
            "not accepted (level {}, nation {:?}, class {:?}, a transaction waits: {}, finished: {}, the rules: {rule:?}; the instance: {})",
            player.level,
            player.nation,
            player.class,
            player.has_pending_txn(),
            player.quests.has_finished(quest),
            lines.quest_lines(),
        )
    })?;
    let (index, rewards) = rewards_for(quest, family);
    if matches!(quest.tasks, QuestTasks::Kill(_)) {
        // Before the work is done nothing is paid.
        s.prepare(quest);
        let untouched = Wealth::of(s.player(), content);
        turn_in(&mut s, quest, index);
        s.settle().await;
        let same = Wealth::of(s.player(), content) == untouched && is_accepted(s.player(), quest);
        check(same, || "turned in before the kills".to_owned())?;
        do_kills(&mut s, quest, zone, content).await?;
    }

    s.prepare(quest);
    let has_premium = s.player().premiums.active().is_some();
    let before = Wealth::of(s.player(), content);
    let before_pay = before.experience;
    let expected = paid(before, quest, &rewards, has_premium);
    turn_in(&mut s, quest, index);
    let done = |player: &Player| has_completed(player, quest) && !player.has_pending_txn();
    check(s.until(done).await, || "not turned in".to_owned())?;
    let got = Wealth::of(s.player(), content);
    let at_cap = i64::from(s.player().level) >= content.mechanics.count(CountKey::LevelCap);
    // What the cap takes off a gain was never recorded officially, so only there it is a bound.
    let is_paid = if at_cap {
        let range = before_pay..=expected.experience;
        range.contains(&got.experience)
            && Wealth {
                experience: expected.experience,
                ..got.clone()
            } == expected
    } else {
        got == expected
    };
    check(is_paid, || {
        format!("paid {got:?}, the data says {expected:?}")
    })?;
    check(!is_accepted(s.player(), quest), || {
        "finished and still accepted".to_owned()
    })?;

    s.leave().await?;
    let row = s.row(quest).ok_or("no row after the relog")?;
    let is_whole = row.completed && row.count == 1 && row.owed.is_empty();
    check(is_whole, || format!("stored {row:?}"))?;
    let hours = quest.repeat_hours.map(|hours| i64::from(hours) * HOUR_MS);
    let wait = match (row.completed_at, row.repeatable_at) {
        (Some(done), Some(again)) => Some(again.as_millisecond() - done.as_millisecond()),
        _ => None,
    };
    check(wait == hours, || format!("comes again after {wait:?} ms"))?;
    s.enter().await?;
    let after = Wealth::of(s.player(), content);
    check(after == got, || {
        format!("after the relog {after:?}, before {got:?}")
    })?;
    refused_a_second_time(&mut s, quest, index, &got, content).await?;
    let Some(hours) = quest.repeat_hours.filter(|_| !quest.is_repeatable) else {
        return Ok(());
    };
    // The wait is over while the character is away.
    s.leave().await?;
    s.clock
        .advance(Duration::from_secs(u64::from(hours) * 3_600));
    s.enter().await?;
    accept(&mut s, quest);
    let taken = s.until(|player| is_accepted(player, quest)).await;
    check(taken, || "does not come again after its hours".to_owned())
}

/// Turning in once more pays nothing, and it can be taken again at once only if the data says so.
async fn refused_a_second_time(
    s: &mut Stay,
    quest: &Quest,
    reward: i32,
    paid: &Wealth,
    content: &Content,
) -> Result<(), String> {
    turn_in(s, quest, reward);
    s.settle().await;
    // The experience is left out: `prepare` set the level back.
    let twice = Wealth::of(s.player(), content);
    let is_same = twice.items == paid.items
        && twice.gold == paid.gold
        && twice.battle_points == paid.battle_points;
    check(is_same, || format!("paid twice: {twice:?}"))?;
    let done = s.player().quests.completed().find(|q| q.quest == quest.id);
    check(done.is_some_and(|q| q.count == 1), || {
        "counted twice".to_owned()
    })?;
    accept(s, quest);
    s.settle().await;
    let again = is_accepted(s.player(), quest);
    check(again == quest.is_repeatable, || {
        format!("taken again at once: {again}")
    })
}

/// The one quest that asks for an item that does not exist: nobody offers it, whatever the operator switches
/// on, and a player who had it could not turn it in.
pub async fn cannot_be_finished(
    content: &Arc<Content>,
    scripts: &ScriptDesk,
    quest: &Quest,
) -> Result<(), String> {
    let mut items = to_bring(quest).into_iter();
    let is_missing = items.any(|(item, _)| content.items.get(item).is_none());
    check(is_missing, || {
        "all its items exist now: let it run like the others".to_owned()
    })?;
    let who = Who {
        nation: Nation::Karus,
        family: CharacterClass::Warrior,
        quest,
        items: &[],
        finished: &[],
        zone: DORION,
        start_ms: START_MS,
    };
    let mut s = Stay::new(content, scripts, &who).await?;
    accept(&mut s, quest);
    s.settle().await;
    check(!is_accepted(s.player(), quest), || {
        "it was accepted".to_owned()
    })?;
    let now = Timestamp::from_millisecond(START_MS).unwrap();
    let log = &mut s.player_mut().quests;
    log.accept(quest, now, expires_at(quest, now))
        .map_err(|refusal| format!("{refusal:?}"))?;
    let before = Wealth::of(s.player(), content);
    turn_in(&mut s, quest, NO_CHOICE);
    s.settle().await;
    let is_open = is_accepted(s.player(), quest) && !has_completed(s.player(), quest);
    let is_same = Wealth::of(s.player(), content) == before;
    check(is_open && is_same, || "it was turned in".to_owned())
}

/// The log lines of the instance while a [`Lines::install`] guard lives (the test runs its tasks on this thread).
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<u8>>>);

impl Lines {
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    /// The first four lines that name a quest, an NPC or a script (the script host's own report of a failed
    /// call names its file, line and reason), one line each.
    fn quest_lines(&self) -> String {
        let text = String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned();
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| {
                line.contains("quest")
                    || line.contains("npc")
                    || line.contains("NPC")
                    || line.contains("script")
            })
            .take(4)
            .collect();
        lines.join(" | ")
    }
}

impl std::io::Write for Lines {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
