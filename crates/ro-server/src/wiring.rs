//! The Phase 1 wiring (R-ARCH-5: the only place the game crates meet): World behind the login API
//! ([`LoginGateway`]) and the side services ([`SessionDirectory`]), the admin views and the
//! `shutdown` command, and the start of the game in the boot order of plan Task 34:
//!
//! game-server rows (K116) → content → quest scripts → event scripts → persistence writer → the rooms of the
//! last run released → World → (every listener bound, admin API) → the instances of the zones the zone
//! endpoints serve → the events of the last run ended or resumed → the rankings → zone endpoints → side services → login API
//! last, so no login is served before World and the instances run. Every address and
//! port comes from the game-server rows ([`crate::network`]).
//!
//! Every listener is bound before any instance starts, so a taken port (a Node server still
//! running, K38) stops the boot before anything serves; the error names the service and the port
//! ([`BootError::Listen`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::SocketAddr;
use std::num::NonZeroUsize;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::account_panel::{ASKED_QUEUE, PanelBridge, ResetWarnings, tell_of_resets};
use crate::dev_commands::{DEV_SEND_POSITION, register_dev_commands};
use futures::future::BoxFuture;
use metrics_exporter_prometheus::PrometheusHandle;
use rand::rngs::{StdRng, SysRng};
use rand::{CryptoRng, SeedableRng};
use ro_admin::{AdminError, AdminEvent, AdminHandle, CommandRegistry, LogTail, View, spawn_admin};
use ro_content::{Content, ContentHandle};
use ro_db::moderation::PgModeration;
use ro_db::{
    AccountEventKind, AccountEventSource, CharacterRepo, CharacterRow, HuntingRaceRepo,
    LuckyDrawRepo, NewAccountEvent, PasswordHasher, PgAccountEvents, PgAccountPanel, PgAccountRepo,
    PgCharacterRepo, PgItemRepo, PgPool, PgServerSettings, ServerSettingsRepo,
};
use ro_game::channel_load::{ChannelPools, REVIEW_EVERY, spawn_channel_review};
use ro_game::event::dungeon::desk::{
    DungeonDeps, DungeonRules, dungeon_prices, spawn_dungeon_desk,
};
use ro_game::event::dungeon::parties::{WorldParties, spawn_party_watch};
use ro_game::event::dungeon::port::{ClanRooms, DungeonInput};
use ro_game::gm::GmContext;
use ro_game::instance::{
    ActorIdRange, InstanceDef, InstanceHandle, InstanceId, InstanceInput, InstanceLinks,
};
use ro_game::item::CsprngSerials;
use ro_game::item::service::{TotpSource, spawn_seal_desk_with_totp};
use ro_game::moderation::report::{PgReportStore, spawn_reports};
use ro_game::movement::{MovementConfig, SpeedCheckConfig};
use ro_game::persist::{PersistHandle, spawn_writer_with};
use ro_game::player::points::PointCalendar;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::reward::desk::spawn_reward_desk;
use ro_game::server_number::ServerNumber;
use ro_game::server_zone::ServerZone;
use ro_game::violation_policy::past_ledgers;
use ro_game::world::event::runs::PgRunLedger;
use ro_game::world::event::schedule::EventZone;
use ro_game::world::event::service::{EventDeps, EventDirectorHandle, EventService};
use ro_game::world::event::{
    PgRoomLedger, ReleasedRooms, RoomKeeper, RoomLedger, release_rooms_of_last_run,
};
use ro_game::world::ranking::ledger::PgRankingLedger;
use ro_game::world::ranking::period::SeasonRule;
use ro_game::world::ranking::service::{RankingDeps, RankingHandle, RankingService};
use ro_game::world::{
    ChannelEntry, ChannelKey, ChannelNo, ChannelOpen, EndpointId, Presence, PresenceUpdate,
    RoomDeps, RoomLimits, SessionAccount, SessionDoor, TransferPort, WorldDeps, WorldError,
    WorldHandle, WorldTransfers, channel_name, spawn_world_with_rooms,
};
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{
    EndpointError, TcpEndpoint, TcpEndpointDeps, TcpSessionDeps, UdpEndpoint, UdpEndpointDeps,
    UeConnector, ZoneEndpointConfig,
};
use ro_login::panel::editor::{EditorDeps, EditorState};
use ro_login::panel::{PanelDeps, PanelState};
use ro_login::{
    GatewayError, LoginConfig, LoginDeps, LoginError, LoginListeners, LoginState, WorldGateway,
    ZoneTicket,
};
use ro_net_tcp::{CipherKey, TcpConn};
use ro_protocol::facts;
use ro_protocol::socketio::Service;
use ro_protocol::wire_dump::WireDump;
use ro_social::{ActorDirectory, ClanCharacter, PresenceSink, SocialError, SocialServer};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, Clock, SystemClock, ZoneId};
use serde_json::json;
use tokio::sync::{broadcast, watch};

use crate::boot::{BootError, BootStep, Pools};
use crate::bosses::ClanBosses;
use crate::channel_starter::{ServerChannels, boot_channels};
use crate::chat_directory::PeerChatDirectory;
use crate::config::{Config, Mode};
use crate::content_editor::{ContentDesk, EditorBridge};
use crate::event_scripts::{EVENT_RELOAD_COMMAND, event_reload_handler, load_event_scripts};
use crate::game_server_admin::register_game_server_admin;
use crate::games::{Games, GamesDesk};
use crate::gm_audit::spawn_gm_audit;
use crate::kick_log::{past_kicks, spawn_kick_log};
use crate::kings::Kings;
use crate::logging::subsystem;
use crate::logging::wire::start_wire_log;
use crate::maintenance::{StateCell, register_state_commands};
use crate::marketplace;
use crate::moderation::{self, ChatPresence, Moderation};
use crate::network::{
    Network, PlannedChannel, channel_capacities, check_channel_wire_numbers, check_lone_channels,
};
use crate::outage::{OutagePhase, watch_outage};
use crate::rooms::{
    InstanceFactory, InstanceNumbers, ServerRooms, closed_events, room_channels, room_endpoints,
    room_only_zones, room_zones,
};
use crate::shutdown::{ShutdownLatch, StopCause, leave_wait};
use crate::social_services::{self, SocialServices};
use crate::tasks::{GameTask, WatchedTask};

/// The admin command that requests the shutdown (K94 P8: the same path as the signals).
pub const SHUTDOWN_COMMAND: &str = "shutdown";

// P9-411: the parts of the wiring, one file each; every item keeps its path `crate::wiring::<name>`. The start of
// the game (`start.rs`) calls its stages: the listeners and numbers (`listen.rs`), the admin commands
// (`registry.rs`), the channels, purges and machine log (`upkeep.rs`), the dungeons, games, events and rankings
// (`play.rs`), the side services (`serve.rs`) and the login API with its windows (`login_stage.rs`).
mod admin_api;
mod game;
mod listen;
mod login_api;
mod login_stage;
mod play;
mod registry;
mod serve;
mod side;
mod start;
mod upkeep;

pub use self::admin_api::*;
pub use self::game::*;
use self::listen::*;
pub use self::login_api::*;
use self::login_stage::*;
use self::play::*;
use self::registry::*;
use self::serve::*;
pub use self::side::*;
pub(crate) use self::start::*;
use self::upkeep::*;

#[cfg(test)]
mod tests;
