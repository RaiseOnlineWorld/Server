//! The friends and the party board of the server (Phase 6 Tasks 8 and 14): their two tasks in `ro-game`, the
//! clan sockets of `ro-social`, and World between them ([`start`]).

use std::num::NonZeroUsize;
use std::sync::Arc;

use futures::future::BoxFuture;
use rand::CryptoRng;
use ro_content::ZoneTable;
use ro_db::FriendRepo;
use ro_game::moderation::punishment::Forbidden;
use ro_game::social::companions::{Companions, follow};
use ro_game::social::finder::{
    self, Board, Draft, Entry, Filter, FinderHandle, FinderRefusal, FinderRules,
};
use ro_game::social::friend::{
    self, Friend, FriendAnswer, FriendCommand, FriendDeps, FriendHandle, FriendRules, FriendSocket,
    Invitation,
};
use ro_game::world::WorldHandle;
use ro_social::{
    BoardAnswer, BoardAsk, BoardEntry, CompanionDesk, CompanionSockets, FriendEntry, FriendsAnswer,
    FriendsAsk,
};
use ro_util::{CharacterId, Clock};

use crate::moderation::is_refused;

/// What [`start`] needs.
pub struct CompanionParts<'a, R> {
    /// World.
    pub world: &'a WorldHandle,
    /// The clan sockets.
    pub sockets: CompanionSockets,
    /// The friend lists.
    pub friends: Arc<R>,
    /// The zones, for their names.
    pub zones: &'a ZoneTable,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// Draws the names of invitations.
    pub rng: Box<dyn CryptoRng + Send>,
    /// The messages that wait for each of the two tasks.
    pub queue: NonZeroUsize,
}

/// Starts both services and lets the clan sockets reach them. Call it after World and the side services
/// are there and before a player can enter; hand the result to the instances
/// (`WorldTransfers::with_companions`). At the end [`FriendHandle::stop`] waits for the running changes,
/// before the database pool closes.
pub fn start<R: FriendRepo + 'static>(parts: CompanionParts<'_, R>) -> Companions {
    let clock = Arc::clone(&parts.clock);
    let (friends, _) = friend::spawn(FriendDeps {
        repo: parts.friends,
        socket: Arc::new(Sockets(parts.sockets.clone())),
        clock: Arc::clone(&parts.clock),
        rng: parts.rng,
        rules: FriendRules::default(),
        queue: parts.queue,
    });
    let names = finder::zone_names(parts.zones.definitions());
    let board = Board::new(FinderRules::default(), names);
    let route = Arc::new(parts.world.clone());
    let (finder, _) = finder::spawn(board, route, parts.clock, parts.queue);
    let companions = Companions { friends, finder };
    tokio::spawn(follow(parts.world.clone(), companions.clone()));
    let desk = Desk::new(companions.clone(), parts.world.clone(), clock);
    parts.sockets.open(Arc::new(desk));
    companions
}

/// The clan sockets as the friends need them.
#[derive(Debug)]
struct Sockets(CompanionSockets);

impl FriendSocket for Sockets {
    fn invite(&self, to: CharacterId, invitation: &Invitation) -> bool {
        self.0.invite(to.0, &invitation.name, &invitation.hash)
    }

    fn list_changed(&self, to: CharacterId) {
        self.0.list_changed(to.0);
    }
}

/// What the window of the party board shows a punished player (ours; the game writes the client's own line
/// beside it).
pub const PUNISHED_TEXT: &str = "You may not do this while you are punished.";

/// The two services as the clan sockets need them.
pub struct Desk {
    services: Companions,
    /// Who may not enter the board (Phase 6 Task 19).
    world: WorldHandle,
    clock: Arc<dyn Clock>,
}

impl Desk {
    /// A desk before `services`, whose askers `world` knows.
    pub fn new(services: Companions, world: WorldHandle, clock: Arc<dyn Clock>) -> Self {
        Self {
            services,
            world,
            clock,
        }
    }
}

impl CompanionDesk for Desk {
    fn friends(&self, by: i64, ask: FriendsAsk) -> BoxFuture<'static, FriendsAnswer> {
        Box::pin(ask_friends(
            self.services.friends.clone(),
            CharacterId(by),
            ask,
        ))
    }

    fn board(&self, by: i64, ask: BoardAsk) -> BoxFuture<'static, BoardAnswer> {
        let finder = self.services.finder.clone();
        let (world, clock) = (self.world.clone(), Arc::clone(&self.clock));
        Box::pin(async move {
            let player = CharacterId(by);
            // The title is a line everybody reads.
            if matches!(ask, BoardAsk::Enter(_))
                && (is_refused(&world, clock.as_ref(), player, Forbidden::Party).await
                    || is_refused(&world, clock.as_ref(), player, Forbidden::Speech).await)
            {
                return BoardAnswer::Refused(PUNISHED_TEXT.to_owned());
            }
            ask_board(finder, CharacterId(by), ask)
                .await
                .unwrap_or_else(|reason| BoardAnswer::Refused(reason.text().to_owned()))
        })
    }
}

/// Carries out `ask` and reads the list after it, which the client needs after every line.
async fn ask_friends(friends: FriendHandle, by: CharacterId, ask: FriendsAsk) -> FriendsAnswer {
    let command = match ask {
        FriendsAsk::List => None,
        FriendsAsk::Invite(name) => Some(FriendCommand::Invite(name)),
        FriendsAsk::Accept(hash) => Some(FriendCommand::Accept(hash)),
        FriendsAsk::Remove(entry) => Some(FriendCommand::Remove(CharacterId(entry))),
    };
    let mut text = None;
    if let Some(command) = command {
        text = match friends.ask(by, command).await {
            Ok(FriendAnswer::Added { name }) if !name.is_empty() => {
                Some(format!("{name} is your friend now."))
            }
            // The client writes its own line for an invitation, and a removal shows in the list.
            Ok(_) => None,
            Err(reason) => Some(reason.text().to_owned()),
        };
    }
    let list = match friends.ask(by, FriendCommand::List).await {
        Ok(FriendAnswer::List(list)) => Some(list.into_iter().map(friend_entry).collect()),
        Ok(_) => None,
        Err(reason) => {
            text.get_or_insert_with(|| reason.text().to_owned());
            None
        }
    };
    FriendsAnswer { text, list }
}

fn friend_entry(friend: Friend) -> FriendEntry {
    FriendEntry {
        character: friend.character.0,
        name: friend.name,
        class: friend.class,
        level: friend.level,
        is_online: friend.is_online,
        since: friend.since.to_string(),
    }
}

async fn ask_board(
    finder: FinderHandle,
    by: CharacterId,
    ask: BoardAsk,
) -> Result<BoardAnswer, FinderRefusal> {
    Ok(match ask {
        BoardAsk::List(filter) => {
            let filter = Filter {
                page: filter.page,
                text: filter.search,
                zone: filter.zone,
                min_level: filter.min_level,
                max_level: filter.max_level,
            };
            let page = finder.search(by, filter).await?;
            let entries = page.entries.into_iter().map(board_entry).collect();
            BoardAnswer::Page(entries, count(page.pages))
        }
        BoardAsk::Enter(draft) => {
            let draft = Draft {
                title: draft.title,
                purpose: draft.purpose,
                class: draft.class,
                min_level: draft.min_level,
                max_level: draft.max_level,
            };
            finder.publish(by, draft).await?;
            BoardAnswer::Entered
        }
        // Gone already is as good: the window waits for the word.
        BoardAsk::Leave => {
            finder.withdraw(by).await?;
            BoardAnswer::Left
        }
        BoardAsk::State => BoardAnswer::State(i32::from(u8::from(finder.state(by).await?))),
    })
}

fn board_entry(entry: Entry) -> BoardEntry {
    let seek_open = i32::from(u8::from(entry.state()));
    BoardEntry {
        character: entry.card.character.0,
        name: entry.card.name,
        class: i32::from(entry.card.class),
        level: entry.card.level,
        awake_level: entry.card.awake_level,
        nation: i32::from(entry.card.nation),
        zone_id: entry.zone.0,
        zone: entry.zone_name,
        title: entry.title,
        is_leader: entry.is_leader,
        seek_open,
        purpose: i32::from(u8::from(entry.purpose)),
        wanted_class: i32::from(entry.class),
        min_level: entry.min_level,
        max_level: entry.max_level,
        members: (count(entry.members), count(entry.places)),
    }
}

fn count(number: usize) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}
