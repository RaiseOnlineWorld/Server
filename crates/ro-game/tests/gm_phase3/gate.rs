//! **Nobody but a full GM uses a GM function** (K240 (5)): the test walks the client's own list of requests,
//! not a list of ours, so a GM request that gets served later without the check of the account's authority
//! fails here without anybody thinking of it.

use super::*;
use ro_game::gm::is_gm_rpc;
use ro_protocol::matrix;
use ro_protocol::rpcs::RPCS;
use ro_protocol::tables::RpcInfo;

/// GM functions with a handler of their own instead of a [`GmCall`]. Each looks at the account's authority
/// itself.
const OTHERS: [(&str, &str); 5] = [
    // `item/inbound.rs`, `clear_request`.
    ("SocialSystemComponent_C", "Server_ClearMyInventoryRequest"),
    // `instance/craft.rs`, `on_craft_experience`.
    ("SocialSystemComponent_C", "Server_CraftingXPManupulation"),
    // `instance/character_service.rs`, `reload_premium`.
    ("SocialSystemComponent_C", "Server_ReloadPremiumFromDB"),
    // `instance/item_service.rs`, `on_recover`.
    ("MMOPlayerController_C", "Server_RecoverItem"),
    // Phase 7 (`instance/event/ranking.rs`).
    ("SocialSystemComponent_C", "Server_RankReset"),
];

/// GM requests the catalog calls implemented as written on purpose (K218 (2), K219 (7)) without a served
/// [`GmCall`]: no path of the client calls them, so a full GM's call is logged and changes nothing (a
/// [`GmCall::Unserved`]) and anybody else's is a violation.
const LOGGED_ONLY: [&str; 1] = [
    // `docs/phase-4/re-c6-zone-bonus.md`; matrix audit M2 (2026-12-28).
    social::UpdateZoneBonusByZoneIdParams::NAME,
];

/// Parts of names that GM functions have. A request with one of them is a GM function or stands in
/// [`EVERYBODYS`] with its reason.
const MARKS: [&str; 24] = [
    "Gm",
    "GM",
    "Admin",
    "Authority",
    "Cheat",
    "ClearMy",
    "Command",
    "Dump",
    "GetTarget",
    "Kill",
    "Manupulation",
    "OnServer",
    "Override",
    "RankReset",
    "Recast",
    "Recover",
    "Reload",
    "Rob",
    "Scan",
    "SetTarget",
    "Spawn",
    "Test",
    "UpdateMagic",
    "UpdateSkill",
];

/// Requests with such a name that every player may send, and why.
const EVERYBODYS: [(&str, &str); 16] = [
    ("AntiCheatMessageToServer", "the client's report"),
    ("ServerCommandModeAccept", "the commander of an event"),
    ("ServerCommandModeCancel", "the commander of an event"),
    ("ServerCommandModeIsAgree", "the commander of an event"),
    ("ServerCommandModePvpTradeOkey", "the commander of an event"),
    (
        "ServerCommandModePvpTradeReady",
        "the commander of an event",
    ),
    ("Server_ExecutePartyCommand", "the leader of a party"),
    (
        "Server_SocialCommand_ResetPoints",
        "pays for it; the client's word that it is free counts for nothing",
    ),
    (
        "Server_TestShopGiveRewardItem",
        "the server's own switch opens the test shop, for everybody or nobody",
    ),
    ("Server_RaceTestCallback", "not served"),
    // Refused by the catalog before anybody looks at the caller.
    ("Server_GetSpecificCommandStatus", "refused for everybody"),
    ("ServerPremiumReloadShop", "refused for everybody"),
    ("Server_TestCraftingBonusSkill", "refused for everybody"),
    ("TeleportTest", "refused for everybody"),
    ("TestOTPLambdaMethod", "refused for everybody"),
    ("bpf__RunOnServer__pf", "refused for everybody"),
];

/// The requests of the client's classes a player owns.
fn requests() -> impl Iterator<Item = &'static RpcInfo> {
    // `NPC_C` only declares the pawn's functions again; a client has no connection of its own to one, and
    // the catalog refuses them.
    RPCS.iter()
        .filter(|rpc| rpc.direction == ro_protocol::Dir::C2S && rpc.class != "NPC_C")
}

fn is_gms(rpc: &RpcInfo) -> bool {
    is_gm_rpc(rpc.class, rpc.name) || OTHERS.contains(&(rpc.class, rpc.name))
}

#[test]
fn every_request_that_sounds_like_a_gms_is_one_or_says_why_not() {
    let mut named = 0;
    for rpc in requests() {
        if !MARKS.iter().any(|mark| rpc.name.contains(mark)) {
            continue;
        }
        named += 1;
        let everybodys = EVERYBODYS.iter().any(|(name, _)| *name == rpc.name);
        assert_ne!(
            is_gms(rpc),
            everybodys,
            "{}.{}: put it behind the check of the authority (`GmCall`), or say in EVERYBODYS why every \
             player may send it",
            rpc.class,
            rpc.name
        );
    }
    assert!(named > 70, "vacuum guard: {named}");
    for (class, name) in OTHERS {
        assert!(
            requests().any(|r| (r.class, r.name) == (class, name)),
            "{name}"
        );
    }
}

/// `prefix` and zeros, `len` bits.
fn zeros(prefix: &[bool], len: usize) -> Bits {
    let mut w = BitWriter::new();
    for bit in prefix.iter().take(len) {
        w.write_bit(*bit);
    }
    while w.num_bits() < len {
        w.write_bit(false);
    }
    Bits::from_writer(w)
}

/// Parameters of `rpc` that decode: all of them 0 or absent, or, where one must be there, that one 0. Found by
/// trying, so that a request that is new to the server needs nothing here.
fn sample(rpc: &RpcInfo) -> Bits {
    // More than the longest row of the window takes (95 numbers).
    const ROOM: usize = 8_192;
    let prefixes: [&[bool]; 4] = [&[], &[true], &[false, true], &[false, false, true]];
    for prefix in prefixes {
        let long = zeros(prefix, ROOM);
        let mut r = long.reader();
        let used = match matrix::rpc_view(rpc.class, rpc.name, &mut r) {
            Some(Ok(_)) => ROOM - r.remaining(),
            Some(Err(_)) => continue,
            // No codec: the server does not read them either.
            None => 0,
        };
        let bits = zeros(prefix, used);
        let is_read = match decode_gm_call(rpc.class, rpc.name, &bits) {
            Ok(Some(_)) => true,
            // Not a panel call: its own handler reads it.
            Ok(None) => OTHERS.contains(&(rpc.class, rpc.name)),
            Err(_) => false,
        };
        if is_read {
            return bits;
        }
    }
    panic!(
        "{}.{}: no parameters found that decode",
        rpc.class, rpc.name
    );
}

/// The request as one field of a bunch, as `ro_net_ue::rpc::write_rpc` writes it.
fn field(rpc: &RpcInfo) -> BitWriter {
    let class = ro_net_ue::rpc::class_info(rpc.class).unwrap();
    let params = sample(rpc);
    let mut w = BitWriter::new();
    w.write_int_wrapped(
        u32::from(rpc.index.unwrap()),
        u32::from(class.net_field_count.unwrap()) + 1,
    );
    w.write_int_packed(u32::try_from(params.len()).unwrap());
    params.write_to(&mut w);
    w
}

impl Gm {
    /// The client sends `rpc` on the object it belongs to.
    fn sends(&mut self, rpc: &RpcInfo) {
        let field = field(rpc);
        match rpc.class {
            "SocialSystemComponent_C" => self.panel(&[field]),
            "ModularPlayerCharacter_C" => self.pawn_calls(&[field]),
            "MMOPlayerController_C" => {
                let channel = self.h.pc_channel();
                let bunch = self.h.client.actor_calls(channel, true, &[field]);
                self.h.send(&[bunch]);
            }
            other => panic!("a GM request on {other}: say here how it is sent"),
        }
    }

    /// Everything a GM function could have changed on the sender, and the monster beside it.
    fn state(&self) -> String {
        let p = self.player();
        format!(
            "{:?}",
            (
                p.authority,
                p.gm_mode,
                p.level,
                p.gold,
                (p.class, p.race, p.nation),
                p.unit.position,
                p.unit.health,
                &p.inventory,
                self.h.instance.npcs().iter().count(),
                self.h.instance.npc(self.npc).map(|npc| npc.unit.health),
            )
        )
    }

    fn refusals(&self) -> f64 {
        self.violations("unauthorized_gm") + self.violations("unexpected_message")
    }
}

/// Every GM request, one after the other, from a player and from a GM of the lower rank: each is counted
/// against the sender, nothing goes on to World or to the database, no line and no answer comes back, and
/// nothing changed.
#[tokio::test]
async fn nobody_but_a_full_gm_is_served() {
    let all: Vec<&RpcInfo> = requests().filter(|rpc| is_gms(rpc)).collect();
    assert!(all.len() > 60, "vacuum guard: {}", all.len());
    for authority in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        for some in all.chunks(8) {
            let mut g = gm(authority).await;
            // The first call opens the component; what comes at the entry is read here.
            g.panel(&[call(&social::ServerPingParams {}, component())]);
            let _ = drain(&mut g.h.tcp).await;
            let before = g.state();
            for rpc in some {
                let counted = g.refusals();
                g.sends(rpc);
                let name = rpc.name;
                assert!(g.forwards.try_recv().is_err(), "{authority:?} {name}");
                g.no_item_job();
                assert_eq!(g.state(), before, "{authority:?} {name}");
                let lines = drain(&mut g.h.tcp).await;
                assert!(
                    !lines
                        .iter()
                        .any(|m| matches!(m, TcpMessage::WriteLogFromServer(_))),
                    "{authority:?} {name}: {lines:?}"
                );
                if is_gm_rpc(rpc.class, name) {
                    assert_eq!(g.refusals(), counted + 1.0, "{authority:?} {name}");
                }
            }
            assert_eq!(g.violations("malformed_packet"), 0.0, "{authority:?}");
        }
    }
}

/// The same requests from a full GM: none is held against it, and what the catalog calls implemented is
/// served, but for the [`LOGGED_ONLY`] ones, which are only logged. Vacuum guard: each of those is met, implemented
/// and unserved.
#[tokio::test]
async fn a_full_gm_is_not_refused() {
    let all: Vec<&RpcInfo> = requests()
        .filter(|rpc| is_gm_rpc(rpc.class, rpc.name))
        .collect();
    let mut logged = Vec::new();
    for some in all.chunks(8) {
        let mut g = gm(Authority::AuthorityGameMaster).await;
        g.panel(&[call(&social::ServerPingParams {}, component())]);
        for rpc in some {
            let read = decode_gm_call(rpc.class, rpc.name, &sample(rpc))
                .unwrap()
                .unwrap();
            let record = matrix::rpc_record(rpc.class, rpc.name).unwrap();
            if LOGGED_ONLY.contains(&rpc.name) {
                assert!(record.is_implemented(), "{}", rpc.name);
                assert!(
                    !read.is_served(),
                    "{}: served, so no longer logged only",
                    rpc.name
                );
                logged.push(rpc.name);
            } else if record.is_implemented() {
                assert!(read.is_served(), "{}", rpc.name);
            }
            g.sends(rpc);
        }
        assert_eq!(g.violations("unauthorized_gm"), 0.0);
        assert_eq!(g.violations("malformed_packet"), 0.0);
    }
    assert_eq!(logged, LOGGED_ONLY, "vacuum guard");
}
