//! The Clan Bank log window's header on the real clan desk (social-desks-2, K171): `get` is answered from the clan's
//! state in memory, so it reads no diary; the moves (`logs`) read it. The clans are the real owner over a repository
//! that holds one clan and counts its diary reads; World is real, over the repositories in memory.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use std::future::Future;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use jiff::Timestamp;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::clan::{
    Balances, ClanAuthority, ClanCommitted, ClanError, ClanLogRow, ClanMemberRow, ClanRecord,
    ClanRepo, ClanRow, ClanState, Recruitment,
};
use ro_db::{DbError, MemAccountRepo, MemCharacterRepo, MemMarketRepo};
use ro_game::social::clan::{ClanRules, Clans};
use ro_game::social::{SocialRepos, actor};
use ro_game::world::{WorldConfig, WorldDeps, spawn_world};
use ro_server::clan_yard::ClanLook;
use ro_server::clans::ClanDesk;
use ro_social::{BankHeader, ClanService};
use ro_util::{CharacterId, ClanId, Clock, ManualClock};

const QUEUE: NonZeroUsize = NonZeroUsize::new(16).unwrap();
const CLAN: ClanId = ClanId(7);
const LEADER: CharacterId = CharacterId(41);
/// The coins in the clan's bank.
const COINS: i64 = 1_234;

/// One clan in memory, whose diary is never there: every read of it is counted and fails.
#[derive(Debug)]
struct CountedDiary {
    state: ClanState,
    reads: AtomicUsize,
}

impl ClanRepo for CountedDiary {
    fn load_all(&self) -> impl Future<Output = Result<Vec<ClanState>, DbError>> + Send {
        std::future::ready(Ok(vec![self.state.clone()]))
    }

    fn read(&self, id: ClanId) -> impl Future<Output = Result<Option<ClanState>, DbError>> + Send {
        std::future::ready(Ok((id == self.state.clan.id).then(|| self.state.clone())))
    }

    fn clan_of(
        &self,
        member: CharacterId,
    ) -> impl Future<Output = Result<Option<ClanState>, DbError>> + Send {
        let is_member = self.state.members.iter().any(|m| m.character == member);
        std::future::ready(Ok(is_member.then(|| self.state.clone())))
    }

    fn log(
        &self,
        _id: ClanId,
        _before: Option<i64>,
        _limit: i64,
    ) -> impl Future<Output = Result<Vec<ClanLogRow>, DbError>> + Send {
        self.reads.fetch_add(1, Ordering::SeqCst);
        std::future::ready(Err(DbError::Connect("no diary in this test".to_owned())))
    }

    fn commit(
        &self,
        _record: &ClanRecord,
    ) -> impl Future<Output = Result<ClanCommitted, ClanError>> + Send {
        std::future::ready(Err(ClanError::Conflict("no change in this test")))
    }
}

fn clan() -> ClanState {
    let founded = Timestamp::from_second(1_790_000_000).unwrap();
    ClanState {
        clan: ClanRow {
            id: CLAN,
            name: "Bankers".to_owned(),
            nation: 1,
            type_flag: 0,
            grade: 0,
            notice: String::new(),
            recruitment: Recruitment {
                description: String::new(),
                application_type: 0,
                minimum_level: 1,
                minimum_points: 0,
            },
            symbol: 1,
            leader: LEADER,
            cape_id: None,
            alliance_parent: None,
            alliance_left_at: None,
            balances: Balances {
                bank_gold: COINS,
                ..Balances::default()
            },
            premium_ends_at: None,
            is_premium_nation_change_used: false,
            created_at: founded,
            name_changed_at: None,
            pending_name: None,
            pending_name_at: None,
        },
        members: vec![ClanMemberRow {
            character: LEADER,
            authority: ClanAuthority::Leader,
            joined_at: founded,
            donated: Balances::default(),
            name: "leader".to_owned(),
            class: 1,
            level: 1,
            awake_level: 0,
            logged_out_at: None,
        }],
        applications: Vec::new(),
        buildings: Vec::new(),
        materials: Vec::new(),
        bank: Vec::new(),
    }
}

/// social-desks-2: the header of the Clan Bank log window comes from the clan's state alone; the desk reads no
/// diary for it. The moves of the same window do read the diary, which shows the count sees the desk's reads.
#[tokio::test]
async fn the_clan_bank_header_reads_no_diary() {
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts, clock.clone()));
    let world = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: QUEUE,
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(31)),
            characters: characters.clone(),
        },
    )
    .handle;
    let repo = Arc::new(CountedDiary {
        state: clan(),
        reads: AtomicUsize::new(0),
    });
    let market = Arc::new(MemMarketRepo::new(characters.clone()));
    let content = ro_content::ContentHandle::new(common::content());
    let rules = ClanRules::default();
    let owner = Clans::load(repo.clone(), content.snapshot(), rules)
        .await
        .unwrap();
    let (clans, _task) = actor::spawn(
        owner,
        actor::ActorDeps {
            route: Arc::new(world.clone()),
            commits: Arc::new(SocialRepos::new(repo.clone(), market)),
            clock: clock.clone(),
            queue: QUEUE,
        },
    );
    let look = ClanLook {
        rules,
        content,
        clock: clock.clone(),
    };
    let desk = ClanDesk::new(clans, repo.clone(), world, characters, look);

    assert_eq!(
        desk.bank_header(LEADER.0).await,
        Some(BankHeader {
            coins: COINS,
            is_premium: false,
        })
    );
    assert_eq!(repo.reads.load(Ordering::SeqCst), 0, "no diary is read");
    assert_eq!(
        desk.bank_log(LEADER.0, None).await,
        None,
        "the moves need the diary, which is not there"
    );
    assert_eq!(
        repo.reads.load(Ordering::SeqCst),
        1,
        "vacuum guard: a read of the desk is counted"
    );
}
