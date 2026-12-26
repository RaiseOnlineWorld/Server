#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use ro_game::game_day::DAILY_RESET_MINUTE_UTC;
use ro_game::instance::ActorIdRange;
use ro_game::party::PartyRules;
use ro_game::quest::rules::QuestSettings;
use ro_game::quest::wheel::WheelSettings;
use ro_script::ScriptLimits;
use ro_server::config::{
    DEFAULT_SERVER_ID, LogFileFormat, MAX_TICK_HZ, MIN_TICK_HZ, Mode, PartySection,
    QuestScriptLimitsSection, QuestSection, QuestWheelSection, REMOVED_KEYS, ZoneEndpointLimits,
    load_config,
};

fn repo_config(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../config")
        .join(name)
}

/// Runs `f` with the three secret-carrying variables removed from the process environment.
fn without_env<R>(f: impl FnOnce() -> R) -> R {
    temp_env::with_vars_unset(["RO_DB_URL", "RO_ADMIN_TOKEN", "RO_CHAT_IDENTITY_KEY"], f)
}

/// Writes `body` to a temporary config file and loads it.
fn load_str(body: &str) -> anyhow::Result<ro_server::config::Config> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("c.toml");
    std::fs::write(&path, body)?;
    load_config(&path)
}

const VALID: &str = r#"
client_build = "2026-12-04"
mode = "development"
[db]
url = "postgres://u:hunter2pw@127.0.0.1:5432/x"
[admin]
allowed_cidrs = []
[log]
dir = "logs"
[login]
tls = { cert_path = "certs/server-cert.pem", key_path = "certs/server-key.pem" }
session_ttl_s = 7200
[social]
max_connections = 16
[social_tls]
cert_path = "certs/server-cert.pem"
key_path = "certs/server-key.pem"
[world]
credential_ttl_ms = 60000
session_ttl_s = 7200
instance_capacity = 10
queue_capacity = 16
[instance]
inbound_capacity = 64
npc_actor_ids = { first = 257, last = 1023 }
spawned_actor_ids = { first = 1024, last = 4095 }
player_actor_ids = { first = 4096, last = 8192 }
[persistence]
[net]
[speed_check]
tolerance_pct = 25
window_ms = 1000
[movement]
history_len = 32
history_slack_ms = 300
correction_min_interval_ms = 1000
speed_exceeded = "correct"
invalid_position = "correct"
[interest]
relevant_timeout_ms = 5000
join_classes = ["ChatAreaMaradon_C", "ChatArea_Base_C"]
grid = { cell_size_cm = 8000, hysteresis_pct = 10, max_visible = 128, update_every_ticks = 6 }
budget = { per_connection_per_tick = 4 }
[npc]
max_per_instance = 2000
[items]
permissive_equip = false
[quest]
maximum_accepted = 5
script_wait_ms = 2000
[quest_wheel]
minimum_level = 84
excluded_premium = 1
wait_hours_after_success = 24
wait_hours_after_failure = 48
excludes_player_kill_quest = true
[party]
maximum_members = 8
invite_lifetime_s = 30
absence_grace_s = 60
vitals_interval_ms = 2000
[quest_script_limits]
call_steps = 10000
tick_steps = 40000
tick_time_ms = 4
call_backstop_ms = 50
call_bytes = 262144
vm_bytes = 16777216
load_steps = 100000
load_backstop_ms = 1000
call_actions = 8
call_cost = 1000
"#;

#[test]
fn development_config_parses() {
    let c = without_env(|| load_config(&repo_config("development.toml"))).unwrap();
    // K339: the repository serves client build 2026-12-23 (17.0.1).
    assert_eq!(c.client_build.as_str(), "2026-12-23");
    assert_eq!(c.tick_hz, 30, "K91 (2)");
    assert_eq!(c.mode, Mode::Development);
    assert_eq!(c.admin.bind, "127.0.0.1:9130".parse().unwrap());
    assert_eq!(c.admin.token, None);
    assert_eq!(c.log.level, "debug");
    // K102: the equip rules have landed (Phase 3 E2E-A fix round), so development runs them too;
    // the switch itself stays.
    assert!(
        !c.items.permissive_equip,
        "development.toml runs the equip rules (K102 switch off)"
    );
    assert!(
        c.items.test_shop_open,
        "development.toml lets the server setting open the test shop (K55)"
    );
    assert!(c.items.helper_every_channel, "K211");
    // K116: the LAN setup (0.0.0.0, 192.168.1.103, lan_public_ip 203.0.113.6) is game-server rows.
    let text = std::fs::read_to_string(repo_config("development.toml")).unwrap();
    for gone in ["lan_public_ip", "192.168.1.103", "0.0.0.0", "203.0.113.6"] {
        assert!(!text.contains(gone), "{gone} is a game-server row now");
    }
}

#[test]
fn production_config_parses() {
    let c = without_env(|| load_config(&repo_config("production.toml"))).unwrap();
    assert_eq!(c.mode, Mode::Production);
    // K272 (2): `scripts/build.*` and `scripts/ci.*` read this file's build.
    assert_eq!(c.client_build.as_str(), "2026-12-23");
    assert_eq!(c.log.level, "info");
    // K174: during development the test shop is open in production too; the server setting decides
    // (closed when development ends, on the user's reminder).
    assert!(c.items.test_shop_open);
    assert!(c.items.test_shop_open(None));
    assert!(!c.items.test_shop_open(Some(false)));
    assert!(c.items.helper_every_channel, "K211");
    // Left out, the channel rules decide.
    let text = std::fs::read_to_string(repo_config("production.toml")).unwrap();
    let without = text.replace("helper_every_channel = true\n", "");
    assert_ne!(without, text, "vacuum guard");
    assert!(
        !without_env(|| load_str(&without))
            .unwrap()
            .items
            .helper_every_channel
    );
}

#[test]
fn committed_configs_contain_no_credentials() {
    for name in ["development.toml", "production.toml"] {
        let text = std::fs::read_to_string(repo_config(name)).unwrap();
        let c = without_env(|| load_str(&text)).unwrap();
        let authority = c.db.url.expose().split("//").nth(1).unwrap_or("");
        let userinfo = authority.split('@').next().unwrap_or("");
        assert!(!userinfo.contains(':'), "{name}: password in db.url");
        assert!(!text.contains("token ="), "{name}: token in file");
    }
}

#[test]
fn env_overrides_db_url() {
    let c = temp_env::with_var(
        "RO_DB_URL",
        Some("postgres://envuser@127.0.0.1/envdb"),
        || load_config(&repo_config("development.toml")),
    )
    .unwrap();
    assert_eq!(c.db.url.expose(), "postgres://envuser@127.0.0.1/envdb");
}

#[test]
fn env_provides_admin_token() {
    let c = temp_env::with_var("RO_ADMIN_TOKEN", Some("tok-from-env"), || {
        load_config(&repo_config("development.toml"))
    })
    .unwrap();
    assert_eq!(
        c.admin.token.as_ref().map(|t| t.expose()),
        Some("tok-from-env")
    );
}

/// Unset and empty both leave the chat to the rule by address (K128); a set key is never printed.
#[test]
fn env_provides_the_chat_identity_key() {
    let load = |value: Option<&str>| {
        temp_env::with_var("RO_CHAT_IDENTITY_KEY", value, || load_str(VALID)).unwrap()
    };
    assert_eq!(load(None).chat.identity_key(), None);
    assert_eq!(load(Some("")).chat.identity_key(), None);
    let set = load(Some("made-up-key"));
    assert_eq!(
        set.chat.identity_key(),
        ro_social::IdentityKey::new("made-up-key")
    );
    assert!(set.chat.identity_key().is_some(), "vacuum guard");
    let shown = format!("{set:?} {:?}", set.chat.identity_key());
    assert!(!shown.contains("made-up-key"), "{shown}");
}

#[test]
fn defaults_apply() {
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(c.tick_hz, 30);
    assert_eq!(c.persistence, ro_game::persist::PersistConfig::default());
    assert_eq!(c.net, ro_net_tcp::TcpLimits::default());
    assert_eq!(c.log.level, "info");
    assert_eq!(c.admin.bind, "127.0.0.1:9130".parse().unwrap());
    assert_eq!(c.log.file_format, LogFileFormat::Json);
    assert!(c.log.console);
    assert_eq!(c.log.ring_lines, 1000);
    assert_eq!(c.log.max_files, 7);
    assert!(!c.log.wire_dump, "the wire log is off by default (Task 41)");
    assert_eq!(c.log.wire_dump_lines_per_minute, 60);
}

#[test]
fn the_committed_production_config_keeps_the_wire_log_off() {
    // K120 (user, 2026-12-10): the development config keeps the wire log on while we develop;
    // production must never switch it on (the loader refuses it there as well).
    let text = std::fs::read_to_string(repo_config("production.toml")).unwrap();
    assert!(
        !text
            .lines()
            .any(|l| l.trim_start().starts_with("wire_dump = true")),
        "production.toml switches the wire log on"
    );
    let dev = std::fs::read_to_string(repo_config("development.toml")).unwrap();
    assert!(
        dev.lines()
            .any(|l| l.trim_start().starts_with("wire_dump = true")),
        "development.toml must keep the wire log on (K120)"
    );
}

#[test]
fn the_wire_log_is_allowed_in_development() {
    let dev = VALID.replace(
        "[log]",
        "[log]
wire_dump = true
wire_dump_lines_per_minute = 5",
    );
    let c = without_env(|| load_str(&dev)).unwrap();
    assert!(c.log.wire_dump);
    assert_eq!(c.log.wire_dump_lines_per_minute, 5);
}

#[test]
fn the_wire_log_is_refused_in_production() {
    let prod = VALID.replace("\"development\"", "\"production\"").replace(
        "[log]",
        "[log]
wire_dump = true",
    );
    let err = without_env(|| load_str(&prod)).unwrap_err();
    assert!(format!("{err:#}").contains("log.wire_dump"), "{err:#}");
    // Vacuum guard: the same file without the switch loads.
    let off = prod.replace("wire_dump = true", "wire_dump = false");
    assert_eq!(
        without_env(|| load_str(&off)).unwrap().mode,
        Mode::Production
    );
}

#[test]
fn zero_wire_log_lines_per_minute_is_refused() {
    let bad = VALID.replace(
        "[log]",
        "[log]
wire_dump_lines_per_minute = 0",
    );
    let err = without_env(|| load_str(&bad)).unwrap_err();
    assert!(
        format!("{err:#}").contains("log.wire_dump_lines_per_minute"),
        "{err:#}"
    );
}

#[test]
fn human_log_file_is_allowed_in_development() {
    let dev = VALID.replace(
        "[log]",
        "[log]
file_format = \"human\"
ring_lines = 0",
    );
    let c = without_env(|| load_str(&dev)).unwrap();
    assert_eq!(c.log.file_format, LogFileFormat::Human);
    assert_eq!(c.log.ring_lines, 0);
}

#[test]
fn human_log_file_is_rejected_in_production() {
    let prod = VALID.replace("\"development\"", "\"production\"").replace(
        "[log]",
        "[log]
file_format = \"human\"",
    );
    let err = without_env(|| load_str(&prod)).unwrap_err();
    assert!(format!("{err:#}").contains("log.file_format"), "{err:#}");
    // Vacuum guard: the same file with JSON loads.
    let json = prod.replace("\"human\"", "\"json\"");
    assert_eq!(
        without_env(|| load_str(&json)).unwrap().mode,
        Mode::Production
    );
}

#[test]
fn unknown_log_file_format_is_rejected() {
    let bad = VALID.replace(
        "[log]",
        "[log]
file_format = \"xml\"",
    );
    assert!(without_env(|| load_str(&bad)).is_err());
}

#[test]
fn ring_above_the_maximum_is_rejected() {
    let max = ro_server::logging::ring::MAX_RING_LINES;
    let ok = VALID.replace(
        "[log]",
        &format!(
            "[log]
ring_lines = {max}"
        ),
    );
    assert_eq!(without_env(|| load_str(&ok)).unwrap().log.ring_lines, max);
    let bad = VALID.replace(
        "[log]",
        &format!(
            "[log]
ring_lines = {}",
            max + 1
        ),
    );
    let err = without_env(|| load_str(&bad)).unwrap_err();
    assert!(format!("{err:#}").contains("log.ring_lines"), "{err:#}");
}

#[test]
fn invalid_build_id_is_rejected() {
    let bad = VALID.replace("2026-12-04", "a/b");
    assert!(without_env(|| load_str(&bad)).is_err());
}

#[test]
fn zero_tick_hz_is_rejected() {
    let bad = format!("tick_hz = 0\n{VALID}");
    let err = without_env(|| load_str(&bad)).unwrap_err();
    assert!(format!("{err:#}").contains("tick_hz"), "{err:#}");
}

#[test]
fn tick_hz_is_bounded() {
    assert_eq!(MIN_TICK_HZ, 10, "udp.net_update_hz");
    for ok in [MIN_TICK_HZ, 30, MAX_TICK_HZ] {
        let c = without_env(|| load_str(&format!("tick_hz = {ok}\n{VALID}"))).unwrap();
        assert_eq!(c.tick_hz, ok);
        assert_eq!(c.instance_config().unwrap().tick_hz.get(), ok);
    }
    for bad in [MIN_TICK_HZ - 1, MAX_TICK_HZ + 1] {
        let err = without_env(|| load_str(&format!("tick_hz = {bad}\n{VALID}"))).unwrap_err();
        assert!(format!("{err:#}").contains("tick_hz"), "{err:#}");
    }
}

#[test]
fn invalid_log_level_is_rejected() {
    let bad = VALID.replace("[log]", "[log]\nlevel = \"loud\"");
    let err = without_env(|| load_str(&bad)).unwrap_err();
    assert!(format!("{err:#}").contains("log.level"), "{err:#}");
}

#[test]
fn missing_file_is_an_error() {
    assert!(without_env(|| load_config(Path::new("does/not/exist.toml"))).is_err());
}

#[test]
fn debug_output_redacts_secrets() {
    let c = temp_env::with_var("RO_ADMIN_TOKEN", Some("tok-very-secret"), || {
        load_str(VALID)
    })
    .unwrap();
    assert_eq!(c.db.url.expose(), "postgres://u:hunter2pw@127.0.0.1:5432/x");
    let shown = format!("{c:?} {c:#?}");
    assert!(!shown.contains("hunter2pw"), "db password leaked: {shown}");
    assert!(
        !shown.contains("tok-very-secret"),
        "admin token leaked: {shown}"
    );
    assert!(
        shown.contains("redacted"),
        "vacuum guard: redaction marker missing"
    );
}

/// Loads `text`, which must be refused, and returns the error text.
fn rejected_with(text: &str) -> String {
    format!("{:#}", without_env(|| load_str(text)).unwrap_err())
}

/// Loads `VALID` with `from` replaced by `to` and returns the error text.
fn rejected(from: &str, to: &str) -> String {
    let bad = VALID.replace(from, to);
    assert_ne!(bad, VALID, "vacuum guard: {from:?} is in VALID");
    format!("{:#}", without_env(|| load_str(&bad)).unwrap_err())
}

#[test]
fn development_config_has_every_phase1_section() {
    let c = without_env(|| load_config(&repo_config("development.toml"))).unwrap();
    // K116: the development row of game.game_server; its listeners and zone endpoints are rows.
    assert_eq!(c.server_id, 1, "K91 (8)");
    // K91 item 11 certificates in certs/.
    assert!(c.login.tls.cert_path.starts_with("certs"));
    assert!(c.login.tls.key_path.starts_with("certs"));
    assert!(c.social_tls.cert_path.starts_with("certs"));
    assert_eq!(c.social.max_connections, 1024);
    // World: K91 (5) credential lifetime; one session lifetime for World and the login API.
    assert_eq!(c.world.credential_ttl_ms, 60_000);
    assert_eq!(c.world.session_ttl_s, c.login.session_ttl_s);
    // K34: about 300-500 players per instance.
    assert_eq!(c.world.instance_capacity, 500);
    // Instances: 30 Hz (K91 (2)); three disjoint actor id ranges (K148): the placed NPCs 257-1023,
    // the spawned NPCs 1024-4095, the players from 4096.
    let instance = c.instance_config().unwrap();
    assert_eq!(instance.tick_hz.get(), 30);
    let range = |first, last| ActorIdRange { first, last };
    assert_eq!(c.instance.npc_actor_ids, range(257, 1023));
    assert_eq!(c.instance.spawned_actor_ids, range(1024, 4095));
    assert_eq!(c.instance.player_actor_ids.first, 4096);
    // Persistence: K91 (9) a save every 60 s; K94 P9 a drain deadline.
    assert_eq!(c.persistence.save_interval_s.get(), 60);
    assert_eq!(c.persistence.drain_deadline_s.get(), 30);
    c.net.validate().unwrap();
    // K91 (6): +25 % over a 1 s window.
    assert_eq!(c.speed_check, ro_game::movement::SpeedCheckConfig::K91);
}

/// The server's local time is UTC+3 in both committed files and without the key; an offset that does not
/// exist stops the boot (docs/phase-4/wire-times.md).
#[test]
fn the_servers_utc_offset_is_a_checked_setting() {
    let official = ro_game::server_zone::ServerZone::default();
    for name in ["development.toml", "production.toml"] {
        let text = std::fs::read_to_string(repo_config(name)).unwrap();
        assert!(text.contains("\nserver_utc_offset_hours = 3\n"), "{name}");
        let c = without_env(|| load_config(&repo_config(name))).unwrap();
        assert_eq!(c.server_zone().unwrap(), official, "{name}");
    }
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(c.server_zone().unwrap(), official, "no key");
    let set = |hours: &str| {
        VALID.replacen(
            "mode =",
            &format!("server_utc_offset_hours = {hours}\nmode ="),
            1,
        )
    };
    let c = without_env(|| load_str(&set("0"))).unwrap();
    assert_eq!(c.server_zone().unwrap().wire_s(7), 7);
    let err = without_env(|| load_str(&set("15"))).unwrap_err();
    assert!(
        format!("{err:#}").contains("server_utc_offset_hours"),
        "{err:#}"
    );
}

#[test]
fn a_zero_speed_check_window_is_rejected() {
    let err = rejected("window_ms = 1000", "window_ms = 0");
    assert!(err.contains("speed_check.window_ms"), "{err}");
}

/// Phase 2 Task 19: both committed configurations carry the `[interest]` section with the
/// registered values (docs/phase-2/guessed-values.md); the chat areas are the only classes opened at
/// the join without relevancy facts (Task 8a). The section is mandatory and strict.
#[test]
fn the_committed_configs_carry_the_registered_interest_section() {
    use ro_game::instance::OpenBudget;
    use ro_game::interest::InterestConfig;
    for name in ["development.toml", "production.toml"] {
        let c = without_env(|| load_config(&repo_config(name))).unwrap();
        let i = &c.interest;
        assert_eq!(
            i.grid,
            InterestConfig {
                cell_size_cm: 8000,
                hysteresis_pct: 10,
                max_visible: 128,
                update_every_ticks: 6,
            },
            "{name}"
        );
        assert_eq!(
            i.budget,
            OpenBudget {
                per_connection_per_tick: 4
            },
            "{name}"
        );
        assert_eq!(i.relevant_timeout_ms, 5000, "{name}");
        assert_eq!(
            i.join_classes,
            ["ChatAreaMaradon_C", "ChatArea_Base_C"],
            "{name}"
        );
        // The facts give every other class its radius; the setup of a Dorion level is accepted.
        i.setup(["NPC_C", "ChatAreaMaradon_C"]).unwrap();
    }
    let missing = VALID.replace("[interest]", "[unused_interest]");
    assert!(without_env(|| load_str(&missing)).is_err());
    let unknown = VALID.replace(
        "relevant_timeout_ms = 5000",
        "relevant_timeout_ms = 5000
radius_cm = 1",
    );
    assert!(
        without_env(|| load_str(&unknown)).is_err(),
        "a radius is no tunable"
    );
}

#[test]
fn production_config_has_every_phase1_section() {
    let c = without_env(|| load_config(&repo_config("production.toml"))).unwrap();
    assert_eq!(c.tick_hz, 30);
    assert_eq!(c.server_id, 1);
}

#[test]
fn a_missing_phase1_section_is_rejected() {
    let bad = VALID.replace("[world]", "[unused]");
    assert!(without_env(|| load_str(&bad)).is_err());
}

#[test]
fn overlapping_actor_id_ranges_are_rejected() {
    // Vacuum guard: the three disjoint ranges of VALID load.
    assert!(without_env(|| load_str(VALID)).is_ok());
    // The placed NPCs' range reaches into the spawned NPCs'.
    let err = rejected(
        "npc_actor_ids = { first = 257, last = 1023 }",
        "npc_actor_ids = { first = 257, last = 1024 }",
    );
    assert!(err.contains("overlap"), "{err}");
    assert!(err.contains("instance.npc_actor_ids"), "{err}");
    assert!(err.contains("instance.spawned_actor_ids"), "{err}");
    // The spawned NPCs' range reaches into the players'.
    let err = rejected(
        "spawned_actor_ids = { first = 1024, last = 4095 }",
        "spawned_actor_ids = { first = 1024, last = 4096 }",
    );
    assert!(err.contains("overlap"), "{err}");
    assert!(err.contains("instance.spawned_actor_ids"), "{err}");
    assert!(err.contains("instance.player_actor_ids"), "{err}");
    // The placed NPCs' range reaches past the spawned NPCs' into the players'.
    let err = rejected(
        "player_actor_ids = { first = 4096, last = 8192 }",
        "player_actor_ids = { first = 900, last = 999 }",
    );
    assert!(err.contains("overlap"), "{err}");
    assert!(err.contains("instance.player_actor_ids"), "{err}");
    assert!(err.contains("instance.npc_actor_ids"), "{err}");
    // An empty range is refused by its key.
    let err = rejected(
        "player_actor_ids = { first = 4096, last = 8192 }",
        "player_actor_ids = { first = 4096, last = 1000 }",
    );
    assert!(err.contains("player_actor_ids"), "{err}");
    let err = rejected(
        "spawned_actor_ids = { first = 1024, last = 4095 }",
        "spawned_actor_ids = { first = 1024, last = 1000 }",
    );
    assert!(err.contains("spawned_actor_ids"), "{err}");
}

#[test]
fn session_lifetimes_must_agree() {
    let err = rejected(
        "[world]\ncredential_ttl_ms = 60000\nsession_ttl_s = 7200",
        "[world]\ncredential_ttl_ms = 60000\nsession_ttl_s = 3600",
    );
    assert!(err.contains("session_ttl_s"), "{err}");
}

#[test]
fn tcp_limits_are_validated() {
    // A byte bucket smaller than the largest frame never passes one (Task 18 review).
    let err = rejected(
        "[net]",
        "[net]\nmax_payload_len = 4096\ninbound = { bytes_per_s = 100 }",
    );
    assert!(err.contains("bytes_per_s"), "{err}");
    // flood_grace_ms = 0 is refused by its type.
    let err = rejected("[net]", "[net]\ninbound = { flood_grace_ms = 0 }");
    assert!(
        err.contains("flood_grace_ms") || err.contains("nonzero") || err.contains("zero"),
        "{err}"
    );
}

// ---------------------------------------------------------------- K116: addresses left config

#[test]
fn every_key_k116_moved_into_the_game_server_tables_is_refused_by_name() {
    // vacuum guard: the login, social and zone endpoint keys of Phase 1, and the connection cap
    // the zone endpoint row holds
    assert_eq!(REMOVED_KEYS.len(), 13);
    for &(section, key, now_in) in REMOVED_KEYS {
        let bad = if key.is_empty() {
            format!(
                "{VALID}[[{section}]]\nendpoint = 1\nbind_ip = \"0.0.0.0\"\npublic_ip = \"192.168.1.103\"\nudp_port = 7000\nzone_ids = [7000]\n"
            )
        } else {
            let value = if key.ends_with("_ports") {
                "[1]"
            } else if key == "server_id" || key == "tcp_max_connections" {
                "1"
            } else {
                "\"x\""
            };
            if VALID.contains(&format!("[{section}]\n")) {
                VALID.replace(
                    &format!("[{section}]\n"),
                    &format!("[{section}]\n{key} = {value}\n"),
                )
            } else {
                format!("{VALID}[{section}]\n{key} = {value}\n")
            }
        };
        assert_ne!(bad, VALID, "vacuum guard: [{section}] is in VALID");
        let err = format!("{:#}", without_env(|| load_str(&bad)).unwrap_err());
        let name = if key.is_empty() {
            format!("[[{section}]]")
        } else {
            format!("{section}.{key}")
        };
        assert!(err.contains(&format!("`{name}`")), "{name}: {err}");
        assert!(err.contains("K116"), "{name}: {err}");
        assert!(
            err.contains(now_in),
            "{name}: names where it lives now: {err}"
        );
        assert!(err.contains("game_server"), "{name}: {err}");
    }
}

#[test]
fn the_zone_endpoint_limits_section_is_optional_and_strict() {
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(c.zone_endpoint_limits, None, "absent: the code defaults");
    let set = format!("{VALID}[zone_endpoint_limits]\nudp_idle_timeout_ms = 1234\n");
    let c = without_env(|| load_str(&set)).unwrap();
    let limits = c.zone_endpoint_limits.unwrap();
    assert_eq!(limits.udp_idle_timeout_ms.get(), 1234);
    assert_eq!(
        limits.tcp_handshake_timeout_ms,
        ZoneEndpointLimits::default().tcp_handshake_timeout_ms,
        "a key not given keeps its default"
    );
    // So does a key of the inner table: the UDP default, not the zone TCP one (Phase 4 Task 20, N-3).
    let set = format!("{VALID}[zone_endpoint_limits]\nudp_inbound = {{ burst = 900 }}\n");
    let c = without_env(|| load_str(&set)).unwrap();
    let inbound = c.zone_endpoint_limits.unwrap().udp_inbound;
    let code = ro_game::zone::UdpInboundLimit::default();
    assert_eq!(inbound.burst.get(), 900);
    assert_ne!(code.burst.get(), 900, "vacuum guard");
    assert_eq!(
        (inbound.packets_per_s, inbound.bytes_per_s),
        (code.packets_per_s, code.bytes_per_s)
    );
    // The defaults are today's code defaults (ro-game EndpointLimits).
    let code = ro_game::zone::EndpointLimits::default();
    let cap = code.tcp_max_connections;
    assert_eq!(ZoneEndpointLimits::default().with_connection_cap(cap), code);
    let err = rejected_with(&format!(
        "{VALID}[zone_endpoint_limits]\nudp_idle_timeout = 1\n"
    ));
    assert!(err.contains("udp_idle_timeout"), "{err}");
}

#[test]
fn the_default_server_id_is_the_development_row() {
    assert_eq!(DEFAULT_SERVER_ID, ro_db::DEVELOPMENT_SERVER_ID);
    // confique needs a literal default: it must load as the same id.
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(c.server_id, DEFAULT_SERVER_ID);
}

#[test]
fn the_committed_configs_hold_no_removed_key() {
    for name in ["development.toml", "production.toml"] {
        let text = std::fs::read_to_string(repo_config(name)).unwrap();
        ro_server::config::check_removed_keys(&text).unwrap();
        // vacuum guard: the check reads the file's sections
        assert!(
            text.contains("[login]") && text.contains("[social]"),
            "{name}"
        );
    }
}

#[test]
fn server_id_selects_the_game_server_row() {
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(c.server_id, DEFAULT_SERVER_ID);
    assert_eq!(DEFAULT_SERVER_ID, 1);
    let two = without_env(|| load_str(&format!("server_id = 2\n{VALID}"))).unwrap();
    assert_eq!(two.server_id, 2);
    for bad in ["0", "-1"] {
        let err = without_env(|| load_str(&format!("server_id = {bad}\n{VALID}"))).unwrap_err();
        assert!(format!("{err:#}").contains("server_id"), "{bad}: {err:#}");
    }
}

#[test]
fn a_zero_social_connection_cap_is_rejected() {
    let err = rejected("max_connections = 16", "max_connections = 0");
    assert!(err.contains("social.max_connections"), "{err}");
}

#[test]
fn npc_actor_ids_are_the_game_range_type() {
    // The section carries ro-game's own range type (`ZoneSetup::from_content` takes it).
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(
        c.instance.npc_actor_ids,
        ActorIdRange {
            first: 257,
            last: 1023
        }
    );
}

#[test]
fn release_builds_unwind_on_panic() {
    // Task 29 relies on unwinding: a panicking instance drops its players, whose leave reporters
    // report `Failed`. `panic = "abort"` would end the process instead (R-ARCH-10).
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let text = std::fs::read_to_string(manifest).unwrap();
    let doc: toml::Table = text.parse().unwrap();
    let profiles = doc["profile"].as_table().unwrap();
    assert!(!profiles.is_empty(), "vacuum guard: profiles");
    for (name, profile) in profiles {
        let panic = profile.get("panic").and_then(toml::Value::as_str);
        assert_ne!(panic, Some("abort"), "profile {name}");
    }
    assert_eq!(
        profiles["release"]
            .get("panic")
            .and_then(toml::Value::as_str),
        Some("unwind")
    );
}

/// Phase 2 Task 22 (K113 Q8): a refused move is logged or corrected; a kick is Phase 8 and the
/// configuration refuses it.
#[test]
fn a_kick_policy_is_refused() {
    for (from, to) in [
        ("speed_exceeded = \"correct\"", "speed_exceeded = \"kick\""),
        (
            "invalid_position = \"correct\"",
            "invalid_position = \"kick\"",
        ),
    ] {
        let err = rejected(from, to);
        assert!(
            err.contains("Phase 8") && err.contains("K113 Q8"),
            "{to}: {err}"
        );
    }
    // vacuum guard: "log" is accepted
    let logged = VALID.replace("speed_exceeded = \"correct\"", "speed_exceeded = \"log\"");
    let c = without_env(|| load_str(&logged)).unwrap();
    assert_eq!(
        c.movement.speed_exceeded,
        ro_game::movement::PolicySetting::Log
    );
}

/// Area review M-6: the settings of the ground heights and the web shop stand in both committed
/// files, and production has no shop until an operator names its folder.
#[test]
fn the_committed_configs_hold_the_shop_and_ground_settings() {
    for (name, shop_dir) in [
        ("development.toml", "docs/research/shop"),
        ("production.toml", ""),
    ] {
        let text = std::fs::read_to_string(repo_config(name)).unwrap();
        for key in [
            "zones_dir",
            "event_scripts_dir",
            "quest_scripts_dir",
            "market_not_ordered_file",
            "web_shop_dir",
            "web_shop_host",
        ] {
            let line = format!("{key} = ");
            assert_eq!(text.lines().filter(|l| l.starts_with(&line)).count(), 1);
        }
        let c = without_env(|| load_config(&repo_config(name))).unwrap();
        assert_eq!(c.zones_dir, Path::new("data/zones"), "{name}");
        // K339: the quest scripts of build 2026-12-23
        assert_eq!(
            c.event_scripts_dir,
            Path::new("scripts/lua/events"),
            "{name}"
        );
        assert_eq!(
            c.quest_scripts_dir,
            Path::new("scripts/lua/quests-2026-12-23"),
            "{name}"
        );
        assert_eq!(
            c.market_not_ordered_file,
            Path::new("config/market-not-ordered.txt"),
            "{name}"
        );
        assert_eq!(c.web_shop_dir, Path::new(shop_dir), "{name}");
        assert_eq!(c.web_shop_host, "shop.riseonlineworld.com", "{name}");
    }
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(c.web_shop_dir, Path::new(""), "no key: no shop");
}

/// P9-294: the rules Phase 5 kept in code are settings: the quests (`[quest]`), the party (`[party]`) and
/// the limits of the quest scripts (`[quest_script_limits]`). Both committed files hold the values the code
/// had (every one `guessed`), and a changed value reaches the rules.
#[test]
fn the_quest_party_and_script_rules_are_settings() {
    for name in ["development.toml", "production.toml"] {
        let c = without_env(|| load_config(&repo_config(name))).unwrap();
        assert_eq!(c.quest_settings(), QuestSettings::default(), "{name}");
        assert_eq!(c.daily_reset_minute_utc, DAILY_RESET_MINUTE_UTC, "{name}");
        assert_eq!(c.party.rules(), PartyRules::default(), "{name}");
        assert_eq!(
            c.quest_script_limits.limits(),
            ScriptLimits::default(),
            "{name}"
        );
        // what code that builds a `Config` by hand takes
        assert_eq!(c.quest, QuestSection::default(), "{name}");
        assert_eq!(c.quest_wheel, QuestWheelSection::default(), "{name}");
        assert_eq!(c.party, PartySection::default(), "{name}");
        assert_eq!(
            c.quest_script_limits,
            QuestScriptLimitsSection::default(),
            "{name}"
        );
    }
    let changed = VALID
        .replace("maximum_accepted = 5", "maximum_accepted = 3")
        .replace("script_wait_ms = 2000", "script_wait_ms = 1500")
        .replace("maximum_members = 8", "maximum_members = 6")
        .replace("vitals_interval_ms = 2000", "vitals_interval_ms = 500")
        .replace("tick_time_ms = 4", "tick_time_ms = 6")
        .replace("minimum_level = 84", "minimum_level = 80")
        .replace("excluded_premium = 1", "excluded_premium = 0")
        .replace(
            "wait_hours_after_failure = 48",
            "wait_hours_after_failure = 36",
        )
        .replace(
            "mode = \"development\"",
            "mode = \"development\"\ndaily_reset_minute_utc = 1200",
        );
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(
        c.daily_reset_minute_utc, DAILY_RESET_MINUTE_UTC,
        "the default of a file without the key"
    );
    let c = without_env(|| load_str(&changed)).unwrap();
    assert_eq!(
        c.quest_settings(),
        QuestSettings {
            maximum_accepted: 3,
            script_wait: Duration::from_millis(1_500),
            daily_reset_minute_utc: 1_200,
            wheel: WheelSettings {
                minimum_level: 80,
                excluded_premium: ro_protocol::enums::EPremiumType::None,
                wait_hours_after_success: 24,
                wait_hours_after_failure: 36,
                excludes_player_kill_quest: true,
            },
        }
    );
    let party = c.party.rules();
    assert_eq!(party.maximum_members, 6);
    assert_eq!(party.vitals_interval, Duration::from_millis(500));
    assert_eq!(party.invite_lifetime, Duration::from_secs(30));
    assert_eq!(party.absence_grace, Duration::from_secs(60));
    assert_eq!(
        c.quest_script_limits.limits().tick_time,
        Duration::from_millis(6)
    );
}

/// A rule that cannot work stops the boot and names its key.
#[test]
fn quest_party_and_script_rules_that_cannot_work_are_refused() {
    for (from, to, key) in [
        (
            "maximum_accepted = 5",
            "maximum_accepted = 0",
            "quest.maximum_accepted",
        ),
        (
            "script_wait_ms = 2000",
            "script_wait_ms = 0",
            "quest.script_wait_ms",
        ),
        (
            "maximum_members = 8",
            "maximum_members = 1",
            "party.maximum_members",
        ),
        (
            "invite_lifetime_s = 30",
            "invite_lifetime_s = 0",
            "party.invite_lifetime_s",
        ),
        (
            "absence_grace_s = 60",
            "absence_grace_s = 0",
            "party.absence_grace_s",
        ),
        (
            "vitals_interval_ms = 2000",
            "vitals_interval_ms = 0",
            "party.vitals_interval_ms",
        ),
        (
            "call_steps = 10000",
            "call_steps = 50000",
            "quest_script_limits",
        ),
        ("vm_bytes = 16777216", "vm_bytes = 0", "quest_script_limits"),
        (
            "minimum_level = 84",
            "minimum_level = 0",
            "quest_wheel.minimum_level",
        ),
        (
            "excluded_premium = 1",
            "excluded_premium = 200",
            "is not a premium type",
        ),
        (
            "mode = \"development\"",
            "mode = \"development\"\ndaily_reset_minute_utc = 1440",
            "daily_reset_minute_utc",
        ),
    ] {
        let error = rejected(from, to);
        assert!(error.contains(key), "{to}: {error}");
    }
    // vacuum guard: each section is required
    for section in [
        "[quest]\n",
        "[quest_wheel]\n",
        "[party]\n",
        "[quest_script_limits]\n",
    ] {
        assert!(VALID.contains(section), "{section}");
    }
    let party = "[party]\nmaximum_members = 8\ninvite_lifetime_s = 30\nabsence_grace_s = 60\nvitals_interval_ms = 2000\n";
    let error = rejected(party, "");
    assert!(error.contains("party"), "{error}");
}
