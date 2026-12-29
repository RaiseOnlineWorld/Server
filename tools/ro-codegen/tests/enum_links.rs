//! The Phase 2 enum and struct review (Phase 2 Task 41, decision K124, `docs/phase-2/enum-review.md`):
//! every Phase 2 wire field that carries a code is linked to its client enum where the evidence
//! allows, with the exact values the server relies on; a code that has no enum stays unlinked; the
//! two channel-rule rows the review took back are Phase 2 rows with the channel rules' shape.
//!
//! The end of the file pins the Phase 2 Task 16b UDP blocks: the correction RPCs' meanings and
//! unconfirmed indices, the GM reply structs and the GM parameters' meanings.

#![allow(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

mod common;

use std::path::Path;

use common::b;
use ro_codegen::model::{RepTy, Rpc};
use ro_codegen::{Catalog, load};

fn committed() -> Catalog {
    load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog"),
        &b("2026-12-04"),
    )
    .unwrap()
}

/// The values of enum `name` as (name without scope, value).
fn values(c: &Catalog, name: &str) -> Vec<(String, i64)> {
    let e = c.enums.iter().find(|e| e.name == name).unwrap();
    e.values
        .iter()
        .map(|v| {
            let short = v.name.rsplit("::").next().unwrap_or(&v.name);
            (short.to_owned(), v.value)
        })
        .collect()
}

fn value(c: &Catalog, name: &str, member: &str) -> i64 {
    values(c, name)
        .into_iter()
        .find(|(n, _)| n == member)
        .unwrap()
        .1
}

fn rpc<'c>(c: &'c Catalog, class: &str, name: &str) -> &'c Rpc {
    c.rpcs
        .iter()
        .find(|r| r.class == class && r.name == name)
        .unwrap()
}

/// Every field of `fields` (nested lists included) as (path of its list, name, enum).
fn collect_enum_fields(
    fields: &[ro_codegen::model::TcpField],
    path: &str,
    out: &mut Vec<(String, String, Option<String>)>,
) {
    for f in fields {
        out.push((path.to_owned(), f.name.clone(), f.enum_name.clone()));
        collect_enum_fields(&f.fields, &format!("{path}.{}", f.name), out);
    }
}

fn param_ty<'c>(r: &'c Rpc, name: &str) -> (&'c RepTy, Option<u8>) {
    let p = r.params.iter().find(|p| p.name == name).unwrap();
    (&p.ty, p.bits)
}

#[test]
fn the_nation_of_a_chat_line_carries_the_nation_enum() {
    let c = committed();
    assert_eq!(
        (value(&c, "Nation", "KARUS"), value(&c, "Nation", "ELMORAD")),
        (1, 2)
    );
    let out = c
        .socketio_events
        .iter()
        .find(|e| e.service.as_str() == "chat_auction" && e.name == "chat_message_out")
        .unwrap();
    let nation = out
        .params
        .iter()
        .find(|p| p.name == "player_nation")
        .unwrap();
    assert_eq!(nation.enum_name.as_deref(), Some("Nation"));
    // Every TCP 0x27 chat line names the sender's nation the same way.
    let chat = c.tcp.iter().find(|o| o.id == 0x27).unwrap();
    let nations: Vec<Option<&str>> = chat
        .sub_opcodes
        .iter()
        .flat_map(|m| m.fields.iter())
        .filter(|f| f.name == "user_nation")
        .map(|f| f.enum_name.as_deref())
        .collect();
    assert_eq!(
        nations.len(),
        8,
        "vacuum guard: the 0x27 lines with a nation"
    );
    assert!(nations.iter().all(|n| *n == Some("Nation")), "{nations:?}");
}

#[test]
fn the_chat_message_type_carries_emessagetype() {
    let c = committed();
    for (direction, event) in [("c2s", "chat_message"), ("s2c", "chat_message_out")] {
        let e = c
            .socketio_events
            .iter()
            .find(|e| e.direction.as_str() == direction && e.name == event)
            .unwrap();
        let t = e.params.iter().find(|p| p.name == "message_type").unwrap();
        assert_eq!(t.enum_name.as_deref(), Some("EMessageType"), "{event}");
    }
    // K126: the delivered types.
    assert_eq!(
        [
            value(&c, "EMessageType", "Say"),
            value(&c, "EMessageType", "Yell"),
            value(&c, "EMessageType", "Whisper"),
            value(&c, "EMessageType", "Global"),
        ],
        [1, 2, 6, 8]
    );
}

#[test]
fn the_system_message_and_the_gm_rpcs_carry_their_enums() {
    let c = committed();
    let system = rpc(&c, "SocialSystemComponent_C", "Client_ReceiveSystemMessage");
    assert_eq!(
        param_ty(system, "SystemMessageType"),
        (&RepTy::Enum("MMO_ESystemMessageType".to_owned()), Some(4))
    );
    assert_eq!(value(&c, "MMO_ESystemMessageType", "Alert"), 1);
    for (class, name) in [
        ("SocialSystemComponent_C", "Server_GmChangeGmMode"),
        ("ModularPlayerCharacter_C", "MulticatNewGmMode"),
    ] {
        assert_eq!(
            param_ty(rpc(&c, class, name), "NewGmMode").0,
            &RepTy::Enum("EGmModeType".to_owned()),
            "{name}"
        );
    }
    assert_eq!(
        values(&c, "EGmModeType")
            .into_iter()
            .filter(|(n, _)| !n.ends_with("_MAX"))
            .collect::<Vec<_>>(),
        [
            ("NoGmMode".to_owned(), 0),
            ("HideGmMode".to_owned(), 1),
            ("FxGmMode".to_owned(), 2),
            ("GmMode".to_owned(), 3),
        ]
    );
    let authority = rpc(
        &c,
        "SocialSystemComponent_C",
        "Server_GmUpdatePlayerAuthority",
    );
    assert_eq!(
        param_ty(authority, "NewAuthority").0,
        &RepTy::Enum("AuthorityTypes".to_owned())
    );
    let authorities: Vec<i64> = values(&c, "AuthorityTypes")
        .into_iter()
        .filter(|(n, _)| !n.ends_with("_MAX"))
        .map(|(_, v)| v)
        .collect();
    assert_eq!(authorities, [0, 1, 11, 12, 250, 255]);
    // The account's GM level on the zone TCP (K94 P4): the self state, the actor list and the 0x31
    // record carry the same enum (Task 41).
    let mut tcp_authorities = Vec::new();
    for op in &c.tcp {
        for m in &op.sub_opcodes {
            collect_enum_fields(
                &m.fields,
                &format!("{:#04x}:{}", op.id, m.name),
                &mut tcp_authorities,
            );
        }
    }
    let mut linked: Vec<&str> = tcp_authorities
        .iter()
        .filter(|(_, name, e)| name == "authority" && e.as_deref() == Some("AuthorityTypes"))
        .map(|(path, ..)| path.as_str())
        .collect();
    linked.sort_unstable();
    assert_eq!(
        linked,
        [
            "0x03:actor_spawn_full_list.entries.character.full_body",
            "0x03:actor_spawn_self_full.character",
            "0x31:inventory_full_sync"
        ]
    );
    let nation = rpc(&c, "SocialSystemComponent_C", "Server_GmChangeNation");
    assert_eq!(
        param_ty(nation, "NewNation").0,
        &RepTy::Enum("Nation".to_owned())
    );
}

#[test]
fn a_code_without_a_client_enum_stays_unlinked() {
    // 0x38: the client switches on 1, 2, 3 and a default (peer RE Task 8a batch 2), no enum; the
    // 0x05/0x03 destination index (a position in the gate's menu) matches no enum. (Server_JoinChannelID's
    // ChannelType is linked since Phase 6: the class exports of both builds name EChannelTypes as its
    // parameter's enum, docs/phase-4/enum-widths.md.)
    let c = committed();
    let field = |op: u8, message: &str, name: &str| {
        let o = c.tcp.iter().find(|o| o.id == op).unwrap();
        let m = o.sub_opcodes.iter().find(|m| m.name == message).unwrap();
        m.fields
            .iter()
            .find(|f| f.name == name)
            .unwrap()
            .enum_name
            .clone()
    };
    assert_eq!(field(0x38, "town_teleport_reject", "reject_reason"), None);
    assert_eq!(
        field(0x05, "gate_teleport_request", "destination_index"),
        None
    );
    let join = rpc(&c, "SocialSystemComponent_C", "Server_JoinChannelID");
    assert_eq!(
        param_ty(join, "ChannelType").0,
        &RepTy::Enum("MMO_EChannelTypes".to_owned())
    );
}

/// Task 41 took the pair back to phase 2 as the channel rules; K136 (the Phase 2 acceptance) moved
/// it to phase 8 because neither side ever sent it. The parameter meanings stay.
#[test]
fn the_channel_rule_status_rows_carry_the_channel_rules() {
    let c = committed();
    let request = rpc(
        &c,
        "SocialSystemComponent_C",
        "Server_GetSpecificCommandStatus",
    );
    assert_eq!(request.phase, Some(8));
    assert!(request.params.is_empty());
    let status = rpc(
        &c,
        "SocialSystemComponent_C",
        "Client_GetSpecificCommandStatus",
    );
    assert_eq!(status.phase, Some(8));
    let rules = c
        .structs
        .iter()
        .find(|s| s.name == "ChannelSpesificRulesData")
        .unwrap();
    // The rules after ChannelId, in order: IsRowEnable, then the five Is…Disabled flags.
    let rule_names: Vec<&str> = rules
        .fields
        .iter()
        .skip(1)
        .map(|f| f.name.as_str())
        .collect();
    let params: Vec<&str> = status.params.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        params.len(),
        rule_names.len(),
        "{params:?} / {rule_names:?}"
    );
    assert_eq!(rule_names[0], "IsRowEnable");
    for (param, rule) in params.iter().zip(&rule_names).skip(1) {
        assert_eq!(Some(*param), rule.strip_prefix("Is"), "{param} / {rule}");
    }
    assert!(status.params.iter().all(|p| p.ty == RepTy::Bool));
}

// ------------------------------------------------------------------------------------------------
// Phase 2 Task 16b: the peer's UDP blocks
// ------------------------------------------------------------------------------------------------

/// The build-layer RPC record of `class.name` as TOML.
fn build_record(class: &str, name: &str) -> toml::Value {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/builds/2026-12-04/udp/rpcs.toml");
    let doc: toml::Value = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    doc["rpc"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["class"].as_str() == Some(class) && r["name"].as_str() == Some(name))
        .cloned()
        .unwrap()
}

#[test]
fn the_correction_rpcs_have_meanings_and_unconfirmed_indices() {
    let c = committed();
    for (class, name) in [
        ("MMOPlayerController_C", "ClientSetLocation"),
        ("ModularPlayerCharacter_C", "ClientAdjustPosition"),
        ("NPC_C", "ClientAdjustPosition"),
        ("ModularPlayerCharacter_C", "MulticastResetLocation"),
    ] {
        let r = rpc(&c, class, name);
        assert!(!r.params.is_empty(), "{class}.{name}");
        for p in &r.params {
            assert!(!p.meaning.trim().is_empty(), "{class}.{name}.{}", p.name);
        }
    }
    // The indices 12 and 216 stay guessed until a live send or a net cache index dump.
    for (class, name, index) in [
        ("MMOPlayerController_C", "ClientSetLocation", 12),
        ("ModularPlayerCharacter_C", "MulticastResetLocation", 216),
    ] {
        let record = build_record(class, name);
        assert_eq!(record["index"].as_integer(), Some(index), "{class}.{name}");
        assert_eq!(record["status"].as_str(), Some("guessed"), "{class}.{name}");
        assert_eq!(
            rpc(&c, class, name).index,
            Some(u16::try_from(index).unwrap())
        );
    }
    // The Transform members the reset carries have meanings too.
    let transform = c.structs.iter().find(|s| s.name == "Transform").unwrap();
    assert!(
        transform
            .fields
            .iter()
            .all(|f| !f.meaning.trim().is_empty())
    );
}

#[test]
fn the_gm_reply_structs_are_catalogued() {
    let c = committed();
    let list = rpc(
        &c,
        "SocialSystemComponent_C",
        "Client_Client_GetActiveZoneList",
    );
    assert_eq!(
        param_ty(list, "ZoneList").0,
        &RepTy::Array(Box::new(RepTy::Struct(
            "ZoneNetWorkOnlineServer".to_owned()
        )))
    );
    let members = |name: &str| -> Vec<String> {
        c.structs
            .iter()
            .find(|s| s.name == name)
            .unwrap()
            .fields
            .iter()
            .map(|f| f.name.clone())
            .collect()
    };
    assert_eq!(
        members("ZoneNetWorkOnlineServer"),
        [
            "m_nZoneNumber",
            "MainZoneNumber",
            "MaxUser",
            "MaxLogin",
            "TotalUser",
            "PremUsersPercent",
            "ZoneIP",
            "ZonePort",
            "ZoneName",
            "ZoneSpesificParameters"
        ]
    );
    assert_eq!(
        members("BeaconRegisterUser"),
        ["ZoneID", "UserName", "PlayerID", "SessionId", "ClanID"]
    );
    // The portal beacon's replies have no index: their class is not in the client's net tables.
    // K363 carried them to phase 9 (K366 (5)); K398 (1) closed them as never sent, back in phase 8.
    for name in ["ClientGetUserInfo", "ClientGetUserInfoFailed"] {
        let r = rpc(&c, "MMOOnlineBeaconClientServer", name);
        assert_eq!(r.index, None, "{name}");
        assert_eq!(r.phase, Some(8), "{name}");
    }
}

#[test]
fn every_phase_two_gm_parameter_has_a_meaning() {
    let c = committed();
    let rows: Vec<&Rpc> = c
        .rpcs
        .iter()
        .filter(|r| r.class == "SocialSystemComponent_C" && r.name.starts_with("Server_Gm"))
        .collect();
    assert!(rows.len() >= 25, "only {} Server_Gm* records", rows.len());
    for r in rows {
        for p in &r.params {
            assert!(!p.meaning.trim().is_empty(), "{}.{}", r.name, p.name);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Phase 3 Task 2 (K124, `docs/phase-3/enum-review.md`): the 14 catalog links of the review.
// ---------------------------------------------------------------------------------------------

#[test]
fn the_combat_actor_selectors_carry_replication_type() {
    let c = committed();
    assert_eq!(
        [
            value(&c, "ReplicationType", "PlayerRep"),
            value(&c, "ReplicationType", "AIRep"),
            value(&c, "ReplicationType", "OtherRep"),
        ],
        [0, 1, 2]
    );
    // The six selectors that are the 2nd argument of the actor resolver 0x14565FE00, and the three
    // Task 16 added: the target registries of the c2s 0x06 basic-attack request and of the c2s 0x19
    // mode 1 cast (captured: 1 for every monster target), and the s2c 0x21 target realm, whose
    // resolver call the R3-06 Ghidra pass read.
    let mut linked = Vec::new();
    for op in c
        .tcp
        .iter()
        .filter(|o| matches!(o.id, 0x06 | 0x14 | 0x16 | 0x19 | 0x21))
    {
        for m in &op.sub_opcodes {
            let mut all = Vec::new();
            collect_enum_fields(&m.fields, "", &mut all);
            for (_, name, e) in all {
                if e.as_deref() == Some("ReplicationType") {
                    linked.push(format!("{:#04x}:{}:{name}", op.id, m.name));
                }
            }
        }
    }
    linked.sort_unstable();
    assert_eq!(linked.len(), 9, "vacuum guard: {linked:?}");
    for (op, message, name) in [
        (0x06, "player_attack_event", "target_registry"),
        (0x06, "basic_attack_request", "target_registry"),
        (0x14, "actor_skill_effect", "actor_type"),
        (0x16, "skill_lock_removed_broadcast", "actor_type"),
        (0x19, "skill_cast_phase_broadcast", "actor_type"),
        (0x19, "skill_cast", "target_registry"),
        (0x21, "magic_attack_arrow_apply", "caster_realm"),
        (0x21, "magic_attack_arrow_apply", "target_realm"),
        (
            0x21,
            "server_player_magic_attack_arrow_targeted",
            "target_realm",
        ),
    ] {
        let wanted = format!("{op:#04x}:{message}:{name}");
        assert!(linked.contains(&wanted), "{wanted} in {linked:?}");
    }
}

#[test]
fn the_unconfirmed_actor_selectors_stay_unlinked() {
    // Review 1a: each note calls the byte the actor-table key but names no resolver call.
    let c = committed();
    for (op, name) in [
        (0x19, "secondary_target_registry"),
        (0x15, "actor_registry"),
    ] {
        let o = c.tcp.iter().find(|o| o.id == op).unwrap();
        let mut all = Vec::new();
        for m in &o.sub_opcodes {
            collect_enum_fields(&m.fields, "", &mut all);
        }
        let hits: Vec<_> = all.iter().filter(|(_, n, _)| n == name).collect();
        assert!(!hits.is_empty(), "vacuum guard: {op:#04x} {name}");
        assert!(hits.iter().all(|(_, _, e)| e.is_none()), "{op:#04x} {name}");
    }
}

#[test]
fn the_cast_mode_carries_magic_send_type() {
    let c = committed();
    assert_eq!(
        [
            value(&c, "MagicSendType", "Target"),
            value(&c, "MagicSendType", "TargetLocation"),
            value(&c, "MagicSendType", "BosYolla"),
            value(&c, "MagicSendType", "PartyId"),
        ],
        [1, 2, 3, 4]
    );
    let o = c.tcp.iter().find(|o| o.id == 0x19).unwrap();
    let cast: Vec<_> = o
        .sub_opcodes
        .iter()
        .flat_map(|m| m.fields.iter())
        .filter(|f| f.name == "cast_mode")
        .collect();
    assert_eq!(cast.len(), 1, "vacuum guard");
    assert_eq!(cast[0].enum_name.as_deref(), Some("MagicSendType"));
    // Task 16 (study S18, R3-06 as corrected in ee0f7661): the byte that the first pass called
    // `caster_type` (c2s) and `hit_type` (s2c) is the magic phase in both directions, 1 casting and
    // 3 effecting.
    assert_eq!(
        [
            value(&c, "MagicOpcodeBluePrint", "MAGIC_CASTING"),
            value(&c, "MagicOpcodeBluePrint", "MAGIC_EFFECTING"),
        ],
        [1, 3]
    );
    let mut phases: Vec<_> = o
        .sub_opcodes
        .iter()
        .flat_map(|m| m.fields.iter().map(move |f| (m.name.as_str(), f)))
        .filter(|(_, f)| f.name == "phase")
        .map(|(m, f)| (m, f.enum_name.as_deref()))
        .collect();
    phases.sort_unstable();
    assert_eq!(
        phases,
        [
            ("skill_cast", Some("MagicOpcodeBluePrint")),
            ("skill_cast_phase_broadcast", Some("MagicOpcodeBluePrint")),
        ]
    );
    assert!(
        o.sub_opcodes
            .iter()
            .flat_map(|m| m.fields.iter())
            .all(|f| f.name != "caster_type" && f.name != "hit_type")
    );
    // The skill result's refusal reason is `SkillFailedType` (R3-06).
    let result = c.tcp.iter().find(|o| o.id == 0x20).unwrap();
    let failed = result.sub_opcodes[0]
        .fields
        .iter()
        .find(|f| f.name == "failed_type")
        .unwrap();
    assert_eq!(failed.enum_name.as_deref(), Some("SkillFailedType"));
}

#[test]
fn the_item_flag_of_every_tcp_slot_copy_carries_item_flag() {
    let c = committed();
    assert_eq!(value(&c, "ItemFlag", "ITEM_FLAG_NONE"), 0);
    assert_eq!(value(&c, "ItemFlag", "ITEM_FLAG_RENTED"), 1);
    let mut found = Vec::new();
    for op in c.tcp.iter().filter(|o| matches!(o.id, 0x29 | 0x30)) {
        for m in &op.sub_opcodes {
            let mut all = Vec::new();
            collect_enum_fields(&m.fields, &format!("{:#04x}:{}", op.id, m.name), &mut all);
            for (path, name, e) in all {
                if matches!(
                    name.as_str(),
                    "item_flag" | "new_slot_item_flag" | "old_slot_item_flag"
                ) && e.as_deref() == Some("ItemFlag")
                {
                    found.push(format!("{path}.{name}"));
                }
            }
        }
    }
    found.sort_unstable();
    assert_eq!(found.len(), 5, "vacuum guard: {found:?}");
}

#[test]
fn the_death_notice_and_the_repair_slot_carry_their_enums() {
    let c = committed();
    let r = rpc(&c, "ModularPlayerCharacter_C", "ClinetDeatNotice");
    for name in ["DeatNation", "KillerNation"] {
        let (ty, bits) = param_ty(r, name);
        assert_eq!(ty, &RepTy::Enum("Nation".to_owned()), "{name}");
        assert_eq!(bits, Some(3), "{name}: the width follows the enum");
    }
    // The twin's parameters agree with the Blueprint ones.
    let native = rpc(&c, "ModularPlayerCharacter_C", "ClinetNativeDeatNotice");
    assert_eq!(
        param_ty(native, "bpp__DeatNation__pf"),
        param_ty(r, "DeatNation")
    );
    // R3-11 live read: the two remaining EnumProperty parameters carry named enums.
    assert_eq!(
        param_ty(r, "DeadNoticeType"),
        (&RepTy::Enum("EDeathNoticeType".to_owned()), Some(3))
    );
    assert_eq!(value(&c, "EDeathNoticeType", "DeathNoticeNone"), 3);
    let repair = rpc(&c, "ModularPlayerCharacter_C", "EquipItemRepair");
    assert_eq!(
        param_ty(repair, "equipSlotIndex"),
        (&RepTy::Enum("EquipmentType".to_owned()), Some(8))
    );
    // Not the NPC_C class: it carries only the native twin.
    assert!(
        !c.rpcs
            .iter()
            .any(|x| x.class == "NPC_C" && x.name == "ClinetDeatNotice")
    );
}
