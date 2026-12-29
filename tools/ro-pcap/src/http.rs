//! `ro-pcap convert-http`: the official login HTTP API bodies as a sanitized golden fixture.
//!
//! Inputs, all read-only files of the Node prototype:
//! - its login cache (`login-cache/*.json`): official `POST /login` responses the prototype cached
//!   (`server/components/login-http-api.js:267`: only `req.url === '/login'` is cached), each a JSON
//!   object with `status` and the response `body` as text;
//! - its server logs: every request body the client sent (`[LOGIN-API]   Body (<n>b): ...`, the JSON
//!   may span lines) and, in proxy runs, the official server's responses
//!   (`[PROXY-LOGIN]   REAL status=<n> body=...` and `[PROXY-ZONE] RAW /<route> RESPONSE (<n>b): ...`).
//!
//! One record per body: `{"route", "method", "dir", "body", "source_ref"}`, `body` the sanitized
//! JSON as text. Credentials and identities are replaced in memory before anything is written
//! (R-SEC-1): by key (passwords, secrets, tickets, tokens, session keys, hardware ids, account and
//! character names, account and character ids) and by the token net of the TCP sanitizer over every
//! string (JWTs, e-mail addresses, public IPv4 addresses, long hexadecimal and base64-like
//! tokens); replacements keep length and character class, and one original always maps to one
//! synthetic value. The output is scanned for every original before it is written. The source
//! reference of a cached response is its index, never its file name (which holds the account
//! name).
//!
//! Not written, counted per reason in `fixtures.toml`: responses cut by the log line limit, bodies
//! of routes outside the login API, and bodies with a key whose meaning is open (they are not
//! coded, R-PROTO-1, so they cannot round-trip).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::guard::check_input_path;
use crate::output;
use crate::sanitize::leak::{self, LeakReport};
use crate::sanitize::{Kind, Sanitizer};

/// Routes of the login HTTP API (`catalog/http/endpoints.toml`) that have a JSON body.
const ROUTES: [&str; 7] = [
    "/pre-login",
    "/login",
    "/servers",
    "/characters",
    "/create-character",
    "/select-character",
    "/logout",
];

/// (route, direction, key): keys the client sends whose meaning is open. Bodies with them are not
/// written. Source: `catalog/http/endpoints.toml`, endpoint `characters` (prototype
/// `logs/server_gm.log:26744`).
const OPEN_KEYS: [(&str, &str, &str); 1] = [("/characters", "c2s", "selectchacter")];

/// Lines a request body may span in a log before it counts as unreadable.
const MAX_BODY_LINES: usize = 400;

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct HttpConvertOptions {
    /// Login cache files or directories (`*.json` files in them).
    pub cache: Vec<PathBuf>,
    /// Server log files.
    pub logs: Vec<PathBuf>,
    /// Build label, a single path component such as `2026-12-04`.
    pub build: String,
    /// Output directory: `http.jsonl` is written there and the `[http]` tables of `fixtures.toml`
    /// are replaced; the other tables are kept.
    pub out: PathBuf,
    /// Written as `http.min_samples`; the conversion fails with fewer records.
    pub min_samples: usize,
}

/// `http.min_samples` of the 2026-12-04 fixture: every body of the inputs that can be written (the
/// login cache and the seven fixed prototype logs `server_20261207_111433`, `server_auxfree`,
/// `server_fullproxy`, `server_fullproxy2`, `server_fullproxy3`, `server_gm`,
/// `server_hwid_restart`). `server_gm.log` was overwritten by a new prototype run on 2026-12-08
/// 22:51 (after the conversion), so a rerun today finds fewer bodies and stops; the committed
/// fixture keeps the 54 records converted from the earlier file.
pub const MIN_SAMPLES_HTTP: usize = 54;

/// What a conversion wrote.
#[derive(Debug, Clone, Default)]
pub struct HttpConvertSummary {
    /// Records written.
    pub written: usize,
    /// Bodies found in the inputs, written or not.
    pub input_records: usize,
    /// Bodies not written, per reason.
    pub excluded: BTreeMap<String, usize>,
    /// Replacements per kind (kinds and counts only, never values).
    pub counts: BTreeMap<&'static str, usize>,
}

/// A body found in the inputs.
struct Found {
    route: String,
    method: String,
    dir: &'static str,
    body: Value,
    source_ref: String,
}

#[derive(Serialize)]
struct Row<'a> {
    route: &'a str,
    method: &'a str,
    dir: &'a str,
    body: String,
    source_ref: &'a str,
}

fn io(what: &'static str) -> impl Fn(std::io::Error) -> ConvertError {
    move |source| ConvertError::Io { what, source }
}

fn cache_files(path: &Path) -> Result<Vec<PathBuf>, ConvertError> {
    if !path.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path).map_err(io("login cache"))? {
        let file = entry.map_err(io("login cache"))?.path();
        if file.extension().is_some_and(|e| e == "json") {
            files.push(file);
        }
    }
    files.sort();
    Ok(files)
}

fn read_cache(paths: &[PathBuf], found: &mut Vec<Found>) -> Result<(), ConvertError> {
    let mut index = 0usize;
    for path in paths {
        for file in cache_files(&check_input_path(path)?)? {
            let text = std::fs::read_to_string(&file).map_err(io("login cache"))?;
            let bad = |reason| ConvertError::BadRecord {
                file: "login cache",
                line: 0,
                reason,
            };
            let entry: Value = serde_json::from_str(&text).map_err(|_| bad("not JSON"))?;
            if entry.get("status").and_then(Value::as_u64) != Some(200) {
                continue;
            }
            let body = entry
                .get("body")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("no body text"))?;
            let body = serde_json::from_str(body).map_err(|_| bad("body is not JSON"))?;
            index += 1;
            found.push(Found {
                route: "/login".to_owned(),
                method: "POST".to_owned(),
                dir: "s2c",
                body,
                source_ref: format!("login-cache#{index}"),
            });
        }
    }
    Ok(())
}

/// The text after `marker` in `line`.
fn after<'l>(line: &'l str, marker: &str) -> Option<&'l str> {
    line.find(marker).map(|i| &line[i + marker.len()..])
}

/// `(method, route)` of a `[LOGIN-API] <METHOD> <route>` line.
fn request_line(line: &str) -> Option<(String, String)> {
    let rest = after(line, "[LOGIN-API] ")?;
    let (method, route) = rest.split_once(' ')?;
    if !matches!(method, "GET" | "POST") || !route.starts_with('/') || route.contains(' ') {
        return None;
    }
    Some((method.to_owned(), route.trim().to_owned()))
}

/// The text after `): ` of a `(<n>b): ` marker that follows `prefix`.
fn sized(line: &str, prefix: &str) -> Option<String> {
    let rest = after(line, prefix)?;
    let (size, text) = rest.split_once("b): ")?;
    size.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.to_owned())
}

fn read_log(
    path: &Path,
    found: &mut Vec<Found>,
    excluded: &mut BTreeMap<String, usize>,
) -> Result<(), ConvertError> {
    let file = check_input_path(path)?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = std::fs::read(&file).map_err(io("log"))?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let mut current: Option<(String, String)> = None;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let at = format!("logs/{name}:{}", i + 1);
        if let Some(request) = request_line(line) {
            current = Some(request);
        } else if let Some(first) = sized(line, "[LOGIN-API]   Body (") {
            let mut json = first;
            let mut end = i;
            let mut parsed = serde_json::from_str::<Value>(&json).ok();
            while parsed.is_none() && end + 1 < lines.len() && end - i < MAX_BODY_LINES {
                end += 1;
                json.push('\n');
                json.push_str(lines[end]);
                parsed = serde_json::from_str::<Value>(&json).ok();
            }
            match (parsed, &current) {
                (Some(body), Some((method, route))) => found.push(Found {
                    route: route.clone(),
                    method: method.clone(),
                    dir: "c2s",
                    body,
                    source_ref: at,
                }),
                _ => *excluded.entry("unreadable".to_owned()).or_default() += 1,
            }
            i = end;
        } else if let Some(rest) = after(line, "REAL status=")
            && let Some((_, body)) = rest.split_once(" body=")
            && let Some((method, route)) = &current
        {
            push_response(found, excluded, method, route, body, at);
        } else if let Some(rest) = after(line, "] RAW /")
            && let Some((route, rest)) = rest.split_once(" RESPONSE (")
            && let Some((_, body)) = rest.split_once("b): ")
        {
            let method = current.as_ref().map_or("POST", |c| c.0.as_str());
            let route = format!("/{route}");
            push_response(found, excluded, method, &route, body, at);
        }
        i += 1;
    }
    Ok(())
}

fn push_response(
    found: &mut Vec<Found>,
    excluded: &mut BTreeMap<String, usize>,
    method: &str,
    route: &str,
    body: &str,
    source_ref: String,
) {
    match serde_json::from_str::<Value>(body.trim_end()) {
        Ok(body) => found.push(Found {
            route: route.to_owned(),
            method: method.to_owned(),
            dir: "s2c",
            body,
            source_ref,
        }),
        // The prototype cuts long log lines: the body is incomplete.
        Err(_) => *excluded.entry("cut_by_the_log".to_owned()).or_default() += 1,
    }
}

/// The kind of a string value, by its key.
fn string_kind(key: &str) -> Option<Kind> {
    Some(match key {
        "username" | "accountName" => Kind::HttpAccountName,
        "password" => Kind::HttpPassword,
        "secret" => Kind::HttpSecret,
        "ticket" => Kind::HttpTicket,
        "token" | "token2" | "token3" => Kind::HttpToken,
        "sessionkey" | "session_key" => Kind::HttpSessionKey,
        "mac" | "motherboard" => Kind::HttpHardwareId,
        // Character names; server names are `Name`.
        "name" => Kind::PlayerName,
        _ => return None,
    })
}

/// Keys whose integer value is an account, character or clan id.
const ID_KEYS: [&str; 5] = ["userid", "user_id", "id", "character_id", "Clan"];

fn sanitize(s: &mut Sanitizer, key: Option<&str>, value: &mut Value) -> Result<(), ConvertError> {
    match value {
        Value::Object(map) => {
            for (k, child) in map.iter_mut() {
                sanitize(s, Some(k), child)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                sanitize(s, None, item)?;
            }
        }
        Value::String(text) => {
            let mut bytes = match key.and_then(string_kind) {
                // Secrets get a value unrelated to the original: no length, character or
                // equality information survives.
                Some(kind @ Kind::HttpPassword) => s.replace_opaque(text.as_bytes(), kind, |n| {
                    format!("password{n:04}").into_bytes()
                }),
                Some(kind @ Kind::HttpSecret) => {
                    s.replace_opaque(text.as_bytes(), kind, |n| format!("{n:032x}").into_bytes())
                }
                Some(kind) => s.replace(text.as_bytes(), kind),
                None => text.as_bytes().to_vec(),
            };
            s.net(&mut bytes);
            *text = String::from_utf8(bytes).map_err(|_| ConvertError::Render)?;
        }
        Value::Number(n) if key.is_some_and(|k| ID_KEYS.contains(&k)) => {
            // 0 and -1 are "none", not identities.
            if let Some(id) = n.as_u64().filter(|id| *id > 0) {
                let digits = s.replace(id.to_string().as_bytes(), Kind::HttpNumericId);
                let text = String::from_utf8(digits).map_err(|_| ConvertError::Render)?;
                let id: u64 = text.parse().map_err(|_| ConvertError::Render)?;
                *n = id.into();
            }
        }
        _ => {}
    }
    Ok(())
}

/// The reason a body is not written, if any.
fn exclusion(f: &Found) -> Option<String> {
    if !ROUTES.contains(&f.route.as_str()) {
        return Some("other_route".to_owned());
    }
    let open = OPEN_KEYS
        .iter()
        .find(|(route, dir, key)| *route == f.route && *dir == f.dir && f.body.get(key).is_some());
    open.map(|(_, _, key)| format!("open_key_{key}"))
}

const METHOD: &str = "Credentials and identities were replaced in memory before writing, with the sanitizer of the TCP fixtures: replacements keep the byte length and the character class, and one original always maps to one synthetic value. Passwords and pre-login secrets are the exception: each occurrence gets a fixed-form value unrelated to the original (`password<nnnn>`, 32 hexadecimal digits of a counter), so their length and their equality with other values are hidden. Replaced by key: username, accountName, password, secret, ticket, token, token2, token3, sessionkey, session_key, mac, motherboard, the character name (name), and the account, character and clan ids (userid, user_id, id, character_id, Clan; 0 and -1 stay). Replaced in every string as a safety net: JWTs, e-mail addresses, public IPv4 addresses, hexadecimal ids of 16 or more digits and base64-like tokens of 32 or more characters. Keys are written in sorted order. The result was scanned for every replaced original; the originals are not stored anywhere.";

fn http_tables(summary: &HttpConvertSummary, min_samples: usize) -> String {
    let mut t = format!("\n{}\n[http]\n", output::HTTP_COMMENT);
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.written));
    t.push_str(&format!("input_records = {}\n", summary.input_records));
    t.push_str("sources = \"Node prototype login-cache/*.json (official /login responses) and logs/*.log (client request bodies; official responses of proxy runs)\"\n");
    t.push_str("excluded_reason = \"cut_by_the_log: the prototype cut the log line, the body is incomplete. other_route: not a login API route with a body. open_key_<key>: the body has a key whose meaning is open (R-PROTO-1), so it cannot round-trip.\"\n");
    t.push_str("\n[http.excluded]\n");
    for (reason, n) in &summary.excluded {
        t.push_str(&format!("{reason} = {n}\n"));
    }
    t.push_str(&format!("\n[http.sanitization]\nmethod = \"{METHOD}\"\n"));
    t.push_str("\n[http.sanitization.counts]\n");
    for (kind, n) in &summary.counts {
        t.push_str(&format!("{kind} = {n}\n"));
    }
    t
}

/// Converts the inputs into `http.jsonl` and the `[http]` tables of `fixtures.toml`.
///
/// Order of work: path guard, read, sanitize in memory, scan the result for every original, and
/// only then write. On any error nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`].
pub fn convert_http(options: &HttpConvertOptions) -> Result<HttpConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let mut found = Vec::new();
    let mut summary = HttpConvertSummary::default();
    read_cache(&options.cache, &mut found)?;
    let mut logs = options.logs.clone();
    logs.sort();
    for log in &logs {
        read_log(log, &mut found, &mut summary.excluded)?;
    }
    summary.input_records = found.len() + summary.excluded.values().sum::<usize>();
    let mut kept = Vec::new();
    for f in found {
        match exclusion(&f) {
            Some(reason) => *summary.excluded.entry(reason).or_default() += 1,
            None => kept.push(f),
        }
    }
    if kept.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: "http",
            records: kept.len(),
            min_samples: options.min_samples,
        });
    }

    let mut sanitizer = Sanitizer::new();
    for f in &mut kept {
        sanitize(&mut sanitizer, None, &mut f.body)?;
    }
    let mut rows = Vec::with_capacity(kept.len());
    for f in &kept {
        let body = serde_json::to_string(&f.body).map_err(|_| ConvertError::Render)?;
        rows.push(Row {
            route: &f.route,
            method: &f.method,
            dir: f.dir,
            body,
            source_ref: &f.source_ref,
        });
    }
    let jsonl = output::jsonl(&rows)?;
    let mut report = LeakReport::default();
    leak::scan(&sanitizer, jsonl.as_bytes(), false, &mut report);
    if !report.is_clean() {
        return Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        });
    }
    summary.written = rows.len();
    summary.counts = sanitizer.counts().clone();

    let existing = match std::fs::read_to_string(options.out.join("fixtures.toml")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            format!("build = \"{}\"\n", options.build)
        }
        Err(e) => return Err(io("fixtures.toml")(e)),
    };
    let toml = output::put_part(
        &existing,
        "http",
        &http_tables(&summary, options.min_samples),
    );
    output::write_all(
        &options.out,
        &[("http.jsonl", jsonl), ("fixtures.toml", toml)],
    )?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "[LOGIN-API] POST /pre-login\n\
[LOGIN-API]   Body (60b): {\n\t\"secret\": \"0123456789abcdef0123456789abcdef\",\n\t\"username\": \"testerab\"\n}\n\
[PROXY-LOGIN]   REAL status=200 body={\"ticket\":\"eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJ4In0.c2lnbmF0dXJlMTIz\",\"version\":0.1}\n\
[LOGIN-API] POST /login\n\
[LOGIN-API]   Body (20b): {\"username\":\"testerab\",\"password\":\"s3cretpw\",\"ticket\":\"\",\"mac\":\"m\",\"motherboard\":\"b\"}\n\
[PROXY-LOGIN]   REAL status=200 body={\"type\":\"success\",\"userid\":100004,\"nation\":0,\"accountName\":\"testerab\",\"ip\":\"203.0.113.70:16099\"}\n\
[LOGIN-API] POST /characters\n\
[LOGIN-API]   Body (42b): {\"serverId\": 1, \"selectchacter\": 1}\n\
[PROXY-ZONE] RAW /characters RESPONSE (4241b): {\"type\":\"success\",\"nation\":1,\"results\":[{\"id\":1000005,\"na\n\
[LOGIN-API] POST /token\n\
[LOGIN-API]   Body (2b): {}\n";

    fn run(log: &str) -> (tempfile::TempDir, HttpConvertSummary, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("server_test.log");
        std::fs::write(&log_path, log).unwrap();
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(
            out.join("fixtures.toml"),
            "build = \"b\"\n\n[nmt]\nmin_samples = 1\n",
        )
        .unwrap();
        let summary = convert_http(&HttpConvertOptions {
            cache: Vec::new(),
            logs: vec![log_path],
            build: "b".to_owned(),
            out: out.clone(),
            min_samples: 1,
        })
        .unwrap();
        let jsonl = std::fs::read_to_string(out.join("http.jsonl")).unwrap();
        let toml = std::fs::read_to_string(out.join("fixtures.toml")).unwrap();
        assert_eq!(output::convention_broken(&toml), None);
        (dir, summary, jsonl, toml)
    }

    #[test]
    fn bodies_are_read_sanitized_and_excluded_with_their_reason() {
        let (_dir, summary, jsonl, toml) = run(LOG);
        let rows: Vec<Value> = jsonl
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let routes: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r["route"].as_str().unwrap(), r["dir"].as_str().unwrap()))
            .collect();
        assert_eq!(
            routes,
            [
                ("/pre-login", "c2s"),
                ("/pre-login", "s2c"),
                ("/login", "c2s"),
                ("/login", "s2c")
            ]
        );
        assert_eq!(summary.excluded["cut_by_the_log"], 1);
        assert_eq!(summary.excluded["open_key_selectchacter"], 1);
        assert_eq!(summary.excluded["other_route"], 1);
        assert_eq!(summary.input_records, 7);
        for original in [
            "testerab",
            "s3cretpw",
            "0123456789abcdef",
            "eyJhbGci",
            "100004",
            "203.0.113.70",
        ] {
            assert!(!jsonl.contains(original), "{original} leaked");
            assert!(!toml.contains(original), "{original} leaked");
        }
        // Shape, length and character class stay; one original maps to one value everywhere.
        let login: Value = serde_json::from_str(rows[3]["body"].as_str().unwrap()).unwrap();
        let request: Value = serde_json::from_str(rows[2]["body"].as_str().unwrap()).unwrap();
        assert_eq!(login["accountName"], request["username"]);
        assert_eq!(login["accountName"].as_str().unwrap().len(), 8);
        let id = login["userid"].as_u64().unwrap();
        assert_eq!(id.to_string().len(), 6);
        assert_eq!(login["nation"], 0);
        assert_eq!(request["ticket"], "");
        // Secrets: fixed form, unrelated to the original (8 characters, equal to nothing). Each opaque
        // kind is numbered on its own (G-Q-34): the one password is the first, after the pre-login secret.
        assert_eq!(request["password"], "password0001");
        let pre_request: Value = serde_json::from_str(rows[0]["body"].as_str().unwrap()).unwrap();
        assert_eq!(pre_request["secret"], format!("{:032x}", 1));
        let pre: Value = serde_json::from_str(rows[1]["body"].as_str().unwrap()).unwrap();
        assert_eq!(pre["version"], 0.1);
        assert!(login["ip"].as_str().unwrap().ends_with(":16099"));
        // The other tables of fixtures.toml are kept.
        let t: toml::Table = toml.parse().unwrap();
        assert_eq!(t["nmt"]["min_samples"].as_integer(), Some(1));
        assert_eq!(t["http"]["records"].as_integer(), Some(4));
    }

    #[test]
    fn a_second_run_replaces_the_http_tables_and_is_identical() {
        let (dir, _, jsonl, toml) = run(LOG);
        let out = dir.path().join("out");
        let again = convert_http(&HttpConvertOptions {
            cache: Vec::new(),
            logs: vec![dir.path().join("server_test.log")],
            build: "b".to_owned(),
            out: out.clone(),
            min_samples: 1,
        });
        assert!(again.is_ok());
        assert_eq!(
            std::fs::read_to_string(out.join("http.jsonl")).unwrap(),
            jsonl
        );
        assert_eq!(
            std::fs::read_to_string(out.join("fixtures.toml")).unwrap(),
            toml
        );
    }

    #[test]
    fn fewer_records_than_min_samples_write_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("server_x.log");
        std::fs::write(
            &log,
            "[LOGIN-API] POST /token\n[LOGIN-API]   Body (2b): {}\n",
        )
        .unwrap();
        let out = dir.path().join("out");
        let result = convert_http(&HttpConvertOptions {
            cache: Vec::new(),
            logs: vec![log],
            build: "b".to_owned(),
            out: out.clone(),
            min_samples: 1,
        });
        assert!(matches!(result, Err(ConvertError::TooFewSamples { .. })));
        assert!(!out.join("http.jsonl").exists());
    }
}
