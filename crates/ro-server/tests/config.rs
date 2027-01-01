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
    load_config, require_environment,
};

fn repo_config(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../config")
        .join(name)
}

/// Runs `f` with the variables a configuration reads removed from the process environment.
fn without_env<R>(f: impl FnOnce() -> R) -> R {
    temp_env::with_vars_unset(
        [
            "RO_DB_URL",
            "RO_ADMIN_TOKEN",
            "RO_METRICS_TOKEN",
            "RO_MAINTENANCE",
            "RO_GM_NETWORKS",
            "RO_PRELOGIN_SALT",
            "RO_HARDWARE_KEY",
            "RO_TOTP_KEY",
            "RO_SMTP_HOST",
            "RO_SMTP_USER",
            "RO_SMTP_PASSWORD",
            "RO_MAIL_FROM",
            "RO_CHAT_IDENTITY_KEY",
            "RO_CHAT_SALT",
        ],
        f,
    )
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
    // Keys and string values only: a comment may name them (G-Q-65).
    let text = std::fs::read_to_string(repo_config("development.toml")).unwrap();
    let words = keys_and_strings(&text);
    assert!(
        words.iter().any(|w| w == "client_build"),
        "vacuum guard: {words:?}"
    );
    for gone in ["lan_public_ip", "192.168.1.103", "0.0.0.0", "203.0.113.6"] {
        assert!(
            !words.iter().any(|w| w.contains(gone)),
            "{gone} is a game-server row now"
        );
    }
}

/// Every key and every string value of a TOML document, nested tables and arrays included;
/// comments are not part of it.
fn keys_and_strings(text: &str) -> Vec<String> {
    fn walk(value: &toml::Value, out: &mut Vec<String>) {
        match value {
            toml::Value::String(s) => out.push(s.clone()),
            toml::Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
            toml::Value::Table(table) => {
                for (key, v) in table {
                    out.push(key.clone());
                    walk(v, out);
                }
            }
            _ => {}
        }
    }
    let table: toml::Table = text.parse().unwrap();
    let mut out = Vec::new();
    walk(&toml::Value::Table(table), &mut out);
    out
}

#[test]
fn the_scan_for_moved_keys_reads_keys_and_values_but_not_comments() {
    let words = keys_and_strings(
        "# lan_public_ip moved to the rows; 0.0.0.0 too\n[a]\nbind = \"0.0.0.0:1\"\nlist = [\"x\"]\n",
    );
    assert_eq!(words, ["a", "bind", "0.0.0.0:1", "list", "x"]);
}

#[test]
fn production_config_parses() {
    let c = without_env(|| load_config(&repo_config("production.toml"))).unwrap();
    assert_eq!(c.mode, Mode::Production);
    // K272 (2): `scripts/build.*` and `scripts/ci.*` read this file's build.
    assert_eq!(c.client_build.as_str(), "2026-12-23");
    assert_eq!(c.log.level, "info");
    // K233 (4): the test shop is closed on the live server, whatever the server setting says.
    assert!(!c.items.test_shop_open);
    assert!(!c.items.test_shop_open(None));
    assert!(!c.items.test_shop_open(Some(true)));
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
    // K301 (2), K308 (5): rare drops are announced; left out, still announced; false turns it off.
    assert!(c.items.announce_rare_drops);
    let without = text.replace("announce_rare_drops = true\n", "");
    assert_ne!(without, text, "vacuum guard");
    assert!(
        without_env(|| load_str(&without))
            .unwrap()
            .items
            .announce_rare_drops
    );
    let off = text.replace(
        "announce_rare_drops = true\n",
        "announce_rare_drops = false\n",
    );
    assert!(
        !without_env(|| load_str(&off))
            .unwrap()
            .items
            .announce_rare_drops
    );
    // K324: the upgrade captcha every 50 upgrades; left out, still 50; the setting changes the number.
    assert_eq!(c.items.upgrade_captcha_every, 50);
    let without = text.replace("upgrade_captcha_every = 50\n", "");
    assert_ne!(without, text, "vacuum guard");
    let every = |text: &str| {
        without_env(|| load_str(text))
            .unwrap()
            .items
            .upgrade_captcha_every
    };
    assert_eq!(every(&without), 50);
    let changed = text.replace(
        "upgrade_captcha_every = 50\n",
        "upgrade_captcha_every = 7\n",
    );
    assert_ne!(changed, text, "vacuum guard");
    assert_eq!(every(&changed), 7);
}

#[test]
fn committed_configs_contain_no_credentials() {
    for name in ["development.toml", "production.toml"] {
        let text = std::fs::read_to_string(repo_config(name)).unwrap();
        let c = without_env(|| load_str(&text)).unwrap();
        let authority = c.db.url.expose().split("//").nth(1).unwrap_or("");
        let userinfo = authority.split('@').next().unwrap_or("");
        assert!(!userinfo.contains(':'), "{name}: password in db.url");
        // No `token = …` line (a key that ends in `token`, like `loopback_without_token`, is no token).
        let has_token = text.lines().any(|line| {
            line.split_once('=')
                .is_some_and(|(key, _)| key.trim() == "token")
        });
        assert!(!has_token, "{name}: token in file");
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

/// K417: the chat and auction salt comes from `RO_CHAT_SALT` alone; unset and empty both leave the auction's
/// registration hash unchecked, and a set salt is never printed.
#[test]
fn env_provides_the_chat_salt() {
    let load = |value: Option<&str>| {
        temp_env::with_var("RO_CHAT_SALT", value, || load_str(VALID)).unwrap()
    };
    assert_eq!(load(None).chat.salt(), None);
    assert_eq!(load(Some("")).chat.salt(), None);
    let set = load(Some("made-up-chat-salt"));
    assert_eq!(
        set.chat.salt(),
        ro_social::ChatSalt::new("made-up-chat-salt")
    );
    assert!(set.chat.salt().is_some(), "vacuum guard");
    let shown = format!("{set:?} {:?}", set.chat.salt());
    assert!(!shown.contains("made-up-chat-salt"), "{shown}");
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
fn an_outage_that_moves_players_out_before_the_logins_close_is_refused() {
    let with = |section: &str| format!("{VALID}\n[outage]\n{section}\n");
    let c = without_env(|| load_str(&with("move_out_after_s = 120"))).unwrap();
    assert_eq!(c.outage.unwrap().no_login_after_s.get(), 60);
    for bad in ["move_out_after_s = 60", "no_login_after_s = 300"] {
        let err = without_env(|| load_str(&with(bad))).unwrap_err();
        assert!(
            format!("{err:#}").contains("outage.no_login_after_s"),
            "{bad}: {err:#}"
        );
    }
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
    // Phase 8 Task 11: a final save and an item transaction of 5,000 players, and a spare.
    assert_eq!(c.persistence.queue_capacity.get(), 12_000);
    // K234 (3): one minute, five minutes.
    assert_eq!(c.outage, Some(ro_server::outage::OutageConfig::default()));
    c.net.validate().unwrap();
    // K91 (6): +25 % over a 1 s window.
    assert_eq!(c.speed_check, ro_game::movement::SpeedCheckConfig::K91);
}

/// The content editor speaks plain HTTP: it never listens where another machine reaches it, not in
/// development either.
#[test]
fn the_content_editor_listens_on_this_machine_only() {
    let load = |bind: &str, origin: &str| {
        let section = format!("[editor]\nbind = \"{bind}\"\norigin = \"{origin}\"");
        without_env(|| load_str(&format!("{VALID}\n{section}\n")))
    };
    let good = load("127.0.0.1:9132", "http://localhost:9132").unwrap();
    assert_eq!(good.editor.unwrap().bind.port(), 9132);
    assert!(load("[::1]:9132", "http://localhost:9132").is_ok());
    for (bind, origin) in [
        ("0.0.0.0:9132", "http://localhost:9132"),
        ("192.0.2.1:9132", "http://localhost:9132"),
        ("127.0.0.1:9132", "http://editor.example.org"),
        ("127.0.0.1:9132", "localhost:9132"),
    ] {
        let err = load(bind, origin).unwrap_err();
        assert!(
            format!("{err:#}").contains("editor."),
            "{bind} {origin}: {err:#}"
        );
    }
    assert!(without_env(|| load_str(VALID)).unwrap().editor.is_none());
    // On the live server it stays off until somebody needs it.
    let live = std::fs::read_to_string(repo_config("production.toml")).unwrap();
    assert!(!live.lines().any(|line| line == "[editor]"));
}

/// Phase 8 Task 20: a key nobody can guess, or none.
#[test]
fn a_short_hardware_key_is_refused_and_none_is_allowed() {
    let load = |key: Option<&str>| {
        without_env(|| temp_env::with_var("RO_HARDWARE_KEY", key, || load_str(VALID)))
    };
    for none in [None, Some("")] {
        assert!(load(none).unwrap().hardware_key().unwrap().is_none());
    }
    let long = "k".repeat(32);
    let config = load(Some(&long)).unwrap();
    assert!(config.hardware_key().unwrap().is_some());
    assert!(!format!("{config:?}").contains(&long));
    let err = load(Some(&long[1..])).unwrap_err();
    assert!(format!("{err:#}").contains("RO_HARDWARE_KEY"), "{err:#}");
}

/// K412 (2): the key of the 2FA secrets is one nobody can guess, or none (2FA is then not offered); it never
/// shows in the configuration's `Debug`.
#[test]
fn a_short_totp_key_is_refused_and_none_is_allowed() {
    let load = |key: Option<&str>| {
        without_env(|| temp_env::with_var("RO_TOTP_KEY", key, || load_str(VALID)))
    };
    for none in [None, Some("")] {
        assert!(load(none).unwrap().totp_key().unwrap().is_none());
    }
    let long = "t".repeat(32);
    let config = load(Some(&long)).unwrap();
    assert!(config.totp_key().unwrap().is_some());
    assert!(!format!("{config:?}").contains(&long));
    let err = load(Some(&long[1..])).unwrap_err();
    assert!(format!("{err:#}").contains("RO_TOTP_KEY"), "{err:#}");
}

/// K234 (4), K305 (1): without named networks a GM logs in from everywhere, the live server too; with them,
/// from those only.
#[test]
fn a_gm_logs_in_from_the_named_networks_only_in_production() {
    let office = "198.51.100.7".parse().unwrap();
    let load = |file: &str, list: Option<&str>| {
        without_env(|| {
            temp_env::with_vars(
                [
                    ("RO_GM_NETWORKS", list),
                    ("RO_ADMIN_TOKEN", Some("0123456789abcdef0123456789abcdef")),
                ],
                || load_config(&repo_config(file)),
            )
        })
    };
    let networks = |file, list| load(file, list).unwrap().gm_networks().unwrap();
    assert!(networks("development.toml", None).allows(office));
    assert!(!networks("development.toml", Some("192.0.2.0/24")).allows(office));
    // K305 (1): no list is enforced until the user names networks.
    assert!(networks("production.toml", None).allows(office));
    assert!(networks("production.toml", Some("")).allows(office));
    assert!(!networks("production.toml", None).is_nobody());
    let named = networks("production.toml", Some("192.0.2.0/24, 198.51.100.7"));
    assert!(named.allows(office) && !named.allows("198.51.100.8".parse().unwrap()));
    for bad in ["0.0.0.0/0", "192.0.2.1, ::/0", "the office"] {
        let err = load("production.toml", Some(bad)).unwrap_err();
        assert!(format!("{err:#}").contains("RO_GM_NETWORKS"), "{err:#}");
    }
    // The addresses of people belong into no file of the repository.
    for file in ["development.toml", "production.toml"] {
        let text = std::fs::read_to_string(repo_config(file)).unwrap();
        assert!(
            !text.lines().any(|l| l.starts_with("gm_networks")),
            "{file}"
        );
    }
}

#[test]
fn the_violation_policy_goes_no_further_than_decided() {
    use ro_game::violation_policy::{PolicySettings, Step};
    use ro_server::violation_config::policy;
    let load = |text: &str| without_env(|| load_str(&format!("{VALID}\n{text}\n")));
    // Without the section, and as committed: nothing harder than a correction, and nobody is
    // disconnected for a claim, until the user has decided.
    let c = load("").unwrap();
    let deps = policy(c.violation.as_ref(), c.violation_rule.as_deref()).unwrap();
    assert_eq!(*deps.rules, PolicySettings::default().rules().unwrap());
    assert!(!deps.gm_claim_disconnect);
    for file in ["development.toml", "production.toml"] {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/");
        let text = std::fs::read_to_string(format!("{path}{file}")).unwrap();
        for line in ["highest_step = \"correct\"", "gm_claim_disconnect = false"] {
            assert!(text.lines().any(|l| l == line), "{file}: {line}");
        }
    }

    let kick = "[violation]\nhighest_step = \"kick\"\ngm_claim_disconnect = true\n\
                [[violation_rule]]\nkind = \"refused_call\"\nseverity = \"high\"\ncount = 2\n\
                window_s = 60\naction = \"kick\"";
    let c = load(kick).unwrap();
    assert_eq!(c.violation.as_ref().unwrap().highest_step, Step::Kick);
    assert_eq!(c.violation_rule.as_ref().unwrap().len(), 1);
    assert!(
        policy(c.violation.as_ref(), c.violation_rule.as_deref())
            .unwrap()
            .gm_claim_disconnect
    );
    // A rule that is too hard for its kind, and a step that does not exist.
    let too_hard = kick.replace("refused_call", "flood_rate");
    let err = load(&too_hard).unwrap_err();
    assert!(format!("{err:#}").contains("too hard"), "{err:#}");
    assert!(load("[violation]\nhighest_step = \"ban\"").is_err());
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

/// `[limits]` (Phase 8 Task 3): absent, it is the code's default; one assumption makes the limits per
/// address; too few places for it, a text that is no network and a load test's network in production
/// stop the boot.
#[test]
fn the_limits_follow_from_the_players_of_one_address() {
    let absent = without_env(|| load_str(VALID)).unwrap();
    assert!(absent.limits.is_none());
    let default = ro_server::config::LimitsSection::default().login().unwrap();
    assert_eq!(default, ro_login::LoginLimits::default());
    for file in ["development.toml", "production.toml"] {
        let c = without_env(|| load_config(&repo_config(file))).unwrap();
        let limits = c.limits.expect("the committed files state them");
        assert_eq!(limits.login().unwrap(), default, "{file}");
    }

    let with = |section: &str| without_env(|| load_str(&format!("{VALID}\n[limits]\n{section}")));
    let c = with("players_per_address = 40\ntrusted_test_sources = [\"192.0.2.0/24\"]").unwrap();
    let limits = c.limits.unwrap().login().unwrap();
    assert_eq!(limits.failed_logins, 40);
    assert_eq!(limits.connections.login_per_source, 160);
    assert_eq!(limits.connections.shop_per_source, 240);
    assert_eq!(limits.sources.key("192.0.2.7".parse().unwrap()), None);
    assert!(limits.sources.key("192.0.3.7".parse().unwrap()).is_some());

    for (section, names) in [
        ("players_per_address = 200", "login connections"),
        ("shop_connections = 100", "shop connections"),
        (
            "trusted_test_sources = [\"everywhere\"]",
            "limits.trusted_test_sources",
        ),
        ("per_address = 256", "per_address"),
    ] {
        let error = format!("{:#}", with(section).unwrap_err());
        assert!(error.contains(names), "{section}: {error}");
    }
    let production = VALID.replace("\"development\"", "\"production\"");
    let load =
        |section: &str| without_env(|| load_str(&format!("{production}\n[limits]\n{section}")));
    assert!(load("trusted_test_sources = []").is_ok(), "vacuum guard");
    let error = load("trusted_test_sources = [\"192.0.2.0/24\"]").unwrap_err();
    assert!(
        format!("{error:#}").contains("refused in production"),
        "{error:#}"
    );
}

/// Phase 8 Task 4: with the committed settings one client's burst leaves room in the queue it shares with
/// the whole instance, and a full instance whose clients all send as much as the busiest one measured (68
/// datagrams a second, docs/phase-8/client-rates.md) fits several times.
#[test]
fn a_full_busy_instance_fits_its_queue() {
    const BUSIEST_PER_S: u32 = 68;
    for file in ["development.toml", "production.toml"] {
        let c = without_env(|| load_config(&repo_config(file))).unwrap();
        let queue = u32::try_from(c.instance.inbound_capacity.get()).unwrap();
        let rate = c.zone_endpoint_limits.unwrap_or_default().udp_inbound;
        assert!(rate.burst.get() * 6 <= queue, "{file}");
        assert!(rate.packets_per_s.get() > BUSIEST_PER_S * 4, "{file}");
        let per_tick = c.world.instance_capacity * BUSIEST_PER_S / c.tick_hz;
        assert_eq!(
            (c.world.instance_capacity, per_tick),
            (500, 1_133),
            "{file}"
        );
        assert!(per_tick * 3 <= queue, "{file}");
    }
    let production = without_env(|| load_config(&repo_config("production.toml"))).unwrap();
    // 5,000 players with a chat and an auction socket each, and a fifth to spare.
    assert_eq!(production.social.max_connections, 12_000);
}

#[test]
fn a_log_without_a_daily_limit_is_refused() {
    let err = rejected("dir = \"logs\"", "dir = \"logs\"\nmax_mib_per_day = 0");
    assert!(err.contains("log.max_mib_per_day"), "{err}");
}

#[test]
fn the_metrics_listener_is_off_without_a_token_and_never_shares_the_admin_token() {
    let production = VALID.replace("\"development\"", "\"production\"");
    let c = without_env(|| load_str(VALID)).unwrap();
    assert_eq!(c.metrics.effective_token(), None);
    assert_eq!(c.metrics.bind, "127.0.0.1:9131".parse().unwrap());
    let c = temp_env::with_vars(
        [
            ("RO_DB_URL", None),
            ("RO_ADMIN_TOKEN", None),
            ("RO_METRICS_TOKEN", Some("  ")),
        ],
        || load_str(&production),
    )
    .unwrap();
    assert_eq!(c.metrics.effective_token(), None, "blank counts as absent");

    let good = "metrics-token-of-the-config-tests";
    let with = |token: &str, extra: &str| {
        temp_env::with_vars(
            [
                ("RO_DB_URL", None),
                ("RO_ADMIN_TOKEN", Some("admin-token-of-the-config-tests-00")),
                ("RO_METRICS_TOKEN", Some(token)),
            ],
            || load_str(&format!("{production}\n{extra}")),
        )
    };
    let c = with(good, "").unwrap();
    assert_eq!(c.metrics.effective_token(), Some(good));
    assert!(!format!("{c:?}").contains(good), "Debug shows the token");
    for (token, extra, names) in [
        ("short", "", "fewer than 32"),
        (
            "admin-token-of-the-config-tests-00",
            "",
            "is the admin token",
        ),
        (good, "[metrics]\nbind = \"0.0.0.0:9131\"", "metrics.bind"),
    ] {
        let error = format!("{:#}", with(token, extra).unwrap_err());
        assert!(error.contains(names), "{error}");
        assert!(!error.contains(token) || token == "short", "{error}");
    }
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
            "navmesh_dir",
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
        assert_eq!(c.navmesh_dir, Path::new("data/navmesh"), "{name}");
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

/// Phase 8 Task 7: a deployment starts the server closed through the environment; no committed file
/// does, so a restart after it is an ordinary one.
#[test]
fn maintenance_comes_from_the_environment() {
    for name in ["development.toml", "production.toml"] {
        let path = repo_config(name);
        assert!(!without_env(|| load_config(&path)).unwrap().maintenance);
        for (value, closed) in [("true", true), ("1", true), ("false", false)] {
            let c = temp_env::with_var("RO_MAINTENANCE", Some(value), || load_config(&path));
            assert_eq!(c.unwrap().maintenance, closed, "{name} {value}");
        }
    }
}

/// G-P8-01: production takes its secrets from the environment and says which one is missing.
#[test]
fn production_requires_its_secrets_from_the_environment() {
    let names = ["RO_DB_URL", "RO_ADMIN_TOKEN"];
    let with = |set: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            set.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    };
    let both = with(&[
        ("RO_DB_URL", "postgres://x"),
        ("RO_ADMIN_TOKEN", "hunter2pw"),
    ]);
    assert!(require_environment(Mode::Production, &names, both).is_ok());
    let error = require_environment(Mode::Production, &names, with(&[]))
        .unwrap_err()
        .to_string();
    assert!(error.contains("RO_DB_URL and RO_ADMIN_TOKEN"), "{error}");
    let blank = with(&[("RO_DB_URL", "  "), ("RO_ADMIN_TOKEN", "hunter2pw")]);
    let error = require_environment(Mode::Production, &names, blank)
        .unwrap_err()
        .to_string();
    assert!(error.contains("needs RO_DB_URL from"), "{error}");
    assert!(!error.contains("hunter2pw"), "{error}");
    assert!(require_environment(Mode::Development, &names, with(&[])).is_ok());
}

/// G-P8-02: the admin API speaks plain HTTP, so production never binds it outside loopback, token and
/// networks or not.
#[test]
fn production_refuses_an_admin_bind_outside_loopback() {
    let text = std::fs::read_to_string(repo_config("production.toml")).unwrap();
    for bind in ["0.0.0.0:9130", "192.168.1.103:9130", "[::]:9130"] {
        let public = text.replace("127.0.0.1:9130", bind);
        assert_ne!(public, text, "vacuum guard");
        let error = rejected_with(&public);
        assert!(
            error.contains("admin.bind") && error.contains("SSH tunnel"),
            "{error}"
        );
        // Development on a LAN may, guarded by ro-admin.
        let lan = public
            .replace("mode = \"production\"", "mode = \"development\"")
            .replace("file_format = \"json\"", "file_format = \"human\"");
        assert!(without_env(|| load_str(&lan)).is_ok(), "{bind}");
    }
    let v6 = text.replace("127.0.0.1:9130", "[::1]:9130");
    assert!(without_env(|| load_str(&v6)).is_ok());
}

/// Data review N-2: the binary knows the stamp of the snapshot and mapping it was built with.
#[test]
fn the_binary_carries_the_stamp_of_its_snapshot_and_mapping() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let stamp = ro_db::content_stamp::content_stamp(
        &root
            .join("data/builds")
            .join(ro_protocol::CLIENT_BUILD)
            .join("manifest.toml"),
        &root.join("docs/data/mapping"),
    )
    .unwrap();
    assert_eq!(ro_server::boot::content_source(), stamp);
}

/// The text of a file of the repository.
fn repo_text(path: &str) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

/// Phase 8 Task 7: `scripts/deploy.sh` proves a step by words this program writes. A changed word would
/// make every deployment go back, or worse, take a wrong answer for a right one.
#[test]
fn the_deployment_script_reads_the_words_the_server_writes() {
    use ro_db::SchemaStatus;
    use ro_server::boot::BootStep;
    use ro_server::maintenance::{
        CHECK_COMMAND, CLOSED_LINE, OPEN_COMMAND, STATE_COMMAND, ServerState,
    };
    use ro_server::operations::status_word;
    let script = repo_text("scripts/deploy.sh");
    for word in [
        BootStep::Login.message(),
        CLOSED_LINE,
        STATE_COMMAND,
        OPEN_COMMAND,
        CHECK_COMMAND,
        status_word(SchemaStatus::UpToDate),
        status_word(SchemaStatus::Behind),
    ] {
        assert!(script.contains(word), "{word}");
    }
    for state in [ServerState::Closed, ServerState::Open] {
        assert!(script.contains(&format!("wait_for {} ", state.as_str())));
    }
    // The two lines of the final saves: message and field as the console format writes them.
    assert!(
        script.contains("persistence drained unsaved=0$") && script.contains("shutdown complete$")
    );
    let shutdown = repo_text("crates/ro-server/src/shutdown.rs");
    assert!(shutdown.contains("unsaved = 0, \"persistence drained\""));
    assert!(repo_text("crates/ro-server/src/boot.rs").contains("\"shutdown complete\""));
}

/// systemd kills a server that is still saving when its stop limit is below the worst case.
#[test]
fn the_service_waits_for_the_whole_shutdown() {
    let unit = repo_text("ops/systemd/ro-server.service");
    let limit: u64 = unit
        .lines()
        .find_map(|line| line.strip_prefix("TimeoutStopSec="))
        .unwrap()
        .parse()
        .unwrap();
    let c = without_env(|| load_config(&repo_config("production.toml"))).unwrap();
    let worst =
        ro_server::shutdown::WORST_CASE_FIXED.as_secs() + c.persistence.drain_deadline_s.get();
    assert!(limit > worst, "TimeoutStopSec {limit}, worst case {worst}");
}

/// K233 (4): the live server does not start with the developer test shop open.
#[test]
fn production_refuses_the_open_test_shop() {
    let text = std::fs::read_to_string(repo_config("production.toml")).unwrap();
    let open = text.replace("test_shop_open = false", "test_shop_open = true");
    assert_ne!(open, text, "vacuum guard");
    let error = format!("{:#}", without_env(|| load_str(&open)).unwrap_err());
    assert!(error.contains("items.test_shop_open"), "{error}");
}

/// K401 (3): the switch that turns the server's own macro captchas off is for development only: the
/// development file turns it on, production's keeps it off and refuses it on.
#[test]
fn production_refuses_the_macro_captchas_off() {
    let development = without_env(|| load_config(&repo_config("development.toml"))).unwrap();
    assert!(development.items.macro_captchas_off);
    let text = std::fs::read_to_string(repo_config("production.toml")).unwrap();
    let live = without_env(|| load_config(&repo_config("production.toml"))).unwrap();
    assert!(!live.items.macro_captchas_off);
    let off = text.replace("macro_captchas_off = false", "macro_captchas_off = true");
    assert_ne!(off, text, "vacuum guard");
    let error = format!("{:#}", without_env(|| load_str(&off)).unwrap_err());
    assert!(error.contains("items.macro_captchas_off"), "{error}");
}

/// `[panel]` (Phase 8 Task 12): optional; https exactly with a certificate, and always in production.
#[test]
fn the_panel_section_names_an_origin_that_fits_its_certificate() {
    const TLS: &str = "[panel.tls]\ncert_path = \"c.pem\"\nkey_path = \"k.pem\"";
    assert!(without_env(|| load_str(VALID)).unwrap().panel.is_none());
    let production = VALID.replace("\"development\"", "\"production\"");
    let load = |base: &str, origin: &str, rest: &str| {
        without_env(|| load_str(&format!("{base}\n[panel]\norigin = \"{origin}\"\n{rest}")))
    };
    let (http, https) = ("http://localhost:9250", "https://account.example.org");
    let panel = load(VALID, http, "").unwrap().panel.unwrap();
    assert_eq!(
        panel.connections.get(),
        ro_login::config::PANEL_MAX_CONNECTIONS
    );
    assert!(load(&production, https, TLS).is_ok());
    for (base, origin, rest, names) in [
        (VALID, https, "", "exactly when"),
        (VALID, http, TLS, "exactly when"),
        (VALID, "http://account.example.org", "", "this machine only"),
        (VALID, http, "connections = 100", "panel.connections"),
        (VALID, http, "port = 1", "port"),
        (production.as_str(), http, "", "https in production"),
    ] {
        let error = format!("{:#}", load(base, origin, rest).unwrap_err());
        assert!(error.contains(names), "{origin} {rest}: {error}");
    }
    let development = without_env(|| load_config(&repo_config("development.toml"))).unwrap();
    assert_eq!(development.panel.unwrap().origin, http);
    let live = without_env(|| load_config(&repo_config("production.toml"))).unwrap();
    assert!(live.panel.is_none(), "off until there is a domain");
}

/// P9-618: `[panel.trusted_proxy]` is off by default; when set it names at least one address, only
/// addresses of this machine, and one of the two headers.
#[test]
fn the_panels_trusted_proxy_is_off_by_default_and_only_on_this_machine() {
    use ro_login::ForwardedHeader;
    let load = |rest: &str| {
        without_env(|| {
            load_str(&format!(
                "{VALID}\n[panel]\norigin = \"http://localhost:9250\"\n{rest}"
            ))
        })
    };
    assert_eq!(load("").unwrap().panel.unwrap().trusted_proxy, None);
    let on = load(
        "[panel.trusted_proxy]\naddresses = [\"127.0.0.1\", \"::1\"]\nheader = \"x-forwarded-for\"",
    )
    .unwrap()
    .panel
    .unwrap()
    .trusted_proxy
    .unwrap();
    assert_eq!(on.header, ForwardedHeader::XForwardedFor);
    assert_eq!(on.addresses.len(), 2);
    let rfc = load("[panel.trusted_proxy]\naddresses = [\"127.0.0.1\"]\nheader = \"forwarded\"")
        .unwrap()
        .panel
        .unwrap()
        .trusted_proxy
        .unwrap();
    assert_eq!(rfc.header, ForwardedHeader::Forwarded);
    for (rest, names) in [
        ("addresses = []\nheader = \"forwarded\"", "names no address"),
        (
            "addresses = [\"127.0.0.1\", \"203.0.113.1\"]\nheader = \"forwarded\"",
            "203.0.113.1 is not an address of this machine",
        ),
        (
            "addresses = [\"127.0.0.1\"]\nheader = \"x-real-ip\"",
            "x-real-ip",
        ),
        ("addresses = [\"127.0.0.1\"]", "header"),
        (
            "addresses = [\"127.0.0.1\"]\nheader = \"forwarded\"\ntrust_all = true",
            "trust_all",
        ),
    ] {
        let error = format!(
            "{:#}",
            load(&format!("[panel.trusted_proxy]\n{rest}")).unwrap_err()
        );
        assert!(error.contains(names), "{rest}: {error}");
    }
    for file in ["development.toml", "production.toml"] {
        let c = without_env(|| load_config(&repo_config(file))).unwrap();
        assert!(
            c.panel.is_none_or(|panel| panel.trusted_proxy.is_none()),
            "{file}"
        );
    }
}

/// K300 (4), K308 (7), K309 (3): the registration page is open by default; the reset mails are logged by
/// default, written to files in development only, and sent by SMTP with the four values of the environment.
#[test]
fn the_panel_registers_by_default_and_mails_by_its_setting() {
    use ro_server::config::PanelMail;
    let load = |base: &str, rest: &str| {
        without_env(|| {
            load_str(&format!(
                "{base}\n[panel]\norigin = \"http://localhost:9250\"\n{rest}"
            ))
        })
    };
    let panel = load(VALID, "").unwrap().panel.unwrap();
    assert!(panel.registration);
    assert_eq!(panel.mail, PanelMail::Log);
    assert_eq!(panel.mail_dir, std::path::PathBuf::from("tmp/panel-mail"));
    let closed = load(
        VALID,
        "registration = false\nmail = \"files\"\nmail_dir = \"x\"",
    )
    .unwrap()
    .panel
    .unwrap();
    assert!(!closed.registration);
    assert_eq!(closed.mail, PanelMail::Files);
    assert_eq!(closed.mail_dir, std::path::PathBuf::from("x"));
    // K309 (3): SMTP needs the server, the account and the sender from the environment.
    let smtp = format!("{:#}", load(VALID, "mail = \"smtp\"").unwrap_err());
    assert!(smtp.contains("RO_SMTP_HOST"), "{smtp}");
    let with = |host: &str, from: &str, mail: &str| {
        temp_env::with_vars(
            [
                ("RO_SMTP_HOST", Some(host)),
                ("RO_SMTP_USER", Some("panel")),
                ("RO_SMTP_PASSWORD", Some("test-only-value")),
                ("RO_MAIL_FROM", Some(from)),
            ],
            || {
                load_str(&format!(
                    "{VALID}\n[panel]\norigin = \"http://localhost:9250\"\nmail = \"{mail}\""
                ))
            },
        )
    };
    let wrapped = with("mail.example.org", "panel@example.org", "smtp").unwrap();
    assert_eq!(wrapped.panel.unwrap().mail, PanelMail::Smtp);
    let starttls = with(
        "mail.example.org:2525",
        "panel@example.org",
        "smtp-starttls",
    )
    .unwrap();
    assert_eq!(starttls.panel.unwrap().mail, PanelMail::SmtpStartTls);
    let settings = starttls
        .mail
        .smtp(ro_login::panel::SmtpTls::StartTls)
        .unwrap();
    assert_eq!(
        settings.host_and_port(),
        Ok(("mail.example.org", Some(2525)))
    );
    for (host, from, names) in [
        ("mail.example.org:x", "panel@example.org", "RO_SMTP_HOST"),
        (
            "mail.example.org",
            "Panel <panel@example.org>",
            "RO_MAIL_FROM",
        ),
    ] {
        let error = format!("{:#}", with(host, from, "smtp").unwrap_err());
        assert!(error.contains(names), "{host} {from}: {error}");
        assert!(!error.contains("test-only-value"), "{error}");
    }
    let production = VALID.replace("\"development\"", "\"production\"");
    let tls = "[panel.tls]\ncert_path = \"c.pem\"\nkey_path = \"k.pem\"";
    let live = |rest: &str| {
        without_env(|| {
            load_str(&format!(
                "{production}\n[panel]\norigin = \"https://account.example.org\"\n{rest}\n{tls}"
            ))
        })
    };
    assert!(live("mail = \"log\"").is_ok(), "vacuum guard");
    let files = format!("{:#}", live("mail = \"files\"").unwrap_err());
    assert!(files.contains("development only"), "{files}");
    let development = without_env(|| load_config(&repo_config("development.toml"))).unwrap();
    let local = development.panel.unwrap();
    assert!(local.registration);
    assert_eq!(local.mail, PanelMail::Files);
}

/// K278: the development command `debug_call` is off unless the setting turns it on, and the setting is
/// refused in production.
#[test]
fn the_debug_calls_are_off_by_default_and_refused_in_production() {
    let development = without_env(|| load_str(VALID)).unwrap();
    assert!(!development.admin.debug_calls);
    let on = VALID.replace(
        "allowed_cidrs = []",
        "allowed_cidrs = []\ndebug_calls = true",
    );
    assert!(without_env(|| load_str(&on)).unwrap().admin.debug_calls);
    for file in ["development.toml", "production.toml"] {
        let c = without_env(|| load_config(&repo_config(file))).unwrap();
        assert!(!c.admin.debug_calls, "{file}");
    }
    let production = on.replace("\"development\"", "\"production\"");
    let error = without_env(|| load_str(&production)).unwrap_err();
    assert!(
        format!("{error:#}").contains("admin.debug_calls is for development only"),
        "{error:#}"
    );
    // Vacuum guard: the same production file without the setting loads its admin section.
    let off = VALID.replace("\"development\"", "\"production\"");
    let error = without_env(|| load_str(&off))
        .err()
        .map(|e| format!("{e:#}"));
    assert!(
        !error.is_some_and(|e| e.contains("debug_calls")),
        "the refusal comes from the setting"
    );
}

/// K397 (4), P9-607: tokenless loopback use of the admin API is a development setting: off by default, on in
/// the development file, off in the production file and refused in production.
#[test]
fn the_tokenless_loopback_admin_is_a_development_setting() {
    assert!(
        !without_env(|| load_str(VALID))
            .unwrap()
            .admin
            .loopback_without_token
    );
    let development = without_env(|| load_config(&repo_config("development.toml"))).unwrap();
    assert!(
        development.admin.loopback_without_token,
        "the dev server keeps working"
    );
    let production = without_env(|| load_config(&repo_config("production.toml"))).unwrap();
    assert!(!production.admin.loopback_without_token);
    let on = VALID
        .replace(
            "allowed_cidrs = []",
            "allowed_cidrs = []\nloopback_without_token = true",
        )
        .replace("\"development\"", "\"production\"");
    let error = without_env(|| load_str(&on)).unwrap_err();
    assert!(
        format!("{error:#}").contains("admin.loopback_without_token is for development only"),
        "vacuum guard: {error:#}"
    );
}

/// K276 (3): the economy log keeps its rows 30 days unless the setting says otherwise; 0 is refused.
#[test]
fn the_economy_log_keeps_its_rows_thirty_days_by_default() {
    assert_eq!(
        without_env(|| load_str(VALID))
            .unwrap()
            .db
            .economy_log_keep_days,
        30
    );
    for file in ["development.toml", "production.toml"] {
        let c = without_env(|| load_config(&repo_config(file))).unwrap();
        assert_eq!(c.db.economy_log_keep_days, 30, "{file}");
    }
    let url = "url = \"postgres://u:hunter2pw@127.0.0.1:5432/x\"";
    let days = |n: u32| VALID.replace(url, &format!("{url}\neconomy_log_keep_days = {n}"));
    assert_eq!(
        without_env(|| load_str(&days(90)))
            .unwrap()
            .db
            .economy_log_keep_days,
        90
    );
    let error = without_env(|| load_str(&days(0))).unwrap_err();
    assert!(
        format!("{error:#}").contains("db.economy_log_keep_days must be at least 1"),
        "{error:#}"
    );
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

/// Phase 8 Task 30 (K228 (5)): the switch of the load client is off by default and in both committed files,
/// allowed in development, and refused in production.
#[test]
fn production_refuses_the_load_switch() {
    assert!(!without_env(|| load_str(VALID)).unwrap().load_test);
    for file in ["development.toml", "production.toml"] {
        let c = without_env(|| load_config(&repo_config(file))).unwrap();
        assert!(!c.load_test, "{file}");
    }
    let on = VALID.replace(
        "mode = \"development\"",
        "mode = \"development\"\nload_test = true",
    );
    assert_ne!(on, VALID, "vacuum guard");
    assert!(without_env(|| load_str(&on)).unwrap().load_test);
    let production = on.replace("\"development\"", "\"production\"");
    let error = format!("{:#}", without_env(|| load_str(&production)).unwrap_err());
    assert!(error.contains("load_test"), "{error}");
    // Vacuum guard: the same production file without the switch is not refused for it.
    let off = VALID.replace("\"development\"", "\"production\"");
    let error = without_env(|| load_str(&off))
        .err()
        .map(|e| format!("{e:#}"));
    assert!(
        !error.is_some_and(|e| e.contains("load_test")),
        "vacuum guard"
    );
}
