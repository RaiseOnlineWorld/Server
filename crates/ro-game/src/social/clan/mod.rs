//! The owner of the clans (Phase 6 Tasks 4 and 10 to 12): who is in which clan, the balances, and every
//! change of them.
//!
//! | File | Holds |
//! |---|---|
//! | [`member`] | founding, invitations, applications, ranks, the ends of a membership |
//! | [`bank`] | donations and the refund of a removed member |
//! | [`types`] | commands, answers, the numbers of the clans |
//! | [`rights`] | who may do what |
//! | [`building`] | upgrades, repairs, bonuses, the Warehouse |
//! | [`cape`], [`alliance`] | the cape, the one ally |
//! | [`lists`] | what the windows list |
//! | [`speed_up`] | the speed-ups of the clan shop |
//! | [`premium`] | Clan Premium |
//! | [`item_bank`], [`bank_lock`] | the Clan Bank, and who uses it |
//! | [`sweep`] | ends finished constructions and sessions at a bank |
//! | [`refund`] | the market hears of the gold in a box |
//! | [`name`] | the texts players write |
//! | [`nation`] | the move of the whole clan to the other nation |
//! | [`wire`] | requests and records of the zone connection |
//! | [`follow`] | memory after a commit, and what players hear |
//!
//! A change this module does not follow in memory is read back after its commit ([`follow`]).

mod alliance;
mod bank;
pub mod bank_desk;
mod bank_lock;
pub mod building;
mod cape;
mod event;
mod follow;
mod item_bank;
mod lists;
mod member;
mod name;
mod nation;
pub mod premium;
mod refund;
pub mod rights;
pub mod speed_up;
mod sweep;
mod types;
pub mod wire;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use jiff::Timestamp;
use ro_content::{ClanBuildingTable, Content, ContentHandle};
use ro_db::clan::{ClanAuthority, ClanChange, ClanState};
use ro_db::{CharacterItem, ClanRepo, DbError};
use ro_protocol::enums::EClanBankaCloseReason;
use ro_util::{CharacterId, ClanId};
use tokio::sync::{broadcast, mpsc};

pub use alliance::AllyRequest;
pub use event::ClanEvent;
pub use lists::{ClanQuery, OpenApplication};
pub(crate) use nation::other_nation;
pub use refund::BoxKeeper;
pub use sweep::{CLAN_SWEEP_CLOCK, spawn_clan_sweep};
pub use types::{
    BankRules, CLAN_NAME_SCROLL, ClanAnswer, ClanCommand, ClanDraft, ClanRules, ClanTag, MemberRef,
    Newcomer, PremiumRules,
};

use self::bank_desk::{BankTopic, BankWord};
use super::actor::{Followed, Handle, Owner, Reading, Step, Topic};
use super::{
    Group, SocialChange, SocialCommitted, SocialEvent, SocialInput, SocialRefusal, SocialUpdate,
};
use crate::item::SerialSource;
use crate::player::stats::RunningBonus;

/// `content.clan_building_type` of the Main Hall.
const MAIN_HALL: i32 = 1;
/// The news a slow listener may fall behind.
const NEWS: usize = 256;

/// The most members `state` may have now: `base` and what its Main Hall adds (F 31129).
pub fn member_limit(base: i64, buildings: &ClanBuildingTable, state: &ClanState) -> i64 {
    base.saturating_add(building::hall_places(buildings, state))
}

/// The address of the clans' owner.
pub type ClanHandle = Handle<ClanCommand, ClanAnswer>;

/// An open invitation ([`member`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    clan: ClanId,
    by: CharacterId,
    to: Newcomer,
    until: Timestamp,
}

/// What the owner remembers of a running step.
#[derive(Debug)]
pub enum ClanNote {
    /// A change of a clan: memory does what the database did.
    Change {
        /// The change.
        change: ClanChange,
        /// When.
        at: Timestamp,
    },
    /// A character joins.
    Joined {
        /// The clan.
        clan: ClanId,
        /// Who.
        who: CharacterId,
        /// What is known of it; `None`: the clan is read again.
        newcomer: Option<Newcomer>,
        /// Whose invitation it accepted.
        invited_by: Option<CharacterId>,
        /// When.
        at: Timestamp,
    },
    /// A character asks to join.
    Applied {
        /// The clan.
        clan: ClanId,
        /// Who.
        applicant: Newcomer,
        /// When.
        at: Timestamp,
        /// The oldest application, which went to make room (K357 (7), P9-426).
        replaces: Option<CharacterId>,
    },
    /// Pieces go into the Clan Bank.
    Banked {
        /// The clan.
        clan: ClanId,
        /// The stack as it lies there then.
        item: Box<CharacterItem>,
    },
    /// A member opens the Clan Bank: nothing is written.
    BankOpened {
        /// The clan.
        clan: ClanId,
        /// Who.
        holder: CharacterId,
        /// It is over then.
        until: Timestamp,
        /// Clan Premium ran at the opening.
        had_premium: bool,
        /// When.
        at: Timestamp,
    },
    /// A member closes the Clan Bank: nothing is written.
    BankClosed {
        /// Who.
        holder: CharacterId,
    },
    /// The server tells the members of these clans that Clan Premium has ended, at the end it ended at:
    /// nothing is written (P9-417).
    PremiumsEnded {
        /// The clans and the ends.
        ended: Vec<(ClanId, Timestamp)>,
    },
    /// The server ends sessions at Clan Banks: nothing is written.
    BankEnded {
        /// Who loses which bank, and why.
        ended: Vec<(CharacterId, EClanBankaCloseReason)>,
    },
    /// A player is invited: nothing is written.
    Invited {
        /// The invitation.
        invitation: Invitation,
        /// It came over the clan socket.
        by_socket: bool,
        /// When.
        at: Timestamp,
    },
    /// Another clan is asked to become an ally: nothing is written.
    AllyAsked {
        /// The question.
        request: AllyRequest,
        /// When.
        at: Timestamp,
    },
    /// The question is answered with no: nothing is written.
    AllyDenied {
        /// The clan that asked.
        parent: ClanId,
        /// The clan that was asked.
        child: ClanId,
    },
    /// A member is in a zone and looks like this: nothing is written.
    Seen {
        /// Who.
        who: CharacterId,
        /// `PlayerClass`.
        class: i32,
        /// Its level.
        level: i32,
        /// Its awake level.
        awake_level: i32,
    },
    /// A member left the zone: nothing is written.
    Gone {
        /// Who.
        who: CharacterId,
        /// When.
        at: Timestamp,
    },
    /// The castle war began or ended ([`ClanCommand::CastleWar`]).
    CastleWar {
        /// Whether it runs now.
        running: bool,
    },
    /// An invitation is refused: nothing is written.
    Declined {
        /// Who refused.
        by: CharacterId,
        /// Whose invitation.
        from: CharacterId,
    },
}

/// What the clan sockets push of a commit, as the official ones did ([`Clans::news`]).
#[derive(Debug, Clone)]
pub struct ClanNews {
    /// Whom.
    pub to: CharacterId,
    /// What.
    pub kind: NewsKind,
}

/// The kinds of [`ClanNews`].
#[derive(Debug, Clone)]
pub enum NewsKind {
    /// It was removed from this clan, as the clan was before.
    Kicked(Arc<ClanState>),
    /// It has another rank.
    RankChanged(ClanAuthority),
    /// It is in this clan from now on.
    Joined(Arc<ClanState>),
    /// It is in no clan any more, by itself or because the clan ended.
    Left(Arc<ClanState>),
    /// Its clan says something else about itself or asks for something else.
    Described(Arc<ClanState>),
    /// The server closed the Clan Bank it had open: its time is over.
    BankClosed,
    /// It is invited over the socket.
    Invited {
        /// Who invites.
        by: CharacterId,
        /// Its name.
        by_name: String,
        /// The clan.
        clan: String,
    },
    /// Its clan is asked to become an ally.
    AllyAsked {
        /// The question.
        request: AllyRequest,
        /// The clan that asks.
        clan: String,
    },
}

/// What a change of clans holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClanKey {
    /// A clan with everything in it.
    Clan(ClanId),
    /// The one clan a character may have: held by every way into a clan, so that nobody gets two.
    Of(CharacterId),
}

/// The clans in memory.
pub struct Clans<R> {
    repo: Arc<R>,
    rules: ClanRules,
    /// The buildings, the capes and the items it judges with: those of the last reload it took.
    content: Arc<Content>,
    /// Where a reload puts new content ([`Self::following`]); `None`: the content of the start stays.
    content_source: Option<ContentHandle>,
    clans: BTreeMap<ClanId, Arc<ClanState>>,
    clan_of: HashMap<CharacterId, ClanId>,
    /// By who is invited and who invites.
    invitations: BTreeMap<(CharacterId, CharacterId), Invitation>,
    /// By the clan that is asked and the one that asks ([`alliance`]).
    ally_requests: BTreeMap<(ClanId, ClanId), AllyRequest>,
    /// Who uses the Clan Banks.
    bank_lock: bank_lock::BankLock,
    /// Numbers for the parts of stacks. Only the owner's task draws; judging borrows the state. `None`: a stack
    /// goes into the Clan Bank whole.
    serials: Option<RefCell<Box<dyn SerialSource>>>,
    /// What is known of who asks to join; empty after a start of the server.
    applicants: HashMap<CharacterId, Newcomer>,
    /// The members in the game: since their instance's [`ClanCommand::Seen`], until its
    /// [`ClanCommand::Gone`] (memory only, for the clan window's `IsOnline`; a `Gone` of an old instance that
    /// comes after the `Seen` of the next one shows the member away until it is seen again, guessed).
    playing: BTreeSet<CharacterId>,
    /// The end of each clan's Clan Premium its members were told of (P9-417); memory only. Empty after a
    /// start, when the first look tells only of an end since [`premium::TOLD_AFTER_A_START`].
    premium_ends_told: BTreeMap<ClanId, Timestamp>,
    news: broadcast::Sender<ClanNews>,
    /// Who holds the boxes the refunds go into.
    boxes: Option<Arc<dyn BoxKeeper>>,
    /// A castle war runs ([`ClanCommand::CastleWar`]): alliances do not change. Memory only; a start of the
    /// server ends a war (`world/event/restart.rs`).
    castle_war: bool,
    /// Hears of every clan that was disbanded, once its end is committed or read back (K425 (b)): the event service
    /// frees the castle of a running war. `None` = nobody.
    disbands: Option<mpsc::UnboundedSender<ClanId>>,
}

impl<R: ClanRepo + 'static> Clans<R> {
    /// The living clans of `repo`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn load(
        repo: Arc<R>,
        content: Arc<Content>,
        rules: ClanRules,
    ) -> Result<Self, DbError> {
        let states = repo.load_all().await?;
        let mut clans = Self {
            repo,
            rules,
            content,
            content_source: None,
            clans: BTreeMap::new(),
            clan_of: HashMap::new(),
            invitations: BTreeMap::new(),
            ally_requests: BTreeMap::new(),
            bank_lock: bank_lock::BankLock::default(),
            serials: None,
            applicants: HashMap::new(),
            playing: BTreeSet::new(),
            premium_ends_told: BTreeMap::new(),
            news: broadcast::channel(NEWS).0,
            boxes: None,
            castle_war: false,
            disbands: None,
        };
        for state in states {
            clans.put(state);
        }
        tracing::info!(clans = clans.clans.len(), "clans loaded");
        Ok(clans)
    }
}

impl<R> std::fmt::Debug for Clans<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clans")
            .field("rules", &self.rules)
            .field("clans", &self.clans.len())
            .finish_non_exhaustive()
    }
}

impl<R> Clans<R> {
    /// The same with the owner of the boxes that refunds of gold go into.
    #[must_use]
    pub fn with_boxes(self, boxes: Arc<dyn BoxKeeper>) -> Self {
        Self {
            boxes: Some(boxes),
            ..self
        }
    }

    /// The same with a source of numbers for the parts of stacks in the Clan Bank.
    #[must_use]
    pub fn with_serials(self, serials: Box<dyn SerialSource>) -> Self {
        Self {
            serials: Some(RefCell::new(serials)),
            ..self
        }
    }

    /// The same following `source`: from its next message on, the owner judges with the content of the last
    /// reload ([`Owner::take_content`], Phase 8 Task 22): a cape's price and grade, a building's prices,
    /// times, needs and effects. What was committed before keeps what it was judged with.
    #[must_use]
    pub fn following(self, source: ContentHandle) -> Self {
        Self {
            content: source.snapshot(),
            content_source: Some(source),
            ..self
        }
    }

    /// Who is in which clan, for World's channel placement (K298 (3), [`crate::world::WorldHandle::clan_roster`]);
    /// World hears of every later change with the members' projections.
    pub fn roster(&self) -> Vec<(CharacterId, ClanId)> {
        self.clan_of
            .iter()
            .map(|(member, clan)| (*member, *clan))
            .collect()
    }

    /// Tells `to` of every clan that is disbanded (K425 (b)): the event service frees the castle of a running war.
    #[must_use]
    pub fn reporting_disbands(self, to: mpsc::UnboundedSender<ClanId>) -> Self {
        Self {
            disbands: Some(to),
            ..self
        }
    }

    /// `clan` is disbanded: whoever listens hears it ([`Self::reporting_disbands`]).
    fn tell_disbanded(&self, clan: ClanId) {
        if let Some(to) = &self.disbands
            && to.send(clan).is_err()
        {
            tracing::warn!(
                clan_id = clan.0,
                "the event service did not hear of the disband"
            );
        }
    }

    /// What the clan sockets have to push. A listener that fell behind misses it: the client reads the
    /// state again with its next request.
    pub fn news(&self) -> broadcast::Receiver<ClanNews> {
        self.news.subscribe()
    }

    fn put(&mut self, state: ClanState) {
        let id = state.clan.id;
        for member in &state.members {
            self.clan_of.insert(member.character, id);
        }
        self.clans.insert(id, Arc::new(state));
    }

    /// Takes the clan out; its members.
    fn remove(&mut self, id: ClanId) -> Vec<CharacterId> {
        let Some(state) = self.clans.remove(&id) else {
            return Vec::new();
        };
        let members: Vec<CharacterId> = state.members.iter().map(|m| m.character).collect();
        for member in &members {
            if self.clan_of.get(member) == Some(&id) {
                self.clan_of.remove(member);
            }
        }
        members
    }

    fn own(&self, character: CharacterId) -> Result<&Arc<ClanState>, SocialRefusal> {
        self.clan_of
            .get(&character)
            .and_then(|id| self.clans.get(id))
            .ok_or(SocialRefusal::NoClan)
    }

    /// Who hears `by`. An alliance has the id of the clan that leads it, whose own row names no leader
    /// (`docs/data/tables/clan.md`).
    fn hearers(&self, by: CharacterId, with_ally: bool) -> Option<Group> {
        let own = self.own(by).ok()?;
        let lead = own.clan.alliance_parent.unwrap_or(own.clan.id);
        let (id, clans): (ClanId, Vec<&Arc<ClanState>>) = if with_ally {
            let allied = self
                .clans
                .values()
                .filter(|state| state.clan.id == lead || state.clan.alliance_parent == Some(lead));
            (lead, allied.collect())
        } else {
            (own.clan.id, vec![own])
        };
        if with_ally && clans.len() < 2 {
            return None;
        }
        let members = clans.iter().flat_map(|state| &state.members);
        Some(Group {
            id: id.0,
            members: members.map(|member| member.character).collect(),
        })
    }
}

type Judged = Step<ClanAnswer, ClanNote>;

fn member_of(state: &ClanState, character: CharacterId) -> Option<&ro_db::clan::ClanMemberRow> {
    state.members.iter().find(|m| m.character == character)
}

/// A change the clan's owner writes by itself.
fn commit(change: ClanChange, note: ClanNote) -> Judged {
    Step::Commit {
        change: SocialChange::Clan(change),
        note,
    }
}

/// [`commit`] of a change that is its own note.
fn alone(change: ClanChange, at: Timestamp) -> Judged {
    commit(change.clone(), ClanNote::Change { change, at })
}

impl<R: ClanRepo + 'static> Owner for Clans<R> {
    const NAME: &'static str = "clan";
    type Key = ClanKey;
    type Command = ClanCommand;
    type Answer = ClanAnswer;
    type Note = ClanNote;
    /// The living clan.
    type Row = Option<ClanState>;

    fn keys(&self, by: CharacterId, command: &ClanCommand) -> Result<Vec<ClanKey>, SocialRefusal> {
        let own = || -> Result<ClanKey, SocialRefusal> { Ok(ClanKey::Clan(self.own(by)?.clan.id)) };
        Ok(match command {
            ClanCommand::Look(_)
            | ClanCommand::Own
            | ClanCommand::Members
            | ClanCommand::Hearers { .. }
            | ClanCommand::List(_)
            | ClanCommand::Asked
            | ClanCommand::Applications
            | ClanCommand::Seen { .. }
            | ClanCommand::Gone
            | ClanCommand::CastleWar { .. }
            | ClanCommand::BankClose
            | ClanCommand::BankLook
            | ClanCommand::EndBankSessions
            | ClanCommand::EndPremiums
            | ClanCommand::NamesDue
            | ClanCommand::Due => Vec::new(),
            ClanCommand::CancelApplication(clan) => {
                vec![ClanKey::Clan(*clan), ClanKey::Of(by)]
            }
            ClanCommand::AskAlly(to) => self.ally_keys(by, self.clan_asked(*to)?)?,
            ClanCommand::AnswerAlly { parent, .. } => self.ally_keys(by, *parent)?,
            ClanCommand::EndAlly(_) => {
                let ally = self.ally(self.own(by)?).ok_or(SocialRefusal::NoAlly)?;
                self.ally_keys(by, ally.clan.id)?
            }
            ClanCommand::FinishUpgrade { clan, .. }
            | ClanCommand::LeftWithNation(clan)
            | ClanCommand::ShowName(clan) => vec![ClanKey::Clan(*clan)],
            ClanCommand::Create(_) => vec![ClanKey::Of(by)],
            ClanCommand::Apply { clan, .. } => vec![ClanKey::Clan(*clan), ClanKey::Of(by)],
            // The invitation says which clan; without one there is nothing to hold.
            ClanCommand::AcceptInvite(from) | ClanCommand::DeclineInvite(from) => {
                let invitation = self.invitations.get(&(by, *from));
                let clan = invitation.ok_or(SocialRefusal::NoRequest)?.clan;
                vec![ClanKey::Clan(clan), ClanKey::Of(by)]
            }
            ClanCommand::AnswerApplication { who, .. } => vec![own()?, ClanKey::Of(*who)],
            ClanCommand::Invite { to, .. } => vec![own()?, ClanKey::Of(to.character)],
            // Who has no clan has nothing to read.
            ClanCommand::ReadAgain => own().into_iter().collect(),
            ClanCommand::Donate { .. }
            | ClanCommand::DonateMaterial { .. }
            | ClanCommand::DestroyMaterial(_)
            | ClanCommand::Upgrade(_)
            | ClanCommand::Repair(_)
            | ClanCommand::ActivateBonus(_)
            | ClanCommand::BuyPremium
            | ClanCommand::BuyGoods { .. }
            | ClanCommand::UseSpeedUp { .. }
            | ClanCommand::BuyCape(_)
            | ClanCommand::BankOpen
            | ClanCommand::BankDeposit { .. }
            | ClanCommand::BankWithdraw { .. }
            | ClanCommand::BankMove { .. }
            | ClanCommand::BankCoins(_)
            | ClanCommand::Leave
            | ClanCommand::Kick(_)
            | ClanCommand::SetLeader(_)
            | ClanCommand::SetAssistant { .. }
            | ClanCommand::Notice(_)
            | ClanCommand::Recruit(_)
            | ClanCommand::Rename(_)
            | ClanCommand::RenameWithItem(_)
            | ClanCommand::ChangeNation
            | ClanCommand::Disband => vec![own()?],
        })
    }

    fn judge(
        &self,
        by: CharacterId,
        command: ClanCommand,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let answer = |answer| Ok(Step::Answer(answer));
        match command {
            ClanCommand::Look(id) => answer(ClanAnswer::Clan(self.clans.get(&id).cloned())),
            ClanCommand::Own => answer(ClanAnswer::Clan(self.own(by).ok().cloned())),
            ClanCommand::Members => answer(ClanAnswer::Clan(Some(Arc::clone(self.own(by)?)))),
            ClanCommand::Hearers { with_ally } => {
                answer(ClanAnswer::Hearers(self.hearers(by, with_ally)))
            }
            ClanCommand::Create(draft) => self.draft(by, draft, at),
            ClanCommand::Invite { to, by_socket } => self.invite(by, *to, by_socket, at),
            ClanCommand::AcceptInvite(from) => self.accept_invite(by, from, at),
            ClanCommand::DeclineInvite(from) => self.decline_invite(by, from, at),
            ClanCommand::Apply { clan, applicant } => self.apply(by, clan, *applicant, at),
            ClanCommand::AnswerApplication { who, accept } => {
                self.answer_application(by, who, accept, at)
            }
            ClanCommand::Donate { currency, amount } => self.donate(by, currency, amount, at),
            ClanCommand::DonateMaterial { item, count } => {
                self.donate_material(by, item, count, at)
            }
            ClanCommand::DestroyMaterial(item) => self.destroy_material(by, item, at),
            ClanCommand::Upgrade(building) => self.upgrade(by, building, at),
            ClanCommand::Repair(building) => self.repair(by, building, at),
            ClanCommand::ActivateBonus(kind) => self.activate(by, kind, at),
            ClanCommand::BuyPremium => self.buy_premium(by, at),
            ClanCommand::BuyGoods { item, count } => self.buy_goods(by, item, count, at),
            ClanCommand::UseSpeedUp { building, item } => self.use_speed_up(by, building, item, at),
            ClanCommand::BuyCape(cape) => self.buy_cape(by, cape, at),
            ClanCommand::List(query) => answer(ClanAnswer::Clans(self.list(by, &query))),
            ClanCommand::Asked => answer(ClanAnswer::Asked(self.asked(by))),
            ClanCommand::Applications => answer(ClanAnswer::Applications(self.applications(by)?)),
            ClanCommand::CancelApplication(clan) => self.cancel_application(by, clan, at),
            ClanCommand::AskAlly(to) => self.ask_ally(by, to, at),
            ClanCommand::AnswerAlly { parent, accept } => self.answer_ally(by, parent, accept, at),
            ClanCommand::EndAlly(with) => self.end_ally(by, with, at),
            ClanCommand::BankOpen => self.bank_open(by, at),
            ClanCommand::BankLook => {
                answer(self.bank_view(by, at).ok_or(SocialRefusal::BankNotOpen)?)
            }
            ClanCommand::BankClose => Ok(Step::Remember {
                note: ClanNote::BankClosed { holder: by },
            }),
            ClanCommand::EndBankSessions => Ok(self.end_bank_sessions(at)),
            ClanCommand::EndPremiums => Ok(self.end_premiums(at)),
            ClanCommand::BankDeposit { item, count, slot } => {
                self.bank_deposit(by, *item, count, slot, at)
            }
            ClanCommand::BankWithdraw {
                slot,
                serial,
                count,
                into,
            } => self.bank_withdraw(by, (slot, serial), (count, into), at),
            ClanCommand::BankMove { slot, serial, to } => {
                self.bank_move(by, (slot, serial), to, at)
            }
            ClanCommand::BankCoins(delta) => self.bank_coins(by, delta, at),
            ClanCommand::Due => answer(ClanAnswer::Due(self.due(at))),
            ClanCommand::FinishUpgrade { clan, building } => {
                self.finish_upgrade(clan, building, at)
            }
            ClanCommand::Leave => self.leave(by, at),
            ClanCommand::Kick(who) => self.kick(by, &who, at),
            ClanCommand::SetLeader(who) => self.set_leader(by, &who, at),
            ClanCommand::SetAssistant { who, on } => self.set_assistant(by, &who, on, at),
            ClanCommand::Notice(notice) => self.notice(by, notice, at),
            ClanCommand::Recruit(recruitment) => self.recruit(by, recruitment, at),
            ClanCommand::Rename(to) => self.rename(by, to, at),
            ClanCommand::RenameWithItem(to) => self.rename_with_item(by, to, at),
            ClanCommand::NamesDue => answer(ClanAnswer::NamesDue(self.names_due(at))),
            ClanCommand::ShowName(clan) => self.show_name(clan, at),
            ClanCommand::ChangeNation => self.change_nation(by, at),
            ClanCommand::Seen {
                class,
                level,
                awake_level,
            } => Ok(Step::Remember {
                note: ClanNote::Seen {
                    who: by,
                    class,
                    level,
                    awake_level,
                },
            }),
            ClanCommand::Gone => Ok(Step::Remember {
                note: ClanNote::Gone { who: by, at },
            }),
            ClanCommand::CastleWar { running } => Ok(Step::Remember {
                note: ClanNote::CastleWar { running },
            }),
            ClanCommand::ReadAgain => Ok(Step::Reread(ClanAnswer::Done)),
            ClanCommand::LeftWithNation(clan) => Ok(self.left_with_nation(by, clan, at)),
            ClanCommand::Disband => self.disband(by, at),
        }
    }

    fn committed(&mut self, note: ClanNote, made: SocialCommitted) -> Followed<ClanAnswer> {
        let made = match made {
            SocialCommitted::Clan(made) => made,
            SocialCommitted::Nothing => ro_db::clan::ClanCommitted::default(),
            SocialCommitted::Market(_) => {
                tracing::error!("a clan change was answered by another service");
                return Followed {
                    answer: ClanAnswer::Done,
                    changed: Vec::new(),
                    is_complete: false,
                };
            }
        };
        self.publish(&note);
        if let (
            ClanNote::Change {
                change: ClanChange::Kick { member, .. },
                ..
            },
            Some(refund),
        ) = (&note, made.refund)
            && refund.paid.gold > 0
            && let Some(boxes) = &self.boxes
        {
            boxes.read_again(*member);
        }
        let opened = match &note {
            ClanNote::BankOpened { holder, at, .. } => Some((*holder, *at)),
            _ => None,
        };
        let changed = self.follow(note, made);
        let bank = opened.and_then(|(holder, at)| self.bank_view(holder, at));
        let answer = made.founded.map_or(ClanAnswer::Done, ClanAnswer::Founded);
        Followed {
            answer: bank.unwrap_or(answer),
            is_complete: changed.is_some(),
            changed: changed.unwrap_or_default(),
        }
    }

    fn tell(&self, note: &ClanNote, made: SocialCommitted) -> Vec<(CharacterId, SocialEvent)> {
        let made = match made {
            SocialCommitted::Clan(made) => made,
            SocialCommitted::Nothing | SocialCommitted::Market(_) => {
                ro_db::clan::ClanCommitted::default()
            }
        };
        self.events(note, made)
            .into_iter()
            .map(|(to, event)| (to, SocialEvent::Clan(event)))
            .collect()
    }

    fn topic(command: &ClanCommand) -> Topic {
        match command {
            ClanCommand::BankOpen => Topic::Bank(BankTopic::Open),
            ClanCommand::BankLook => Topic::Bank(BankTopic::Look),
            ClanCommand::BankDeposit { .. }
            | ClanCommand::BankWithdraw { .. }
            | ClanCommand::BankMove { .. }
            | ClanCommand::BankCoins(_) => Topic::Bank(BankTopic::Operation),
            ClanCommand::Members => Topic::Members,
            ClanCommand::Notice(_) => Topic::ClanNotice,
            ClanCommand::RenameWithItem(_) => Topic::ClanRename,
            _ => Topic::Other,
        }
    }

    fn replied(&self, by: CharacterId, topic: Topic, answer: &ClanAnswer) -> Option<SocialInput> {
        match (topic, answer) {
            (Topic::Bank(topic), _) => self.bank_word(by, topic, answer).map(SocialInput::Bank),
            (Topic::Members, ClanAnswer::Clan(Some(state))) => {
                let event = ClanEvent::Members {
                    state: Arc::clone(state),
                    playing: state
                        .members
                        .iter()
                        .map(|member| member.character)
                        .filter(|who| self.playing.contains(who))
                        .collect(),
                };
                Some(SocialInput::Event(crate::social::SocialEvent::Clan(event)))
            }
            (
                Topic::Members
                | Topic::Other
                | Topic::Asked(_)
                | Topic::ClanNotice
                | Topic::ClanRename,
                _,
            ) => None,
        }
    }

    fn refused_about(&self, topic: Topic, reason: SocialRefusal) -> SocialInput {
        match topic {
            Topic::Bank(topic) => SocialInput::Bank(BankWord::Refused(topic, reason)),
            Topic::ClanNotice => match wire::notice_error_code(reason) {
                Some(code) => SocialInput::Event(crate::social::SocialEvent::Clan(
                    ClanEvent::NoticeRefused(code),
                )),
                None => self.refused(reason),
            },
            Topic::ClanRename => SocialInput::Event(crate::social::SocialEvent::Clan(
                ClanEvent::RenameRefused(wire::rename_error_code(reason)),
            )),
            Topic::Members | Topic::Other | Topic::Asked(_) => self.refused(reason),
        }
    }

    fn read(&self, key: ClanKey) -> Reading<Option<ClanState>> {
        let repo = Arc::clone(&self.repo);
        Box::pin(async move {
            match key {
                ClanKey::Clan(id) => repo.read(id).await,
                ClanKey::Of(character) => repo.clan_of(character).await,
            }
        })
    }

    fn replace(&mut self, key: ClanKey, row: Option<ClanState>) -> Vec<CharacterId> {
        let old = match key {
            ClanKey::Clan(id) => self.clans.get(&id).cloned(),
            ClanKey::Of(_) => None,
        };
        // A clan memory held that the database no longer has was disbanded (an answer that was lost).
        if let (ClanKey::Clan(id), Some(_), None) = (key, &old, &row) {
            self.tell_disbanded(id);
        }
        let before: BTreeSet<CharacterId> = match key {
            ClanKey::Clan(id) => self.remove(id).into_iter().collect(),
            ClanKey::Of(_) => BTreeSet::new(),
        };
        let mut changed = before.clone();
        if let ClanKey::Of(character) = key {
            changed.insert(character);
        }
        if let Some(state) = row {
            // A founder's clan is a new one, so nothing newer than this row can be in memory.
            if !(matches!(key, ClanKey::Of(_)) && self.clans.contains_key(&state.clan.id)) {
                let members: Vec<CharacterId> = state.members.iter().map(|m| m.character).collect();
                self.put(state);
                for member in &members {
                    if !before.contains(member) {
                        self.welcome(*member);
                    }
                }
                changed.extend(members);
            }
        }
        // The answer of the change that ended a membership was lost: the socket still has to hear of it.
        if let Some(old) = old {
            for who in before.iter().filter(|who| !self.clan_of.contains_key(who)) {
                self.bank_lock.release(*who);
                let kind = NewsKind::Left(Arc::clone(&old));
                let _ = self.news.send(ClanNews { to: *who, kind });
            }
        }
        changed.into_iter().collect()
    }

    fn take_content(&mut self) -> Vec<CharacterId> {
        let Some(new) = self
            .content_source
            .as_ref()
            .and_then(|source| source.newer_than(&self.content))
        else {
            return Vec::new();
        };
        // The running bonuses of the clans of members in the game, as the old content counts them.
        let played: BTreeSet<ClanId> = self
            .playing
            .iter()
            .filter_map(|member| self.clan_of.get(member).copied())
            .collect();
        let before: Vec<(ClanId, Vec<RunningBonus>)> = played
            .into_iter()
            .filter_map(|id| Some((id, self.running(self.clans.get(&id)?))))
            .collect();
        self.content = new;
        let moved = before.into_iter().filter(|(id, bonuses)| {
            self.clans
                .get(id)
                .is_some_and(|state| self.running(state) != *bonuses)
        });
        let moved: BTreeSet<ClanId> = moved.map(|(id, _)| id).collect();
        let told: Vec<CharacterId> = self
            .playing
            .iter()
            .filter(|member| {
                self.clan_of
                    .get(*member)
                    .is_some_and(|id| moved.contains(id))
            })
            .copied()
            .collect();
        tracing::info!(
            clans = self.clans.len(),
            told = told.len(),
            "the clans work with new content"
        );
        told
    }

    fn project(&self, character: CharacterId) -> SocialUpdate {
        let tag = self.own(character).ok().and_then(|state| {
            let clan = &state.clan;
            Some(Arc::new(ClanTag {
                id: clan.id,
                name: clan.name.clone(),
                authority: member_of(state, character)?.authority,
                grade: clan.grade,
                cape: clan.cape_id,
                // The same number for both clans: that of the one that leads (`guessed` for its own members).
                alliance: self
                    .ally(state)
                    .map(|_| clan.alliance_parent.unwrap_or(clan.id)),
                bonuses: self.running(state),
            }))
        });
        SocialUpdate::Clan(tag)
    }
}
