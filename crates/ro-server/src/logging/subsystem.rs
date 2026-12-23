//! The subsystem prefixes of log lines (K95, R-LOG-3): the one documented list.
//!
//! Every log line names its subsystem (`admin: listening ...`). The formatters derive it from the
//! `tracing` target, so call sites never write the prefix into the message text:
//! - a target that is itself a listed subsystem (`tracing::info!(target: subsystem::SHUTDOWN, ...)`)
//!   is used as is;
//! - otherwise the crate root of the target (`ro_admin::server` -> `ro_admin`) is mapped through
//!   [`CRATES`];
//! - a crate outside the workspace (`sqlx::query`) prints its crate root (`sqlx`).
//!
//! A new workspace crate needs a row in [`CRATES`]; the unit test below fails until it has one.

/// Process start: configuration, logging, database connection, schema and build checks, banner.
pub const BOOT: &str = "boot";
/// The shutdown sequence and its steps.
pub const SHUTDOWN: &str = "shutdown";
/// The admin HTTP/WebSocket API (`ro-admin`).
pub const ADMIN: &str = "admin";
/// Database access, migrations and repositories (`ro-db`).
pub const DB: &str = "db";
/// Static content loaded at boot (`ro-content`).
pub const CONTENT: &str = "content";
/// The login HTTP API (`ro-login`).
pub const LOGIN: &str = "login";
/// Game instances, the tick and the world (`ro-game`).
pub const ZONE: &str = "zone";
/// The zone TCP connection: framing, cipher, queues (`ro-net-tcp`).
pub const TCP: &str = "tcp";
/// The UE UDP packet layer, bunches and replication (`ro-net-ue`, `ro-bitstream`).
pub const UDP: &str = "udp";
/// Generated protocol code (`ro-protocol`).
pub const PROTO: &str = "proto";
/// Lua scripting (`ro-script`).
pub const SCRIPT: &str = "script";
/// Side services: chat, subevent, game events (`ro-social`).
pub const SOCIAL: &str = "social";
/// The zlib wrapper (`ro-zlib`).
pub const ZLIB: &str = "zlib";
/// Shared helpers (`ro-util`).
pub const UTIL: &str = "util";

/// Every subsystem prefix, in documentation order.
pub const ALL: &[&str] = &[
    BOOT, SHUTDOWN, ADMIN, DB, CONTENT, LOGIN, ZONE, TCP, UDP, PROTO, SCRIPT, SOCIAL, ZLIB, UTIL,
];

/// Workspace crate (library name) to subsystem. `ro_server` is the binary's own crate: its
/// lines are boot lines unless a call site names another subsystem as target.
pub const CRATES: &[(&str, &str)] = &[
    ("ro_admin", ADMIN),
    ("ro_bitstream", UDP),
    ("ro_content", CONTENT),
    ("ro_db", DB),
    ("ro_game", ZONE),
    ("ro_login", LOGIN),
    ("ro_net_tcp", TCP),
    ("ro_net_ue", UDP),
    ("ro_protocol", PROTO),
    ("ro_script", SCRIPT),
    ("ro_server", BOOT),
    ("ro_social", SOCIAL),
    ("ro_util", UTIL),
    ("ro_zlib", ZLIB),
];

/// The subsystem prefix of a `tracing` target (rules in the module documentation).
pub fn of_target(target: &str) -> &str {
    if let Some(listed) = ALL.iter().find(|s| **s == target) {
        return listed;
    }
    let root = target.split("::").next().unwrap_or(target);
    CRATES
        .iter()
        .find(|(krate, _)| *krate == root)
        .map_or(root, |(_, subsystem)| subsystem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_subsystem_targets_are_used_as_is() {
        assert_eq!(ALL.len(), 14, "vacuum guard: the documented list");
        for s in ALL {
            assert_eq!(of_target(s), *s);
        }
    }

    #[test]
    fn workspace_module_paths_map_to_their_crate_subsystem() {
        assert_eq!(of_target("ro_admin::server"), "admin");
        assert_eq!(of_target("ro_db"), "db");
        assert_eq!(of_target("ro_server::boot"), "boot");
        assert_eq!(of_target("ro_net_ue::packet::notify"), "udp");
        assert_eq!(of_target("ro_game::instance"), "zone");
    }

    #[test]
    fn external_crates_print_their_crate_root() {
        assert_eq!(of_target("sqlx::query"), "sqlx");
        assert_eq!(of_target("hyper"), "hyper");
    }

    #[test]
    fn prefixes_are_unique_lowercase_words_and_every_mapping_is_listed() {
        for (i, s) in ALL.iter().enumerate() {
            assert!(
                !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase()),
                "{s:?}"
            );
            assert!(!ALL[..i].contains(s), "duplicate prefix {s}");
        }
        for (krate, s) in CRATES {
            assert!(ALL.contains(s), "{krate} maps to unlisted {s}");
        }
    }

    #[test]
    fn every_workspace_crate_has_a_subsystem() {
        let crates_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut seen = 0;
        for entry in std::fs::read_dir(&crates_dir).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            if !name.starts_with("ro-") {
                continue;
            }
            seen += 1;
            let lib = name.replace('-', "_");
            assert!(
                CRATES.iter().any(|(krate, _)| *krate == lib),
                "crates/{name} has no subsystem prefix in logging::subsystem::CRATES (R-LOG-3)"
            );
        }
        assert!(seen >= 14, "vacuum guard: found {seen} workspace crates");
    }
}
