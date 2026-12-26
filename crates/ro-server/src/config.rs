//! Server configuration: a TOML file plus environment overrides, validated at load time.

use std::fmt;
use std::net::SocketAddr;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use anyhow::{Context, bail};
use confique::Config as _;
use ro_game::equipment::ItemsConfig;
use ro_game::instance::{ActorIdRange, InstanceConfig};
use ro_game::movement::{MovementSettings, SpeedCheckConfig};
use ro_game::npc::NpcConfig;
use ro_game::party::PartyRules;
use ro_game::persist::PersistConfig;
use ro_game::quest::rules::QuestSettings;
use ro_game::quest::wheel::WheelSettings;
use ro_game::server_zone::ServerZone;
use ro_game::world::WorldConfig;
use ro_game::zone::EndpointLimits;
use ro_game::zone::remote_actors::InterestTuning;
use ro_net_tcp::TcpLimits;
use ro_protocol::enums::EPremiumType;
use ro_protocol::facts;
use ro_script::ScriptLimits;
use ro_util::ClientBuild;
use serde::{Deserialize, Deserializer};

use crate::logging::ring::MAX_RING_LINES;

/// Lowest `tick_hz`: the game state's property updates go out at `udp.net_update_hz` (10 Hz,
/// observed), one per `tick_hz / net_update_hz` ticks; a slower tick could not keep that rate.
pub const MIN_TICK_HZ: u32 = positive_u32(facts::UDP_NET_UPDATE_HZ);

/// A positive integer fact as `u32`; out of range fails the build.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
const fn positive_u32(value: i64) -> u32 {
    assert!(
        value > 0 && value <= u32::MAX as i64,
        "fact out of u32 range"
    );
    value as u32
}

/// Highest `tick_hz`: tokio's timer has a resolution of 1 ms, so a tick period below 1 ms cannot
/// be kept.
pub const MAX_TICK_HZ: u32 = 1000;

/// The minutes of a day: `daily_reset_minute_utc` stays below.
const MINUTES_PER_DAY: u16 = 1_440;

/// Deployment mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Local development.
    Development,
    /// Production.
    Production,
}

impl Mode {
    /// The mode as written in the configuration (`development`, `production`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Production => "production",
        }
    }
}

/// A secret string. Its `Debug` output never shows the value (R-SEC-1);
/// the only way to read it is [`Secret::expose`].
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wraps a value. Exists for tests and programmatic `Config` construction; real configuration
    /// reaches a `Secret` only through serde (file or environment).
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The secret value in clear text. Never log or print the result.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(Self)
    }
}

/// The keys decision K116 moved from the config files into the game-server tables:
/// `(section, key, where it lives now)`, an empty key naming a whole section. A file that still
/// holds one is refused, naming the key and its table.
pub const REMOVED_KEYS: &[(&str, &str, &str)] = &[
    (
        "login",
        "bind",
        "game.game_server_listener (service login_tls)",
    ),
    (
        "login",
        "dev_bind",
        "game.game_server_listener (service login_dev)",
    ),
    (
        "login",
        "server_id",
        "the top-level key server_id and game.game_server",
    ),
    ("login", "server_name", "game.game_server.name"),
    ("login", "lan_public_ip", "game.game_server.lan_public_ip"),
    ("social", "bind_ip", "game.game_server_listener.listen_ip"),
    (
        "social",
        "chat_auction_ports",
        "game.game_server_listener (service chat_auction)",
    ),
    (
        "social",
        "clan_ports",
        "game.game_server_listener (services clan, clan_http)",
    ),
    (
        "social",
        "subevent_ports",
        "game.game_server_listener (service subevent)",
    ),
    (
        "social",
        "game_events_ports",
        "game.game_server_listener (service game_events)",
    ),
    ("social", "shard_name", "game.game_server.shard_name"),
    (
        "zone_endpoints",
        "",
        "game.game_server_zone_endpoint and game.game_server_endpoint_zone",
    ),
    (
        "zone_endpoint_limits",
        "tcp_max_connections",
        "game.game_server_zone_endpoint.max_connections",
    ),
];

/// The default `server_id`: the development row's id (K91 (8), guessed; one source with the seed,
/// `ro_db::DEVELOPMENT_SERVER_ID`). confique needs a literal default, so `Config::server_id` writes
/// it once more; a test ties the two.
pub const DEFAULT_SERVER_ID: i32 = ro_db::DEVELOPMENT_SERVER_ID;

/// Top-level server configuration. Network addresses and ports are not part of it: they are the
/// rows of the game server `server_id` selects (K116, [`crate::network`]).
#[derive(Debug, confique::Config)]
pub struct Config {
    /// The client build this server serves.
    pub client_build: ClientBuild,
    /// Deployment mode.
    pub mode: Mode,
    /// The `game.game_server` row this process runs (K116); 1 by default.
    #[config(default = 1)]
    pub server_id: i32,
    /// Instance ticks per second, [`MIN_TICK_HZ`]..=[`MAX_TICK_HZ`]. 30 per K91 (2), `guessed`
    /// (docs/phase-1/guessed-values.md).
    #[config(default = 30)]
    pub tick_hz: u32,
    /// The folder of the ground-height grids (Phase 4 Task 4b, K182): one subfolder per client
    /// build, `<zones_dir>/<client_build>/manifest.json` (`docs/phase-4/ground-height.md` section
    /// 7). A missing or refused grid leaves its level without ground data (its NPCs keep their
    /// height, logged at boot). Relative paths start at the working directory, like `log.dir`.
    #[config(default = "data/zones")]
    pub zones_dir: PathBuf,
    /// The folder of the event scripts (Phase 7 Task 6, `docs/tools/event-scripts.md`). It must register every
    /// event of the content exactly once, or the boot stops. Read again by the admin command
    /// `event_reload`. Relative paths start at the working directory.
    #[config(default = "scripts/lua/events")]
    pub event_scripts_dir: PathBuf,
    /// The folder of the quest scripts (Phase 5 Task 12b, `docs/tools/scripts.md`). It must register every
    /// quest of the content exactly once, or the boot stops. Read again by the admin command `reloadlua`.
    /// Relative paths start at the working directory.
    #[config(default = "scripts/lua/quests")]
    pub quest_scripts_dir: PathBuf,
    /// The items nobody may name in a buy order of the marketplace (Phase 6 Task 17): one item or one range
    /// `first-last` a line. The default is the list the official server named on 2026-12-10. Empty: every
    /// item may be ordered, as with a file that cannot be read (an `error` line at boot). Relative paths
    /// start at the working directory.
    #[config(default = "config/market-not-ordered.txt")]
    pub market_not_ordered_file: PathBuf,
    /// The folder of the web shop's design (Phase 4 Task 28, K203): the local copy of the official
    /// shop, whose styles and pictures the shop's page serves at run time (never committed). Empty, the
    /// default: the shop is off (a boot line says so) and its host gets the login API's 404. A folder
    /// that does not exist leaves the page with our own styles and no pictures. Relative paths
    /// start at the working directory.
    #[config(default = "")]
    pub web_shop_dir: PathBuf,
    /// The host name of the web shop: the client's hard-coded shop URL names it
    /// (`docs/phase-4/re-premium.md` B9); requests of this `Host` on the login listener go to the
    /// shop.
    #[config(default = "shop.riseonlineworld.com")]
    pub web_shop_host: String,
    /// How many hours the server's local time is ahead of UTC (-12 to 14). The end of an item, a binding,
    /// a registered animal and a premium is sent in it, as the official server (UTC+3) does
    /// (`docs/phase-4/wire-times.md`); storage and every check stay in UTC.
    #[config(default = 3)]
    pub server_utc_offset_hours: i8,
    /// The daily reset, in minutes after midnight UTC (0 to 1439): the quests' daily reset and the helper's
    /// day (K219 (5): 22:00 server time, UTC+3; P9-355).
    #[config(default = 1140)]
    pub daily_reset_minute_utc: u16,
    /// Database settings.
    #[config(nested)]
    pub db: DbConfig,
    /// Admin API settings.
    #[config(nested)]
    pub admin: AdminConfig,
    /// Chat settings.
    #[config(nested)]
    pub chat: ChatConfig,
    /// Logging settings.
    #[config(nested)]
    pub log: LogConfig,
    /// `[login]`: the login API's TLS files and session lifetime (ro-login).
    pub login: LoginSection,
    /// `[social]`: the side services' connection cap (ro-social).
    pub social: SocialSection,
    /// `[social_tls]`: certificate and key of the side services' TLS listeners (K91 item 11:
    /// `certs/`; the certificate must cover every side-service host).
    pub social_tls: ro_social::TlsConfig,
    /// `[world]`: World (ro-game).
    pub world: WorldConfig,
    /// `[instance]`: the instances (ro-game), with the top-level `tick_hz`.
    pub instance: InstanceSection,
    /// `[persistence]`: the persistence queue and writer (ro-game, spec 11.4).
    pub persistence: PersistConfig,
    /// `[net]`: limits of every zone TCP connection (ro-net-tcp).
    pub net: TcpLimits,
    /// `[speed_check]`: the tolerance of the server-side speed check of client moves (ro-game;
    /// K91 (6) +25 % over a 1 s window, K108; `guessed`).
    pub speed_check: SpeedCheckConfig,
    /// `[movement]`: the move history, the policy of each refused move kind (`log` or `correct`;
    /// `kick` is refused, K113 Q8) and the correction rate (ro-game, Phase 2 Task 22; guessed).
    pub movement: MovementSettings,
    /// `[interest]`: interest management of every instance (ro-game, spec 9.5, Phase 2 Task 19):
    /// grid, cap, update period, open budget, relevant timeout and the level classes opened at the
    /// join without relevancy facts (guessed); the radii are the catalog's relevancy facts.
    pub interest: InterestTuning,
    /// `[npc]`: the spawned NPCs of every instance (ro-game, Phase 3 Task 18): the instance size the
    /// boot warns above (guessed).
    pub npc: NpcConfig,
    /// `[items]`: the equip fallback of K102 (ro-game, Phase 3 Task 22, D-3): `permissive_equip`
    /// accepts every equip into a range-checked slot without the equip rules; `false` in both
    /// committed configurations since the E2E-A fix round (the rules have landed).
    pub items: ItemsConfig,
    /// `[zone_endpoint_limits]` (optional): the timers and queue sizes of every zone endpoint; the
    /// connection cap is the row's `max_connections` (K116). Absent: [`ZoneEndpointLimits::default`].
    pub zone_endpoint_limits: Option<ZoneEndpointLimits>,
    /// `[[channel_capacity]]` (optional): the seats of single channels (K34; a tunable, not a
    /// network value, K116). A channel without an entry has `world.instance_capacity`. Every entry
    /// must name an enabled channel row of this server (checked at boot,
    /// `network::channel_capacities`).
    pub channel_capacity: Option<Vec<ChannelCapacity>>,
    /// `[quest]`: our own rules of the quests (Phase 5, P9-294; `guessed`).
    pub quest: QuestSection,
    /// `[quest_wheel]`: the conditions of the quest wheel (K227 (4), P9-355).
    pub quest_wheel: QuestWheelSection,
    /// `[party]`: the numbers of the party rules (Phase 5 Task 7, P9-294).
    pub party: PartySection,
    /// `[quest_script_limits]`: the limits of the quest scripts' host (Phase 5 Task 4, P9-294; `guessed`).
    pub quest_script_limits: QuestScriptLimitsSection,
}

/// The `[quest]` section: our own rules of the quests ([`QuestSettings`], P9-294). Every value is
/// `guessed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestSection {
    /// The most accepted quests. No client code enforces a limit; the quest list has the text "You can have 5
    /// quest at max".
    pub maximum_accepted: usize,
    /// How long an accept waits for the scripts of an instance that has no script time left, in
    /// milliseconds.
    pub script_wait_ms: u64,
}

/// Whole milliseconds of `duration`; a duration beyond `u64` milliseconds is the largest.
fn whole_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl Default for QuestSection {
    /// The values of the committed configuration files: [`QuestSettings::default`] (`config.rs` tests hold
    /// them equal). For code that builds a [`Config`] by hand, such as tests.
    fn default() -> Self {
        let rules = QuestSettings::default();
        Self {
            maximum_accepted: rules.maximum_accepted,
            script_wait_ms: whole_ms(rules.script_wait),
        }
    }
}

impl QuestSection {
    fn validate(&self) -> anyhow::Result<()> {
        if self.maximum_accepted == 0 {
            bail!("quest.maximum_accepted must be greater than 0");
        }
        if self.script_wait_ms == 0 {
            bail!("quest.script_wait_ms must be greater than 0");
        }
        Ok(())
    }
}

/// The `[quest_wheel]` section: the conditions of the quest wheel ([`WheelSettings`], K227 (4), P9-355). The
/// committed files hold the official conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestWheelSection {
    /// The lowest level that may spin (84).
    pub minimum_level: i32,
    /// The premium that does not open the wheel, as its number in `EPremiumType` (1, Elite).
    #[serde(deserialize_with = "premium_type")]
    pub excluded_premium: EPremiumType,
    /// Hours from a turn-in to the next spin (24).
    pub wait_hours_after_success: u32,
    /// Hours from the end of a quest that was not finished to the next spin (48).
    pub wait_hours_after_failure: u32,
    /// No spin while another quest against players is accepted (`true`).
    pub excludes_player_kill_quest: bool,
}

/// A premium type given as its number.
fn premium_type<'de, D: Deserializer<'de>>(deserializer: D) -> Result<EPremiumType, D::Error> {
    let number = u8::deserialize(deserializer)?;
    EPremiumType::try_from(number).map_err(|number| {
        serde::de::Error::custom(format_args!(
            "{number} is not a premium type (EPremiumType)"
        ))
    })
}

impl Default for QuestWheelSection {
    /// The values of the committed configuration files: [`WheelSettings::default`].
    fn default() -> Self {
        let rules = WheelSettings::default();
        Self {
            minimum_level: rules.minimum_level,
            excluded_premium: rules.excluded_premium,
            wait_hours_after_success: rules.wait_hours_after_success,
            wait_hours_after_failure: rules.wait_hours_after_failure,
            excludes_player_kill_quest: rules.excludes_player_kill_quest,
        }
    }
}

impl QuestWheelSection {
    /// The rules of the wheel.
    pub fn settings(&self) -> WheelSettings {
        WheelSettings {
            minimum_level: self.minimum_level,
            excluded_premium: self.excluded_premium,
            wait_hours_after_success: self.wait_hours_after_success,
            wait_hours_after_failure: self.wait_hours_after_failure,
            excludes_player_kill_quest: self.excludes_player_kill_quest,
        }
    }

    fn validate(&self) -> anyhow::Result<()> {
        if self.minimum_level < 1 {
            bail!(
                "quest_wheel.minimum_level {} is below 1",
                self.minimum_level
            );
        }
        Ok(())
    }
}

/// The `[party]` section: the numbers of the party rules ([`PartyRules`], P9-294). The size is the official
/// one; every other value is `guessed` (`docs/phase-6/re-party.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartySection {
    /// The most members of a party (8 on the official server).
    pub maximum_members: usize,
    /// How long an invite can be accepted, in seconds.
    pub invite_lifetime_s: u64,
    /// How long a member that is not in the game keeps its place, in seconds (K223 (3)).
    pub absence_grace_s: u64,
    /// The least time between two reports of one member's health and mana to World, in milliseconds.
    pub vitals_interval_ms: u64,
}

impl Default for PartySection {
    /// The values of the committed configuration files: [`PartyRules::default`].
    fn default() -> Self {
        let rules = PartyRules::default();
        Self {
            maximum_members: rules.maximum_members,
            invite_lifetime_s: rules.invite_lifetime.as_secs(),
            absence_grace_s: rules.absence_grace.as_secs(),
            vitals_interval_ms: whole_ms(rules.vitals_interval),
        }
    }
}

impl PartySection {
    /// The rules of World's party book.
    pub fn rules(&self) -> PartyRules {
        PartyRules {
            maximum_members: self.maximum_members,
            invite_lifetime: Duration::from_secs(self.invite_lifetime_s),
            absence_grace: Duration::from_secs(self.absence_grace_s),
            vitals_interval: Duration::from_millis(self.vitals_interval_ms),
        }
    }

    fn validate(&self) -> anyhow::Result<()> {
        if self.maximum_members < 2 {
            bail!(
                "party.maximum_members {} is below 2: a party has two members at least",
                self.maximum_members
            );
        }
        for (key, value) in [
            ("party.invite_lifetime_s", self.invite_lifetime_s),
            ("party.absence_grace_s", self.absence_grace_s),
            ("party.vitals_interval_ms", self.vitals_interval_ms),
        ] {
            if value == 0 {
                bail!("{key} must be greater than 0");
            }
        }
        Ok(())
    }
}

/// The `[quest_script_limits]` section: the limits of the quest scripts' host ([`ScriptLimits`], P9-294).
/// Every value is ours (`guessed`); a step is one interrupt of Luau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestScriptLimitsSection {
    /// The steps of one call.
    pub call_steps: u64,
    /// The steps of one instance per tick.
    pub tick_steps: u64,
    /// When the calls of a tick have taken this long, the next ones wait for the next tick, in
    /// milliseconds.
    pub tick_time_ms: u64,
    /// Ends a call that ran this long although it did not use up its steps, in milliseconds.
    pub call_backstop_ms: u64,
    /// The memory one call may add, in bytes.
    pub call_bytes: usize,
    /// The memory of one VM, in bytes.
    pub vm_bytes: usize,
    /// The steps of one file while it is loaded and checked.
    pub load_steps: u64,
    /// The backstop of one file while it is loaded, in milliseconds.
    pub load_backstop_ms: u64,
    /// The most requests of one hook.
    pub call_actions: usize,
    /// The cost units one hook may spend on API functions.
    pub call_cost: u32,
}

impl Default for QuestScriptLimitsSection {
    /// The values of the committed configuration files: [`ScriptLimits::default`].
    fn default() -> Self {
        let limits = ScriptLimits::default();
        Self {
            call_steps: limits.call_steps,
            tick_steps: limits.tick_steps,
            tick_time_ms: whole_ms(limits.tick_time),
            call_backstop_ms: whole_ms(limits.call_backstop),
            call_bytes: limits.call_bytes,
            vm_bytes: limits.vm_bytes,
            load_steps: limits.load_steps,
            load_backstop_ms: whole_ms(limits.load_backstop),
            call_actions: limits.call_actions,
            call_cost: limits.call_cost,
        }
    }
}

impl QuestScriptLimitsSection {
    /// The limits of the script host.
    pub fn limits(&self) -> ScriptLimits {
        ScriptLimits {
            call_steps: self.call_steps,
            tick_steps: self.tick_steps,
            tick_time: Duration::from_millis(self.tick_time_ms),
            call_backstop: Duration::from_millis(self.call_backstop_ms),
            call_bytes: self.call_bytes,
            vm_bytes: self.vm_bytes,
            load_steps: self.load_steps,
            load_backstop: Duration::from_millis(self.load_backstop_ms),
            call_actions: self.call_actions,
            call_cost: self.call_cost,
        }
    }
}

/// One `[[channel_capacity]]` entry: the seats of channel `channel` of zone `zone`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelCapacity {
    /// The zone's main number.
    pub zone: i32,
    /// The channel number, from 1.
    pub channel: std::num::NonZeroU16,
    /// Its seats.
    pub capacity: NonZeroU32,
}

/// The `[zone_endpoint_limits]` section: every `ro_game::zone::EndpointLimits` value except
/// `tcp_max_connections`, which is a column of the zone endpoint row (K116). Each key defaults to
/// the code default (the UDP timeouts to the engine's net driver facts, the others guessed,
/// docs/phase-1/guessed-values.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ZoneEndpointLimits {
    /// `EndpointLimits::tcp_handshake_timeout_ms`.
    pub tcp_handshake_timeout_ms: NonZeroU64,
    /// `EndpointLimits::udp_login_timeout_ms`.
    pub udp_login_timeout_ms: NonZeroU64,
    /// `EndpointLimits::udp_idle_timeout_ms`.
    pub udp_idle_timeout_ms: NonZeroU64,
    /// `EndpointLimits::udp_recently_closed_ms`.
    pub udp_recently_closed_ms: NonZeroU64,
    /// `EndpointLimits::udp_max_pending`.
    pub udp_max_pending: NonZeroUsize,
    /// `EndpointLimits::udp_poll_interval_ms`.
    pub udp_poll_interval_ms: NonZeroU64,
    /// `EndpointLimits::udp_outbound_queue`.
    pub udp_outbound_queue: NonZeroUsize,
    /// `EndpointLimits::udp_inbound`.
    pub udp_inbound: ro_game::zone::UdpInboundLimit,
}

impl Default for ZoneEndpointLimits {
    fn default() -> Self {
        let code = EndpointLimits::default();
        Self {
            tcp_handshake_timeout_ms: code.tcp_handshake_timeout_ms,
            udp_login_timeout_ms: code.udp_login_timeout_ms,
            udp_idle_timeout_ms: code.udp_idle_timeout_ms,
            udp_recently_closed_ms: code.udp_recently_closed_ms,
            udp_max_pending: code.udp_max_pending,
            udp_poll_interval_ms: code.udp_poll_interval_ms,
            udp_outbound_queue: code.udp_outbound_queue,
            udp_inbound: code.udp_inbound,
        }
    }
}

impl ZoneEndpointLimits {
    /// The limits of one endpoint: these values and the row's connection cap.
    pub fn with_connection_cap(self, tcp_max_connections: NonZeroUsize) -> EndpointLimits {
        EndpointLimits {
            tcp_handshake_timeout_ms: self.tcp_handshake_timeout_ms,
            tcp_max_connections,
            udp_login_timeout_ms: self.udp_login_timeout_ms,
            udp_idle_timeout_ms: self.udp_idle_timeout_ms,
            udp_recently_closed_ms: self.udp_recently_closed_ms,
            udp_max_pending: self.udp_max_pending,
            udp_poll_interval_ms: self.udp_poll_interval_ms,
            udp_outbound_queue: self.udp_outbound_queue,
            udp_inbound: self.udp_inbound,
        }
    }
}

/// The `[login]` section: what the login API takes from the configuration. Its listeners and the
/// server list are game-server rows (K116).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginSection {
    /// Certificate and key of the TLS listener (K91 item 11: `certs/`).
    pub tls: ro_login::TlsConfig,
    /// Lifetime of a login session in seconds: the `exp - iat` of the session token; must equal
    /// `world.session_ttl_s` (World owns the session; 7200, guessed).
    pub session_ttl_s: u64,
}

/// The `[social]` section: what the side services take from the configuration. Their listeners
/// and the shard name are game-server rows (K116).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SocialSection {
    /// Open connections one listener holds at most (`ro_social::SocialConfig::max_connections`,
    /// guessed).
    pub max_connections: usize,
}

/// The `[instance]` section: what every instance gets besides `tick_hz`. The actor ids of players,
/// of the level's placed NPCs and of the spawned NPCs are three disjoint ranges of one id space,
/// one allocator each (K94 P5, K148): [`Config::validate`] refuses an overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceSection {
    /// Capacity of an instance's inbound queue, also the most inputs one tick takes (`guessed`).
    pub inbound_capacity: NonZeroUsize,
    /// The runtime actor ids an instance gives its players, one per entry (K94 P5, `guessed`).
    pub player_actor_ids: ActorIdRange,
    /// The runtime actor ids the level's placed NPCs take (`ZoneSetup::from_content`, Task 35,
    /// `guessed`); disjoint from the other two ranges.
    pub npc_actor_ids: ActorIdRange,
    /// The runtime actor ids of the NPCs the instance's spawners create, monsters and bosses
    /// (K148, Phase 3 Task 20, `guessed`); disjoint from the other two ranges.
    pub spawned_actor_ids: ActorIdRange,
}

impl Config {
    /// The instance settings: `tick_hz` and the `[instance]` section.
    ///
    /// # Errors
    /// `tick_hz = 0` ([`Config::validate`] refuses it earlier).
    pub fn instance_config(&self) -> anyhow::Result<InstanceConfig> {
        Ok(InstanceConfig {
            tick_hz: NonZeroU32::new(self.tick_hz).context("tick_hz must be greater than 0")?,
            inbound_capacity: self.instance.inbound_capacity,
            player_actor_ids: self.instance.player_actor_ids,
        })
    }

    /// The quest rules of the instances: `[quest]`, `[quest_wheel]` and `daily_reset_minute_utc`.
    pub fn quest_settings(&self) -> QuestSettings {
        QuestSettings {
            maximum_accepted: self.quest.maximum_accepted,
            script_wait: Duration::from_millis(self.quest.script_wait_ms),
            daily_reset_minute_utc: self.daily_reset_minute_utc,
            wheel: self.quest_wheel.settings(),
        }
    }

    /// The server's local time (`server_utc_offset_hours`).
    ///
    /// # Errors
    /// An offset that does not exist.
    pub fn server_zone(&self) -> anyhow::Result<ServerZone> {
        ServerZone::from_hours(self.server_utc_offset_hours).with_context(|| {
            format!(
                "server_utc_offset_hours {} is not between -12 and 14",
                self.server_utc_offset_hours
            )
        })
    }

    /// Checks the rules a file cannot express: the ranges of `tick_hz`, `server_id` and `log.*`, a
    /// JSON log file in production (R-LOG-4), the TCP limits, the side-service connection cap, the
    /// actor-id ranges and the session lifetime World and the login API share. The network rows are
    /// checked at boot ([`crate::network::validate_network`]).
    ///
    /// # Errors
    /// The first rule broken, naming its key.
    pub fn validate(&self) -> anyhow::Result<()> {
        if !(MIN_TICK_HZ..=MAX_TICK_HZ).contains(&self.tick_hz) {
            bail!(
                "tick_hz {} is outside {MIN_TICK_HZ}..={MAX_TICK_HZ}",
                self.tick_hz
            );
        }
        if self.server_id <= 0 {
            bail!(
                "server_id {} is not a game_server_id (1..=2147483647)",
                self.server_id
            );
        }
        if tracing::Level::from_str(&self.log.level).is_err() {
            bail!(
                "log.level {:?} is not one of trace, debug, info, warn, error",
                self.log.level
            );
        }
        if self.log.ring_lines > MAX_RING_LINES {
            bail!(
                "log.ring_lines {} is above the maximum {MAX_RING_LINES}",
                self.log.ring_lines
            );
        }
        if self.mode == Mode::Production && self.log.file_format != LogFileFormat::Json {
            bail!("log.file_format must be \"json\" in production (R-LOG-4)");
        }
        if self.mode == Mode::Production && self.log.wire_dump {
            bail!("log.wire_dump is for development only and is refused in production");
        }
        if self.log.wire_dump_lines_per_minute == 0 {
            bail!("log.wire_dump_lines_per_minute must be greater than 0");
        }
        self.net.validate().context("net")?;
        if self.speed_check.window_ms == 0 {
            bail!("speed_check.window_ms must be greater than 0");
        }
        self.movement.config().map_err(|e| anyhow::anyhow!(e))?;
        self.server_zone()?;
        if self.daily_reset_minute_utc >= MINUTES_PER_DAY {
            bail!(
                "daily_reset_minute_utc {} is not a minute of the day (0 to {})",
                self.daily_reset_minute_utc,
                MINUTES_PER_DAY - 1
            );
        }
        self.quest.validate()?;
        self.quest_wheel.validate()?;
        self.party.validate()?;
        self.quest_script_limits
            .limits()
            .validate()
            .map_err(|e| anyhow::anyhow!("quest_script_limits: {e}"))?;
        if !(1..=tokio::sync::Semaphore::MAX_PERMITS).contains(&self.social.max_connections) {
            bail!(
                "social.max_connections {} is not between 1 and the semaphore limit",
                self.social.max_connections
            );
        }
        if self.world.session_ttl_s != self.login.session_ttl_s {
            bail!(
                "world.session_ttl_s ({}) differs from login.session_ttl_s ({}): World owns the session the login token stands for",
                self.world.session_ttl_s,
                self.login.session_ttl_s
            );
        }
        if self.world.credential_ttl_ms == 0
            || self.world.session_ttl_s == 0
            || self.world.instance_capacity == 0
        {
            bail!(
                "world.credential_ttl_ms, world.session_ttl_s and world.instance_capacity must be greater than 0"
            );
        }
        let ranges = [
            ("instance.player_actor_ids", self.instance.player_actor_ids),
            ("instance.npc_actor_ids", self.instance.npc_actor_ids),
            (
                "instance.spawned_actor_ids",
                self.instance.spawned_actor_ids,
            ),
        ];
        for (key, range) in ranges {
            if range.is_empty() || range.first == 0 {
                bail!(
                    "{key} {}..={} is empty or starts at 0",
                    range.first,
                    range.last
                );
            }
        }
        let mut channels = std::collections::BTreeSet::new();
        for entry in self.channel_capacity.iter().flatten() {
            if !channels.insert((entry.zone, entry.channel)) {
                bail!(
                    "channel_capacity names zone {} channel {} twice",
                    entry.zone,
                    entry.channel
                );
            }
        }
        for (at, (key, range)) in ranges.iter().enumerate() {
            for (other_key, other) in ranges.iter().skip(at.saturating_add(1)) {
                if range.overlaps(*other) {
                    bail!(
                        "{key} {}..={} overlap {other_key} {}..={} (disjoint ranges of one actor id space, K148)",
                        range.first,
                        range.last,
                        other.first,
                        other.last
                    );
                }
            }
        }
        Ok(())
    }
}

/// Database settings.
#[derive(Debug, confique::Config)]
pub struct DbConfig {
    /// Connection URL. Files hold it without a password; the full URL comes from `RO_DB_URL`.
    #[config(env = "RO_DB_URL")]
    pub url: Secret,
}

/// Admin API settings.
#[derive(Debug, confique::Config)]
pub struct AdminConfig {
    /// Address the admin API binds to.
    #[config(default = "127.0.0.1:9130")]
    pub bind: SocketAddr,
    /// Admin token, from `RO_ADMIN_TOKEN`. Never stored in files.
    #[config(env = "RO_ADMIN_TOKEN")]
    pub token: Option<Secret>,
    /// CIDR ranges allowed to reach the admin API.
    #[config(default = [])]
    pub allowed_cidrs: Vec<String>,
}

/// Chat settings.
#[derive(Debug, confique::Config)]
pub struct ChatConfig {
    /// The client's constant in its identity token (`ro_social::IdentityKey`), from
    /// `RO_CHAT_IDENTITY_KEY`. Never stored in files. Unset or empty: chat sockets are bound by address
    /// (K128). Set it only once it is proven which field of the handshake carries the token (G-P6-08):
    /// with it a socket without a fitting token cannot chat.
    #[config(env = "RO_CHAT_IDENTITY_KEY")]
    pub identity_key: Option<Secret>,
}

impl ChatConfig {
    /// The key for the chat service, if one is set.
    pub fn identity_key(&self) -> Option<ro_social::IdentityKey> {
        ro_social::IdentityKey::new(self.identity_key.as_ref()?.expose())
    }
}

/// Format of the log file (K95, R-LOG-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFileFormat {
    /// One JSON object per line; required in production.
    Json,
    /// The human console pattern; allowed in development only.
    Human,
}

/// Logging settings (K95, R-LOG-1..9).
#[derive(Debug, Clone, confique::Config)]
pub struct LogConfig {
    /// Directory of the daily rotating log files; created if missing.
    pub dir: PathBuf,
    /// Minimum level: `trace`, `debug`, `info`, `warn` or `error`.
    #[config(default = "info")]
    pub level: String,
    /// Format of the log file: `json` (required in production) or `human` (development only).
    #[config(default = "json")]
    pub file_format: LogFileFormat,
    /// Whether log lines are also printed to the console (stdout) in the human pattern.
    #[config(default = true)]
    pub console: bool,
    /// Lines kept in memory for the admin API's `GET /logs/tail`; 0 turns the ring off.
    /// At most [`MAX_RING_LINES`].
    #[config(default = 1000)]
    pub ring_lines: usize,
    /// Daily log files kept; older ones are deleted at rotation. 0 keeps every file. Also the
    /// retention of the wire log files.
    #[config(default = 7)]
    pub max_files: usize,
    /// The development wire log (plan Task 41, [`crate::logging::wire`]): one line in
    /// `wire.log.<date>` for every message whose implementation matrix record is not
    /// `implemented`. Development only: refused in production.
    #[config(default = false)]
    pub wire_dump: bool,
    /// The most wire log lines per connection and record in one minute (at least 1); the lines
    /// held back are counted in one `WIRE-SUPPRESSED` line.
    #[config(default = 60)]
    pub wire_dump_lines_per_minute: u32,
}

/// Refuses a file that still holds a key decision K116 moved into the game-server tables
/// ([`REMOVED_KEYS`]): such a key is never silently ignored. A file that is not valid TOML is left
/// to the loader, whose message is the better one.
///
/// # Errors
/// The first removed key found, by name.
pub fn check_removed_keys(text: &str) -> anyhow::Result<()> {
    let Ok(table) = text.parse::<toml::Table>() else {
        return Ok(());
    };
    for &(section, key, now_in) in REMOVED_KEYS {
        let Some(value) = table.get(section) else {
            continue;
        };
        let found = if key.is_empty() {
            true
        } else {
            value.as_table().is_some_and(|t| t.contains_key(key))
        };
        if found {
            let name = if key.is_empty() {
                format!("[[{section}]]")
            } else {
                format!("{section}.{key}")
            };
            bail!(
                "config key `{name}` was removed by decision K116: it lives in {now_in} now (the server list and every address and port are game-server rows; docs/tools/game-servers.md); delete the key from the file and change the rows with the admin API or SQL"
            );
        }
    }
    Ok(())
}

/// Loads the configuration: environment variables win over the file at `path`. A key moved into
/// the game-server tables is refused first ([`check_removed_keys`]); then [`Config::validate`]
/// checks it.
///
/// # Errors
/// An unreadable or malformed file, a removed key, a missing section, an invalid `client_build`,
/// or a rule of [`Config::validate`]; the message names the file.
pub fn load_config(path: &Path) -> anyhow::Result<Config> {
    if let Ok(text) = std::fs::read_to_string(path) {
        check_removed_keys(&text).with_context(|| format!("invalid config {}", path.display()))?;
    }
    let cfg = Config::builder()
        .env()
        .file(path)
        .load()
        .with_context(|| format!("loading config {}", path.display()))?;
    cfg.validate()
        .with_context(|| format!("invalid config {}", path.display()))?;
    Ok(cfg)
}
