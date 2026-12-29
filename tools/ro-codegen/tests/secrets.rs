//! Secrets and personal data in the catalog (G-Q-30, R-SEC-1): the `secret` key (credentials) and
//! the `sensitive` key (personal data such as machine identifiers) of a field, the redacting `Debug`
//! the generators write for a struct with such a member, the generated types of the committed
//! catalog that carry them, and the guards that every field named like a credential or a machine
//! identifier is marked.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests"
)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{META, b, errors, handles, load_files, opcode};
use ro_codegen::generate::{Generated, generate_to_string};
use ro_codegen::{ValidationError, load};
use serde_json::Value;

const REDACTED: &str = "<redacted>";

/// The attribute line `#[derive(...)]` directly above `pub struct <ty>`.
fn derive_of<'a>(code: &'a str, ty: &str) -> &'a str {
    let at = code
        .find(&format!("pub struct {ty} "))
        .unwrap_or_else(|| panic!("no struct {ty} in\n{code}"));
    let start = code[..at].rfind("#[derive(").unwrap();
    let end = start + code[start..].find(")]").unwrap();
    &code[start..end]
}

/// Every generated Rust file joined, for checks that do not care which file holds an item.
fn all_rust(generated: &Generated) -> String {
    generated.rust.values().cloned().collect()
}

/// Asserts the redacting `Debug` of struct `ty` in `code`: no derived `Debug`, an impl that prints
/// `plain` from the value and `secret` as the redaction marker.
#[track_caller]
fn assert_redacting_debug(code: &str, ty: &str, secret: &str, plain: &str) {
    assert!(
        !derive_of(code, ty).contains("Debug"),
        "{ty} still derives Debug: {}",
        derive_of(code, ty)
    );
    assert!(
        code.contains(&format!("impl ::std::fmt::Debug for {ty} {{")),
        "no Debug impl for {ty}"
    );
    assert!(
        code.contains(&format!(".field(\"{secret}\", &\"{REDACTED}\")")),
        "{secret} of {ty} is not redacted"
    );
    assert!(
        code.contains(&format!(".field(\"{plain}\", &self.{plain})")),
        "{plain} of {ty} is not printed"
    );
}

// ------------------------------------------------------------------------------------------------
// Generators

#[test]
fn an_http_object_with_a_secret_key_gets_a_redacting_debug() {
    let objects = r#"
[[endpoint]]
name = "login"
method = ["POST"]
path = "/login"
request = "Req"
response = "Resp"
source = "test"
status = "verified"

[[http_object]]
name = "Req"
direction = "c2s"
source = "test"
status = "verified"
fields = [
    { name = "user_name", wire = "username", type = "string", max_len = 8, meaning = "name" },
    { name = "password", wire = "password", type = "string", max_len = 8, meaning = "password", secret = true },
]

[[http_object]]
name = "Resp"
direction = "s2c"
source = "test"
status = "verified"
fields = [{ name = "outcome", wire = "type", type = "string", meaning = "result" }]
"#;
    let c = load_files(&[("http/a.toml", objects)]).unwrap();
    let code = &generate_to_string(&c).unwrap().rust["http.rs"];
    assert_redacting_debug(code, "Req", "password", "user_name");
    // An object without a secret keeps its derived Debug.
    assert!(derive_of(code, "Resp").contains("Debug"), "{code}");
}

#[test]
fn a_tcp_message_with_a_secret_field_gets_a_redacting_debug() {
    let fields = r#"{ name = "n", type = "u8", meaning = "count" },
        { name = "key", type = "string", len = { prefix = "u16" }, encoding = "ansi", meaning = "session key", secret = true }"#;
    let c = load_files(&[("a.toml", &opcode("", fields))]).unwrap();
    let generated = generate_to_string(&c).unwrap();
    let code = all_rust(&generated);
    let ty = code
        .lines()
        .find_map(|l| l.strip_prefix("impl ::std::fmt::Debug for "))
        .and_then(|rest| rest.strip_suffix(" {"))
        .unwrap_or_else(|| panic!("no Debug impl in the TCP code"))
        .to_owned();
    assert_redacting_debug(&code, &ty, "key", "n");
}

#[test]
fn rpc_struct_nmt_class_and_packet_records_redact_their_secrets() {
    let base = format!(
        "[[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{META}\
         params = [{{ name = \"Count\", type = \"i32\" }}, {{ name = \"Key\", type = \"fstring\", secret = true }}]\n\n\
         [[struct]]\nname = \"S\"\n{META}\
         fields = [{{ name = \"Count\", type = \"i32\" }}, {{ name = \"Pass\", type = \"fstring\", secret = true }}]\n\n\
         [[nmt]]\nid = 1\nname = \"N\"\n{META}\
         params = [{{ name = \"Count\", type = \"u8\" }}, {{ name = \"Token\", type = \"fstring\", secret = true }}]\n\n\
         [[class]]\nname = \"C\"\npath = \"/Game/C.C_C\"\n{META}\
         fields = [{{ name = \"Count\", type = \"i32\" }}, {{ name = \"Key\", type = \"fstring\", secret = true }}]\n\n\
         [[packet]]\nname = \"P\"\nmeaning = \"m\"\n{META}\
         fields = [{{ name = \"count\", type = \"uint\", bits = 8, meaning = \"m\" }}, \
                   {{ name = \"key\", type = \"uint\", bits = 8, meaning = \"m\", secret = true }}]\n"
    );
    let c = load_files(&[
        ("a.toml", &base),
        ("builds/x/l.toml", &handles(&["Count", "Key"])),
    ])
    .unwrap();
    let g = generate_to_string(&c).unwrap();
    assert_redacting_debug(&g.rust["rpcs.rs"], "RParams", "key", "count");
    assert_redacting_debug(&g.rust["structs.rs"], "S", "pass", "count");
    assert_redacting_debug(&g.rust["nmt.rs"], "N", "token", "count");
    assert_redacting_debug(&all_rust(&g), "CRep", "key", "count");
    assert_redacting_debug(&g.rust["packet.rs"], "P", "key", "count");
}

#[test]
fn a_secret_with_a_fixed_value_or_on_a_container_is_invalid() {
    let invalid = |found: &[ValidationError]| {
        found.iter().any(|e| {
            matches!(e, ValidationError::InvalidLayout { reason, .. } if reason.contains("secret"))
        })
    };
    // A constant is in the catalog and in the generated code: it is no secret.
    let tcp = opcode(
        "",
        r#"{ name = "k", type = "u8", const = { int = 0x0 }, meaning = "m", secret = true }"#,
    );
    let found = errors(&[("a.toml", &tcp)]);
    assert!(invalid(&found), "{found:?}");
    // A nested object holds its own keys; they are marked one by one.
    let http = r#"
[[http_object]]
name = "Outer"
direction = "s2c"
source = "test"
status = "verified"
fields = [{ name = "inner", wire = "inner", type = "object:Inner", meaning = "m", secret = true }]

[[http_object]]
name = "Inner"
direction = "s2c"
source = "test"
status = "verified"
fields = [{ name = "outcome", wire = "type", type = "string", meaning = "result" }]
"#;
    let found = errors(&[("http/a.toml", http)]);
    assert!(invalid(&found), "{found:?}");
    // Vacuum guard: the same records without `secret` are valid.
    assert_eq!(
        errors(&[("a.toml", &tcp.replace(", secret = true", ""))]),
        []
    );
    assert_eq!(
        errors(&[("http/a.toml", &http.replace(", secret = true", ""))]),
        []
    );
}

#[test]
fn a_sensitive_field_is_redacted_like_a_secret() {
    let objects = r#"
[[endpoint]]
name = "login"
method = ["POST"]
path = "/login"
request = "Req"
response = "Resp"
source = "test"
status = "verified"

[[http_object]]
name = "Req"
direction = "c2s"
source = "test"
status = "verified"
fields = [
    { name = "user_name", wire = "username", type = "string", max_len = 8, meaning = "name" },
    { name = "mac", wire = "mac", type = "string", max_len = 8, meaning = "machine id", sensitive = true },
]

[[http_object]]
name = "Resp"
direction = "s2c"
source = "test"
status = "verified"
fields = [{ name = "outcome", wire = "type", type = "string", meaning = "result" }]
"#;
    let c = load_files(&[("http/a.toml", objects)]).unwrap();
    let code = &generate_to_string(&c).unwrap().rust["http.rs"];
    assert_redacting_debug(code, "Req", "mac", "user_name");
    assert!(code.contains("Personal data: never logged"), "{code}");
    let rpc = format!(
        "[[rpc]]
class = \"C\"
name = \"R\"
direction = \"c2s\"
{META}         params = [{{ name = \"Count\", type = \"i32\" }}, {{ name = \"Ip\", type = \"fstring\", sensitive = true }}]
"
    );
    let c = load_files(&[("a.toml", &rpc)]).unwrap();
    assert_redacting_debug(
        &generate_to_string(&c).unwrap().rust["rpcs.rs"],
        "RParams",
        "ip",
        "count",
    );
    // A constant is no personal data of the player.
    let tcp = opcode(
        "",
        r#"{ name = "k", type = "u8", const = { int = 0x0 }, meaning = "m", sensitive = true }"#,
    );
    assert!(
        errors(&[("a.toml", &tcp)]).iter().any(|e| matches!(
            e,
            ValidationError::InvalidLayout { reason, .. } if reason.contains("sensitive")
        )),
        "{:?}",
        errors(&[("a.toml", &tcp)])
    );
}

#[test]
fn raw_socketio_objects_print_their_keys_only() {
    use ro_protocol::socketio::{LuckyDrawOpen, LuckyDrawOpenReply};
    let request: LuckyDrawOpen =
        serde_json::from_str(r#"{"slot":"raw-sentinel","count":"raw-sentinel"}"#).unwrap();
    let reply = LuckyDrawOpenReply::new(true, "session-visible".into());
    let printed = format!(
        "{request:?}
{reply:?}"
    );
    assert!(!printed.contains("raw-sentinel"), "{printed}");
    // Vacuum guard: the keys and the reply's own values are printed.
    for visible in ["slot", "count", "session-visible"] {
        assert!(printed.contains(visible), "{visible}: {printed}");
    }
}

// ------------------------------------------------------------------------------------------------
// The generated types of the committed catalog

#[test]
fn generated_login_api_types_never_print_credentials() {
    use ro_protocol::http::{
        LoginRequest, LoginResponse, PreLoginRequest, PreLoginResponse, SelectCharacterRequest,
    };
    let login = LoginRequest {
        user_name: "user-visible".to_owned(),
        password: "pw-sentinel".to_owned(),
        ticket: "ticket-sentinel".to_owned(),
        mac: "mac-sentinel".to_owned(),
        motherboard: "board-sentinel".to_owned(),
    };
    let reply = LoginResponse {
        outcome: "success".to_owned(),
        redirect: "authorized".to_owned(),
        message: "message-visible".to_owned(),
        token: "token-sentinel".to_owned(),
        token2: "token2-sentinel".to_owned(),
        token3: "token3-sentinel".to_owned(),
        session_key: "session-sentinel".to_owned(),
        user_id: 1,
        nation: 1,
        account_name: "account-visible".to_owned(),
        client_address: "address-sentinel".to_owned(),
        last_version: 1,
    };
    let pre = PreLoginRequest {
        secret: "secret-sentinel".to_owned(),
        user_name: "user-visible".to_owned(),
    };
    let pre_reply = PreLoginResponse {
        ticket: "pre-ticket-sentinel".to_owned(),
        api_version: 0.1,
    };
    let select = SelectCharacterRequest {
        ticket: "select-ticket-sentinel".to_owned(),
    };
    let printed = [
        format!("{login:?}"),
        format!("{login:#?}"),
        format!("{reply:?}"),
        format!("{pre:?}"),
        format!("{pre_reply:?}"),
        format!("{select:?}"),
    ]
    .join("\n");
    assert!(!printed.contains("sentinel"), "{printed}");
    // Vacuum guard: the other values are printed.
    for visible in ["user-visible", "message-visible", "account-visible"] {
        assert!(printed.contains(visible), "{visible}: {printed}");
    }
    assert!(printed.contains(REDACTED), "{printed}");
}

#[test]
fn generated_udp_types_never_print_keys_tokens_or_passwords() {
    use ro_protocol::FString;
    use ro_protocol::rpcs::{mmo_player_controller_c as pc, social_system_component_c as social};
    let secret = FString::new("udp-sentinel");
    // FString prints its units, not its text: the check looks for the secret's own Debug form.
    let shown = format!("{secret:?}");
    let hello = ro_protocol::nmt::Hello {
        b_is_little_endian: 1,
        local_network_version: 2,
        encryption_token: secret.clone(),
        net_features: 3,
    };
    let travel = pc::ClinetTravelZoneParams {
        zone_number: Some(1),
        zone_port: Some(2),
        zone_host: Some(FString::new("host-visible")),
        travel_my_user_id: Some(3),
        travel_my_character_id: Some(4),
        travel_session_key: Some(secret.clone()),
    };
    let protect = pc::ServerProtectItemParams {
        itemslot: Some(1),
        required_item_id: Some(2),
        protection_password: Some(secret.clone()),
    };
    let nft = pc::CreateNftCharterParams {
        player_id: Some(1),
        wallet_address: None,
        protection_password: Some(secret.clone()),
    };
    let otp = social::TestOtpLambdaMethodParams {
        otp_key: Some(secret.clone()),
    };
    for printed in [
        format!("{hello:?}"),
        format!("{travel:?}"),
        format!("{protect:?}"),
        format!("{nft:?}"),
        format!("{otp:?}"),
    ] {
        assert!(!printed.contains(&shown), "{printed}");
        assert!(printed.contains(REDACTED), "{printed}");
    }
    let machine = pc::ServerSetMyMacAddressAndHardwareIdParams {
        mac_addr_str: Some(secret.clone()),
        hardware_id_str: Some(secret.clone()),
    };
    let client = pc::SetClientTypeParams {
        client_type: Some(1),
        player_ip: Some(secret.clone()),
    };
    let beacon = ro_protocol::structs::BeaconTeleportUser {
        teleport_error: FString::new("error-visible"),
        teleport_guid: secret.clone(),
        player_id: 1,
        player_ses_idx: 2,
        zone_id: 3,
        zone_port: 4,
        zone_adress: FString::new("zone-visible"),
        zone_kanal_id: 5,
    };
    for printed in [
        format!("{machine:?}"),
        format!("{client:?}"),
        format!("{beacon:?}"),
    ] {
        assert!(!printed.contains(&shown), "{printed}");
        assert!(printed.contains(REDACTED), "{printed}");
    }
    // Vacuum guard: a plain FString member is printed in the same form.
    assert!(format!("{travel:?}").contains(&format!("{:?}", FString::new("host-visible"))));
}

// ------------------------------------------------------------------------------------------------
// Catalog guard

/// Parts of a field name that mark a credential (case-insensitive).
const CREDENTIAL_MARKS: [&str; 13] = [
    "password",
    "passwd",
    "token",
    "session_key",
    "secret",
    "ticket",
    "key",
    "nonce",
    "otp",
    "hash",
    "guid",
    "encryption",
    "cookie",
];

/// Fields whose name matches a credential mark but whose value is no secret, reviewed one by one:
/// (record kind, record key, field path, why it is no secret).
const NOT_SECRET: [(&str, &str, &str, &str); 21] = [
    (
        "tcp",
        "actor_transform/gate_teleport_request",
        "gate_guid",
        "the id of a gate stored in the level asset, the same for every player (fact tcp.teleport_request.string_kind = static-gate-guid); not a credential, it opens nothing",
    ),
    (
        "packet",
        "HandshakePacket",
        "secret_id",
        "which of the two server secrets made the cookie (0 or 1); the secret itself is never on the wire",
    ),
    (
        "packet",
        "HandshakePacket",
        "cookie",
        "the stateless handshake cookie: the server sends it to the client in the clear and the client echoes it; it proves the address for one handshake and opens nothing else",
    ),
    (
        "packet",
        "HandshakePacket",
        "orig_cookie",
        "the cookie of the handshake a restart refers to, as public as `cookie`",
    ),
    (
        "packet",
        "BunchHeader",
        "has_must_be_mapped_guids",
        "a flag of the bunch header",
    ),
    (
        "tcp",
        "login_sub_tunnel/login_sub_tunnel",
        "nonce_len",
        "the length of the cipher nonce, not the nonce",
    ),
    (
        "nmt",
        "Skip",
        "PackageGuid",
        "the GUID of a content package, the same for every client",
    ),
    (
        "nmt",
        "Abort",
        "PackageGuid",
        "the GUID of a content package, the same for every client",
    ),
    (
        "nmt",
        "NetGUIDAssign",
        "NetGUID",
        "the network id of a replicated object",
    ),
    (
        "rpc",
        "MMOPlayerController_C.ClientTravelInternal",
        "MapPackageGuid",
        "the GUID of the map package to travel to, the same for every client",
    ),
    (
        "rpc",
        "MMOPlayerController_C.NativeServerNftEquip",
        "NftTokenID",
        "id of an NFT token, a public chain identifier",
    ),
    (
        "rpc",
        "MMOPlayerController_C.NativeServerNftUnEquip",
        "NftTokenID",
        "id of an NFT token, a public chain identifier",
    ),
    (
        "rpc",
        "SocialSystemComponent_C.Client_UpdateClientTicketCount",
        "NewTicketCount",
        "number of lucky draw tickets",
    ),
    (
        "struct",
        "BingoEventTicketGenerateResultInfo",
        "TicketBGColor",
        "background colour of a bingo ticket",
    ),
    (
        "struct",
        "BingoEventTicketGenerateResultInfo",
        "DrawTicket",
        "the drawn bingo ticket of the event, a game value",
    ),
    (
        "struct",
        "GameNftInfo",
        "TokenId",
        "id of an NFT token, a public chain identifier",
    ),
    (
        "struct",
        "LuckyDrawParticipantInfo",
        "TicketCount",
        "number of lucky draw tickets",
    ),
    (
        "socketio_event",
        "lucky_detail",
        "total_ticket",
        "number of lucky draw tickets the draw has sold",
    ),
    (
        "struct",
        "LuckyDrawSettings",
        "PerPlayerMaxTicket",
        "most lucky draw tickets per player, a setting",
    ),
    (
        "struct",
        "PlayerSequentialRewards",
        "EventHash",
        "the hash that names a reward event, game data",
    ),
    (
        "struct",
        "QuestTaskStatus",
        "QuestHash",
        "the hash that names a quest, game data",
    ),
];

/// Words of a field name that mark personal data: an identifier of the player's machine or
/// connection, or the address of the player's chain wallet, which links the player to an identity
/// (decisions of the user and the controller in the Task 39c review). Names are split into words at `_` and at
/// case changes (`MacAddrStr` = mac, addr, str; `PlayerIP` = player, ip), so that `mace_r` is no
/// `mac`.
const MACHINE_WORDS: [&str; 8] = [
    "mac",
    "hardware",
    "hwid",
    "motherboard",
    "machine",
    "device",
    "ip",
    "wallet",
];

/// Fields whose name has a machine word but whose value is no personal data, reviewed one by one:
/// (record kind, record key, field path, why).
const NOT_SENSITIVE: [(&str, &str, &str, &str); 3] = [
    (
        "http_object",
        "SelectCharacterResponse",
        "zone_address",
        "the address of the zone server, the same for every client",
    ),
    (
        "struct",
        "PunishmentDetails",
        "AffectIP",
        "a flag: whether a punishment covers the address, not the address",
    ),
    (
        "struct",
        "PunishmentDetails",
        "AffectHardware",
        "a flag: whether a punishment covers the machine, not its id",
    ),
];

/// One field of the catalog: (record kind, record key, field path, its names, `secret`,
/// `sensitive`).
type FieldRow = (&'static str, String, String, Vec<String>, bool, bool);

/// The fields of the records of one kind, nested TCP fields included, read through their serde
/// form so that every field type is covered alike.
fn rows_of(kind: &'static str, records: Value, key: impl Fn(&Value) -> String) -> Vec<FieldRow> {
    fn walk(kind: &'static str, record: &str, path: &str, list: &Value, out: &mut Vec<FieldRow>) {
        for f in list.as_array().into_iter().flatten() {
            let names: Vec<String> = ["name", "wire", "json_name", "client_name"]
                .iter()
                .filter_map(|k| f.get(*k).and_then(Value::as_str).map(str::to_owned))
                .collect();
            let name = names.first().cloned().unwrap_or_default();
            let here = if path.is_empty() {
                name.clone()
            } else {
                format!("{path}.{name}")
            };
            let flag = |key: &str| f.get(key).and_then(Value::as_bool).unwrap_or(false);
            out.push((
                kind,
                record.to_owned(),
                here.clone(),
                names,
                flag("secret"),
                flag("sensitive"),
            ));
            if let Some(nested) = f.get("fields") {
                walk(kind, record, &here, nested, out);
            }
        }
    }
    let mut out = Vec::new();
    for r in records.as_array().into_iter().flatten() {
        let record = key(r);
        for list in ["fields", "params", "handshake_query"] {
            if let Some(l) = r.get(list) {
                walk(kind, &record, "", l, &mut out);
            }
        }
        // TCP: the fields are those of the messages of an opcode.
        for m in r
            .get("sub_opcodes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let message = format!(
                "{record}/{}",
                m.get("name").and_then(Value::as_str).unwrap_or_default()
            );
            if let Some(l) = m.get("fields") {
                walk(kind, &message, "", l, &mut out);
            }
        }
    }
    out
}

fn committed_rows() -> Vec<FieldRow> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let c = load(&root, &b("2026-12-04")).unwrap();
    let name = |r: &Value| r["name"].as_str().unwrap_or_default().to_owned();
    let json = |v: serde_json::Result<Value>| v.unwrap();
    let mut rows = Vec::new();
    rows.extend(rows_of(
        "http_object",
        json(serde_json::to_value(&c.http_objects)),
        name,
    ));
    rows.extend(rows_of(
        "socketio_service",
        json(serde_json::to_value(&c.socketio_services)),
        name,
    ));
    rows.extend(rows_of(
        "socketio_event",
        json(serde_json::to_value(&c.socketio_events)),
        name,
    ));
    rows.extend(rows_of("tcp", json(serde_json::to_value(&c.tcp)), name));
    rows.extend(rows_of(
        "class",
        json(serde_json::to_value(&c.udp_classes)),
        name,
    ));
    rows.extend(rows_of("rpc", json(serde_json::to_value(&c.rpcs)), |r| {
        format!("{}.{}", r["class"].as_str().unwrap_or_default(), name(r))
    }));
    rows.extend(rows_of(
        "struct",
        json(serde_json::to_value(&c.structs)),
        name,
    ));
    rows.extend(rows_of("nmt", json(serde_json::to_value(&c.nmt)), name));
    rows.extend(rows_of(
        "packet",
        json(serde_json::to_value(&c.packets)),
        name,
    ));
    rows
}

fn names_a_credential(names: &[String]) -> bool {
    names.iter().any(|n| {
        let n = n.to_ascii_lowercase();
        CREDENTIAL_MARKS.iter().any(|m| n.contains(m))
    })
}

/// The words of a name, lower case: split at `_` and where the case changes (`IPAddress` = ip,
/// address; `HardwareIDStr` = hardware, id, str).
fn words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut out = Vec::new();
    let mut word = String::new();
    for (i, c) in chars.iter().enumerate() {
        if *c == '_' {
            out.push(std::mem::take(&mut word));
            continue;
        }
        let prev = i.checked_sub(1).and_then(|p| chars.get(p));
        let next = chars.get(i + 1);
        let starts = c.is_ascii_uppercase()
            && prev.is_some_and(|p| {
                p.is_ascii_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_ascii_uppercase() && next.is_some_and(char::is_ascii_lowercase))
            });
        if starts {
            out.push(std::mem::take(&mut word));
        }
        word.push(c.to_ascii_lowercase());
    }
    out.push(word);
    out.retain(|w| !w.is_empty());
    out
}

/// Machine words as they appear run together in a lower-case name (`clientip`, `userhwid`): such a
/// name is one word to [`words`], so these are looked for inside every word. Each is long or rare
/// enough not to occur in another word (`ip` alone would: `ship`, `equip`, `tooltip`).
const MACHINE_INFIXES: [&str; 12] = [
    "hwid",
    "ipaddr",
    "clientip",
    "remoteip",
    "localip",
    "publicip",
    "userip",
    "macaddr",
    "hardwareid",
    "deviceid",
    "machineid",
    "motherboard",
];

fn names_a_machine(names: &[String]) -> bool {
    names.iter().flat_map(|n| words(n)).any(|w| {
        MACHINE_WORDS.contains(&w.as_str()) || MACHINE_INFIXES.iter().any(|i| w.contains(i))
    })
}

/// Checks that every row `matches` selects has the flag `marked` picks, unless `allowed` lists it
/// (and then it has not); every allowlist entry must match. Returns the matched rows.
fn guard(
    rows: &[FieldRow],
    matches: fn(&[String]) -> bool,
    marked: fn(&FieldRow) -> bool,
    allowed: &[(&str, &str, &str, &str)],
    flag: &str,
) -> BTreeSet<String> {
    let allowed: Vec<_> = allowed
        .iter()
        .map(|(kind, record, field, _)| (*kind, *record, *field))
        .collect();
    let mut matched = BTreeSet::new();
    let mut used = BTreeSet::new();
    let mut unmarked = Vec::new();
    for row in rows {
        let (kind, record, path, names) = (row.0, &row.1, &row.2, &row.3);
        if !matches(names) {
            continue;
        }
        let entry = (kind, record.as_str(), path.as_str());
        matched.insert(format!("{kind} {record} {path}"));
        if allowed.contains(&entry) {
            used.insert(entry);
            assert!(
                !marked(row),
                "{kind} {record} {path} is allowlisted and `{flag}`"
            );
        } else if !marked(row) {
            unmarked.push(format!("{kind} {record} {path}"));
        }
    }
    assert!(unmarked.is_empty(), "not marked `{flag}`: {unmarked:#?}");
    let stale: Vec<_> = allowed.iter().filter(|a| !used.contains(*a)).collect();
    assert!(
        stale.is_empty(),
        "allowlist entries that match nothing: {stale:?}"
    );
    matched
}

#[test]
fn every_field_named_like_a_credential_is_marked_secret() {
    let matched = guard(
        &committed_rows(),
        names_a_credential,
        |row| row.4,
        &NOT_SECRET,
        "secret",
    );
    // Vacuum guard: the credentials of the login API are among the matched fields.
    for want in [
        "http_object LoginRequest password",
        "http_object LoginResponse session_key",
        "tcp inventory_full_sync/inventory_full_sync session_key",
        "tcp login/login_result session_guid",
        "nmt Hello EncryptionToken",
        "socketio_event pazar_items hash",
    ] {
        assert!(matched.contains(want), "{want} not matched: {matched:#?}");
    }
    assert!(matched.len() >= 40, "{}", matched.len());
}

#[test]
fn every_field_named_like_a_machine_identifier_is_marked_sensitive() {
    let matched = guard(
        &committed_rows(),
        names_a_machine,
        |row| row.5,
        &NOT_SENSITIVE,
        "sensitive",
    );
    // Vacuum guard: the hardware ids of the login and of the RPC are among the matched fields.
    for want in [
        "http_object LoginRequest mac",
        "http_object LoginRequest motherboard",
        "http_object LoginResponse client_address",
        "rpc MMOPlayerController_C.Server_SetMyMacAddressAndHardwareID MacAddrStr",
        "rpc MMOPlayerController_C.Server_SetMyMacAddressAndHardwareID HardwareIDStr",
        "rpc MMOPlayerController_C.CreateNftCharter WalletAddress",
        "struct LuckyDrawParticipantInfo PlayerWalletAddress",
    ] {
        assert!(matched.contains(want), "{want} not matched: {matched:#?}");
    }
    assert!(matched.len() >= 11, "{}", matched.len());
}

#[test]
fn run_together_lower_case_machine_names_are_found() {
    let machine = |name: &str| names_a_machine(&[name.to_owned()]);
    // G-Q-61: one lower-case word each, which the split at case changes does not separate.
    for name in [
        "clientip",
        "ipaddr",
        "remoteipaddress",
        "userhwid",
        "macaddress",
        "devicehardwareid",
        "machineidstr",
        "Player_clientip",
    ] {
        assert!(machine(name), "{name} not found");
    }
    // Vacuum guard: words that only contain the letters of a machine word stay unmatched.
    for name in [
        "ship",
        "equip",
        "tooltip",
        "macro",
        "description",
        "zipcode",
        "mace_r",
    ] {
        assert!(!machine(name), "{name} found");
    }
}

#[test]
fn names_split_into_words_at_underscores_and_case_changes() {
    assert_eq!(words("MacAddrStr"), ["mac", "addr", "str"]);
    assert_eq!(words("HardwareIDStr"), ["hardware", "id", "str"]);
    assert_eq!(words("IPAddress"), ["ip", "address"]);
    assert_eq!(words("PlayerIP"), ["player", "ip"]);
    assert_eq!(words("mace_r"), ["mace", "r"]);
    assert_eq!(words("iPremiumTime"), ["i", "premium", "time"]);
    assert_eq!(words("zone_address"), ["zone", "address"]);
}
