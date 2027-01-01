//! Server configuration: a TOML file plus environment overrides, validated at load time.

use std::fmt;
use std::net::SocketAddr;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use anyhow::{Context, bail};
use confique::Config as _;
use ro_db::totp::TotpKey;
use ro_game::equipment::ItemsConfig;
use ro_game::hardware_id::HardwareKey;
use ro_game::instance::{ActorIdRange, InstanceConfig};
use ro_game::movement::{MovementSettings, SpeedCheckConfig};
use ro_game::npc::NpcConfig;
use ro_game::party::PartyRules;
use ro_game::persist::PersistConfig;
use ro_game::quest::rules::QuestSettings;
use ro_game::quest::wheel::WheelSettings;
use ro_game::server_zone::ServerZone;
use ro_game::violation_policy::RuleSetting;
use ro_game::world::WorldConfig;
use ro_game::zone::remote_actors::InterestTuning;
use ro_game::zone::{EndpointLimits, UdpInboundLimit};
use ro_net_tcp::TcpLimits;
use ro_protocol::enums::EPremiumType;
use ro_protocol::facts;
use ro_script::ScriptLimits;
use ro_util::ClientBuild;
use ro_util::source_limit::{AllowedNetworks, Sources};
use serde::{Deserialize, Deserializer};

use crate::logging::ring::MAX_RING_LINES;
use crate::outage::OutageConfig;
use crate::violation_config::ViolationSection;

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
    /// Start closed (Phase 8 Task 7): only the admin API listens, nobody can log in, until its command
    /// `open_listeners` ([`crate::maintenance`]). `RO_MAINTENANCE` wins over the file; a deployment
    /// sets it there and takes it away again once the server is open, so the file stays `false`.
    #[config(env = "RO_MAINTENANCE", default = false)]
    pub maintenance: bool,
    /// A server for the synthetic load client (Phase 8 Task 30, K228 (5)): only a server started with it gives
    /// the client a permit ([`crate::load_permit`]). Refused in production.
    #[config(default = false)]
    pub load_test: bool,
    /// The networks a GM may log in from, separated by commas: `203.0.113.0/28, 198.51.100.7` (Phase 8
    /// Task 21, K234 (4)), for the game and the account web panel. Set by `RO_GM_NETWORKS`, not in a file
    /// of the repository: it names addresses of people. Absent: not enforced, a GM may log in from
    /// everywhere, in production too, until the user names networks (K305 (1); [`Config::gm_networks`]).
    #[config(env = "RO_GM_NETWORKS")]
    pub gm_networks: Option<String>,
    /// The key under which the hardware ids of the players are hashed (Phase 8 Task 20), from
    /// `RO_HARDWARE_KEY`, at least 32 characters; without it no machine is noted. Never stored in files.
    #[config(env = "RO_HARDWARE_KEY")]
    pub hardware_key: Option<Secret>,
    /// The key the TOTP secrets of the accounts' two-factor authentication are sealed under (K412 (2)), from
    /// `RO_TOTP_KEY`, at least 32 characters; without it the account web panel offers no 2FA and an account
    /// that has it on cannot lock or unlock items. Never stored in files; a changed key makes every stored
    /// secret unreadable.
    #[config(env = "RO_TOTP_KEY")]
    pub totp_key: Option<Secret>,
    /// The text the client appends to the name in the `secret` of `/pre-login` (Phase 8 Task 20), from
    /// `RO_PRELOGIN_SALT`; without it the secret is not looked at. Never stored in files.
    #[config(env = "RO_PRELOGIN_SALT")]
    pub pre_login_salt: Option<Secret>,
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
    /// The folder of the navmeshes (Phase 8 Tasks 9 and 18, K18): one subfolder per client build,
    /// `<navmesh_dir>/<client_build>/manifest.json` (`docs/tools/ro-uexport.md` section 11). A
    /// missing or refused mesh leaves its level without one: its positions are all accepted and its
    /// monsters walk straight (logged at boot). Relative paths start at the working directory.
    #[config(default = "data/navmesh")]
    pub navmesh_dir: PathBuf,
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
    /// The host of the support ticket window (K308 (6), `docs/phase-8/support-tickets.md`): the client opens
    /// it like the shop, at an address not yet read from the client (`docs/phase-9/re-p9-static-batch13.md`).
    /// Empty, the default: the web shop's host. The pages are served with the shop (`web_shop_dir` set).
    #[config(default = "")]
    pub support_ticket_host: String,
    /// The path the support ticket pages begin with on that host; `/` only on a host of their own.
    #[config(default = "/support")]
    pub support_ticket_path: String,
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
    /// The read-only listener of the monitoring (Phase 8 Task 6).
    #[config(nested)]
    pub metrics: MetricsConfig,
    /// The mail server of the account web panel (K308 (7)), from the environment only.
    #[config(nested)]
    pub mail: MailConfig,
    /// Chat settings.
    #[config(nested)]
    pub chat: ChatConfig,
    /// Logging settings.
    #[config(nested)]
    pub log: LogConfig,
    /// `[login]`: the login API's TLS files and session lifetime (ro-login).
    pub login: LoginSection,
    /// `[limits]` (optional): how many players may share one address and how many connections the login
    /// and the web shop take (Phase 8 Task 3; guessed). Absent: [`LimitsSection::default`].
    pub limits: Option<LimitsSection>,
    /// `[panel]` (optional): the account web panel (Phase 8 Task 12). Needed only with an enabled
    /// `account_panel` listener row.
    pub panel: Option<PanelSection>,
    /// `[editor]` (optional): the content editor of the GMs (Phase 8 Task 22). Absent: it is off.
    pub editor: Option<EditorSection>,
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
    /// `[outage]` (optional): when a database outage closes the logins and when it moves every player
    /// out (K234 (3)). Absent: [`OutageConfig::default`], one and five minutes.
    pub outage: Option<OutageConfig>,
    /// `[net]`: limits of every zone TCP connection (ro-net-tcp).
    pub net: TcpLimits,
    /// `[speed_check]`: the tolerance of the server-side speed check of client moves (ro-game;
    /// K91 (6) +25 % over a 1 s window, K108; `guessed`).
    pub speed_check: SpeedCheckConfig,
    /// `[movement]`: the move history, the policy of each refused move kind (`log` or `correct`;
    /// `kick` is refused, K113 Q8) and the correction rate (ro-game, Phase 2 Task 22; guessed).
    pub movement: MovementSettings,
    /// `[violation]` (optional): how far the server goes by itself against a player (Phase 8 Task 19).
    /// Absent: [`ViolationSection::default`], which corrects refused moves and does nothing more.
    pub violation: Option<ViolationSection>,
    /// `[[violation_rule]]` (optional): when so many violations lead to a step. Absent: the built-in
    /// rules ([`ro_game::violation_policy::PolicySettings::default`], guessed).
    pub violation_rule: Option<Vec<RuleSetting>>,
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
    /// `EndpointLimits::udp_login_deadline_ms`.
    pub udp_login_deadline_ms: NonZeroU64,
    /// `EndpointLimits::udp_idle_timeout_ms`.
    pub udp_idle_timeout_ms: NonZeroU64,
    /// `EndpointLimits::udp_lost_player_ms` (K275).
    pub udp_lost_player_ms: NonZeroU64,
    /// `EndpointLimits::udp_recently_closed_ms`.
    pub udp_recently_closed_ms: NonZeroU64,
    /// `EndpointLimits::udp_max_pending`.
    pub udp_max_pending: NonZeroUsize,
    /// `EndpointLimits::udp_poll_interval_ms`.
    pub udp_poll_interval_ms: NonZeroU64,
    /// `EndpointLimits::udp_outbound_queue`.
    pub udp_outbound_queue: NonZeroUsize,
    /// `EndpointLimits::udp_inbound`: what one client may send over UDP.
    pub udp_inbound: UdpInboundLimit,
    /// `EndpointLimits::udp_receive_bytes_per_connection`.
    pub udp_receive_bytes_per_connection: NonZeroUsize,
}

impl Default for ZoneEndpointLimits {
    fn default() -> Self {
        let code = EndpointLimits::default();
        Self {
            tcp_handshake_timeout_ms: code.tcp_handshake_timeout_ms,
            udp_login_timeout_ms: code.udp_login_timeout_ms,
            udp_login_deadline_ms: code.udp_login_deadline_ms,
            udp_idle_timeout_ms: code.udp_idle_timeout_ms,
            udp_lost_player_ms: code.udp_lost_player_ms,
            udp_recently_closed_ms: code.udp_recently_closed_ms,
            udp_max_pending: code.udp_max_pending,
            udp_poll_interval_ms: code.udp_poll_interval_ms,
            udp_outbound_queue: code.udp_outbound_queue,
            udp_inbound: code.udp_inbound,
            udp_receive_bytes_per_connection: code.udp_receive_bytes_per_connection,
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
            udp_login_deadline_ms: self.udp_login_deadline_ms,
            udp_idle_timeout_ms: self.udp_idle_timeout_ms,
            udp_lost_player_ms: self.udp_lost_player_ms,
            udp_recently_closed_ms: self.udp_recently_closed_ms,
            udp_max_pending: self.udp_max_pending,
            udp_poll_interval_ms: self.udp_poll_interval_ms,
            udp_outbound_queue: self.udp_outbound_queue,
            udp_inbound: self.udp_inbound,
            udp_receive_bytes_per_connection: self.udp_receive_bytes_per_connection,
            // `[limits]`, set by `Network::limit_addresses`.
            players_per_address: EndpointLimits::default().players_per_address,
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

/// The `[limits]` section: the limits per client address, all made from one assumption, and the places
/// of the login listener's connections. Every value is guessed (docs/phase-8/guessed-values.md).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LimitsSection {
    /// The players that may share one address: an internet cafe, the shared address of a mobile carrier.
    /// Every limit per address follows from it: the login's (`ro_login::LoginLimits::for_players`), the
    /// zone endpoints' and the side services' ([`crate::network::Network::limit_addresses`]).
    pub players_per_address: NonZeroU32,
    /// Open connections of each login listener, without the web shop's.
    pub login_connections: NonZeroUsize,
    /// Open connections of the web shop.
    pub shop_connections: NonZeroUsize,
    /// Connections above a limit that are still told so (503) before they are closed.
    pub refusal_connections: usize,
    /// Networks (`address/prefix length`) no limit counts: the machine of a load test. Refused in
    /// production. Loopback needs no entry.
    pub trusted_test_sources: Vec<String>,
}

impl Default for LimitsSection {
    fn default() -> Self {
        use ro_login::config::{
            MAX_CONNECTIONS, PLAYERS_PER_ADDRESS, REFUSAL_CONNECTIONS, SHOP_MAX_CONNECTIONS,
        };
        Self {
            players_per_address: NonZeroU32::new(PLAYERS_PER_ADDRESS).unwrap_or(NonZeroU32::MIN),
            login_connections: NonZeroUsize::new(MAX_CONNECTIONS).unwrap_or(NonZeroUsize::MIN),
            shop_connections: NonZeroUsize::new(SHOP_MAX_CONNECTIONS).unwrap_or(NonZeroUsize::MIN),
            refusal_connections: REFUSAL_CONNECTIONS,
            trusted_test_sources: Vec::new(),
        }
    }
}

impl LimitsSection {
    /// The limits of the login listeners.
    ///
    /// # Errors
    /// A text of `trusted_test_sources` that is no network, or places too few for
    /// `players_per_address`.
    pub fn login(&self) -> anyhow::Result<ro_login::LoginLimits> {
        let mut limits = ro_login::LoginLimits::for_players(self.players_per_address.get());
        limits.connections.login = self.login_connections.get();
        limits.connections.shop = self.shop_connections.get();
        limits.connections.refusals = self.refusal_connections;
        limits.sources = self.sources()?;
        limits.check().map_err(|e| {
            anyhow::anyhow!(
                "limits: {e} (players_per_address {})",
                self.players_per_address
            )
        })?;
        Ok(limits)
    }

    /// Which client addresses are limited.
    ///
    /// # Errors
    /// A text of `trusted_test_sources` that is no network.
    pub fn sources(&self) -> anyhow::Result<Sources> {
        Sources::exempting(&self.trusted_test_sources).context("limits.trusted_test_sources")
    }
}

/// The `[editor]` section: the content editor of the GMs (`docs/phase-8/content-editor.md`). It listens on this
/// machine only; a GM reaches it through an SSH tunnel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorSection {
    /// Its address: a loopback one.
    pub bind: SocketAddr,
    /// The address browsers reach it at, as they write it (`http://localhost:9132`): the port is the
    /// tunnel's end on the GM's machine.
    pub origin: String,
}

impl EditorSection {
    /// The checked origin.
    ///
    /// # Errors
    /// The address is not this machine's, or the text is no origin.
    pub fn origin(&self) -> anyhow::Result<ro_login::panel::PanelOrigin> {
        if !self.bind.ip().to_canonical().is_loopback() {
            bail!(
                "editor.bind {} is refused: the content editor speaks plain HTTP, so it listens on this machine only; reach it through an SSH tunnel",
                self.bind
            );
        }
        ro_login::panel::PanelOrigin::parse(&self.origin)
            .map_err(|e| anyhow::anyhow!("editor.origin {:?}: {e}", self.origin))
    }
}

/// The `[panel]` section: the account web panel (Phase 8 Task 12). Its listener is a game-server row
/// (K116, service `account_panel`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelSection {
    /// The address browsers reach the panel at, as they write it (`https://account.example.org`).
    /// Requests for another host and forms of another origin are refused.
    pub origin: String,
    /// The certificate for that address: one that ordinary browsers accept, not the login's. Absent:
    /// plain HTTP, on loopback only.
    #[serde(default)]
    pub tls: Option<ro_login::TlsConfig>,
    /// Open connections of the panel, apart from the login's and the shop's (guessed).
    #[serde(default = "panel_connections")]
    pub connections: NonZeroUsize,
    /// Whether its registration page makes accounts (K300 (4)): open by default, at the opening too.
    /// The game's own automatic registration is the setting `auto_register` (K21), apart from this.
    #[serde(default = "registration_open")]
    pub registration: bool,
    /// How the reset links of forgotten passwords leave (K308 (7)).
    #[serde(default)]
    pub mail: PanelMail,
    /// The folder of `mail = "files"`; relative paths start at the working directory.
    #[serde(default = "panel_mail_dir")]
    pub mail_dir: PathBuf,
    /// `[panel.trusted_proxy]` (P9-618): the reverse proxy on this machine whose header names the
    /// visitor, so the limits per address count the visitors, not the proxy. Absent (the default): the
    /// connection's address counts and no header is read.
    #[serde(default)]
    pub trusted_proxy: Option<ro_login::TrustedProxy>,
}

/// How the panel's mails leave (`[panel] mail`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelMail {
    /// Nothing is sent; the log says that a mail was due (never to whom or with which link).
    #[default]
    Log,
    /// Each mail becomes a text file in `mail_dir`, with its live link: development only.
    Files,
    /// By the mail server of [`MailConfig`] with TLS from the first byte (port 465 unless `RO_SMTP_HOST`
    /// names one; K309 (3)).
    Smtp,
    /// By the mail server of [`MailConfig`], made TLS by STARTTLS before anything is sent (port 587 unless
    /// `RO_SMTP_HOST` names one).
    #[serde(rename = "smtp-starttls")]
    SmtpStartTls,
}

impl PanelMail {
    /// The protection of the connection when the mails go by SMTP.
    pub const fn smtp_tls(self) -> Option<ro_login::panel::SmtpTls> {
        match self {
            Self::Log | Self::Files => None,
            Self::Smtp => Some(ro_login::panel::SmtpTls::Wrapped),
            Self::SmtpStartTls => Some(ro_login::panel::SmtpTls::StartTls),
        }
    }
}

fn registration_open() -> bool {
    true
}

fn panel_mail_dir() -> PathBuf {
    PathBuf::from("tmp/panel-mail")
}

fn panel_connections() -> NonZeroUsize {
    NonZeroUsize::new(ro_login::config::PANEL_MAX_CONNECTIONS).unwrap_or(NonZeroUsize::MIN)
}

impl PanelSection {
    /// The origin, checked together with the certificate.
    ///
    /// # Errors
    /// An origin browsers would write otherwise, `https` without a certificate or a certificate with
    /// `http`.
    pub fn origin(&self) -> anyhow::Result<ro_login::panel::PanelOrigin> {
        let origin = ro_login::panel::PanelOrigin::parse(&self.origin)
            .map_err(|why| anyhow::anyhow!("panel.origin {:?}: {why}", self.origin))?;
        if origin.is_https() != self.tls.is_some() {
            bail!("panel.origin is https exactly when [panel.tls] names a certificate");
        }
        Ok(origin)
    }

    /// The trusted proxy, when there is one: at least one address, and only addresses of this machine.
    /// A proxy elsewhere would still count as one address for the connection places, and any host whose
    /// header is believed can name whatever address it likes.
    ///
    /// # Errors
    /// No address, or one outside loopback.
    pub fn check_trusted_proxy(&self) -> anyhow::Result<()> {
        let Some(proxy) = &self.trusted_proxy else {
            return Ok(());
        };
        if proxy.addresses.is_empty() {
            bail!("panel.trusted_proxy.addresses names no address");
        }
        if let Some(outside) = proxy
            .addresses
            .iter()
            .find(|address| !address.to_canonical().is_loopback())
        {
            bail!(
                "panel.trusted_proxy.addresses: {outside} is not an address of this machine (loopback); only a proxy on this machine is trusted"
            );
        }
        Ok(())
    }
}

/// The `[social]` section: what the side services take from the configuration. Their listeners
/// and the shard name are game-server rows (K116).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SocialSection {
    /// Open connections one listener holds at most (`ro_social::SocialConfig::max_connections`,
    /// guessed).
    pub max_connections: usize,
    /// Seconds between the purchase of a clan's new name and the moment it shows (K392): 900 (the official
    /// forum guide says 15 to 20 minutes; the exact delay is guessed). 1 to 86,400.
    #[serde(default = "default_clan_rename_delay_s")]
    pub clan_rename_delay_s: u32,
}

/// [`SocialSection::clan_rename_delay_s`] when the file names none: 15 minutes (guessed inside the official 15 to 20).
const fn default_clan_rename_delay_s() -> u32 {
    900
}

/// The longest delay before a clan's new name shows that the configuration accepts: a day (ours).
const CLAN_RENAME_DELAY_MAX_S: u32 = 86_400;

impl SocialSection {
    /// The delay before a clan's new name shows.
    pub fn clan_rename_delay(&self) -> jiff::SignedDuration {
        jiff::SignedDuration::from_secs(i64::from(self.clan_rename_delay_s))
    }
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

    /// Where the support ticket pages are served: `support_ticket_host` (empty: the web shop's host) and
    /// `support_ticket_path` (K308 (6)).
    ///
    /// # Errors
    /// A host that is no plain host name, a path that is no plain path, or `/` on the shop's host.
    pub fn support_ticket_place(&self) -> anyhow::Result<ro_login::webshop::TicketPlace> {
        let host = match self.support_ticket_host.trim() {
            "" => self.web_shop_host.as_str(),
            host => host,
        };
        ro_login::webshop::TicketPlace::new(host, &self.support_ticket_path, &self.web_shop_host)
            .context("support_ticket_host / support_ticket_path")
    }

    /// From where a GM may log in. Without the setting, or with it empty, the list is not enforced
    /// (K305 (1), 2026-12-24): an account with GM authority is a GM from everywhere, in production too.
    ///
    /// # Errors
    /// A text that is no network, and in production a named list that allows every address (naming
    /// networks means limiting; "everywhere" is said by leaving the setting out).
    pub fn gm_networks(&self) -> anyhow::Result<AllowedNetworks> {
        let networks = match self.gm_networks.as_deref().map(str::trim) {
            None | Some("") => return Ok(AllowedNetworks::EVERYWHERE),
            Some(list) => AllowedNetworks::only(list).context("gm_networks (RO_GM_NETWORKS)")?,
        };
        if self.mode == Mode::Production && networks.is_open() {
            bail!(
                "gm_networks (RO_GM_NETWORKS) allows every address, which is refused in production (K234 (4)): name the networks the GMs log in from"
            );
        }
        Ok(networks)
    }

    /// The key of the hardware ids; an empty setting is none.
    ///
    /// # Errors
    /// A key that is too short to keep anybody from trying out ids.
    pub fn hardware_key(&self) -> anyhow::Result<Option<HardwareKey>> {
        let Some(secret) = self.hardware_key.as_ref().map(Secret::expose) else {
            return Ok(None);
        };
        if secret.is_empty() {
            return Ok(None);
        }
        let Some(key) = HardwareKey::new(secret) else {
            bail!(
                "hardware_key (RO_HARDWARE_KEY) has fewer than {} characters: `openssl rand -hex 32` makes one",
                HardwareKey::SHORTEST
            );
        };
        Ok(Some(key))
    }

    /// The key of the 2FA secrets; an empty setting is none.
    ///
    /// # Errors
    /// A key that is too short to keep anybody from trying it out.
    pub fn totp_key(&self) -> anyhow::Result<Option<TotpKey>> {
        let Some(secret) = self.totp_key.as_ref().map(Secret::expose) else {
            return Ok(None);
        };
        if secret.is_empty() {
            return Ok(None);
        }
        let Some(key) = TotpKey::new(secret) else {
            bail!(
                "totp_key (RO_TOTP_KEY) has fewer than {} characters: `openssl rand -hex 32` makes one",
                TotpKey::SHORTEST
            );
        };
        Ok(Some(key))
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
        if self.db.economy_log_keep_days == 0 {
            bail!("db.economy_log_keep_days must be at least 1 (K276)");
        }
        if self.db.quest_log_keep_days == 0 {
            bail!("db.quest_log_keep_days must be at least 1 (K388)");
        }
        if self.mode == Mode::Production && self.load_test {
            bail!(
                "load_test is for a development server under the load client only and is refused in production (K228 (5))"
            );
        }
        if self.mode == Mode::Production && self.admin.debug_calls {
            bail!("admin.debug_calls is for development only and is refused in production");
        }
        if self.mode == Mode::Production && self.admin.loopback_without_token {
            bail!(
                "admin.loopback_without_token is for development only and is refused in production (K397 (4))"
            );
        }
        if self.log.max_mib_per_day == 0 {
            bail!("log.max_mib_per_day must be greater than 0");
        }
        if self.mode == Mode::Production && !self.admin.bind.ip().to_canonical().is_loopback() {
            bail!(
                "admin.bind {} is refused in production: the admin API speaks plain HTTP, so it listens on loopback only; reach it from elsewhere through an SSH tunnel (docs/tools/deployment.md, G-P8-02)",
                self.admin.bind
            );
        }
        if self.log.wire_dump_lines_per_minute == 0 {
            bail!("log.wire_dump_lines_per_minute must be greater than 0");
        }
        self.metrics.validate(&self.admin)?;
        self.gm_networks()?;
        self.support_ticket_place()?;
        self.hardware_key()?;
        self.totp_key()?;
        let limits = self.limits.clone().unwrap_or_default();
        limits.login()?;
        if self.mode == Mode::Production && !limits.trusted_test_sources.is_empty() {
            bail!(
                "limits.trusted_test_sources is for load tests only and is refused in production"
            );
        }
        if self.mode == Mode::Production && self.items.macro_captchas_off {
            bail!(
                "items.macro_captchas_off is for development only and is refused in production (K401 (3)): the server's own macro captchas must run; set it to false"
            );
        }
        if self.mode == Mode::Production && self.items.test_shop_open {
            bail!(
                "items.test_shop_open is refused in production: the developer test shop gives items away (K233 (4)); set it to false"
            );
        }
        crate::violation_config::policy(self.violation.as_ref(), self.violation_rule.as_deref())?;
        let outage = self.outage.unwrap_or_default();
        if !outage.is_ordered() {
            bail!(
                "outage.no_login_after_s ({}) must be below outage.move_out_after_s ({}): nobody logs in while the players are moved out",
                outage.no_login_after_s,
                outage.move_out_after_s
            );
        }
        if let Some(editor) = &self.editor {
            editor.origin()?;
        }
        if let Some(panel) = &self.panel {
            let origin = panel.origin()?;
            panel.check_trusted_proxy()?;
            if self.mode == Mode::Production && !origin.is_https() {
                bail!("panel.origin must be https in production: the panel carries passwords");
            }
            match panel.mail {
                PanelMail::Log => {}
                PanelMail::Files if self.mode == Mode::Production => bail!(
                    "panel.mail = \"files\" is for development only: the files hold live reset links"
                ),
                PanelMail::Files => {}
                PanelMail::Smtp | PanelMail::SmtpStartTls => {}
            }
            if let Some(tls) = panel.mail.smtp_tls() {
                self.mail.smtp(tls).context("panel.mail")?;
            }
            limits
                .login()?
                .for_panel(panel.connections.get())
                .check()
                .map_err(|e| anyhow::anyhow!("panel.connections: {e}"))?;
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
        if !(1..=CLAN_RENAME_DELAY_MAX_S).contains(&self.social.clan_rename_delay_s) {
            bail!(
                "social.clan_rename_delay_s {} is not between 1 and {CLAN_RENAME_DELAY_MAX_S}",
                self.social.clan_rename_delay_s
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

/// The variable with the database URL.
pub const DB_URL_VARIABLE: &str = "RO_DB_URL";

/// The variable with the admin token.
pub const ADMIN_TOKEN_VARIABLE: &str = "RO_ADMIN_TOKEN";

/// Refuses a production process whose secrets do not come from its environment (G-P8-01): without
/// this a missing `RO_DB_URL` falls back to the URL in the file, and the server would run against
/// whatever answers there. `get` reads one variable; blank counts as missing.
///
/// # Errors
/// Names the missing variables, never a value.
pub fn require_environment(
    mode: Mode,
    names: &[&str],
    get: impl Fn(&str) -> Option<String>,
) -> anyhow::Result<()> {
    if mode != Mode::Production {
        return Ok(());
    }
    let missing: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| get(name).is_none_or(|value| value.trim().is_empty()))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    bail!(
        "production needs {} from the environment (docs/tools/deployment.md, \"Secrets\"); the files hold no secret",
        missing.join(" and ")
    )
}

/// Database settings.
#[derive(Debug, confique::Config)]
pub struct DbConfig {
    /// Connection URL. Files hold it without a password; the full URL comes from `RO_DB_URL`.
    #[config(env = "RO_DB_URL")]
    pub url: Secret,
    /// How many days the economy log keeps its rows (K276 (3)); older ones are removed once a day
    /// ([`crate::economy_purge`]). At least 1.
    #[config(default = 30)]
    pub economy_log_keep_days: u16,
    /// How many days the quest log keeps its rows (K388); older ones are removed once a day
    /// ([`crate::economy_purge`]). At least 1.
    #[config(default = 90)]
    pub quest_log_keep_days: u16,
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
    /// The development command `debug_call` (decision K278): one of the calls no official recording
    /// shows, sent to a full GM's own client. Off unless this development setting allows it; never on in
    /// production (refused at load).
    #[config(default = false)]
    pub debug_calls: bool,
    /// A loopback peer may use the admin API without the token (K397 (4)): a development setting, off by
    /// default and refused in production. Without it every peer bears `RO_ADMIN_TOKEN`, and the server does
    /// not start without one.
    #[config(default = false)]
    pub loopback_without_token: bool,
}

/// The mail server the account web panel sends its mails through (K308 (7), K309 (3)). Every value comes
/// from the environment (`.env`, `/etc/rizeonline/server.env`), never from a file of the repository: they
/// name a server, an account and an address, so `Debug` hides them all. Read when `[panel] mail` is
/// `"smtp"` or `"smtp-starttls"`.
#[derive(Debug, confique::Config)]
pub struct MailConfig {
    /// The mail server, `RO_SMTP_HOST`: `host` or `host:port`; always reached by TLS ([`PanelMail`]).
    #[config(env = "RO_SMTP_HOST")]
    pub smtp_host: Option<Secret>,
    /// The account at the mail server, `RO_SMTP_USER`.
    #[config(env = "RO_SMTP_USER")]
    pub smtp_user: Option<Secret>,
    /// Its password, `RO_SMTP_PASSWORD`. Never stored in files.
    #[config(env = "RO_SMTP_PASSWORD")]
    pub smtp_password: Option<Secret>,
    /// The sender address of the mails, `RO_MAIL_FROM`.
    #[config(env = "RO_MAIL_FROM")]
    pub from: Option<Secret>,
}

impl MailConfig {
    /// The settings of the SMTP sender with the protection `tls`, checked. The errors name the missing or
    /// wrong environment key, never a value.
    ///
    /// # Errors
    /// A key is missing or blank, or [`ro_login::panel::SmtpSettings::check`] refuses a value.
    pub fn smtp(
        &self,
        tls: ro_login::panel::SmtpTls,
    ) -> anyhow::Result<ro_login::panel::SmtpSettings> {
        let value = |secret: &Option<Secret>, key: &str| {
            secret
                .as_ref()
                .map(Secret::expose)
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned)
                .with_context(|| format!("{key} is not set: the SMTP sender needs it (docs/tools/deployment.md, \"Secrets\")"))
        };
        let settings = ro_login::panel::SmtpSettings {
            server: value(&self.smtp_host, "RO_SMTP_HOST")?,
            tls,
            user: value(&self.smtp_user, "RO_SMTP_USER")?,
            password: value(&self.smtp_password, "RO_SMTP_PASSWORD")?,
            from: value(&self.from, "RO_MAIL_FROM")?,
        };
        settings.check()?;
        Ok(settings)
    }
}

/// The shortest metrics token accepted: 32 hex digits are 128 bits.
const MIN_METRICS_TOKEN_LEN: usize = 32;

/// The read-only listener a monitoring program reads: `/health` and `/metrics`, nothing else
/// ([`crate::monitor`], `docs/tools/monitoring.md`).
#[derive(Debug, confique::Config)]
pub struct MetricsConfig {
    /// Address it binds to; loopback only.
    #[config(default = "127.0.0.1:9131")]
    pub bind: SocketAddr,
    /// Its token, from `RO_METRICS_TOKEN`; without one the listener stays off. Never stored in files
    /// and never the admin token: the monitoring must not be able to run commands.
    #[config(env = "RO_METRICS_TOKEN")]
    pub token: Option<Secret>,
}

impl MetricsConfig {
    /// The token; `None` when it is absent or blank.
    pub fn effective_token(&self) -> Option<&str> {
        self.token
            .as_ref()
            .map(Secret::expose)
            .filter(|token| !token.trim().is_empty())
    }

    /// Checks the listener against `admin`; nothing to check while it is off.
    fn validate(&self, admin: &AdminConfig) -> anyhow::Result<()> {
        let Some(token) = self.effective_token() else {
            return Ok(());
        };
        if !self.bind.ip().to_canonical().is_loopback() {
            bail!(
                "metrics.bind {} is not a loopback address: the listener speaks plain HTTP (docs/tools/monitoring.md)",
                self.bind
            );
        }
        if token.len() < MIN_METRICS_TOKEN_LEN {
            bail!("RO_METRICS_TOKEN has fewer than {MIN_METRICS_TOKEN_LEN} characters");
        }
        if admin.token.as_ref().is_some_and(|t| t.expose() == token) {
            bail!(
                "RO_METRICS_TOKEN is the admin token: the monitoring must not hold a token that runs commands"
            );
        }
        Ok(())
    }
}

/// Chat settings.
#[derive(Debug, confique::Config)]
pub struct ChatConfig {
    /// The client's constant in its identity token (`ro_social::IdentityKey`), from
    /// `RO_CHAT_IDENTITY_KEY`. Never stored in files. **Ignored since K418 (2):** the chat handshake's `TKN` is a
    /// per-connect value (RE 93b1b391c), so no field carries a token and the server binds chat sockets by address
    /// (K128) with the clan-verified socket kept (the boot warns when it is set). Kept only so an old `.env` loads.
    #[config(env = "RO_CHAT_IDENTITY_KEY")]
    pub identity_key: Option<Secret>,
    /// The salt every client holds for the hashes of its chat and auction sockets (`ro_social::ChatSalt`, P9-592,
    /// K417), from `RO_CHAT_SALT`. Never stored in files. Unset or empty: the registration hash of the auction
    /// socket's `pazarItems` is not looked at (the session key alone decides), as the secret of `/pre-login`
    /// without `RO_PRELOGIN_SALT`.
    #[config(env = "RO_CHAT_SALT")]
    pub salt: Option<Secret>,
}

impl ChatConfig {
    /// The key for the chat service, if one is set.
    pub fn identity_key(&self) -> Option<ro_social::IdentityKey> {
        ro_social::IdentityKey::new(self.identity_key.as_ref()?.expose())
    }

    /// The salt of the chat and auction sockets' hashes, if one is set (K417).
    pub fn salt(&self) -> Option<ro_social::ChatSalt> {
        ro_social::ChatSalt::new(self.salt.as_ref()?.expose())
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
    /// The most the log file may grow in one day, in MiB (Phase 8 Task 4, [`crate::logging::day_cap`]):
    /// above it only `error` lines are written, and above twice that nothing. At least 1. 1024,
    /// guessed: a development day at `debug` writes 3 MiB.
    #[config(default = 1024)]
    pub max_mib_per_day: u32,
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
