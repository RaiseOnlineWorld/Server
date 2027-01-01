//! The clans of the server (Phase 6 Tasks 10 to 12): their owner in `ro-game`, the clan sockets of
//! `ro-social`, and what of World and of the characters stands between them ([`ClanDesk`]).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use futures::future::BoxFuture;
use jiff::Timestamp;
use ro_db::clan::{
    Balances, ClanAuthority, ClanCurrency, ClanLogEvent, ClanLogRow, ClanMemberRow, ClanRepo,
    ClanState, Recruitment,
};
use ro_db::{CharacterRepo, CharacterRow, DbError};
use ro_game::moderation::punishment::Forbidden;
use ro_game::social::clan::premium::has_premium;
use ro_game::social::clan::{ClanDraft, ClanNews, ClanQuery, MemberRef, Newcomer, NewsKind};
use ro_game::social::{ClanAnswer, ClanCommand, ClanHandle, SocialInput, SocialRefusal};
use ro_game::world::WorldHandle;
use ro_protocol::enums::EExternalBonusTypes;
use ro_social::{
    ApplicationView, BankHeader, BankLog, BankLogRow, BankMove, CapeShelf, ClanAct, ClanAmounts,
    ClanMemberView, ClanMoney, ClanRole, ClanSearch, ClanService, ClanSockets, ClanView, ClanYard,
};
use ro_util::{CharacterId, ClanId, ItemId};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

use crate::clan_yard::{BLUEPRINT_GOOD, CLAN_PREMIUM_GOOD, ClanLook, speed_up_good};
use crate::logging::subsystem;
use crate::moderation::is_refused;

/// How many entries of its diary a clan sees (ours).
const DIARY_ROWS: i64 = 100;
/// How many moves the Clan Bank log window is sent (ours; the window's own limit is not read).
const BANK_LOG_ROWS: usize = 100;
/// How many pages of the diary are read for them at the most (ours): the diary holds every event of the clan.
const BANK_LOG_PAGES: usize = 10;

/// The clans as the clan sockets need them.
#[derive(Debug)]
pub struct ClanDesk<R, C> {
    clans: ClanHandle,
    /// For the diary, which no memory holds.
    diaries: Arc<C>,
    world: WorldHandle,
    characters: Arc<R>,
    look: ClanLook,
}

impl<R, C> Clone for ClanDesk<R, C> {
    fn clone(&self) -> Self {
        Self {
            clans: self.clans.clone(),
            diaries: Arc::clone(&self.diaries),
            world: self.world.clone(),
            characters: Arc::clone(&self.characters),
            look: self.look.clone(),
        }
    }
}

impl<R: CharacterRepo + 'static, C: ClanRepo + 'static> ClanDesk<R, C> {
    /// The desk of `clans`, whose diaries `diaries` reads.
    pub fn new(
        clans: ClanHandle,
        diaries: Arc<C>,
        world: WorldHandle,
        characters: Arc<R>,
        look: ClanLook,
    ) -> Self {
        Self {
            clans,
            diaries,
            world,
            characters,
            look,
        }
    }

    async fn own(&self, character: CharacterId) -> Option<ClanView> {
        let state = self.state(character, ClanCommand::Own).await?;
        Some(view(&state, &self.look, &self.online().await))
    }

    /// The clan `command` of `character` asks for.
    async fn state(&self, character: CharacterId, command: ClanCommand) -> Option<Arc<ClanState>> {
        match self.clans.ask(character, command).await {
            Ok(ClanAnswer::Clan(state)) => state,
            _ => None,
        }
    }

    async fn online(&self) -> HashSet<CharacterId> {
        match self.world.players().await {
            Ok(players) => players.iter().map(|player| player.character).collect(),
            Err(error) => {
                tracing::warn!(target: subsystem::SOCIAL, %error, "who plays is not known");
                HashSet::new()
            }
        }
    }

    async fn waiting(&self, by: CharacterId) -> Vec<ApplicationView> {
        let command = ClanCommand::Applications;
        let Ok(ClanAnswer::Applications(open)) = self.clans.ask(by, command).await else {
            return Vec::new();
        };
        let online = self.online().await;
        let mut rows = Vec::with_capacity(open.len());
        for entry in open {
            // The owner knows who asked since the server started; the others are read.
            let who = match entry.who {
                Some(who) => Some(who),
                None => self.character(entry.character).await.ok().map(newcomer),
            };
            if let Some(who) = who {
                rows.push(ApplicationView {
                    character: who.character.0,
                    name: who.name,
                    class: who.class,
                    level: who.level,
                    battle_points: who.battle_points,
                    battle_points_monthly: who.battle_points_monthly,
                    is_online: online.contains(&who.character),
                    at: entry.at.to_string(),
                });
            }
        }
        rows
    }

    async fn read_diary(&self, by: CharacterId) -> Vec<(String, String)> {
        let Some(state) = self.state(by, ClanCommand::Own).await else {
            return Vec::new();
        };
        match self.diaries.log(state.clan.id, None, DIARY_ROWS).await {
            Ok(rows) => rows
                .iter()
                .map(|row| (diary_line(row, &state), row.happened_at.to_string()))
                .collect(),
            Err(error) => {
                tracing::warn!(target: subsystem::SOCIAL, %error, "diary of a clan not read");
                Vec::new()
            }
        }
    }

    /// The Clan Bank log window's moves of the clan of `by` (P11-034): the newest moves of `filter`, read from the
    /// diary (`ItemDeposited`, `ItemWithdrawn`, `CoinsDeposited`, `CoinsWithdrawn`). Every member sees it (`guessed`:
    /// who may open the window is not read).
    async fn read_bank_log(&self, by: CharacterId, filter: Option<BankMove>) -> Option<BankLog> {
        let state = self.state(by, ClanCommand::Own).await?;
        let clan = state.clan.id;
        let diaries: &C = &self.diaries;
        let moves =
            bank_log_moves(filter, move |before| diaries.log(clan, before, DIARY_ROWS)).await?;
        let mut names: HashMap<CharacterId, String> = state
            .members
            .iter()
            .map(|member| (member.character, member.name.clone()))
            .collect();
        let mut who = Vec::with_capacity(moves.len());
        for row in &moves {
            let name = match row.character {
                Some(id) => match names.get(&id) {
                    Some(name) => name.clone(),
                    // A former member: its name is read once.
                    None => {
                        let name = self.character(id).await.map(|r| r.name).unwrap_or_default();
                        names.insert(id, name.clone());
                        name
                    }
                },
                None => String::new(),
            };
            who.push(name);
        }
        let content = self.look.content.snapshot();
        let item_name = |item: i32| {
            let def = content.items.get(ItemId(item));
            def.map(|def| def.item.name.clone()).unwrap_or_default()
        };
        let rows = moves
            .iter()
            .zip(who)
            .filter_map(|(row, name)| bank_row(row, name, item_name))
            .collect();
        Some(BankLog { rows })
    }

    /// The Clan Bank log window's header of the clan of `by` (social-desks-2): the coins and the Clan Premium, from
    /// the clan's state in memory alone; no diary and no character is read (K171). Every member sees it, as the moves.
    async fn read_bank_header(&self, by: CharacterId) -> Option<BankHeader> {
        let state = self.state(by, ClanCommand::Own).await?;
        let at = Timestamp::from_millisecond(self.look.clock.unix_millis())
            .unwrap_or(Timestamp::UNIX_EPOCH);
        Some(BankHeader {
            coins: state.clan.balances.bank_gold,
            is_premium: has_premium(&state, at),
        })
    }

    /// The command `act` comes to. What the client does not say truthfully, an applicant's level for one, is
    /// read from the character.
    async fn command(&self, by: CharacterId, act: ClanAct) -> Result<ClanCommand, SocialRefusal> {
        let member = |id: i64| MemberRef::Id(CharacterId(id));
        Ok(match act {
            ClanAct::Create(form) => {
                // The founder must be a character the server knows; no level is asked (K401 (2)).
                self.character(by).await?;
                ClanCommand::Create(ClanDraft {
                    name: form.name,
                    symbol: form.symbol,
                    recruitment: Recruitment {
                        description: form.description,
                        application_type: form.application_type,
                        minimum_level: form.minimum_level,
                        minimum_points: form.minimum_points,
                    },
                })
            }
            ClanAct::Join(clan) => ClanCommand::Apply {
                clan: clan_id(clan)?,
                applicant: Box::new(newcomer(self.character(by).await?)),
            },
            ClanAct::CancelApplication(clan) => ClanCommand::CancelApplication(clan_id(clan)?),
            ClanAct::AnswerApplication { character, accept } => ClanCommand::AnswerApplication {
                who: CharacterId(character),
                accept,
            },
            ClanAct::Invite(to) => ClanCommand::Invite {
                to: Box::new(newcomer(self.character(CharacterId(to)).await?)),
                by_socket: true,
            },
            ClanAct::AcceptInvite(from) => ClanCommand::AcceptInvite(CharacterId(from)),
            ClanAct::Describe(terms) => ClanCommand::Recruit(Recruitment {
                description: terms.description,
                application_type: terms.application_type,
                minimum_level: terms.minimum_level,
                minimum_points: terms.minimum_points,
            }),
            ClanAct::Rename(name) => ClanCommand::Rename(name),
            ClanAct::RenameWithItem(name) => ClanCommand::RenameWithItem(name),
            ClanAct::ChangeNation => ClanCommand::ChangeNation,
            ClanAct::BuyCape(cape) => {
                ClanCommand::BuyCape(i16::try_from(cape).map_err(|_| SocialRefusal::NoSuchCape)?)
            }
            ClanAct::AskAlly(leader) => ClanCommand::AskAlly(CharacterId(leader)),
            ClanAct::AnswerAlly { parent, accept } => ClanCommand::AnswerAlly {
                parent: clan_id(parent)?,
                accept,
            },
            ClanAct::EndAlly(with) => ClanCommand::EndAlly(with.map(clan_id).transpose()?),
            ClanAct::Buy { good, count } => match (i32::try_from(good), count) {
                // One at a time: the window cannot say that a second one lasts longer.
                (Ok(CLAN_PREMIUM_GOOD), 1) => ClanCommand::BuyPremium,
                (Ok(good), count) => ClanCommand::BuyGoods {
                    item: if good == BLUEPRINT_GOOD {
                        self.look.rules.blueprint
                    } else {
                        speed_up_good(good).ok_or(SocialRefusal::Invalid)?
                    },
                    count: u32::try_from(count).map_err(|_| SocialRefusal::Invalid)?,
                },
                (Err(_), _) => return Err(SocialRefusal::Invalid),
            },
            ClanAct::Leave => ClanCommand::Leave,
            ClanAct::Kick(who) => ClanCommand::Kick(member(who)),
            ClanAct::SetRole {
                character,
                role: ClanRole::Leader,
            } => ClanCommand::SetLeader(member(character)),
            ClanAct::SetRole { character, role } => ClanCommand::SetAssistant {
                who: member(character),
                on: role == ClanRole::Assistant,
            },
            ClanAct::Donate { money, amount } => ClanCommand::Donate {
                currency: match money {
                    ClanMoney::Gold => ClanCurrency::Gold,
                    ClanMoney::BattlePoints => ClanCurrency::BattlePoints,
                    ClanMoney::Cash => ClanCurrency::Cash,
                    ClanMoney::ActionPoints => ClanCurrency::ActionPoints,
                },
                amount,
            },
            ClanAct::DonateMaterial { item, count } => ClanCommand::DonateMaterial {
                item: ItemId(number(item)?),
                count: u32::try_from(count).map_err(|_| SocialRefusal::Invalid)?,
            },
            ClanAct::DestroyMaterial(item) => ClanCommand::DestroyMaterial(ItemId(number(item)?)),
            ClanAct::Upgrade(building) => ClanCommand::Upgrade(number(building)?),
            ClanAct::Repair(building) => ClanCommand::Repair(number(building)?),
            ClanAct::SpeedUp { building, item } => ClanCommand::UseSpeedUp {
                building: number(building)?,
                item: ItemId(number(item)?),
            },
            ClanAct::Activate(kind) => ClanCommand::ActivateBonus(
                u8::try_from(kind)
                    .ok()
                    .and_then(|kind| EExternalBonusTypes::try_from(kind).ok())
                    .ok_or(SocialRefusal::Invalid)?,
            ),
            ClanAct::NotYet => return Err(SocialRefusal::NotYet),
        })
    }

    /// After a clan nation change (K391 (2)): every account of the clan's members leaves the game and its login
    /// session ends, so that its next entry loads the new nation; the database pauses its logins (official 10
    /// minutes). A zone login in progress ends too, so nobody enters with the identity of before. A member standing on
    /// a map of the nation left is saved in Dorion as it leaves, where the database put the offline ones (K423 (6)).
    async fn disconnect_members(&self, state: &ClanState) {
        let mut accounts = Vec::new();
        for member in &state.members {
            match self.character(member.character).await {
                Ok(row) if !accounts.contains(&row.account) => accounts.push(row.account),
                Ok(_) => {}
                // A member that cannot be read keeps its session until it ends; its next login is paused.
                Err(_) => tracing::warn!(
                    target: subsystem::SOCIAL,
                    character_id = member.character.0,
                    "a member of a clan that changed its nation was not disconnected"
                ),
            }
        }
        for account in accounts {
            if let Err(error) = self
                .world
                .end_account_after_clan_nation_change(account)
                .await
            {
                tracing::warn!(
                    target: subsystem::SOCIAL,
                    account_id = account.0,
                    %error,
                    "an account of a clan that changed its nation was not disconnected"
                );
            }
        }
    }

    /// The stored character: its level and points are at most one save behind.
    async fn character(&self, id: CharacterId) -> Result<CharacterRow, SocialRefusal> {
        match self.characters.load(id).await {
            Ok(Some(row)) => Ok(row),
            Ok(None) => Err(SocialRefusal::Invalid),
            Err(error) => {
                tracing::warn!(
                    target: subsystem::SOCIAL,
                    character_id = id.0,
                    %error,
                    "character of a clan request not read"
                );
                Err(SocialRefusal::Database)
            }
        }
    }

    async fn carry_out(&self, by: CharacterId, act: ClanAct) -> bool {
        // The description and the name of a clan are lines everybody reads.
        if matches!(
            act,
            ClanAct::Create(_)
                | ClanAct::Describe(_)
                | ClanAct::Rename(_)
                | ClanAct::RenameWithItem(_)
        ) && is_refused(&self.world, self.look.clock.as_ref(), by, Forbidden::Speech).await
        {
            return false;
        }
        // K391 (2): the members of before, whose accounts the change moved.
        let members = if matches!(act, ClanAct::ChangeNation) {
            self.state(by, ClanCommand::Own).await
        } else {
            None
        };
        let result = match self.command(by, act).await {
            Ok(command) => self.clans.ask(by, command).await,
            Err(reason) => Err(reason),
        };
        match result {
            Ok(_) => {
                if let Some(members) = members {
                    self.disconnect_members(&members).await;
                }
                true
            }
            Err(reason) => {
                // The recorded sockets show no refusal: the game's chat window says it.
                self.world
                    .try_social(by, None, SocialInput::Refused(reason));
                false
            }
        }
    }
}

impl<R: CharacterRepo + 'static, C: ClanRepo + 'static> ClanService for ClanDesk<R, C> {
    fn clan(&self, character: i64) -> BoxFuture<'static, Option<ClanView>> {
        let desk = self.clone();
        Box::pin(async move { desk.own(CharacterId(character)).await })
    }

    fn yard(&self, character: i64) -> BoxFuture<'static, Option<ClanYard>> {
        let desk = self.clone();
        Box::pin(async move {
            let state = desk.state(CharacterId(character), ClanCommand::Own).await?;
            Some(desk.look.yard(&state))
        })
    }

    fn look(&self, clan: i64) -> BoxFuture<'static, Option<ClanView>> {
        let desk = self.clone();
        Box::pin(async move {
            // The owner does not look at who asks.
            let look = ClanCommand::Look(clan_id(clan).ok()?);
            let state = desk.state(CharacterId(0), look).await?;
            Some(view(&state, &desk.look, &desk.online().await))
        })
    }

    fn list(&self, character: i64, search: ClanSearch) -> BoxFuture<'static, Vec<ClanView>> {
        let desk = self.clone();
        Box::pin(async move {
            let command = ClanCommand::List(query(search));
            match desk.clans.ask(CharacterId(character), command).await {
                // A list shows how many members a clan has, not who of them plays.
                Ok(ClanAnswer::Clans(clans)) => clans
                    .iter()
                    .map(|state| view(state, &desk.look, &HashSet::new()))
                    .collect(),
                _ => Vec::new(),
            }
        })
    }

    fn asked(&self, character: i64) -> BoxFuture<'static, Vec<(i64, String)>> {
        let desk = self.clone();
        Box::pin(async move {
            match desk
                .clans
                .ask(CharacterId(character), ClanCommand::Asked)
                .await
            {
                Ok(ClanAnswer::Asked(clans)) => clans
                    .into_iter()
                    .map(|(clan, name)| (i64::from(clan.0), name))
                    .collect(),
                _ => Vec::new(),
            }
        })
    }

    fn applications(&self, character: i64) -> BoxFuture<'static, Vec<ApplicationView>> {
        let desk = self.clone();
        Box::pin(async move { desk.waiting(CharacterId(character)).await })
    }

    fn capes(&self, character: i64) -> BoxFuture<'static, Option<CapeShelf>> {
        let desk = self.clone();
        Box::pin(async move {
            let state = desk.state(CharacterId(character), ClanCommand::Own).await?;
            Some(CapeShelf {
                grade: i32::from(state.clan.grade),
                capes: desk.look.capes(state.clan.nation),
            })
        })
    }

    fn diary(&self, character: i64) -> BoxFuture<'static, Vec<(String, String)>> {
        let desk = self.clone();
        Box::pin(async move { desk.read_diary(CharacterId(character)).await })
    }

    fn bank_log(
        &self,
        character: i64,
        filter: Option<BankMove>,
    ) -> BoxFuture<'static, Option<BankLog>> {
        let desk = self.clone();
        Box::pin(async move { desk.read_bank_log(CharacterId(character), filter).await })
    }

    fn bank_header(&self, character: i64) -> BoxFuture<'static, Option<BankHeader>> {
        let desk = self.clone();
        Box::pin(async move { desk.read_bank_header(CharacterId(character)).await })
    }

    fn act(&self, character: i64, act: ClanAct) -> BoxFuture<'static, bool> {
        let desk = self.clone();
        Box::pin(async move { desk.carry_out(CharacterId(character), act).await })
    }
}

fn number(value: i64) -> Result<i32, SocialRefusal> {
    i32::try_from(value).map_err(|_| SocialRefusal::Invalid)
}

fn clan_id(value: i64) -> Result<ClanId, SocialRefusal> {
    let id = i32::try_from(value).map_err(|_| SocialRefusal::NoSuchClan)?;
    Ok(ClanId(id))
}

/// A number the client sent, held inside its type: a level beyond every level finds the same clans.
fn query(search: ClanSearch) -> ClanQuery {
    match search {
        ClanSearch::Named(text) => ClanQuery::Named(text),
        ClanSearch::Open {
            grade,
            level,
            points,
        } => ClanQuery::Open {
            grade: i16::try_from(grade.max(0)).unwrap_or(i16::MAX),
            level: i32::try_from(level.max(0)).unwrap_or(i32::MAX),
            points: points.max(0),
        },
        ClanSearch::Ranking => ClanQuery::Ranking,
        ClanSearch::Ally => ClanQuery::Ally,
    }
}

/// Whether `event` is a move of the Clan Bank, and which.
const fn bank_move(event: ClanLogEvent) -> Option<BankMove> {
    match event {
        ClanLogEvent::ItemDeposited | ClanLogEvent::CoinsDeposited => Some(BankMove::Put),
        ClanLogEvent::ItemWithdrawn | ClanLogEvent::CoinsWithdrawn => Some(BankMove::Take),
        _ => None,
    }
}

/// The newest moves of `filter` in a clan's diary, [`BANK_LOG_ROWS`] at the most, read through `page` (the
/// [`DIARY_ROWS`] entries below an entry, the newest first), [`BANK_LOG_PAGES`] pages at the most. `None` when a page
/// cannot be read (social-desks-3): the window then gets no answer, never a success that looks empty or cut short.
async fn bank_log_moves<P, F>(filter: Option<BankMove>, mut page: P) -> Option<Vec<ClanLogRow>>
where
    P: FnMut(Option<i64>) -> F,
    F: Future<Output = Result<Vec<ClanLogRow>, DbError>>,
{
    let mut moves = Vec::new();
    let mut before = None;
    for _ in 0..BANK_LOG_PAGES {
        let rows = match page(before).await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::warn!(target: subsystem::SOCIAL, %error, "clan bank log not read");
                return None;
            }
        };
        let is_last = usize::try_from(DIARY_ROWS).is_ok_and(|full| rows.len() < full);
        before = rows.last().map(|row| row.id);
        let room = BANK_LOG_ROWS.saturating_sub(moves.len());
        moves.extend(bank_moves(rows, filter, room));
        if is_last || moves.len() >= BANK_LOG_ROWS {
            break;
        }
    }
    Some(moves)
}

/// The moves of the Clan Bank among `rows` that `filter` keeps (every move when `None`), `room` at the most, in
/// their order.
fn bank_moves(rows: Vec<ClanLogRow>, filter: Option<BankMove>, room: usize) -> Vec<ClanLogRow> {
    let kept = |row: &ClanLogRow| {
        bank_move(row.event).is_some_and(|kind| filter.is_none_or(|wanted| wanted == kind))
    };
    rows.into_iter().filter(kept).take(room).collect()
}

/// The diary entry `row` of `character_name` as a row of the Clan Bank log; `None` for another entry. An item's
/// entry names the item (`item_name` of its number) and its pieces, a coins' entry the coins.
fn bank_row(
    row: &ClanLogRow,
    character_name: String,
    item_name: impl Fn(i32) -> String,
) -> Option<BankLogRow> {
    let kind = bank_move(row.event)?;
    let moved = row.delta.unwrap_or(0).unsigned_abs();
    let moved = i64::try_from(moved).unwrap_or(i64::MAX);
    let (item_name, pieces, coins) = match row.item_id {
        Some(item) => (item_name(item), moved, 0),
        None => (String::new(), 0, moved),
    };
    Some(BankLogRow {
        kind,
        character_name,
        item_name,
        pieces,
        coins,
        at: row.happened_at.to_string(),
    })
}

/// An entry of the diary in words (ours: no recorded message has one).
fn diary_line(row: &ClanLogRow, state: &ClanState) -> String {
    let who = row.character.map_or("The clan", |id| {
        let member = state.members.iter().find(|member| member.character == id);
        member.map_or("A former member", |member| member.name.as_str())
    });
    let what = match row.event {
        ClanLogEvent::Founded => "founded the clan",
        ClanLogEvent::Joined => "joined",
        ClanLogEvent::Left => "left",
        ClanLogEvent::Kicked => "was removed",
        ClanLogEvent::AssistantAppointed => "became an assistant",
        ClanLogEvent::AssistantDismissed => "is no assistant any more",
        ClanLogEvent::LeaderChanged => "leads the clan",
        ClanLogEvent::Renamed => "changed the name of the clan",
        ClanLogEvent::Donated => "donated",
        ClanLogEvent::MaterialDonated => "donated material",
        ClanLogEvent::Refunded => "got a refund",
        ClanLogEvent::CapeBought => "bought a cape",
        ClanLogEvent::UpgradeStarted => "started a construction",
        ClanLogEvent::UpgradeFinished => "finished a construction",
        ClanLogEvent::PremiumBought => "bought Clan Premium",
        ClanLogEvent::AllianceFormed => "has an ally",
        ClanLogEvent::AllianceEnded => "has no ally any more",
        ClanLogEvent::Disbanded => "disbanded the clan",
        ClanLogEvent::BonusActivated => "activated a bonus",
        ClanLogEvent::Repaired => "repaired a building",
        ClanLogEvent::ItemDeposited => "put an item into the Clan Bank",
        ClanLogEvent::ItemWithdrawn => "took an item out of the Clan Bank",
        ClanLogEvent::MaterialBought => "bought material",
        ClanLogEvent::CoinsDeposited => "put coins into the Clan Bank",
        ClanLogEvent::SpedUp => "used a speed-up",
        ClanLogEvent::CoinsWithdrawn => "took coins out of the Clan Bank",
        ClanLogEvent::NationChanged => "moved the clan to the other nation",
        ClanLogEvent::NameShown => "shows its new name",
        ClanLogEvent::MaterialDestroyed => "destroyed material",
    };
    let of = match row.currency {
        Some(ClanCurrency::Gold | ClanCurrency::BankGold) => " coins",
        Some(ClanCurrency::BattlePoints) => " battle points",
        Some(ClanCurrency::Cash) => " Rise Cash",
        Some(ClanCurrency::ActionPoints) => " action points",
        None => "",
    };
    match row.delta {
        Some(delta) => format!("{who} {what}: {}{of}", delta.unsigned_abs()),
        None => format!("{who} {what}"),
    }
}

fn newcomer(row: CharacterRow) -> Newcomer {
    Newcomer {
        character: row.id,
        name: row.name,
        nation: row.nation,
        class: row.class,
        level: row.level,
        awake_level: row.awake_level,
        battle_points: row.loyalty,
        battle_points_monthly: row.loyalty_monthly,
    }
}

const fn role(rank: ClanAuthority) -> ClanRole {
    match rank {
        ClanAuthority::Leader => ClanRole::Leader,
        ClanAuthority::Assistant => ClanRole::Assistant,
        ClanAuthority::Member => ClanRole::Member,
    }
}

pub(crate) const fn amounts(balances: Balances) -> ClanAmounts {
    ClanAmounts {
        gold: balances.gold,
        battle_points: balances.battle_points,
        cash: balances.cash,
        action_points: balances.action_points,
    }
}

fn view(state: &ClanState, look: &ClanLook, online: &HashSet<CharacterId>) -> ClanView {
    let clan = &state.clan;
    let base_member_limit = look.rules.member_limit;
    let member = |row: &ClanMemberRow| ClanMemberView {
        character: row.character.0,
        name: row.name.clone(),
        class: row.class,
        level: row.level,
        awake_level: row.awake_level,
        role: role(row.authority),
        is_online: online.contains(&row.character),
        joined_at: row.joined_at.to_string(),
        last_login: row.logged_out_at.map(|at| at.to_string()),
        donated: amounts(row.donated),
    };
    ClanView {
        id: i64::from(clan.id.0),
        name: clan.name.clone(),
        nation: clan.nation,
        flag: i32::from(clan.type_flag),
        symbol: clan.symbol,
        description: clan.recruitment.description.clone(),
        created_at: clan.created_at.to_string(),
        parent: clan.alliance_parent.map(|parent| i64::from(parent.0)),
        grade: i32::from(clan.grade),
        cape: clan.cape_id.map(i32::from),
        application_type: i32::from(clan.recruitment.application_type),
        minimum_level: clan.recruitment.minimum_level,
        minimum_points: clan.recruitment.minimum_points,
        base_member_limit,
        member_limit: look.member_limit(state),
        balances: amounts(clan.balances),
        members: state.members.iter().map(member).collect(),
    }
}

/// Passes the news of the clans on to the clan sockets until the owner ends.
pub async fn tell_sockets(
    mut news: broadcast::Receiver<ClanNews>,
    sockets: ClanSockets,
    look: ClanLook,
) {
    loop {
        match news.recv().await {
            Ok(ClanNews { to, kind }) => match kind {
                NewsKind::Kicked(clan) => {
                    // It is told to the member that left it: who else plays is not asked for.
                    let clan = view(&clan, &look, &HashSet::new());
                    sockets.kicked(to.0, &clan);
                }
                NewsKind::RankChanged(rank) => sockets.rank_changed(to.0, role(rank)),
                NewsKind::Joined(clan) => {
                    sockets.joined(to.0, &view(&clan, &look, &HashSet::new()));
                }
                // The client hears it in the zone (`Client_ClanBankaClosedByServer`).
                NewsKind::BankClosed => {
                    tracing::debug!(character_id = to.0, "the time at the Clan Bank is over");
                }
                NewsKind::Left(clan) => {
                    sockets.left(to.0, &view(&clan, &look, &HashSet::new()));
                }
                NewsKind::Described(clan) => {
                    sockets.described(to.0, &view(&clan, &look, &HashSet::new()));
                }
                NewsKind::Invited { by, by_name, clan } => {
                    sockets.invited(to.0, by.0, &by_name, &clan);
                }
                NewsKind::AllyAsked { request, clan } => {
                    let (parent, child) = (request.parent.0.into(), request.child.0.into());
                    sockets.ally_asked(to.0, request.by.0, &clan, parent, child);
                }
            },
            Err(RecvError::Lagged(lost)) => {
                tracing::warn!(target: subsystem::SOCIAL, lost, "clan news not told to the sockets");
            }
            Err(RecvError::Closed) => break,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "test code")]
mod tests {
    use super::*;

    fn entry(id: i64, event: ClanLogEvent, item_id: Option<i32>, delta: i64) -> ClanLogRow {
        ClanLogRow {
            id,
            character: Some(CharacterId(7)),
            event,
            currency: item_id.is_none().then_some(ClanCurrency::BankGold),
            item_id,
            delta: Some(delta),
            balance_after: Some(0),
            happened_at: Timestamp::from_second(1_798_000_000).unwrap(),
        }
    }

    fn diary() -> Vec<ClanLogRow> {
        vec![
            entry(6, ClanLogEvent::CoinsWithdrawn, None, -700),
            entry(5, ClanLogEvent::Joined, None, 0),
            entry(4, ClanLogEvent::ItemDeposited, Some(41), 3),
            entry(3, ClanLogEvent::Donated, None, 50),
            entry(2, ClanLogEvent::ItemWithdrawn, Some(41), -1),
            entry(1, ClanLogEvent::CoinsDeposited, None, 900),
        ]
    }

    fn ids(rows: &[ClanLogRow]) -> Vec<i64> {
        rows.iter().map(|row| row.id).collect()
    }

    /// social-desks-3: a diary page that cannot be read gives no Clan Bank log, never one that looks empty or cut
    /// short: the window then gets no answer instead of a success without the bank's history.
    #[tokio::test]
    async fn a_diary_that_cannot_be_read_gives_no_bank_log() {
        type Page = Result<Vec<ClanLogRow>, DbError>;
        let down = || DbError::Connect("the test database is down".to_owned());
        let first_fails = bank_log_moves(None, |_| std::future::ready::<Page>(Err(down()))).await;
        assert_eq!(first_fails, None, "the first page fails");
        let full_page: Vec<ClanLogRow> = (1..=DIARY_ROWS)
            .rev()
            .map(|id| entry(id, ClanLogEvent::Joined, None, 0))
            .collect();
        let mut pages = 0;
        let later_fails = bank_log_moves(None, |_| {
            pages += 1;
            std::future::ready::<Page>(if pages == 1 {
                Ok(full_page.clone())
            } else {
                Err(down())
            })
        })
        .await;
        assert_eq!(later_fails, None, "a later page fails");
        assert_eq!(pages, 2, "vacuum guard: the second page was asked");
        let read = bank_log_moves(None, |_| std::future::ready::<Page>(Ok(diary()))).await;
        assert_eq!(
            read.as_deref().map(ids),
            Some(vec![6, 4, 2, 1]),
            "vacuum guard: a readable diary gives its moves"
        );
    }

    #[test]
    fn the_bank_log_keeps_the_moves_of_the_filter() {
        assert_eq!(ids(&bank_moves(diary(), None, 10)), [6, 4, 2, 1]);
        assert_eq!(ids(&bank_moves(diary(), Some(BankMove::Put), 10)), [4, 1]);
        assert_eq!(ids(&bank_moves(diary(), Some(BankMove::Take), 10)), [6, 2]);
        assert_eq!(ids(&bank_moves(diary(), None, 2)), [6, 4]);
        assert!(bank_moves(diary(), None, 0).is_empty());
    }

    #[test]
    fn a_bank_row_names_an_item_with_its_pieces_and_coins_alone() {
        let name = |item: i32| format!("item {item}");
        let rows: Vec<_> = diary()
            .iter()
            .filter_map(|row| bank_row(row, "Bea".to_owned(), name))
            .collect();
        assert_eq!(rows.len(), 4, "vacuum guard");
        let at = Timestamp::from_second(1_798_000_000).unwrap().to_string();
        assert_eq!(
            rows[0],
            BankLogRow {
                kind: BankMove::Take,
                character_name: "Bea".to_owned(),
                item_name: String::new(),
                pieces: 0,
                coins: 700,
                at: at.clone(),
            }
        );
        assert_eq!(
            rows[1],
            BankLogRow {
                kind: BankMove::Put,
                character_name: "Bea".to_owned(),
                item_name: "item 41".to_owned(),
                pieces: 3,
                coins: 0,
                at,
            }
        );
        assert_eq!((rows[2].kind, rows[2].pieces), (BankMove::Take, 1));
        assert_eq!((rows[3].kind, rows[3].coins), (BankMove::Put, 900));
        let other = entry(9, ClanLogEvent::Joined, None, 0);
        assert!(bank_row(&other, String::new(), name).is_none());
    }
}
